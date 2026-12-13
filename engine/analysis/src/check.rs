//! Checking a painting against its reference: a photo of the work is
//! straightened from its four corners, and both are compared in the same values.

use crate::{Gray, Measure, blur, gray_palette, group, histogram, to_gray};

/// The part of `rgba` inside `corners`, as a `out_w` x `out_h` rectangle.
/// Corners are in pixels: top left, top right, bottom right, bottom left.
pub fn straighten(
    rgba: &[u8],
    width: usize,
    height: usize,
    corners: [[f32; 2]; 4],
    out_w: usize,
    out_h: usize,
) -> Vec<u8> {
    assert_eq!(rgba.len(), width * height * 4);
    // The projective map from the unit square to the four corners.
    let [p0, p1, p2, p3] = corners.map(|p| [p[0] as f64, p[1] as f64]);
    let sum = [p0[0] - p1[0] + p2[0] - p3[0], p0[1] - p1[1] + p2[1] - p3[1]];
    let a = [p1[0] - p2[0], p1[1] - p2[1]];
    let b = [p3[0] - p2[0], p3[1] - p2[1]];
    let cross = a[0] * b[1] - b[0] * a[1];
    let (g, h) = if cross.abs() < 1e-9 {
        (0.0, 0.0)
    } else {
        (
            (sum[0] * b[1] - b[0] * sum[1]) / cross,
            (a[0] * sum[1] - sum[0] * a[1]) / cross,
        )
    };
    let x = [p1[0] - p0[0] + g * p1[0], p3[0] - p0[0] + h * p3[0], p0[0]];
    let y = [p1[1] - p0[1] + g * p1[1], p3[1] - p0[1] + h * p3[1], p0[1]];

    let mut out = Vec::with_capacity(out_w * out_h * 4);
    let last = [
        width.saturating_sub(1) as f64,
        height.saturating_sub(1) as f64,
    ];
    for row in 0..out_h {
        let v = (row as f64 + 0.5) / out_h as f64;
        for column in 0..out_w {
            let u = (column as f64 + 0.5) / out_w as f64;
            let w = g * u + h * v + 1.0;
            let at =
                |m: [f64; 3], last: f64| ((m[0] * u + m[1] * v + m[2]) / w - 0.5).clamp(0.0, last);
            let (sx, sy) = (at(x, last[0]), at(y, last[1]));
            let (x0, y0) = (sx as usize, sy as usize);
            let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
            let (fx, fy) = (sx - x0 as f64, sy - y0 as f64);
            for c in 0..4 {
                let px = |x: usize, y: usize| rgba[(y * width + x) * 4 + c] as f64;
                let top = px(x0, y0) * (1.0 - fx) + px(x1, y0) * fx;
                let bottom = px(x0, y1) * (1.0 - fx) + px(x1, y1) * fx;
                out.push((top * (1.0 - fy) + bottom * fy).round() as u8);
            }
        }
    }
    out
}

/// The reference and the work in the same values, and where they differ.
pub struct Comparison {
    /// RGBA, grays.
    pub reference: Vec<u8>,
    /// RGBA, grays.
    pub work: Vec<u8>,
    /// RGBA: pale gray where the work is right, blue where it is too light,
    /// orange where it is too dark.
    pub difference: Vec<u8>,
    /// The share of the picture in each, 0 to 1.
    pub too_light: f32,
    pub too_dark: f32,
}

const TOO_LIGHT: [u8; 3] = [36, 104, 214];
const TOO_DARK: [u8; 3] = [224, 112, 24];

/// The darkest and lightest values, leaving out specks and glints.
fn range(g: &Gray) -> (f32, f32) {
    let hist = histogram(g);
    let total: u32 = hist.iter().sum();
    let at = |share: f32| {
        let mut seen = 0;
        hist.iter()
            .position(|&n| {
                seen += n;
                seen as f32 > share * total as f32
            })
            .unwrap_or(255) as f32
    };
    (at(0.02), at(0.98))
}

