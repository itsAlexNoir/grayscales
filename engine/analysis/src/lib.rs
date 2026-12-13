//! Value analysis using published methods: CIE L* and Rec.601 luma, Gaussian
//! blur by repeated box blurs, and multi-level Otsu thresholds.

mod check;
mod materials;
mod plan;
mod shapes;
mod sheet;

pub use check::{Comparison, compare, straighten};
pub use materials::{
    Candidate, Gap, Grade, Mix, PAPER, Reach, Redrawn, Used, mix, paper_tone, redraw, scale,
    swatch_colour,
};
pub use plan::{Step, paper_group, step, step_count, toned_step, whites};
pub use shapes::{ColourGroups, area_filter, area_open, blocks, colour_groups};
pub use sheet::{
    A4, PAGE_MARGIN, PAGE_OVERLAP, Rect, crops, edge_map, outline_sheet, transfer_pages, warm_cool,
};

/// One byte of value per pixel.
#[derive(Clone)]
pub struct Gray {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Measure {
    /// CIE L*, scaled from 0..100 to 0..255. Follows perceived lightness.
    Lightness,
    /// Rec.601 weights on the encoded values.
    Luma,
}

fn linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// L* of a relative luminance, scaled to 0..255.
fn lightness(y: f32) -> u8 {
    let l = if y > 0.008856 {
        116.0 * y.cbrt() - 16.0
    } else {
        903.3 * y
    };
    (l * 2.55).round().clamp(0.0, 255.0) as u8
}

/// Steps in the luminance table. Fine enough for the dark end, where L* is steepest.
const Y_STEPS: usize = 1 << 14;

/// Changes to the reference picture, applied before anything else sees it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Adjust {
    /// Added to every channel, -0.5 to 0.5.
    pub brightness: f32,
    /// Scales channels about the middle, 0.5 to 2.
    pub contrast: f32,
    /// 0 is gray, 1 unchanged, 2 twice as colourful.
    pub saturation: f32,
}

impl Default for Adjust {
    fn default() -> Self {
        Adjust {
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
        }
    }
}

impl Adjust {
    /// One colour, adjusted. The display shader does the same.
    pub fn apply(self, rgb: [u8; 3]) -> [u8; 3] {
        if self == Adjust::default() {
            return rgb;
        }
        let c = rgb.map(|v| {
            ((v as f32 / 255.0 - 0.5) * self.contrast + 0.5 + self.brightness).clamp(0.0, 1.0)
        });
        let gray = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        c.map(|v| ((gray + (v - gray) * self.saturation).clamp(0.0, 1.0) * 255.0).round() as u8)
    }
}

/// Converts RGBA8 (alpha ignored) to values.
pub fn to_gray(rgba: &[u8], width: usize, height: usize, measure: Measure) -> Gray {
    assert_eq!(rgba.len(), width * height * 4);
    let pixels = rgba.as_chunks::<4>().0.iter();
    let data = match measure {
        Measure::Luma => pixels
            .map(|p| {
                (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).round() as u8
            })
            .collect(),
        Measure::Lightness => {
            let lin: [f32; 256] = std::array::from_fn(|i| linear(i as u8));
            let table: Vec<u8> = (0..=Y_STEPS)
                .map(|i| lightness(i as f32 / Y_STEPS as f32))
                .collect();
            pixels
                .map(|p| {
                    let y = 0.2126 * lin[p[0] as usize]
                        + 0.7152 * lin[p[1] as usize]
                        + 0.0722 * lin[p[2] as usize];
                    table[((y * Y_STEPS as f32 + 0.5) as usize).min(Y_STEPS)]
                })
                .collect()
        }
    };
    Gray {
        width,
        height,
        data,
    }
}

/// Running-sum box blur of one line with clamped edges.
fn box_line(src: &[u8], dst: &mut [u8], r: usize) {
    let n = src.len();
    let at = |i: isize| src[i.clamp(0, n as isize - 1) as usize] as u32;
    let window = 2 * r as u32 + 1;
    let r = r as isize;
    let mut sum: u32 = (-r..=r).map(at).sum();
    for (i, out) in dst.iter_mut().enumerate() {
        *out = ((sum + window / 2) / window) as u8;
        sum += at(i as isize + r + 1);
        sum -= at(i as isize - r);
    }
}

