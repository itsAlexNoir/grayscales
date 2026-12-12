//! Turns input samples into a stroke: smoothing, width, stamps and merge.

use gs_core::{Document, TILE, Tile, TileKey, mul255, over};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub x: f32,
    pub y: f32,
    /// `None` for fingers, mice and pens without pressure.
    pub pressure: Option<f32>,
    pub time_ms: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Brush {
    /// Largest diameter in pixels.
    pub size: f32,
    /// Smallest diameter as a fraction of `size`.
    pub min_ratio: f32,
    pub opacity: f32,
    /// Straight (not premultiplied) colour.
    pub color: [u8; 3],
    /// 0 follows the input exactly; towards 1 smooths more.
    pub smoothing: f32,
    /// Speed, in pixels per millisecond, that gives the thinnest line.
    pub fast_speed: f32,
    pub erase: bool,
}

impl Default for Brush {
    fn default() -> Self {
        Brush {
            size: 12.0,
            min_ratio: 0.25,
            opacity: 1.0,
            color: [200, 40, 30],
            smoothing: 0.4,
            fast_speed: 3.0,
            erase: false,
        }
    }
}

/// Stamp spacing as a fraction of the current diameter.
const SPACING: f32 = 0.12;

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    radius: f32,
}

/// One disc of a stroke, for renderers that draw it themselves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stamp {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

/// Where a stroke has got to. Small, so a copy can run ahead for prediction.
#[derive(Clone, Copy)]
struct Path {
    brush: Brush,
    last: Option<(Point, Sample)>,
    speed: f32,
    carried: f32,
}

impl Path {
    fn radius(&self, pressure: Option<f32>) -> f32 {
        let b = &self.brush;
        let k = match pressure {
            Some(p) => p.clamp(0.0, 1.0),
            None => 1.0 - (self.speed / b.fast_speed).clamp(0.0, 1.0),
        };
        (b.size * (b.min_ratio + (1.0 - b.min_ratio) * k) / 2.0).max(0.5)
    }

    /// Moves to a sample, calling `stamp` for each disc on the way.
    fn advance(&mut self, sample: Sample, mut stamp: impl FnMut(Point)) {
        let Some((prev, prev_sample)) = self.last else {
            let p = Point {
                x: sample.x,
                y: sample.y,
                radius: self.radius(sample.pressure),
            };
            stamp(p);
            self.last = Some((p, sample));
            return;
        };

        let keep = self.brush.smoothing.clamp(0.0, 0.95);
        let x = prev.x + (sample.x - prev.x) * (1.0 - keep);
        let y = prev.y + (sample.y - prev.y) * (1.0 - keep);
        let dist = (x - prev.x).hypot(y - prev.y);
        let dt = (sample.time_ms - prev_sample.time_ms).max(1.0) as f32;
        let raw = (sample.x - prev_sample.x).hypot(sample.y - prev_sample.y) / dt;
        self.speed += (raw - self.speed) * 0.3;
        let next = Point {
            x,
            y,
            radius: self.radius(sample.pressure),
        };

        let step = (prev.radius * 2.0 * SPACING).max(0.5);
        let mut at = step - self.carried;
        while at <= dist {
            let t = at / dist;
            stamp(Point {
                x: prev.x + (x - prev.x) * t,
                y: prev.y + (y - prev.y) * t,
                radius: prev.radius + (next.radius - prev.radius) * t,
            });
            at += step;
        }
        self.carried = dist - (at - step);
        self.last = Some((next, sample));
    }
}

/// A stroke in progress. Coverage is kept apart from the layer, so stamps
/// that overlap within one stroke do not build up opacity.
pub struct Stroke {
    pub brush: Brush,
    width: u32,
    height: u32,
    mask: HashMap<TileKey, Vec<u8>>,
    path: Path,
    new_stamps: Vec<Stamp>,
}

impl Stroke {
    pub fn new(brush: Brush, width: u32, height: u32) -> Self {
        Stroke {
            brush,
            width,
            height,
            mask: HashMap::new(),
            path: Path {
                brush,
                last: None,
                speed: 0.0,
                carried: 0.0,
            },
            new_stamps: Vec::new(),
        }
    }

    /// Adds a sample and returns the tiles whose appearance changed.
    pub fn push(&mut self, sample: Sample) -> Vec<TileKey> {
        let mut dirty = HashSet::new();
        let mut path = self.path;
        path.advance(sample, |p| self.stamp(p, &mut dirty));
        self.path = path;
        dirty.into_iter().collect()
    }

    /// The stamps these samples would add, without adding them.
    pub fn predict(&self, samples: &[Sample]) -> Vec<Stamp> {
        let mut path = self.path;
        let mut out = Vec::new();
        for &sample in samples {
            path.advance(sample, |p| {
                out.push(Stamp {
                    x: p.x,
                    y: p.y,
                    radius: p.radius,
                })
            });
        }
        out
    }

    /// The stamps added since the last call.
    pub fn take_stamps(&mut self) -> Vec<Stamp> {
        std::mem::take(&mut self.new_stamps)
    }

