//! The artist's own materials: redrawing a picture with the swatches of a set,
//! placing pencils on the value scale, and mixing paint to reach a colour.
//! Colour distances are in OKLab; mixtures follow the single-constant
//! Kubelka-Munk model, which is only a first guess for real pigments.

use crate::shapes::oklab;
use crate::{Measure, colour_groups, to_gray};

/// The swatch number that stands for the bare paper.
pub const PAPER: i32 = -1;
/// A colour further than this from anything the set reaches is a gap.
const GAP: f32 = 0.08;
/// How many colours a picture is divided into before matching.
const COLOURS: usize = 16;

/// One colour a set can lay down. A marker's second and third coats are
/// further candidates with the same swatch number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub swatch: u32,
    pub colour: [u8; 3],
}

/// A colour of the set as the redrawn picture uses it.
#[derive(Debug)]
pub struct Used {
    /// `PAPER`, or a swatch number.
    pub swatch: i32,
    /// Which of the candidates, for swatches with several coats.
    pub candidate: i32,
    pub colour: [u8; 3],
    /// Share of the picture, 0 to 1.
    pub share: f32,
    /// The value groups it appears in, a bit each, 0 the darkest.
    pub values: u32,
}

/// Something in the picture that the set cannot reach.
#[derive(Debug)]
pub struct Gap {
    pub colour: [u8; 3],
    pub share: f32,
    /// 0 a darker one is needed, 1 lighter, 2 more colourful, 3 another hue,
    /// 4 less colourful.
    pub why: u8,
}

/// The grade for one value of the scale.
#[derive(Debug)]
pub struct Grade {
    /// The gray to aim for.
    pub tone: u8,
    pub swatch: i32,
    pub candidate: i32,
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
}

/// As `distance`, but lightness counts double: these are value studies.
fn by_value(a: [f32; 3], b: [f32; 3]) -> f32 {
    distance([a[0] * 2.0, a[1], a[2]], [b[0] * 2.0, b[1], b[2]])
}

fn chroma(c: [f32; 3]) -> f32 {
    c[1].hypot(c[2])
}

fn linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn encoded(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let c = if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (c * 255.0).round() as u8
}

/// The colour of a swatch in a photo: the middle one around a point, so grain
/// does not decide it, corrected by the white paper if a point of it is given.
pub fn swatch_colour(
    rgba: &[u8],
    width: usize,
    height: usize,
    at: [f32; 2],
    white: Option<[f32; 2]>,
) -> [u8; 3] {
    let median = |[x, y]: [f32; 2]| {
        let radius = (width.max(height) / 200).max(2) as isize;
        let mut channels: [Vec<u8>; 3] = Default::default();
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let px = (x as isize + dx).clamp(0, width as isize - 1) as usize;
                let py = (y as isize + dy).clamp(0, height as isize - 1) as usize;
                for (c, channel) in channels.iter_mut().enumerate() {
                    channel.push(rgba[(py * width + px) * 4 + c]);
                }
            }
        }
        channels.map(|mut channel| {
            channel.sort_unstable();
            channel[channel.len() / 2]
        })
    };
    let found = median(at);
    let Some(white) = white.map(median) else {
        return found;
    };
    // Paper reflects about nine tenths of the light.
    std::array::from_fn(|c| encoded(linear(found[c]) * 0.91 / linear(white[c]).max(0.05)))
}

/// The tone of a sheet photographed with white paper beside it, as a
/// percentage of white: the middle of the photo against its lightest part.
pub fn paper_tone(rgba: &[u8], width: usize, height: usize) -> u8 {
    let gray = to_gray(rgba, width, height, Measure::Lightness);
    let mut middle: Vec<u8> = (height * 2 / 5..(height * 3 / 5).max(height * 2 / 5 + 1))
        .flat_map(|y| {
            let row = &gray.data[y * width..(y + 1) * width];
            row[width * 2 / 5..(width * 3 / 5).max(width * 2 / 5 + 1)].to_vec()
        })
        .collect();
    middle.sort_unstable();
    let mut all = gray.data.clone();
    all.sort_unstable();
    let white = all[all.len() * 98 / 100].max(1) as f32;
    (middle[middle.len() / 2] as f32 * 100.0 / white)
        .round()
        .clamp(5.0, 100.0) as u8
}

