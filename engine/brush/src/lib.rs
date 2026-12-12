//! Turns input samples into a stroke: smoothing, width, stamps and merge.

use gs_core::{Document, TILE, Tile, TileKey, mul255, over};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub x: f32,
    pub y: f32,
    /// `None` for fingers, mice and pens without pressure.
    pub pressure: Option<f32>,
    /// How far the pen leans, 0 upright to 1 flat.
    pub tilt: f32,
    pub time_ms: f64,
}

/// The character of a brush. Size, opacity and colour are chosen apart.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Kind {
    /// Crisp, its width following pressure or speed.
    #[default]
    Ink,
    /// Grainy and soft-edged; pressure darkens, leaning the pen widens.
    Pencil,
    /// One width, meant to be used half transparent.
    Marker,
    /// Soft, and builds up where it lingers.
    Airbrush,
}

impl Kind {
    /// The variant numbered `n`, in the order they are declared.
    pub fn of(n: u32) -> Kind {
        match n {
            1 => Kind::Pencil,
            2 => Kind::Marker,
            3 => Kind::Airbrush,
            _ => Kind::Ink,
        }
    }
}

/// How the line is broken up.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Pattern {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

impl Pattern {
    pub fn of(n: u32) -> Pattern {
        match n {
            1 => Pattern::Dashed,
            2 => Pattern::Dotted,
            _ => Pattern::Solid,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Brush {
    pub kind: Kind,
    pub pattern: Pattern,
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
    /// Power applied to pressure: below 1 reaches full width sooner.
    pub curve: f32,
    pub erase: bool,
    /// Also draw the mirror image left to right, and top to bottom.
    pub mirror: [bool; 2],
}

impl Default for Brush {
    fn default() -> Self {
        Brush {
            kind: Kind::Ink,
            pattern: Pattern::Solid,
            size: 12.0,
            min_ratio: 0.25,
            opacity: 1.0,
            color: [200, 40, 30],
            smoothing: 0.4,
            fast_speed: 3.0,
            curve: 1.0,
            erase: false,
            mirror: [false; 2],
        }
    }
}

/// What a renderer needs, besides the stamps, to draw a stroke as the CPU does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tip {
    /// 1 is a crisp edge; 0 fades from the centre.
    pub hardness: f32,
    /// How much of the paper's grain shows, 0 to 1.
    pub grain: f32,
    /// Overlapping stamps add up, where otherwise the darkest one counts.
    pub build: bool,
}

impl Brush {
    pub fn tip(&self) -> Tip {
        let (hardness, grain, build) = match self.kind {
            Kind::Ink => (1.0, 0.0, false),
            Kind::Pencil => (0.7, 0.65, false),
            Kind::Marker => (0.9, 0.0, false),
            Kind::Airbrush => (0.0, 0.0, true),
        };
        // An eraser always takes everything it passes over.
        Tip {
            hardness,
            grain: if self.erase { 0.0 } else { grain },
            build,
        }
    }
}

/// How much a stamp of radius `r` covers a pixel `d` from its centre. The
/// stamp shader uses the same formula.
fn falloff(r: f32, d: f32, hardness: f32) -> f32 {
    ((r + 0.5 - d) / (r * (1.0 - hardness) + 1.0)).clamp(0.0, 1.0)
}

/// The paper under a pencil: a fixed pattern of 0 to 1 over the canvas. The
/// stamp shader uses the same one.
fn grain_at(x: u32, y: u32) -> f32 {
    let h = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263));
    let h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 255) as f32 / 255.0
}

/// Stamp spacing as a fraction of the current diameter.
const SPACING: f32 = 0.12;

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    radius: f32,
    alpha: f32,
}

/// One disc of a stroke, for renderers that draw it themselves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stamp {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    /// Strength of this stamp, 0 to 1.
    pub alpha: f32,
}

/// Where a stroke has got to. Small, so a copy can run ahead for prediction.
#[derive(Clone, Copy)]
struct Path {
    brush: Brush,
    last: Option<(Point, Sample)>,
    speed: f32,
    carried: f32,
    /// Distance covered so far, for dashes and dots.
    travelled: f32,
}