/// Compares two pictures of the same size in the values that `cuts` divides
/// the reference into. A photo's exposure depends on the room, so the work's darkest and
/// lightest points are first moved onto the reference's.
pub fn compare(
    reference: &[u8],
    work: &[u8],
    width: usize,
    height: usize,
    cuts: &[u16],
    sigma: f32,
    measure: Measure,
) -> Comparison {
    let reference = blur(&to_gray(reference, width, height, measure), sigma);
    let mut work = blur(&to_gray(work, width, height, measure), sigma);
    let (low, high) = range(&reference);
    let (from, to) = range(&work);
    // A flat picture has no range to stretch.
    if to - from >= 24.0 && high - low >= 24.0 {
        let scale = (high - low) / (to - from);
        for v in &mut work.data {
            *v = ((*v as f32 - from) * scale + low).round().clamp(0.0, 255.0) as u8;
        }
    }
    let wanted = group(&reference, cuts);
    let found = group(&work, cuts);
    let palette = gray_palette(cuts.len() + 1);
    let shown = |groups: &[u8]| {
        groups
            .iter()
            .flat_map(|&g| {
                let v = palette[g as usize];
                [v, v, v, 255]
            })
            .collect::<Vec<u8>>()
    };
    let (mut light, mut dark) = (0usize, 0usize);
    let mut difference = Vec::with_capacity(width * height * 4);
    for (&want, &have) in wanted.iter().zip(&found) {
        // The picture stays faintly visible, to find your way on it.
        let pale = 170 + palette[want as usize] / 4;
        let colour = match have.cmp(&want) {
            std::cmp::Ordering::Equal => [pale; 3],
            order => {
                let tone = if order.is_gt() {
                    light += 1;
                    TOO_LIGHT
                } else {
                    dark += 1;
                    TOO_DARK
                };
                // One value out is paler than two or more.
                if have.abs_diff(want) > 1 {
                    tone
                } else {
                    tone.map(|c| ((c as u16 * 3 + pale as u16 * 2) / 5) as u8)
                }
            }
        };
        difference.extend([colour[0], colour[1], colour[2], 255]);
    }
    let pixels = (width * height).max(1) as f32;
    Comparison {
        reference: shown(&wanted),
        work: shown(&found),
        difference,
        too_light: light as f32 / pixels,
        too_dark: dark as f32 / pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::equal_cuts;

    /// Five grays in vertical bands.
    fn bands(width: usize, height: usize, tone: impl Fn(u8) -> u8) -> Vec<u8> {
        (0..height)
            .flat_map(|_| 0..width)
            .flat_map(|x| {
                let v = tone((x * 5 / width * 60) as u8);
                [v, v, v, 255]
            })
            .collect()
    }

    #[test]
    fn a_tilted_photo_of_the_work_is_put_back_straight() {
        let flat = bands(100, 80, |v| v);
        // The same sheet seen at an angle on a white table.
        let corners = [[30.0, 20.0], [170.0, 40.0], [160.0, 150.0], [20.0, 130.0]];
        let (w, h) = (200, 180);
        let mut photo = vec![255u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                // Find the sheet point under this pixel by straightening a ramp.
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                if let Some((u, v)) = inside(corners, p) {
                    let at = ((v * 79.0) as usize * 100 + (u * 99.0) as usize) * 4;
                    photo[(y * w + x) * 4..][..4].copy_from_slice(&flat[at..at + 4]);
                }
            }
        }
        let out = straighten(&photo, w, h, corners, 100, 80);
        for x in [10, 30, 50, 70, 90] {
            let at = (40 * 100 + x) * 4;
            assert!(out[at].abs_diff(flat[at]) <= 3, "column {x}: {}", out[at]);
        }
    }

    /// Where `p` is on the sheet, by searching the straightening map.
    fn inside(corners: [[f32; 2]; 4], p: [f32; 2]) -> Option<(f32, f32)> {
        // Invert numerically with Newton steps on a ramp of coordinates.
        let map = |u: f64, v: f64| {
            let [p0, p1, p2, p3] = corners.map(|c| [c[0] as f64, c[1] as f64]);
            let sum = [p0[0] - p1[0] + p2[0] - p3[0], p0[1] - p1[1] + p2[1] - p3[1]];
            let a = [p1[0] - p2[0], p1[1] - p2[1]];
            let b = [p3[0] - p2[0], p3[1] - p2[1]];
            let cross = a[0] * b[1] - b[0] * a[1];
            let g = (sum[0] * b[1] - b[0] * sum[1]) / cross;
            let h = (a[0] * sum[1] - sum[0] * a[1]) / cross;
            let w = g * u + h * v + 1.0;
            [
                ((p1[0] - p0[0] + g * p1[0]) * u + (p3[0] - p0[0] + h * p3[0]) * v + p0[0]) / w,
                ((p1[1] - p0[1] + g * p1[1]) * u + (p3[1] - p0[1] + h * p3[1]) * v + p0[1]) / w,
            ]
        };
        let (mut u, mut v) = (0.5, 0.5);
        for _ in 0..20 {
            let at = map(u, v);
            let du = map(u + 1e-4, v);
            let dv = map(u, v + 1e-4);
            let j = [
                [(du[0] - at[0]) / 1e-4, (dv[0] - at[0]) / 1e-4],
                [(du[1] - at[1]) / 1e-4, (dv[1] - at[1]) / 1e-4],
            ];
            let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
            let e = [p[0] as f64 - at[0], p[1] as f64 - at[1]];
            u += (e[0] * j[1][1] - e[1] * j[0][1]) / det;
            v += (j[0][0] * e[1] - j[1][0] * e[0]) / det;
        }
        ((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)).then_some((u as f32, v as f32))
    }

    #[test]
    fn a_dim_photo_of_a_correct_painting_has_nothing_wrong() {
        let reference = bands(100, 20, |v| v);
        let work = bands(100, 20, |v| v / 2 + 20);
        let c = compare(
            &reference,
            &work,
            100,
            20,
            &equal_cuts(5),
            0.0,
            Measure::Luma,
        );
        assert_eq!((c.too_light, c.too_dark), (0.0, 0.0));
        assert_eq!(c.reference, c.work);
    }

    #[test]
    fn a_band_painted_wrong_is_marked_light_or_dark() {
        let reference = bands(100, 20, |v| v);
        // The second band left as white as the last, the fourth as dark as the first.
        let work = bands(100, 20, |v| match v {
            60 => 240,
            180 => 0,
            v => v,
        });
        let c = compare(
            &reference,
            &work,
            100,
            20,
            &equal_cuts(5),
            0.0,
            Measure::Luma,
        );
        assert_eq!((c.too_light, c.too_dark), (0.2, 0.2));
        assert_eq!(c.difference[30 * 4..][..3], TOO_LIGHT);
        assert_eq!(c.difference[70 * 4..][..3], TOO_DARK);
    }
}