/// Every colour that can be laid down, the paper included.
fn choices(candidates: &[Candidate], paper: Option<[u8; 3]>) -> Vec<(i32, i32, [u8; 3])> {
    let mut all: Vec<_> = candidates
        .iter()
        .enumerate()
        .map(|(i, c)| (c.swatch as i32, i as i32, c.colour))
        .collect();
    if let Some(colour) = paper {
        all.push((PAPER, -1, colour));
    }
    all
}

/// The swatches, `limit` at most, that together come closest to the colours,
/// each weighted by how much of the picture it covers.
fn choose(targets: &[([f32; 3], f32)], choices: &[(i32, i32, [u8; 3])], limit: usize) -> Vec<i32> {
    let mut swatches: Vec<i32> = choices
        .iter()
        .map(|c| c.0)
        .filter(|&s| s != PAPER)
        .collect();
    swatches.sort_unstable();
    swatches.dedup();
    if limit == 0 || swatches.len() <= limit {
        return swatches;
    }
    let labs: Vec<[f32; 3]> = choices.iter().map(|c| oklab(c.2)).collect();
    let cost = |kept: &[i32]| -> f32 {
        targets
            .iter()
            .map(|&(target, share)| {
                let best = choices
                    .iter()
                    .zip(&labs)
                    .filter(|(c, _)| c.0 == PAPER || kept.contains(&c.0))
                    .map(|(_, &lab)| by_value(target, lab))
                    .fold(10.0, f32::min);
                best * share
            })
            .sum()
    };
    // One at a time the swatch that helps most, then swaps while they help.
    let mut kept = Vec::new();
    while kept.len() < limit {
        let best = swatches
            .iter()
            .filter(|s| !kept.contains(*s))
            .map(|&s| (cost(&[&kept[..], &[s]].concat()), s))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .expect("more swatches than the limit");
        kept.push(best.1);
    }
    for i in 0..kept.len() {
        for &s in &swatches {
            if !kept.contains(&s) {
                let mut other = kept.clone();
                other[i] = s;
                if cost(&other) < cost(&kept) - 1e-6 {
                    kept = other;
                }
            }
        }
    }
    kept
}

fn why(target: [f32; 3], reached: [f32; 3]) -> u8 {
    if (target[0] - reached[0]).abs() > GAP * 0.75 {
        u8::from(target[0] > reached[0])
    } else if chroma(target) > chroma(reached) + 0.04 {
        2
    } else if chroma(reached) > chroma(target) + 0.04 {
        4
    } else {
        3
    }
}

/// A picture redrawn with a set, what it takes and what is out of reach.
#[derive(Debug)]
pub struct Redrawn {
    pub rgba: Vec<u8>,
    /// Darkest first.
    pub used: Vec<Used>,
    /// Largest first.
    pub gaps: Vec<Gap>,
}

/// What counts as reaching a colour of the picture.
#[derive(Clone, Copy, Debug)]
pub enum Reach<'a> {
    /// A swatch close to it.
    Swatch,
    /// Paints to mix, and the water that thins them if they are thinned.
    Mix(&'a [Candidate], Option<[u8; 3]>),
    /// A swatch as light or dark, whatever its hue: pencils and charcoal.
    Value,
}