impl Path {
    /// The stamp a pen state gives: radius and strength.
    fn shape(&self, sample: &Sample) -> (f32, f32) {
        let b = &self.brush;
        let k = match sample.pressure {
            Some(p) => p.clamp(0.0, 1.0).powf(b.curve.clamp(0.2, 5.0)),
            None => 1.0 - (self.speed / b.fast_speed).clamp(0.0, 1.0),
        };
        let ranged = |low: f32| low + (1.0 - low) * k;
        let lean = sample.tilt.clamp(0.0, 1.0);
        let (width, alpha) = match b.kind {
            Kind::Ink => (ranged(b.min_ratio), 1.0),
            // A pencil on its side shades: wider and paler.
            Kind::Pencil => (
                ranged(0.6) * (1.0 + 2.0 * lean),
                sample.pressure.map_or(1.0, |_| ranged(0.25)) * (1.0 - 0.5 * lean),
            ),
            Kind::Marker => (1.0, 1.0),
            Kind::Airbrush => (1.0, 0.12 * sample.pressure.map_or(1.0, |_| ranged(0.1))),
        };
        ((b.size * width / 2.0).max(0.5), alpha)
    }

    fn point(&self, x: f32, y: f32, sample: &Sample) -> Point {
        let (radius, alpha) = self.shape(sample);
        Point {
            x,
            y,
            radius,
            alpha,
        }
    }

    /// Whether a stamp this far along the stroke falls in a gap of the pattern.
    fn gap(&self, at: f32) -> bool {
        let size = self.brush.size.max(1.0);
        match self.brush.pattern {
            Pattern::Solid => false,
            Pattern::Dashed => at % (size * 5.0) > size * 2.5,
            Pattern::Dotted => at % (size * 2.0) > size * 2.0 * SPACING,
        }
    }