    /// Antialiased disc, combined with what is there by taking the maximum.
    fn stamp(&mut self, p: Point, dirty: &mut HashSet<TileKey>) {
        self.new_stamps.push(Stamp {
            x: p.x,
            y: p.y,
            radius: p.radius,
        });
        let reach = p.radius + 1.0;
        let x0 = (p.x - reach).floor().max(0.0) as u32;
        let y0 = (p.y - reach).floor().max(0.0) as u32;
        let x1 = ((p.x + reach).ceil().max(0.0) as u32).min(self.width);
        let y1 = ((p.y + reach).ceil().max(0.0) as u32).min(self.height);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let t = TILE as u32;
        for ty in y0 / t..=(y1 - 1) / t {
            for tx in x0 / t..=(x1 - 1) / t {
                let mask = self
                    .mask
                    .entry((tx, ty))
                    .or_insert_with(|| vec![0; TILE * TILE]);
                for y in y0.max(ty * t)..y1.min((ty + 1) * t) {
                    for x in x0.max(tx * t)..x1.min((tx + 1) * t) {
                        let d = (x as f32 + 0.5 - p.x).hypot(y as f32 + 0.5 - p.y);
                        let cov = ((p.radius + 0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
                        let m = &mut mask[((y - ty * t) * t + (x - tx * t)) as usize];
                        *m = (*m).max(cov);
                    }
                }
                dirty.insert((tx, ty));
            }
        }
    }

    /// Applies the stroke to one pixel of a layer, for both preview and merge.
    pub fn blend(&self, x: u32, y: u32, dst: [u8; 4]) -> [u8; 4] {
        let t = TILE as u32;
        match self.mask.get(&(x / t, y / t)) {
            Some(mask) => self.apply(mask[((y % t) * t + x % t) as usize], dst),
            None => dst,
        }
    }

    fn apply(&self, coverage: u8, dst: [u8; 4]) -> [u8; 4] {
        let a = mul255(coverage, (self.brush.opacity.clamp(0.0, 1.0) * 255.0) as u8);
        if a == 0 {
            dst
        } else if self.brush.erase {
            std::array::from_fn(|i| mul255(dst[i], 255 - a))
        } else {
            let c = self.brush.color;
            over([mul255(c[0], a), mul255(c[1], a), mul255(c[2], a), a], dst)
        }
    }

    /// Every tile the stroke has touched.
    pub fn tiles(&self) -> Vec<TileKey> {
        self.mask.keys().copied().collect()
    }

    /// Merges the stroke into a layer as one undo step.
    pub fn commit(self, doc: &mut Document, layer: usize) {
        let keys: Vec<TileKey> = self.mask.keys().copied().collect();
        doc.edit(layer, &keys, |key, tile: &mut Tile| {
            for (i, &cov) in self.mask[&key].iter().enumerate() {
                let (x, y) = (i % TILE, i / TILE);
                let p = self.apply(cov, tile.pixel(x, y));
                tile.set_pixel(x, y, p);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: f32, pressure: Option<f32>, time_ms: f64) -> Sample {
        Sample {
            x,
            y: 50.0,
            pressure,
            time_ms,
        }
    }

    fn brush() -> Brush {
        Brush {
            size: 20.0,
            smoothing: 0.0,
            color: [255, 255, 255],
            ..Brush::default()
        }
    }

    fn thickness(doc: &Document, x: u32) -> usize {
        (0..100)
            .filter(|&y| doc.layers()[0].pixel(x, y)[3] > 127)
            .count()
    }

    fn line(brush: Brush, pressure: Option<f32>, ms_per_step: f64) -> Document {
        let mut doc = Document::new(400, 100);
        let mut stroke = Stroke::new(brush, 400, 100);
        for i in 0..=30 {
            stroke.push(s(20.0 + i as f32 * 10.0, pressure, i as f64 * ms_per_step));
        }
        stroke.commit(&mut doc, 0);
        doc
    }

    #[test]
    fn pressure_sets_width() {
        let light = thickness(&line(brush(), Some(0.0), 16.0), 200);
        let hard = thickness(&line(brush(), Some(1.0), 16.0), 200);
        assert_eq!(hard, 20);
        assert!(light <= 6, "light was {light}");
    }

    #[test]
    fn without_pressure_fast_strokes_are_thinner() {
        let slow = thickness(&line(brush(), None, 100.0), 200);
        let fast = thickness(&line(brush(), None, 3.0), 200);
        assert!(slow > fast * 2, "slow {slow}, fast {fast}");
    }

    #[test]
    fn overlap_within_a_stroke_does_not_darken() {
        let b = Brush {
            opacity: 0.5,
            ..brush()
        };
        let doc = line(b, Some(1.0), 16.0);
        assert_eq!(doc.layers()[0].pixel(200, 50)[3], 127);
    }

    #[test]
    fn eraser_removes_paint_and_undo_brings_it_back() {
        let mut doc = line(brush(), Some(1.0), 16.0);
        let mut stroke = Stroke::new(
            Brush {
                erase: true,
                ..brush()
            },
            400,
            100,
        );
        stroke.push(s(200.0, Some(1.0), 0.0));
        stroke.commit(&mut doc, 0);
        assert_eq!(doc.layers()[0].pixel(200, 50)[3], 0);
        doc.undo().unwrap();
        assert_eq!(doc.layers()[0].pixel(200, 50)[3], 255);
    }

    #[test]
    fn prediction_matches_drawing_and_changes_nothing() {
        let mut stroke = Stroke::new(brush(), 400, 100);
        stroke.push(s(20.0, Some(1.0), 0.0));
        stroke.take_stamps();
        let guessed = stroke.predict(&[s(60.0, Some(0.5), 8.0)]);
        assert!(stroke.take_stamps().is_empty());
        stroke.push(s(60.0, Some(0.5), 8.0));
        assert_eq!(stroke.take_stamps(), guessed);
    }

    #[test]
    fn strokes_outside_the_canvas_are_ignored() {
        let mut stroke = Stroke::new(brush(), 100, 100);
        assert!(stroke.push(s(-500.0, None, 0.0)).is_empty());
    }
}
