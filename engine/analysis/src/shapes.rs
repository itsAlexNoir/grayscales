//! Ways of turning a picture into shapes: connected filters that keep edges
//! where they are, block averaging, and grouping by colour.

use crate::Gray;

fn find(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        // Halve the path on the way up.
        parent[i as usize] = parent[parent[i as usize] as usize];
        i = parent[i as usize];
    }
    i
}

/// Area opening: flattens every bright region smaller than `area` pixels to the
/// level of what surrounds it, moving no other edge. After Meijster and
/// Wilkinson's union-find method.
pub fn area_open(g: &Gray, area: usize) -> Gray {
    let (w, h) = (g.width, g.height);
    let n = w * h;
    // Pixels from the brightest to the darkest.
    let mut start = [0usize; 257];
    for &v in &g.data {
        start[255 - v as usize + 1] += 1;
    }
    for i in 1..257 {
        start[i] += start[i - 1];
    }
    let mut order = vec![0u32; n];
    for (i, &v) in g.data.iter().enumerate() {
        let slot = &mut start[255 - v as usize];
        order[*slot] = i as u32;
        *slot += 1;
    }
    const UNSEEN: u32 = u32::MAX;
    let mut parent = vec![UNSEEN; n];
    let mut size = vec![0u32; n];
    let area = area.min(u32::MAX as usize) as u32;
    for &p in &order {
        let i = p as usize;
        parent[i] = p;
        size[i] = 1;
        let (x, y) = (i % w, i / w);
        let neighbours = [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (y > 0).then(|| i - w),
            (y + 1 < h).then(|| i + w),
        ];
        for j in neighbours.into_iter().flatten() {
            if parent[j] == UNSEEN {
                continue;
            }
            let r = find(&mut parent, j as u32);
            if r == p {
                continue;
            }
            if g.data[r as usize] == g.data[i] || size[r as usize] < area {
                size[i] = size[i].saturating_add(size[r as usize]);
                parent[r as usize] = p;
            } else {
                size[i] = area;
            }
        }
    }
    let mut data = vec![0; n];
    for &p in order.iter().rev() {
        let i = p as usize;
        let up = parent[i] as usize;
        data[i] = if up == i { g.data[i] } else { data[up] };
    }
    Gray {
        width: w,
        height: h,
        data,
    }
}

fn inverted(g: &Gray) -> Gray {
    Gray {
        data: g.data.iter().map(|v| 255 - v).collect(),
        ..*g
    }
}

/// Removes both bright and dark regions smaller than `area`.
pub fn area_filter(g: &Gray, area: usize) -> Gray {
    if area < 2 || g.data.is_empty() {
        return g.clone();
    }
    let opened = area_open(g, area);
    inverted(&area_open(&inverted(&opened), area))
}

/// Replaces each square of `side` pixels with its average.
pub fn blocks(g: &Gray, side: usize) -> Gray {
    let side = side.max(1);
    let mut out = g.clone();
    for top in (0..g.height).step_by(side) {
        for left in (0..g.width).step_by(side) {
            let ys = top..g.height.min(top + side);
            let xs = left..g.width.min(left + side);
            let count = (ys.len() * xs.len()) as u32;
            let sum: u32 = ys
                .clone()
                .flat_map(|y| xs.clone().map(move |x| y * g.width + x))
                .map(|i| g.data[i] as u32)
                .sum();
            for y in ys {
                for x in xs.clone() {
                    out.data[y * g.width + x] = ((sum + count / 2) / count) as u8;
                }
            }
        }
    }
    out
}

/// Björn Ottosson's OKLab, in which distances roughly match how different
/// colours look.
pub(crate) fn oklab(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(crate::linear);
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum()
}

/// A picture grouped by colour.
pub struct ColourGroups {
    /// The group of each pixel.
    pub labels: Vec<u8>,
    /// The average colour of each group, darkest first.
    pub colours: Vec<[u8; 3]>,
}