    /// Moves to a sample, calling `stamp` for each disc on the way.
    fn advance(&mut self, sample: Sample, mut stamp: impl FnMut(Point)) {
        let Some((prev, prev_sample)) = self.last else {
            let p = self.point(sample.x, sample.y, &sample);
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
        let next = self.point(x, y, &sample);

        let step = (prev.radius * 2.0 * SPACING).max(0.5);
        let mut at = step - self.carried;
        while at <= dist {
            let t = at / dist;
            let lerp = |a: f32, b: f32| a + (b - a) * t;
            if !self.gap(self.travelled + at) {
                stamp(Point {
                    x: lerp(prev.x, x),
                    y: lerp(prev.y, y),
                    radius: lerp(prev.radius, next.radius),
                    alpha: lerp(prev.alpha, next.alpha),
                });
            }
            at += step;
        }
        self.carried = dist - (at - step);
        self.travelled += dist;
        self.last = Some((next, sample));
    }
}

/// The stamp and its mirror images, as the brush asks.
fn mirrored(brush: &Brush, size: [f32; 2], p: Point, mut each: impl FnMut(Stamp)) {
    let across = [p.x, size[0] - p.x];
    let down = [p.y, size[1] - p.y];
    for &y in &down[..1 + brush.mirror[1] as usize] {
        for &x in &across[..1 + brush.mirror[0] as usize] {
            each(Stamp {
                x,
                y,
                radius: p.radius,
                alpha: p.alpha,
            });
        }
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
                travelled: 0.0,
            },
            new_stamps: Vec::new(),
        }
    }

    /// Adds a sample and returns the tiles whose appearance changed.
    pub fn push(&mut self, sample: Sample) -> Vec<TileKey> {
        let mut dirty = HashSet::new();
        let mut path = self.path;
        let brush = self.brush;
        let size = [self.width as f32, self.height as f32];
        path.advance(sample, |p| {
            mirrored(&brush, size, p, |stamp| self.stamp(stamp, &mut dirty))
        });
        self.path = path;
        dirty.into_iter().collect()
    }

    /// Replaces the stroke with a straight line, for snapping and shapes.
    /// Every stamp of the line is new again, so a renderer must clear first.
    pub fn line(&mut self, from: Sample, to: Sample) {
        self.mask.clear();
        self.new_stamps.clear();
        self.path = Path {
            brush: Brush {
                smoothing: 0.0,
                ..self.brush
            },
            last: None,
            speed: 0.0,
            carried: 0.0,
            travelled: 0.0,
        };
        self.push(from);
        self.push(Sample {
            // A line keeps the width it was asked for, whatever the time taken.
            time_ms: from.time_ms + 1e9,
            ..to
        });
    }

    /// The stamps these samples would add, without adding them.
    pub fn predict(&self, samples: &[Sample]) -> Vec<Stamp> {
        let mut path = self.path;
        let mut out = Vec::new();
        let size = [self.width as f32, self.height as f32];
        for &sample in samples {
            path.advance(sample, |p| {
                mirrored(&self.brush, size, p, |stamp| out.push(stamp))
            });
        }
        out
    }

    /// The stamps added since the last call.
    pub fn take_stamps(&mut self) -> Vec<Stamp> {
        std::mem::take(&mut self.new_stamps)
    }

    /// Adds one disc to the coverage, shaped by the brush's tip.
    fn stamp(&mut self, p: Stamp, dirty: &mut HashSet<TileKey>) {
        self.new_stamps.push(p);
        let tip = self.brush.tip();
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
                        let mut cov = falloff(p.radius, d, tip.hardness) * p.alpha;
                        if tip.grain > 0.0 {
                            cov *= 1.0 - tip.grain * grain_at(x, y);
                        }
                        let new = (cov * 255.0 + 0.5) as u8;
                        let m = &mut mask[((y - ty * t) * t + (x - tx * t)) as usize];
                        *m = if tip.build {
                            m.saturating_add(mul255(new, 255 - *m))
                        } else {
                            (*m).max(new)
                        };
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
    pub fn commit(self, doc: &mut Document, layer: u32) {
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
            tilt: 0.0,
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
    fn brushes_differ_as_they_should() {
        let middle = |kind: Kind, pressure: f32| {
            let b = Brush { kind, ..brush() };
            line(b, Some(pressure), 16.0).layers()[0].pixel(200, 50)[3]
        };
        assert_eq!(middle(Kind::Ink, 0.5), 255);
        assert!(middle(Kind::Pencil, 0.2) < middle(Kind::Pencil, 1.0));
        // Airbrush builds up with overlapping stamps but stays soft at the edge.
        let air = line(
            Brush {
                kind: Kind::Airbrush,
                ..brush()
            },
            Some(1.0),
            16.0,
        );
        let at = |y| air.layers()[0].pixel(200, y)[3];
        assert!(at(50) > 100 && at(41) < at(45) && at(45) < at(50));
        // A marker keeps its width under the lightest touch, bar its soft edge.
        let marker = Brush {
            kind: Kind::Marker,
            ..brush()
        };
        assert!((18..=20).contains(&thickness(&line(marker, Some(0.1), 16.0), 200)));
    }

    #[test]
    fn dashes_leave_gaps_and_mirroring_doubles() {
        let painted = |b: Brush| {
            let doc = line(b, Some(1.0), 16.0);
            (20..320)
                .filter(|&x| doc.layers()[0].pixel(x, 50)[3] > 127)
                .count()
        };
        let solid = painted(brush());
        let dashed = painted(Brush {
            pattern: Pattern::Dashed,
            size: 8.0,
            ..brush()
        });
        let dotted = painted(Brush {
            pattern: Pattern::Dotted,
            size: 8.0,
            ..brush()
        });
        assert!(solid == 300 && dotted < dashed && dashed < solid);

        let mut stroke = Stroke::new(
            Brush {
                mirror: [true, true],
                ..brush()
            },
            200,
            100,
        );
        stroke.push(Sample {
            x: 30.0,
            y: 20.0,
            pressure: Some(1.0),
            tilt: 0.0,
            time_ms: 0.0,
        });
        let mut doc = Document::new(200, 100);
        stroke.commit(&mut doc, 0);
        for (x, y) in [(30, 20), (170, 20), (30, 80), (170, 80)] {
            assert_eq!(doc.layers()[0].pixel(x, y)[3], 255, "at {x},{y}");
        }
    }

    #[test]
    fn a_straight_line_replaces_what_was_drawn() {
        let mut stroke = Stroke::new(brush(), 400, 100);
        stroke.push(s(20.0, Some(1.0), 0.0));
        stroke.push(Sample {
            y: 10.0,
            ..s(100.0, Some(1.0), 8.0)
        });
        stroke.line(s(20.0, Some(1.0), 0.0), s(300.0, Some(1.0), 900.0));
        let mut doc = Document::new(400, 100);
        stroke.commit(&mut doc, 0);
        assert_eq!(doc.layers()[0].pixel(100, 10)[3], 0);
        assert_eq!(doc.layers()[0].pixel(200, 50)[3], 255);
    }

    #[test]
    fn strokes_outside_the_canvas_are_ignored() {
        let mut stroke = Stroke::new(brush(), 100, 100);
        assert!(stroke.push(s(-500.0, None, 0.0)).is_empty());
    }
}
