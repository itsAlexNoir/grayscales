//! Aids for getting a picture onto paper: its outlines to transfer, how its
//! edges behave, what is warm and cool in it, and crops to choose from.

use crate::shapes::oklab;
use crate::{Gray, group};

/// Page margins and the overlap between pages of a transfer sheet, in cm.
pub const PAGE_MARGIN: f32 = 1.0;
pub const PAGE_OVERLAP: f32 = 1.0;
/// A4, short side first, in cm.
pub const A4: [f32; 2] = [21.0, 29.7];

/// How many A4 pages a drawing of `width` x `height` cm takes, and which way
/// round: (landscape, columns, rows). The fewest pages, upright on a tie.
pub fn transfer_pages(width: f32, height: f32) -> (bool, u32, u32) {
    let pages = |landscape: bool| {
        let [short, long] = A4.map(|v| v - 2.0 * PAGE_MARGIN);
        let (w, h) = if landscape {
            (long, short)
        } else {
            (short, long)
        };
        let count = |total: f32, one: f32| {
            if total <= one + 0.01 {
                1
            } else {
                ((total - PAGE_OVERLAP) / (one - PAGE_OVERLAP) - 0.001).ceil() as u32
            }
        };
        (landscape, count(width, w), count(height, h))
    };
    let (upright, turned) = (pages(false), pages(true));
    if turned.1 * turned.2 < upright.1 * upright.2 {
        turned
    } else {
        upright
    }
}

/// The borders between values as lines on white, at twice the size of `shapes`
/// so that they print smoothly. Returns RGBA with its width and height.
pub fn outline_sheet(
    shapes: &Gray,
    cuts: &[u16],
    pale: bool,
    mirrored: bool,
) -> (Vec<u8>, usize, usize) {
    let (w, h) = (shapes.width, shapes.height);
    let (bw, bh) = (w * 2, h * 2);
    let big: Vec<u8> = (0..bw * bh)
        .map(|i| {
            let x = ((i % bw) as f32 / 2.0 - 0.25).clamp(0.0, (w - 1) as f32);
            let y = ((i / bw) as f32 / 2.0 - 0.25).clamp(0.0, (h - 1) as f32);
            let (x0, y0) = (x as usize, y as usize);
            let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
            let (dx, dy) = (x.fract(), y.fract());
            let at = |x: usize, y: usize| shapes.data[y * w + x] as f32;
            let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * dx;
            let bottom = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * dx;
            (top + (bottom - top) * dy).round() as u8
        })
        .collect();
    let groups = group(
        &Gray {
            width: bw,
            height: bh,
            data: big,
        },
        cuts,
    );
    let ink = if pale { 185 } else { 60 };
    let mut out = vec![255u8; bw * bh * 4];
    for y in 0..bh {
        for x in 0..bw {
            let at = y * bw + x;
            let right = x + 1 < bw && groups[at + 1] != groups[at];
            let below = y + 1 < bh && groups[at + bw] != groups[at];
            if right || below {
                // Two pixels wide: about 0.4 mm on a 30 x 40 cm sheet.
                for (px, py) in [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)] {
                    if px < bw && py < bh {
                        let px = if mirrored { bw - 1 - px } else { px };
                        out[(py * bw + px) * 4..][..3].fill(ink);
                    }
                }
            }
        }
    }
    (out, bw, bh)
}

/// How far apart the values either side of a lost edge may be.
const LOST: u8 = 20;
const FIRM_INK: [u8; 3] = [24, 24, 24];
const SOFT_INK: [u8; 3] = [224, 112, 24];
const LOST_INK: [u8; 3] = [36, 104, 214];