/// Redraws `picture` (RGBA, already simplified) with at most `limit` swatches,
/// 0 for any number. `groups` holds each pixel's value group; `reach` decides
/// what the set is said to lack.
pub fn redraw(
    picture: &[u8],
    groups: &[u8],
    candidates: &[Candidate],
    paper: Option<[u8; 3]>,
    limit: usize,
    reach: Reach,
) -> Redrawn {
    let found = colour_groups(picture, COLOURS);
    let mut counts = vec![0usize; found.colours.len()];
    for &label in &found.labels {
        counts[label as usize] += 1;
    }
    let total = groups.len().max(1) as f32;
    let targets: Vec<([f32; 3], f32)> = found
        .colours
        .iter()
        .zip(&counts)
        .map(|(&c, &n)| (oklab(c), n as f32 / total))
        .collect();
    let all = choices(candidates, paper);
    if all.is_empty() {
        return Redrawn {
            rgba: picture.to_vec(),
            used: Vec::new(),
            gaps: Vec::new(),
        };
    }
    let kept = choose(&targets, &all, limit);
    let nearest = |target: [f32; 3], only: &dyn Fn(i32) -> bool| {
        (0..all.len())
            .filter(|&i| only(all[i].0))
            .min_by(|&a, &b| {
                by_value(target, oklab(all[a].2)).total_cmp(&by_value(target, oklab(all[b].2)))
            })
            .expect("a swatch or the paper")
    };
    let of_colour: Vec<usize> = targets
        .iter()
        .map(|&(t, _)| nearest(t, &|s| s == PAPER || kept.contains(&s)))
        .collect();

    let mut pixels = vec![0usize; all.len()];
    let mut values = vec![0u32; all.len()];
    let mut rgba = Vec::with_capacity(picture.len());
    for (&label, &group) in found.labels.iter().zip(groups) {
        let choice = of_colour[label as usize];
        pixels[choice] += 1;
        values[choice] |= 1 << group.min(31);
        let c = all[choice].2;
        rgba.extend([c[0], c[1], c[2], 255]);
    }
    let mut used: Vec<Used> = (0..all.len())
        .filter(|&i| pixels[i] > 0)
        .map(|i| Used {
            swatch: all[i].0,
            candidate: all[i].1,
            colour: all[i].2,
            share: pixels[i] as f32 / total,
            values: values[i],
        })
        .collect();
    used.sort_by(|a, b| oklab(a.colour)[0].total_cmp(&oklab(b.colour)[0]));

    let mut gaps: Vec<Gap> = found
        .colours
        .iter()
        .zip(&targets)
        .filter_map(|(&colour, &(target, share))| {
            let reached = match reach {
                Reach::Mix(paints, water) => oklab(mix(paints, water, colour)?.colour),
                Reach::Swatch => oklab(all[nearest(target, &|_| true)].2),
                Reach::Value => {
                    // The nearest in lightness, its hue taken to be the target's.
                    let light = all
                        .iter()
                        .map(|c| oklab(c.2)[0])
                        .min_by(|a, b| (a - target[0]).abs().total_cmp(&(b - target[0]).abs()))?;
                    [light, target[1], target[2]]
                }
            };
            (share >= 0.005 && distance(target, reached) > GAP).then(|| Gap {
                colour,
                share,
                why: why(target, reached),
            })
        })
        .collect();
    gaps.sort_by(|a, b| b.share.total_cmp(&a.share));
    Redrawn { rgba, used, gaps }
}

/// A grade for each of `values` values. Graphite and charcoal do not reach
/// black, so the values are spread between the darkest swatch and the paper.
pub fn scale(values: usize, candidates: &[Candidate], paper: Option<[u8; 3]>) -> Vec<Grade> {
    let all = choices(candidates, paper);
    let light = |c: &(i32, i32, [u8; 3])| oklab(c.2)[0];
    let lightest = all.iter().map(light).fold(0.0, f32::max);
    let darkest = all.iter().map(light).fold(1.0, f32::min);
    if all.is_empty() || values < 2 {
        return Vec::new();
    }
    (0..values)
        .map(|i| {
            let target = darkest + (lightest - darkest) * i as f32 / (values - 1) as f32;
            let best = all
                .iter()
                .min_by(|a, b| {
                    (light(a) - target)
                        .abs()
                        .total_cmp(&(light(b) - target).abs())
                })
                .expect("not empty");
            Grade {
                // For a gray, OKLab lightness is the cube root of luminance.
                tone: encoded(target.powi(3)),
                swatch: best.0,
                candidate: best.1,
            }
        })
        .collect()
}

fn absorption(colour: [u8; 3]) -> [f32; 3] {
    colour.map(|c| {
        let r = linear(c).clamp(0.01, 0.99);
        (1.0 - r).powi(2) / (2.0 * r)
    })
}

fn mixed(parts: &[([f32; 3], f32)]) -> [u8; 3] {
    let total: f32 = parts.iter().map(|p| p.1).sum();
    std::array::from_fn(|c| {
        let k = parts.iter().map(|p| p.0[c] * p.1).sum::<f32>() / total;
        encoded(1.0 + k - (k * k + 2.0 * k).sqrt())
    })
}

/// How to mix a colour.
#[derive(Debug)]
pub struct Mix {
    /// Swatch numbers, `PAPER` for water, and their parts, largest first.
    pub parts: Vec<(i32, u32)>,
    /// What the mixture should look like.
    pub colour: [u8; 3],
    /// Whether that is near enough to what was asked for.
    pub close: bool,
    /// What to add a touch of if it comes out too warm, too light or too
    /// strong, when the set has something for it.
    pub cooler: Option<i32>,
    pub darker: Option<i32>,
    pub duller: Option<i32>,
}

