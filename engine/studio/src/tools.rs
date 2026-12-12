//! Tools that change paint other than by brush strokes: moving a selection,
//! filling, and writing the study as a layered file.

use crate::Studio;
use gs_brush::Stamp;
use gs_core::{Lift, Move, PsdLayer, TILE, Tile, TileKey};
use gs_render::{Renderer, Tip};

/// How far a pixel may differ from the one tapped and still be filled.
const FILL_TOLERANCE: u8 = 32;

/// What `finish_selection` does with the lifted paint.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Finish {
    /// Leave it where it has been moved to.
    Keep,
    Delete,
    Cancel,
}

impl Finish {
    /// The apps pass choices as numbers, in the order they are declared.
    pub fn of(n: u32) -> Finish {
        match n {
            0 => Finish::Keep,
            1 => Finish::Delete,
            _ => Finish::Cancel,
        }
    }
}

#[derive(Default)]
pub struct Selecting {
    outline: Vec<[f32; 2]>,
    lift: Option<Lift>,
    how: Move,
    /// Tiles the preview has changed, to be restored or redrawn.
    shown: Vec<TileKey>,
}

/// Dashes along the edges of a polygon.
fn dashes(points: &[[f32; 2]], closed: bool, radius: f32) -> Vec<Stamp> {
    let dash = radius * 8.0;
    let mut out = Vec::new();
    let mut walked = 0.0;
    let edges = points.len().saturating_sub(!closed as usize);
    for i in 0..edges {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut at = 0.0;
        while at < length {
            if (walked + at) % (dash * 2.0) < dash {
                let t = at / length;
                out.push(Stamp {
                    x: a[0] + (b[0] - a[0]) * t,
                    y: a[1] + (b[1] - a[1]) * t,
                    radius,
                    alpha: 1.0,
                });
            }
            at += radius;
        }
        walked += length;
    }
    out
}

impl Studio {
    /// Whether an outline is being drawn or paint has been lifted.
    pub fn selecting(&self) -> bool {
        self.selection.is_some()
    }

    /// Whether paint has been lifted and can be moved.
    pub fn lifted(&self) -> bool {
        self.selection.as_ref().is_some_and(|s| s.lift.is_some())
    }

    fn show_outline(&self, renderer: &Renderer) {
        let Some(s) = &self.selection else {
            return;
        };
        let radius = (self.width.max(self.height) as f32 / 900.0).max(1.0);
        let stamps = match &s.lift {
            Some(lift) => {
                let points: Vec<_> = s.outline.iter().map(|&p| lift.place(s.how, p)).collect();
                dashes(&points, true, radius)
            }
            None => dashes(&s.outline, false, radius),
        };
        let tip = Tip {
            hardness: 1.0,
            grain: 0.0,
            build: false,
        };
        renderer.set_predicted(&stamps, tip);
    }

    /// Adds to the outline being drawn round a part of the active layer.
    pub fn trace_selection(&mut self, renderer: &Renderer, points: &[[f32; 2]]) {
        if self.stroke.is_some() || self.lifted() || !self.can_draw() {
            return;
        }
        let selection = self.selection.get_or_insert_default();
        selection.outline.extend(
            points
                .iter()
                .filter(|p| p[0].is_finite() && p[1].is_finite()),
        );
        self.show_outline(renderer);
    }

    /// Picks up what the outline encloses. False, and nothing selected, if
    /// there is no paint inside it.
    pub fn lift_selection(&mut self, renderer: &Renderer) -> bool {
        let Some(s) = &mut self.selection else {
            return false;
        };
        if s.lift.is_none() {
            s.lift = self.doc.lift(self.active, &s.outline);
        }
        let lifted = s.lift.is_some();
        if lifted {
            self.show_outline(renderer);
        } else {
            self.selection = None;
            renderer.clear_stroke();
        }
        lifted
    }

    /// Where the lifted paint is now.
    pub fn selection_move(&self) -> Move {
        self.selection
            .as_ref()
            .map_or_else(Move::default, |s| s.how)
    }

    /// Shows the lifted paint at a new place, size and angle.
    pub fn move_selection(&mut self, renderer: &Renderer, how: Move) {
        if !(how.scale.is_finite() && how.turn.is_finite())
            || !how.offset.iter().all(|v| v.is_finite())
        {
            return;
        }
        let Some(s) = &mut self.selection else {
            return;
        };
        let Some(lift) = &s.lift else {
            return;
        };
        s.how = Move {
            scale: how.scale.clamp(0.05, 20.0),
            ..how
        };
        let tiles = self.doc.moved(lift, Some(s.how));
        let stale: Vec<TileKey> =
            std::mem::replace(&mut s.shown, tiles.iter().map(|t| t.0).collect())
                .into_iter()
                .filter(|key| !s.shown.contains(key))
                .collect();
        if let Some(index) = self.doc.index_of(lift.layer) {
            renderer.upload_paint(index, &self.doc.layers()[index], &stale);
            renderer.upload_tiles(index, &tiles);
        }
        self.show_outline(renderer);
    }

