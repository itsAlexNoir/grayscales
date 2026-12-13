//! The order to paint a picture in, one value at a time.

use crate::gray_palette;

/// One step of the plan, as two RGBA pictures.
pub struct Step {
    /// The sheet before the step, with the areas to paint now tinted and any
    /// paper to keep white striped.
    pub now: Vec<u8>,
    /// The sheet as it should look after the step.
    pub after: Vec<u8>,
    /// The gray this step lays down.
    pub tone: u8,
    /// Laid with white chalk, on toned paper.
    pub chalk: bool,
}

const PAINT: [u8; 3] = [224, 112, 24];
const KEEP: [u8; 3] = [36, 104, 214];

/// How many steps a picture of `values` values takes. Working light to dark,
/// the lightest value is the bare paper and needs none.
pub fn step_count(values: usize, dark_first: bool) -> usize {
    if dark_first {
        values
    } else {
        values.saturating_sub(1)
    }
}

/// Step `step` of painting `groups` (0 the darkest of `values`). Light to dark,
/// each step covers everything as dark as its value or darker; dark to light,
/// as for opaque paint, everything as light or lighter. None past the end.
pub fn step(
    groups: &[u8],
    width: usize,
    values: usize,
    step: usize,
    dark_first: bool,
) -> Option<Step> {
    if step >= step_count(values, dark_first) {
        return None;
    }
    let palette = gray_palette(values);
    // The value this step lays down.
    let tone = if dark_first { step } else { values - 2 - step };
    let mut now = Vec::with_capacity(groups.len() * 4);
    let mut after = Vec::with_capacity(groups.len() * 4);
    for (i, &group) in groups.iter().enumerate() {
        let group = group as usize;
        let paint = if dark_first {
            group >= tone
        } else {
            group <= tone
        };
        let before = if !paint {
            // Finished already, or never to be touched: its own value.
            palette[group]
        } else if dark_first {
            tone.checked_sub(1).map_or(255, |t| palette[t])
        } else if tone + 2 < values {
            palette[tone + 1]
        } else {
            255
        };
        let done = if paint { palette[tone] } else { palette[group] };
        after.extend([done, done, done, 255]);

        let striped = !dark_first && group == values - 1 && (i % width + i / width) % 16 < 4;
        let colour = if paint {
            PAINT.map(|c| ((c as u16 * 2 + before as u16) / 3) as u8)
        } else if striped {
            KEEP
        } else {
            [before; 3]
        };
        now.extend([colour[0], colour[1], colour[2], 255]);
    }
    Some(Step {
        now,
        after,
        tone: palette[tone],
        chalk: false,
    })
}

/// The value that the bare sheet stands for, on paper of the gray `paper`.
pub fn paper_group(values: usize, paper: u8) -> usize {
    (paper as usize * values.saturating_sub(1) + 127) / 255
}

/// Step `step` on toned paper: first the darks, lightest first, each over
/// everything darker; then white chalk, over everything lighter. The value the
/// paper stands for is left bare, so there are `values - 1` steps.
pub fn toned_step(groups: &[u8], values: usize, step: usize, paper: u8) -> Option<Step> {
    if step + 1 >= values {
        return None;
    }
    let palette = gray_palette(values);
    let bare = paper_group(values, paper);
    let chalk = step >= bare;
    let tone = if chalk { step + 1 } else { bare - 1 - step };
    // The gray of a value once `done` steps are on the sheet.
    let shown = |group: usize, done: usize| {
        if group < bare && done > 0 {
            palette[group.max(bare - done.min(bare))]
        } else if group > bare && done > bare {
            palette[group.min(done)]
        } else {
            paper
        }
    };
    let mut now = Vec::with_capacity(groups.len() * 4);
    let mut after = Vec::with_capacity(groups.len() * 4);
    for &group in groups {
        let group = group as usize;
        let paint = if chalk { group >= tone } else { group <= tone };
        let before = shown(group, step);
        let done = shown(group, step + 1);
        after.extend([done, done, done, 255]);
        let colour = if paint {
            PAINT.map(|c| ((c as u16 * 2 + before as u16) / 3) as u8)
        } else {
            [before; 3]
        };
        now.extend([colour[0], colour[1], colour[2], 255]);
    }
    Some(Step {
        now,
        after,
        tone: palette[tone],
        chalk,
    })
}

/// Small highlights are at most this share of the picture.
const SPECK: usize = 200;