/// Each border between values marked as firm (black), soft (orange) or lost
/// (dashed blue). `light` is the picture's value before simplifying.
pub fn edge_map(light: &Gray, groups: &[u8]) -> Vec<u8> {
    let (w, h) = (light.width, light.height);
    let mut out: Vec<u8> = light
        .data
        .iter()
        .flat_map(|&v| {
            let faded = 190 + v / 5;
            [faded, faded, faded, 255]
        })
        .collect();
    let reach = (w.max(h) / 128).max(3);
    let at = |x: usize, y: usize| light.data[y * w + x];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let right = x + 1 < w && groups[i + 1] != groups[i];
            let below = y + 1 < h && groups[i + w] != groups[i];
            if !(right || below) {
                continue;
            }
            // How much the value changes around here, and how much of that
            // happens within a few pixels.
            let (mut low, mut high, mut step) = (255u8, 0u8, 0u8);
            for sy in y.saturating_sub(reach)..(y + reach + 1).min(h) {
                for sx in x.saturating_sub(reach)..(x + reach + 1).min(w) {
                    let v = at(sx, sy);
                    low = low.min(v);
                    high = high.max(v);
                    step = step
                        .max(v.abs_diff(at((sx + 3).min(w - 1), sy)))
                        .max(v.abs_diff(at(sx, (sy + 3).min(h - 1))));
                }
            }
            let contrast = high - low;
            let ink = if contrast < LOST {
                if (x + y) % 12 >= 6 {
                    continue;
                }
                LOST_INK
            } else if step as u16 * 2 > contrast as u16 {
                FIRM_INK
            } else {
                SOFT_INK
            };
            for py in y.saturating_sub(1)..(y + 2).min(h) {
                for px in x.saturating_sub(1)..(x + 2).min(w) {
                    out[(py * w + px) * 4..][..3].copy_from_slice(&ink);
                }
            }
        }
    }
    out
}

/// Colours with less warmth or coolness than this count as neutral.
const NEUTRAL: f32 = 0.02;

/// The picture split into warm (orange) and cool (blue) areas, neutral ones
/// gray, keeping their lightness. Returns it with the shares warm and cool.
pub fn warm_cool(rgba: &[u8]) -> (Vec<u8>, f32, f32) {
    let pixels = rgba.as_chunks::<4>().0;
    let (mut warm, mut cool) = (0usize, 0usize);
    // Warmth is measured towards orange in OKLab's colour plane.
    let (sin, cos) = 55f32.to_radians().sin_cos();
    let out = pixels
        .iter()
        .flat_map(|p| {
            let lab = oklab([p[0], p[1], p[2]]);
            let v = (lab[0].clamp(0.0, 1.0) * 255.0) as u16;
            let heat = lab[1] * cos + lab[2] * sin;
            let tint = if heat > NEUTRAL {
                warm += 1;
                [224, 112, 24]
            } else if heat < -NEUTRAL {
                cool += 1;
                [36, 104, 214]
            } else {
                [v; 3]
            };
            let [r, g, b] = tint.map(|t: u16| ((t * 2 + v) / 3) as u8);
            [r, g, b, 255]
        })
        .collect();
    let total = pixels.len().max(1) as f32;
    (out, warm as f32 / total, cool as f32 / total)
}

/// A rectangle: left, top, width, height.
pub type Rect = [usize; 4];