    /// Drags the lifted paint from one canvas point to another, and sets its
    /// size and angle. `turn` is clockwise as seen on screen.
    pub fn drag_selection(
        &mut self,
        renderer: &Renderer,
        from: [f32; 2],
        to: [f32; 2],
        scale: f32,
        turn: f32,
    ) {
        let how = self.selection_move();
        self.move_selection(
            renderer,
            Move {
                offset: [
                    how.offset[0] + to[0] - from[0],
                    how.offset[1] + to[1] - from[1],
                ],
                scale,
                // Mirrored, the canvas turns the other way.
                turn: if self.settings.flip { -turn } else { turn },
            },
        );
    }

    /// 0 with no selection, 1 while outlining, 2 with paint lifted.
    pub fn selection_state(&self) -> u32 {
        match (self.selecting(), self.lifted()) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => 2,
        }
    }

    /// Ends the selection. Keeping or deleting is one undo step.
    pub fn finish_selection(&mut self, renderer: &Renderer, how: Finish) {
        let Some(s) = self.selection.take() else {
            return;
        };
        renderer.clear_stroke();
        let Some(lift) = s.lift else {
            return;
        };
        let layer = lift.layer;
        let mut keys = s.shown;
        let moved = s.how != Move::default();
        let tiles: Vec<(TileKey, Tile)> = match how {
            Finish::Keep if moved => self.doc.moved(&lift, Some(s.how)),
            Finish::Delete => self.doc.moved(&lift, None),
            _ => Vec::new(),
        };
        let changed: Vec<TileKey> = tiles.iter().map(|t| t.0).collect();
        if !tiles.is_empty() {
            self.doc.replace(layer, tiles);
        }
        keys.extend(&changed);
        if let Some(index) = self.doc.index_of(layer) {
            renderer.upload_paint(index, &self.doc.layers()[index], &keys);
        }
        let changed: Vec<_> = changed.into_iter().map(|k| (layer, k)).collect();
        self.save(&changed);
    }

    /// Fills the closed area at a canvas point with the brush's colour, on the
    /// active layer.
    pub fn fill(&mut self, renderer: &Renderer, x: f32, y: f32) {
        if self.stroke.is_some() || self.selection.is_some() || !self.can_draw() {
            return;
        }
        if !(0.0..self.width as f32).contains(&x) || !(0.0..self.height as f32).contains(&y) {
            return;
        }
        let active = self.active;
        let keys = self.doc.fill(
            active,
            [x as u32, y as u32],
            self.brush.color,
            self.brush.opacity,
            FILL_TOLERANCE,
        );
        if let Some(index) = self.doc.index_of(active) {
            renderer.upload_paint(index, &self.doc.layers()[index], &keys);
        }
        let changed: Vec<_> = keys.into_iter().map(|k| (active, k)).collect();
        self.save(&changed);
    }

    /// The study as a layered Photoshop file: the reference at the bottom, then
    /// each layer of paint.
    pub fn psd(&self) -> Vec<u8> {
        let (w, h) = (self.width, self.height);
        let fade = self.settings.fade_reference;
        let mut reference = self.photo.clone();
        for pixel in reference.as_chunks_mut::<4>().0 {
            for v in &mut pixel[..3] {
                *v = (*v as f32 + (255.0 - *v as f32) * fade + 0.5) as u8;
            }
            pixel[3] = 255;
        }
        let mut merged = reference.clone();
        for (i, pixel) in merged.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i as u32 % w, i as u32 / w);
            if self
                .doc
                .layers()
                .iter()
                .any(|l| l.tile((x / TILE as u32, y / TILE as u32)).is_some())
            {
                *pixel = self.doc.flatten_at(x, y, *pixel);
            }
        }
        let mut layers = vec![PsdLayer {
            name: "Reference".into(),
            rgba: reference,
            opacity: 1.0,
            blend: Default::default(),
            clip: false,
            visible: true,
        }];
        for (n, layer) in self.doc.layers().iter().enumerate() {
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    let [r, g, b, a] = layer.pixel(x, y);
                    // Stored colours are multiplied by their alpha.
                    let straight = |c: u8| match a {
                        0 => 0,
                        _ => ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8,
                    };
                    rgba.extend([straight(r), straight(g), straight(b), a]);
                }
            }
            layers.push(PsdLayer {
                name: format!("Layer {}", n + 1),
                rgba,
                opacity: layer.props.opacity,
                blend: layer.props.blend,
                clip: layer.props.clip,
                visible: layer.props.visible,
            });
        }
        gs_core::psd(w, h, &layers, &merged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashes_leave_gaps() {
        let stamps = dashes(&[[0.0, 0.0], [100.0, 0.0]], false, 1.0);
        assert!(stamps.iter().all(|s| s.x % 16.0 < 8.0));
        assert!(stamps.len() > 40 && stamps.len() < 60);
    }

    #[test]
    fn a_layered_file_has_the_reference_and_each_layer() {
        let studio = Studio::new(vec![200; 40 * 30 * 4], 40, 30);
        let file = studio.psd();
        assert_eq!(&file[..4], b"8BPS");
        assert_eq!(&file[14..22], [0, 0, 0, 30, 0, 0, 0, 40]);
        // Layer count, after the header and the two empty sections.
        assert_eq!(&file[42..44], 2u16.to_be_bytes());
    }
}