/// Groups RGBA pixels into at most `k` colours, by k-means in OKLab. The same
/// picture always gives the same groups.
pub fn colour_groups(rgba: &[u8], k: usize) -> ColourGroups {
    let pixels = rgba.as_chunks::<4>().0;
    let points: Vec<[f32; 3]> = pixels.iter().map(|p| oklab([p[0], p[1], p[2]])).collect();
    if points.is_empty() || k == 0 {
        return ColourGroups {
            labels: vec![0; points.len()],
            colours: Vec::new(),
        };
    }
    // Start far apart: the first pixel, then each time the one farthest from
    // every centre so far.
    let mut centres = vec![points[0]];
    let mut far: Vec<f32> = points.iter().map(|&p| distance(p, points[0])).collect();
    while centres.len() < k {
        let (at, &d) = far
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .expect("not empty");
        if d < 1e-6 {
            break;
        }
        centres.push(points[at]);
        for (f, &p) in far.iter_mut().zip(&points) {
            *f = f.min(distance(p, points[at]));
        }
    }
    let nearest = |centres: &[[f32; 3]], p| {
        (0..centres.len())
            .min_by(|&a, &b| distance(centres[a], p).total_cmp(&distance(centres[b], p)))
            .expect("not empty")
    };
    let mut labels = vec![0u8; points.len()];
    for _ in 0..12 {
        let mut sums = vec![([0.0f64; 3], 0u32); centres.len()];
        for (label, &p) in labels.iter_mut().zip(&points) {
            let c = nearest(&centres, p);
            *label = c as u8;
            for (sum, v) in sums[c].0.iter_mut().zip(p) {
                *sum += v as f64;
            }
            sums[c].1 += 1;
        }
        for (centre, (sum, count)) in centres.iter_mut().zip(sums) {
            if count > 0 {
                *centre = sum.map(|v| (v / count as f64) as f32);
            }
        }
    }
    // Darkest first, and drop groups that ended up empty.
    let mut sums = vec![([0u64; 3], 0u64); centres.len()];
    for (label, p) in labels.iter().zip(pixels) {
        let entry = &mut sums[*label as usize];
        for (sum, &v) in entry.0.iter_mut().zip(p) {
            *sum += v as u64;
        }
        entry.1 += 1;
    }
    let mut order: Vec<usize> = (0..centres.len()).filter(|&c| sums[c].1 > 0).collect();
    order.sort_by(|&a, &b| centres[a][0].total_cmp(&centres[b][0]));
    let mut rank = vec![0u8; centres.len()];
    for (new, &old) in order.iter().enumerate() {
        rank[old] = new as u8;
    }
    labels.iter_mut().for_each(|l| *l = rank[*l as usize]);
    let colours = order
        .iter()
        .map(|&c| {
            let (sum, count) = sums[c];
            sum.map(|v| ((v + count / 2) / count) as u8)
        })
        .collect();
    ColourGroups { labels, colours }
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
    fn small_spots_go_and_large_shapes_keep_their_edges() {
        let (w, h) = (20, 10);
        let mut data: Vec<u8> = (0..w * h)
            .map(|i| if i % w < 10 { 50 } else { 200 })
            .collect();
        let clean = data.clone();
        data[2 * w + 3] = 250; // a bright speck in the dark half
        data[5 * w + 15] = 0; // a dark speck in the light half
        data[5 * w + 16] = 0;
        let out = area_filter(&gray(w, data.clone()), 8);
        assert_eq!(out.data, clean);
        // Too small an area leaves the two-pixel spot.
        assert_eq!(area_filter(&gray(w, data), 2).data[5 * w + 15], 0);
    }

    #[test]
    fn blocks_average_their_pixels() {
        let out = blocks(&gray(4, vec![0, 100, 9, 9, 100, 200, 9, 9]), 2);
        assert_eq!(out.data, [100, 100, 9, 9, 100, 100, 9, 9]);
    }

    #[test]
    fn colours_group_by_likeness_darkest_first() {
        let pixels: Vec<u8> = [[250u8, 250, 250], [200, 20, 20], [210, 30, 25], [0, 0, 40]]
            .iter()
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect();
        let found = colour_groups(&pixels, 3);
        assert_eq!(found.labels, [2, 1, 1, 0]);
        assert_eq!(found.colours[1], [205, 25, 23]);
        // No more groups than there are colours.
        assert_eq!(colour_groups(&pixels[..4], 5).colours.len(), 1);
    }
}