/// Three paints at most, in tenths, or two in up to thirty to one (strong
/// paints need only a touch), that come closest to `target`. `water` is
/// the colour of the paper for paints that are thinned rather than whitened.
pub fn mix(paints: &[Candidate], water: Option<[u8; 3]>, target: [u8; 3]) -> Option<Mix> {
    let mut all: Vec<(i32, [f32; 3])> = paints
        .iter()
        .take(32)
        .map(|p| (p.swatch as i32, absorption(p.colour)))
        .collect();
    if all.is_empty() {
        return None;
    }
    if let Some(paper) = water {
        all.push((PAPER, absorption(paper)));
    }
    let goal = oklab(target);
    // A further paint has to earn its place.
    let score =
        |colour: [u8; 3], count: usize| distance(goal, oklab(colour)) + 0.006 * count as f32;
    let mut best: (f32, Vec<(usize, u32)>) = (f32::MAX, Vec::new());
    let mut consider = |parts: &[(usize, u32)]| {
        // Water alone is not a mixture of the paints.
        if parts.iter().all(|&(i, _)| all[i].0 == PAPER) {
            return;
        }
        let with: Vec<_> = parts.iter().map(|&(i, n)| (all[i].1, n as f32)).collect();
        let s = score(mixed(&with), parts.len());
        if s < best.0 {
            best = (s, parts.to_vec());
        }
    };
    for a in 0..all.len() {
        consider(&[(a, 10)]);
        for b in a + 1..all.len() {
            for i in 1..10 {
                consider(&[(a, i), (b, 10 - i)]);
            }
            for n in 10..=30 {
                consider(&[(a, n), (b, 1)]);
                consider(&[(a, 1), (b, n)]);
            }
            for c in b + 1..all.len() {
                for i in 1..9 {
                    for j in 1..10 - i {
                        consider(&[(a, i), (b, j), (c, 10 - i - j)]);
                    }
                }
            }
        }
    }
    let mut parts = best.1;
    parts.sort_by_key(|p| std::cmp::Reverse(p.1));
    let divisor = parts.iter().fold(0, |d, &(_, mut n)| {
        let mut d: u32 = d;
        while d > 0 {
            (n, d) = (d, n % d);
        }
        n
    });
    let base: Vec<_> = parts.iter().map(|&(i, n)| (all[i].1, n as f32)).collect();
    let colour = mixed(&base);
    let now = oklab(colour);
    // Which single paint, a touch of it, best moves one quality without
    // moving lightness much.
    let correction = |gain: &dyn Fn([f32; 3]) -> f32| {
        all.iter()
            .filter(|p| p.0 != PAPER)
            .map(|&(swatch, k)| {
                let total: f32 = base.iter().map(|p| p.1).sum();
                let with = [&base[..], &[(k, total / 29.0)]].concat();
                (gain(oklab(mixed(&with))), swatch)
            })
            .filter(|&(gain, _)| gain > 0.004)
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, swatch)| swatch)
    };
    let warmth = |c: [f32; 3]| c[1] + c[2];
    Some(Mix {
        parts: parts
            .iter()
            .map(|&(i, n)| (all[i].0, n / divisor))
            .collect(),
        colour,
        close: distance(goal, now) <= GAP,
        cooler: correction(&|c| warmth(now) - warmth(c) - (c[0] - now[0]).abs() * 0.5),
        darker: correction(&|c| now[0] - c[0]),
        duller: correction(&|c| chroma(now) - chroma(c) - (c[0] - now[0]).abs() * 0.5),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(colours: &[[u8; 3]]) -> Vec<Candidate> {
        colours
            .iter()
            .enumerate()
            .map(|(i, &colour)| Candidate {
                swatch: i as u32,
                colour,
            })
            .collect()
    }

    fn stripes(colours: &[[u8; 3]]) -> Vec<u8> {
        colours
            .iter()
            .flat_map(|c| [c[0], c[1], c[2], 255].repeat(100))
            .collect()
    }

    #[test]
    fn a_redrawn_picture_uses_only_the_colours_of_the_set() {
        let picture = stripes(&[[200, 30, 30], [30, 200, 30], [30, 30, 200], [240, 240, 240]]);
        let groups = [vec![0; 200], vec![1; 200]].concat();
        let palette = set(&[[220, 40, 40], [40, 40, 210], [20, 20, 20]]);
        let redrawn = redraw(&picture, &groups, &palette, None, 0, Reach::Swatch);
        let allowed: Vec<[u8; 3]> = palette.iter().map(|c| c.colour).collect();
        assert!(
            redrawn
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| allowed.contains(&[p[0], p[1], p[2]]))
        );
        // Red for the red stripe, and it lies in the darker value group.
        let red = redrawn.used.iter().find(|u| u.swatch == 0).unwrap();
        assert!(red.values & 1 != 0);
        // Green and white are out of reach.
        assert!(redrawn.gaps.len() >= 2);
        let one = redraw(&picture, &groups, &palette, None, 1, Reach::Swatch);
        assert_eq!(one.used.len(), 1);
    }

    #[test]
    fn the_paper_is_used_where_it_is_closest() {
        let picture = stripes(&[[250, 250, 250], [20, 20, 20]]);
        let paper = Some([246, 246, 243]);
        let redrawn = redraw(
            &picture,
            &[0; 200],
            &set(&[[25, 25, 25]]),
            paper,
            0,
            Reach::Swatch,
        );
        assert_eq!(redrawn.used.len(), 2);
        assert_eq!(redrawn.used[1].swatch, PAPER);
        assert!(redrawn.gaps.is_empty());
    }

    #[test]
    fn pencils_lack_only_values() {
        let picture = stripes(&[[200, 80, 40], [250, 250, 250]]);
        let grays = set(&[[120, 120, 120], [240, 240, 240]]);
        assert!(
            !redraw(&picture, &[0; 200], &grays, None, 0, Reach::Swatch)
                .gaps
                .is_empty()
        );
        assert!(
            redraw(&picture, &[0; 200], &grays, None, 0, Reach::Value)
                .gaps
                .is_empty()
        );
    }

    #[test]
    fn pencils_are_spread_from_the_darkest_to_the_paper() {
        // Light to dark pencils; none is black.
        let pencils = set(&[[190, 190, 190], [120, 120, 120], [70, 70, 70]]);
        let grades = scale(4, &pencils, Some([250, 250, 250]));
        let swatches: Vec<i32> = grades.iter().map(|g| g.swatch).collect();
        assert_eq!(swatches, [2, 1, 0, PAPER]);
        assert!(grades[0].tone < grades[1].tone);
    }

    #[test]
    fn a_mixture_finds_the_paints_it_needs() {
        let paints = set(&[[250, 250, 245], [20, 20, 20], [200, 30, 40], [30, 60, 160]]);
        // A paint's own colour is that paint.
        assert_eq!(mix(&paints, None, [200, 30, 40]).unwrap().parts, [(2, 1)]);
        assert!(mix(&paints, None, [200, 30, 40]).unwrap().close);
        assert!(!mix(&paints[2..3], None, [30, 160, 60]).unwrap().close);
        // A gray takes black and white, and black darkens it.
        let gray = mix(&paints, None, [120, 120, 118]).unwrap();
        assert!(gray.parts.iter().any(|p| p.0 == 0));
        assert!(gray.parts.iter().any(|p| p.0 == 1));
        assert_eq!(gray.darker, Some(1));
        assert!(distance(oklab(gray.colour), oklab([120, 120, 118])) < 0.08);
        // Thinned with water instead of white.
        let pale = mix(&paints[2..3], Some([250, 250, 248]), [235, 170, 170]).unwrap();
        assert!(pale.parts.iter().any(|p| p.0 == PAPER));
        assert!(mix(&[], None, [0, 0, 0]).is_none());
    }

    #[test]
    fn swatches_are_read_against_the_white_paper() {
        // A yellowish, dim photo: paper on the left, gray swatch on the right.
        let rgba: Vec<u8> = (0..40 * 20)
            .flat_map(|i| {
                if i % 40 < 20 {
                    [180, 170, 140, 255]
                } else {
                    [90, 85, 70, 255]
                }
            })
            .collect();
        let read = swatch_colour(&rgba, 40, 20, [30.0, 10.0], Some([5.0, 10.0]));
        assert!(read[0].abs_diff(read[1]) <= 3 && read[1].abs_diff(read[2]) <= 3);
        assert!(read[0] > 90);
        assert_eq!(
            swatch_colour(&rgba, 40, 20, [30.0, 10.0], None),
            [90, 85, 70]
        );
    }

    #[test]
    fn a_grey_sheet_is_read_against_the_white_beside_it() {
        let rgba: Vec<u8> = (0..50 * 50)
            .flat_map(|i| {
                let v = if i % 50 < 5 { 200 } else { 100 };
                [v, v, v, 255]
            })
            .collect();
        let tone = paper_tone(&rgba, 50, 50);
        assert!((45..62).contains(&tone), "{tone}");
    }
}