/// Four crops of the shape `aspect` (width / height) to choose a composition
/// from: the whole picture twice, then closer in and off centre on what stands
/// out.
pub fn crops(gray: &Gray, aspect: f32) -> [Rect; 4] {
    let (w, h) = (gray.width, gray.height);
    let full_w = (h as f32 * aspect).min(w as f32);
    let full_h = full_w / aspect;
    let mut sorted = gray.data.clone();
    sorted.sort_unstable();
    let middle = sorted[sorted.len() / 2];
    // Where the values that differ most from the usual one are.
    let (mut x_sum, mut y_sum, mut total) = (0f64, 0f64, 0f64);
    for (i, &v) in gray.data.iter().enumerate() {
        let weight = (v.abs_diff(middle) as f64).powi(2);
        x_sum += (i % w) as f64 * weight;
        y_sum += (i / w) as f64 * weight;
        total += weight;
    }
    let (cx, cy) = if total > 0.0 {
        ((x_sum / total) as f32, (y_sum / total) as f32)
    } else {
        (w as f32 / 2.0, h as f32 / 2.0)
    };
    // A crop `scale` of the whole, with the point (cx, cy) at (ax, ay) in it.
    let crop = |scale: f32, ax: f32, ay: f32| {
        let (cw, ch) = (full_w * scale, full_h * scale);
        let left = (cx - cw * ax).clamp(0.0, w as f32 - cw);
        let top = (cy - ch * ay).clamp(0.0, h as f32 - ch);
        [left, top, cw, ch].map(|v| v.round() as usize)
    };
    let whole = [
        (w as f32 - full_w) / 2.0,
        (h as f32 - full_h) / 2.0,
        full_w,
        full_h,
    ]
    .map(|v| v.round() as usize);
    let third = |at: f32, of: usize| {
        if at < of as f32 / 2.0 {
            1.0 / 3.0
        } else {
            2.0 / 3.0
        }
    };
    [
        whole,
        whole,
        crop(0.7, 0.5, 0.5),
        crop(0.75, third(cx, w), third(cy, h)),
    ]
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
    fn a_large_drawing_takes_as_few_pages_as_it_can() {
        assert_eq!(transfer_pages(18.0, 25.0), (false, 1, 1));
        assert_eq!(transfer_pages(25.0, 18.0), (true, 1, 1));
        // 30 x 40 cm: two by two, the pages overlapping.
        assert_eq!(transfer_pages(30.0, 40.0), (false, 2, 2));
    }

    #[test]
    fn outlines_are_drawn_where_values_meet_and_mirrored_when_asked() {
        let shapes = gray(8, [[0u8, 0, 255, 255, 255, 255, 255, 255]; 4].concat());
        let (plain, w, h) = outline_sheet(&shapes, &[128], false, false);
        assert_eq!((w, h), (16, 8));
        let dark = |p: &[u8]| -> Vec<usize> { (0..16).filter(|&x| p[x * 4] < 255).collect() };
        let line = dark(&plain);
        assert!(!line.is_empty() && line.iter().all(|&x| x < 6));
        let (turned, ..) = outline_sheet(&shapes, &[128], true, true);
        assert!(dark(&turned).iter().all(|&x| x >= 10));
        assert!(turned.contains(&185));
    }

    #[test]
    fn a_step_is_firm_a_ramp_soft_and_a_faint_one_lost() {
        let w = 64;
        let map = |f: &dyn Fn(usize) -> u8, cut: u16| {
            let light = gray(w, (0..w * 16).map(|i| f(i % w)).collect());
            let groups = group(&light, &[cut]);
            let out = edge_map(&light, &groups);
            out.as_chunks::<4>()
                .0
                .iter()
                .map(|p| [p[0], p[1], p[2]])
                .collect::<Vec<_>>()
        };
        assert!(map(&|x| if x < 32 { 20 } else { 220 }, 128).contains(&FIRM_INK));
        assert!(map(&|x| (x * 4) as u8, 128).contains(&SOFT_INK));
        assert!(map(&|x| if x < 32 { 120 } else { 130 }, 125).contains(&LOST_INK));
    }

    #[test]
    fn warm_and_cool_colours_are_told_apart() {
        let rgba = [200, 90, 40, 255, 40, 80, 200, 255, 128, 128, 128, 255];
        let (_, warm, cool) = warm_cool(&rgba);
        assert!((warm - 1.0 / 3.0).abs() < 0.01 && (cool - 1.0 / 3.0).abs() < 0.01);
    }

    #[test]
    fn crops_keep_the_shape_asked_for_and_stay_inside() {
        let mut data = vec![50u8; 100 * 60];
        for y in 5..15 {
            for x in 70..85 {
                data[y * 100 + x] = 250;
            }
        }
        for [left, top, w, h] in crops(&gray(100, data), 1.0) {
            assert!(left + w <= 100 && top + h <= 60);
            assert!(w.abs_diff(h) <= 1);
        }
    }
}