/// Approximates a Gaussian of standard deviation `sigma` with three box blurs.
pub fn blur(g: &Gray, sigma: f32) -> Gray {
    // A box of radius r has variance r(r+1)/3; three of them add up to sigma^2.
    let r = (((1.0 + 4.0 * sigma * sigma).sqrt() - 1.0) / 2.0).round() as usize;
    let mut out = g.clone();
    if r == 0 || g.data.is_empty() {
        return out;
    }
    let (w, h) = (g.width, g.height);
    let mut line = vec![0; w];
    let mut tmp = vec![0; w * h];
    let mut sums = vec![0u32; w];
    for _ in 0..3 {
        for row in out.data.chunks_exact_mut(w) {
            line[..w].copy_from_slice(row);
            box_line(&line[..w], row, r);
        }
        box_columns(&out.data, &mut tmp, &mut sums, w, r);
        std::mem::swap(&mut out.data, &mut tmp);
    }
    out
}

/// The same box blur down every column, walking whole rows so memory is read in order.
fn box_columns(src: &[u8], dst: &mut [u8], sums: &mut [u32], w: usize, r: usize) {
    let h = (src.len() / w) as isize;
    let row = |y: isize| &src[y.clamp(0, h - 1) as usize * w..][..w];
    let window = 2 * r as u32 + 1;
    let r = r as isize;
    sums.fill(0);
    for y in -r..=r {
        sums.iter_mut()
            .zip(row(y))
            .for_each(|(s, &v)| *s += v as u32);
    }
    for (y, out) in (0..).zip(dst.chunks_exact_mut(w)) {
        for (o, &s) in out.iter_mut().zip(sums.iter()) {
            *o = ((s + window / 2) / window) as u8;
        }
        for ((s, &add), &sub) in sums.iter_mut().zip(row(y + r + 1)).zip(row(y - r)) {
            *s = *s + add as u32 - sub as u32;
        }
    }
}

pub fn histogram(g: &Gray) -> [u32; 256] {
    let mut h = [0; 256];
    for &v in &g.data {
        h[v as usize] += 1;
    }
    h
}

/// Cuts for `n` groups of equal width. A cut is the first value of its group.
pub fn equal_cuts(n: usize) -> Vec<u16> {
    (1..n).map(|i| (i * 256 / n) as u16).collect()
}

/// Exact multi-level Otsu: the cuts that maximise between-class variance,
/// found by dynamic programming. Returns fewer than `n - 1` cuts when the
/// image has fewer than `n` distinct values. A picture of one value has nothing
/// to fit, so it gets equal cuts: white paper stays in the lightest group.
pub fn otsu_cuts(hist: &[u32; 256], n: usize) -> Vec<u16> {
    let mut count = [0f64; 257];
    let mut sum = [0f64; 257];
    for i in 0..256 {
        count[i + 1] = count[i] + hist[i] as f64;
        sum[i + 1] = sum[i] + hist[i] as f64 * i as f64;
    }
    let distinct = hist.iter().filter(|&&c| c > 0).count();
    if distinct < 2 {
        return equal_cuts(n);
    }
    let n = n.min(distinct);
    if n < 2 {
        return Vec::new();
    }
    // Score of a class holding values a..b. Maximising the sum of
    // sum^2/count is equivalent to maximising between-class variance.
    let score = |a: usize, b: usize| {
        let c = count[b] - count[a];
        if c == 0.0 {
            0.0
        } else {
            (sum[b] - sum[a]).powi(2) / c
        }
    };
    let mut best: Vec<f64> = (0..=256).map(|b| score(0, b)).collect();
    let mut from = vec![[0usize; 257]; n];
    for (k, from_k) in from.iter_mut().enumerate().skip(1) {
        let mut next = vec![f64::MIN; 257];
        for b in k + 1..=256 {
            for (a, &prefix) in best.iter().enumerate().take(b).skip(k) {
                let s = prefix + score(a, b);
                if s > next[b] {
                    next[b] = s;
                    from_k[b] = a;
                }
            }
        }
        best = next;
    }
    let mut cuts = vec![0u16; n - 1];
    let mut b = 256;
    for k in (1..n).rev() {
        b = from[k][b];
        cuts[k - 1] = b as u16;
    }
    cuts
}

