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
    })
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
    fn opaque_paint_goes_from_dark_to_light() {
        let groups = [0, 1, 2];
        assert_eq!(step_count(3, true), 3);
        let after: Vec<Vec<u8>> = (0..3)
            .map(|s| grays(&step(&groups, 3, 3, s, true).unwrap().after))
            .collect();
        assert_eq!(after, [[0, 0, 0], [0, 127, 127], [0, 127, 255]]);
    }
}