/// The picture with the white paper to keep striped, and every small highlight
/// ringed: bright spots that simplifying may have swallowed. `light` is the
/// value of each pixel before simplifying, and `top` the value from which it
/// counts as white. Returns the picture and the number of highlights.
pub fn whites(
    groups: &[u8],
    light: &[u8],
    width: usize,
    values: usize,
    top: u8,
) -> (Vec<u8>, usize) {
    let height = groups.len() / width.max(1);
    let palette = gray_palette(values);
    let mut out: Vec<u8> = groups
        .iter()
        .enumerate()
        .flat_map(|(i, &g)| {
            let c = if g as usize + 1 < values {
                // Pale, so that what is kept stands out.
                [170 + palette[g as usize] / 4; 3]
            } else if (i % width + i / width) % 16 < 4 {
                KEEP
            } else {
                [255; 3]
            };
            [c[0], c[1], c[2], 255]
        })
        .collect();

    let mut seen = vec![false; light.len()];
    let mut spots = Vec::new();
    for start in 0..light.len() {
        if seen[start] || light[start] < top {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let (mut count, mut x_sum, mut y_sum, mut brightness) = (0, 0, 0, 0);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % width, i / width);
            count += 1;
            x_sum += x;
            y_sum += y;
            brightness += light[i] as usize;
            let around = [
                (x > 0).then(|| i - 1),
                (x + 1 < width).then(|| i + 1),
                (y > 0).then(|| i - width),
                (y + 1 < height).then(|| i + width),
            ];
            for n in around.into_iter().flatten() {
                if !seen[n] && light[n] >= top {
                    seen[n] = true;
                    stack.push(n);
                }
            }
        }
        if count >= 4 && count <= light.len() / SPECK {
            spots.push((brightness, x_sum / count, y_sum / count, count));
        }
    }
    spots.sort_unstable_by(|a, b| b.cmp(a));
    spots.truncate(30);
    for &(_, cx, cy, count) in &spots {
        let radius = (count as f32 / std::f32::consts::PI).sqrt() + 6.0;
        let reach = radius as usize + 3;
        for y in cy.saturating_sub(reach)..(cy + reach + 1).min(height) {
            for x in cx.saturating_sub(reach)..(cx + reach + 1).min(width) {
                let d = (x as f32 - cx as f32).hypot(y as f32 - cy as f32);
                if (d - radius).abs() <= 1.5 {
                    out[(y * width + x) * 4..][..3].copy_from_slice(&[214, 36, 36]);
                }
            }
        }
    }
    (out, spots.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grays(picture: &[u8]) -> Vec<u8> {
        picture.as_chunks::<4>().0.iter().map(|p| p[0]).collect()
    }

    #[test]
    fn washes_go_from_light_to_dark_over_everything_darker() {
        let groups = [0, 1, 2];
        assert_eq!(step_count(3, false), 2);
        // First the middle value, over the dark too; the light stays paper.
        let first = step(&groups, 3, 3, 0, false).unwrap();
        assert_eq!(grays(&first.after), [127, 127, 255]);
        // Then the dark alone, and the picture is complete.
        let second = step(&groups, 3, 3, 1, false).unwrap();
        assert_eq!(grays(&second.after), [0, 127, 255]);
        assert!(step(&groups, 3, 3, 2, false).is_none());
        // Only what this step paints is tinted.
        assert_eq!(second.now[4..8], [127, 127, 127, 255]);
        assert_ne!(second.now[0], second.now[1]);
    }

    #[test]
    fn on_toned_paper_the_darks_come_first_and_then_the_chalk() {
        let groups = [0, 1, 2, 3, 4];
        // Mid gray paper stands for the middle of five values.
        assert_eq!(paper_group(5, 128), 2);
        let after: Vec<Vec<u8>> = (0..4)
            .map(|s| grays(&toned_step(&groups, 5, s, 128).unwrap().after))
            .collect();
        assert_eq!(after[0], [63, 63, 128, 128, 128]);
        assert_eq!(after[1], [0, 63, 128, 128, 128]);
        assert_eq!(after[2], [0, 63, 128, 191, 191]);
        assert_eq!(after[3], [0, 63, 128, 191, 255]);
        assert!(toned_step(&groups, 5, 4, 128).is_none());
        assert!(!toned_step(&groups, 5, 1, 128).unwrap().chalk);
        assert!(toned_step(&groups, 5, 2, 128).unwrap().chalk);
        // Black paper takes chalk only.
        assert!(toned_step(&groups, 5, 0, 0).unwrap().chalk);
    }

    #[test]
    fn a_small_highlight_is_ringed_even_when_the_shapes_lost_it() {
        let (w, h) = (100, 100);
        let mut light = vec![60u8; w * h];
        for y in 20..24 {
            for x in 30..34 {
                light[y * w + x] = 250;
            }
        }
        // The simplified shapes are all dark.
        let (picture, count) = whites(&vec![0; w * h], &light, w, 3, 200);
        assert_eq!(count, 1);
        assert!(
            picture
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[0] == 214 && p[1] == 36)
        );
    }

    #[test]
    fn opaque_paint_goes_from_dark_to_light() {
        let groups = [0, 1, 2];
        assert_eq!(step_count(3, true), 3);
        let after: Vec<Vec<u8>> = (0..3)
            .map(|s| grays(&step(&groups, 3, 3, s, true).unwrap().after))
            .collect();
        assert_eq!(after, [[0, 0, 0], [0, 127, 127], [0, 127, 255]]);
    }
}