/// Group index of every pixel.
pub fn group(g: &Gray, cuts: &[u16]) -> Vec<u8> {
    let lut: [u8; 256] =
        std::array::from_fn(|v| cuts.iter().filter(|&&c| v as u16 >= c).count() as u8);
    g.data.iter().map(|&v| lut[v as usize]).collect()
}

/// Evenly spaced grays from dark to light, one per group.
pub fn gray_palette(n: usize) -> Vec<u8> {
    match n {
        0 => Vec::new(),
        1 => vec![128],
        _ => (0..n).map(|i| (i * 255 / (n - 1)) as u8).collect(),
    }
}

/// Marks pixels whose right or lower neighbour is in another group.
pub fn outlines(groups: &[u8], width: usize) -> Vec<bool> {
    groups
        .iter()
        .enumerate()
        .map(|(i, &g)| {
            let right = (i + 1) % width != 0 && groups.get(i + 1).is_some_and(|&n| n != g);
            let below = groups.get(i + width).is_some_and(|&n| n != g);
            right || below
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(width: usize, data: Vec<u8>) -> Gray {
        Gray {
            width,
            height: data.len() / width,
            data,
        }
    }

    #[test]
    fn value_measures_on_known_colours() {
        let rgba = [255, 255, 255, 255, 0, 0, 0, 255, 255, 0, 0, 255];
        assert_eq!(to_gray(&rgba, 3, 1, Measure::Luma).data, [255, 0, 76]);
        // Pure red has L* = 53.2.
        assert_eq!(to_gray(&rgba, 3, 1, Measure::Lightness).data, [255, 0, 136]);
    }

    #[test]
    fn equal_cuts_split_the_range() {
        assert_eq!(equal_cuts(4), [64, 128, 192]);
        assert_eq!(
            group(&gray(4, vec![63, 64, 191, 192]), &equal_cuts(4)),
            [0, 1, 2, 3]
        );
    }

    #[test]
    fn otsu_separates_clusters() {
        let mut data = vec![100; 50];
        data.extend(vec![130; 50]);
        data.extend(vec![160; 50]);
        let g = gray(150, data);
        let cuts = otsu_cuts(&histogram(&g), 3);
        let groups = group(&g, &cuts);
        assert_eq!((groups[0], groups[50], groups[100]), (0, 1, 2));
        // Only three values exist, so asking for five gives two cuts.
        assert_eq!(otsu_cuts(&histogram(&g), 5).len(), 2);
    }

    #[test]
    fn a_flat_picture_keeps_its_own_lightness() {
        for (value, expected) in [(255, 2), (128, 1), (0, 0)] {
            let g = gray(4, vec![value; 16]);
            let cuts = otsu_cuts(&histogram(&g), 3);
            assert_eq!(cuts.len(), 2);
            assert_eq!(group(&g, &cuts)[0], expected);
        }
        assert!(otsu_cuts(&histogram(&gray(1, vec![255])), 1).is_empty());
    }

    #[test]
    fn blur_keeps_flat_areas_and_softens_edges() {
        let mut data = vec![0; 32 * 32];
        data.iter_mut()
            .enumerate()
            .filter(|(i, _)| i % 32 >= 16)
            .for_each(|(_, v)| *v = 200);
        let out = blur(&gray(32, data), 2.0);
        assert_eq!((out.data[0], out.data[31]), (0, 200));
        assert!(out.data[16] > 50 && out.data[16] < 150);
    }

    #[test]
    fn outlines_follow_group_borders() {
        assert_eq!(outlines(&[0, 0, 1, 1], 4), [false, true, false, false]);
    }
}
