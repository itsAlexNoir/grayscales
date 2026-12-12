//! Picking up part of a layer to move it, and filling closed shapes.

use crate::{Document, Layer, Rgba, TILE, Tile, TileKey, composite, mul255, over};
use std::collections::BTreeSet;

/// Paint lifted out of one layer, ready to be put back somewhere else.
pub struct Lift {
    pub layer: u32,
    /// Left, top, width and height of the pixels, in canvas pixels.
    bounds: [u32; 4],
    /// Premultiplied paint inside the outline; clear outside it.
    pixels: Vec<Rgba>,
    inside: Vec<bool>,
}

/// Where the lifted paint goes: scaled and turned about its centre, then moved.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Move {
    pub offset: [f32; 2],
    pub scale: f32,
    /// Radians, clockwise on screen.
    pub turn: f32,
}

impl Default for Move {
    fn default() -> Self {
        Move {
            offset: [0.0; 2],
            scale: 1.0,
            turn: 0.0,
        }
    }
}

impl Lift {
    pub fn centre(&self) -> [f32; 2] {
        let [left, top, width, height] = self.bounds.map(|v| v as f32);
        [left + width / 2.0, top + height / 2.0]
    }

    /// Where a canvas point goes under `how`.
    pub fn place(&self, how: Move, [x, y]: [f32; 2]) -> [f32; 2] {
        let [cx, cy] = self.centre();
        let (sin, cos) = how.turn.sin_cos();
        let (dx, dy) = ((x - cx) * how.scale, (y - cy) * how.scale);
        [
            cx + cos * dx - sin * dy + how.offset[0],
            cy + sin * dx + cos * dy + how.offset[1],
        ]
    }

    fn at(&self, x: i64, y: i64) -> Rgba {
        let [_, _, width, height] = self.bounds.map(i64::from);
        if x < 0 || y < 0 || x >= width || y >= height {
            [0; 4]
        } else {
            self.pixels[(y * width + x) as usize]
        }
    }

    /// The paint at a point between pixel centres, relative to the bounds.
    fn sample(&self, x: f32, y: f32) -> Rgba {
        let (x, y) = (x - 0.5, y - 0.5);
        let (x0, y0) = (x.floor() as i64, y.floor() as i64);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let corners = [
            (self.at(x0, y0), (1.0 - fx) * (1.0 - fy)),
            (self.at(x0 + 1, y0), fx * (1.0 - fy)),
            (self.at(x0, y0 + 1), (1.0 - fx) * fy),
            (self.at(x0 + 1, y0 + 1), fx * fy),
        ];
        std::array::from_fn(|c| {
            let sum: f32 = corners.iter().map(|(p, w)| p[c] as f32 * w).sum();
            (sum + 0.5) as u8
        })
    }
}

/// Which pixels of a box are inside a polygon, by the even-odd rule.
fn rasterise(outline: &[[f32; 2]], [left, top, width, height]: [u32; 4]) -> Vec<bool> {
    let mut inside = vec![false; (width * height) as usize];
    let mut crossings = Vec::new();
    for row in 0..height {
        let y = (top + row) as f32 + 0.5;
        crossings.clear();
        for (i, &[ax, ay]) in outline.iter().enumerate() {
            let [bx, by] = outline[(i + 1) % outline.len()];
            if (ay <= y) != (by <= y) {
                crossings.push(ax + (y - ay) / (by - ay) * (bx - ax));
            }
        }
        crossings.sort_by(f32::total_cmp);
        for pair in crossings.as_chunks::<2>().0 {
            let from = (pair[0] - left as f32 - 0.5).ceil().max(0.0) as u32;
            let to = (pair[1] - left as f32 - 0.5)
                .ceil()
                .clamp(0.0, width as f32) as u32;
            for x in from..to {
                inside[(row * width + x) as usize] = true;
            }
        }
    }
    inside
}

/// Tiles that touch a box given as [x0, y0, x1, y1].
fn tiles_over(area: [f32; 4], width: u32, height: u32) -> BTreeSet<TileKey> {
    let x0 = area[0].floor().max(0.0) as u32;
    let y0 = area[1].floor().max(0.0) as u32;
    let x1 = (area[2].ceil().max(0.0) as u32).min(width);
    let y1 = (area[3].ceil().max(0.0) as u32).min(height);
    let t = TILE as u32;
    let mut keys = BTreeSet::new();
    if x0 < x1 && y0 < y1 {
        for ty in y0 / t..=(y1 - 1) / t {
            keys.extend((x0 / t..=(x1 - 1) / t).map(|tx| (tx, ty)));
        }
    }
    keys
}

impl Document {
    /// Picks up what `layer` has inside `outline`. `None` if it has no paint
    /// there. The document is not changed.
    pub fn lift(&self, layer: u32, outline: &[[f32; 2]]) -> Option<Lift> {
        let paint = self.layer(layer)?;
        if outline.len() < 3 {
            return None;
        }
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in outline {
            for i in 0..2 {
                low[i] = low[i].min(p[i]);
                high[i] = high[i].max(p[i]);
            }
        }
        let left = low[0].floor().clamp(0.0, self.width as f32) as u32;
        let top = low[1].floor().clamp(0.0, self.height as f32) as u32;
        let right = high[0].ceil().clamp(0.0, self.width as f32) as u32;
        let bottom = high[1].ceil().clamp(0.0, self.height as f32) as u32;
        if right <= left || bottom <= top {
            return None;
        }
        let bounds = [left, top, right - left, bottom - top];
        let inside = rasterise(outline, bounds);
        let pixels: Vec<Rgba> = inside
            .iter()
            .enumerate()
            .map(|(i, &kept)| {
                let (x, y) = (i as u32 % bounds[2], i as u32 / bounds[2]);
                if kept {
                    paint.pixel(left + x, top + y)
                } else {
                    [0; 4]
                }
            })
            .collect();
        pixels.iter().any(|p| p[3] != 0).then_some(Lift {
            layer,
            bounds,
            pixels,
            inside,
        })
    }

    /// The tiles of the layer as they would be with the lifted paint moved, or
    /// removed when `how` is `None`. The document is not changed.
    pub fn moved(&self, lift: &Lift, how: Option<Move>) -> Vec<(TileKey, Tile)> {
        let Some(layer) = self.layer(lift.layer) else {
            return Vec::new();
        };
        let [left, top, width, height] = lift.bounds;
        let from = [left, top, left + width, top + height].map(|v| v as f32);
        let mut keys = tiles_over(from, self.width, self.height);
        let to = how.map(|how| {
            let corners = [
                [from[0], from[1]],
                [from[2], from[1]],
                [from[0], from[3]],
                [from[2], from[3]],
            ]
            .map(|p| lift.place(how, p));
            corners
                .iter()
                .fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, &[x, y]| {
                    [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
                })
        });
        if let Some(to) = to {
            keys.extend(tiles_over(to, self.width, self.height));
        }
        keys.into_iter()
            .map(|key| (key, self.moved_tile(layer, lift, how, to, key)))
            .collect()
    }

    fn moved_tile(
        &self,
        layer: &Layer,
        lift: &Lift,
        how: Option<Move>,
        to: Option<[f32; 4]>,
        key: TileKey,
    ) -> Tile {
        let [left, top, width, height] = lift.bounds;
        let (tx, ty) = (key.0 * TILE as u32, key.1 * TILE as u32);
        let mut tile = layer.tile(key).cloned().unwrap_or_default();
        let centre = lift.centre();
        let turned = how.map(|h| (h, h.turn.sin_cos()));
        for y in ty..(ty + TILE as u32).min(self.height) {
            for x in tx..(tx + TILE as u32).min(self.width) {
                let local = ((x - tx) as usize, (y - ty) as usize);
                let mut pixel = tile.pixel(local.0, local.1);
                if x >= left
                    && y >= top
                    && x < left + width
                    && y < top + height
                    && lift.inside[((y - top) * width + x - left) as usize]
                {
                    pixel = [0; 4];
                }
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                if let (Some((how, (sin, cos))), Some(to)) = (turned, to)
                    && px >= to[0]
                    && px <= to[2]
                    && py >= to[1]
                    && py <= to[3]
                {
                    // Where this pixel came from.
                    let dx = px - centre[0] - how.offset[0];
                    let dy = py - centre[1] - how.offset[1];
                    let sx = (cos * dx + sin * dy) / how.scale + centre[0];
                    let sy = (cos * dy - sin * dx) / how.scale + centre[1];
                    pixel = over(lift.sample(sx - left as f32, sy - top as f32), pixel);
                }
                tile.set_pixel(local.0, local.1, pixel);
            }
        }
        tile
    }

    /// Replaces whole tiles of a layer as one undo step.
    pub fn replace(&mut self, layer: u32, tiles: Vec<(TileKey, Tile)>) {
        let keys: Vec<TileKey> = tiles.iter().map(|t| t.0).collect();
        let mut tiles: std::collections::HashMap<_, _> = tiles.into_iter().collect();
        self.edit(layer, &keys, |key, tile| {
            if let Some(new) = tiles.remove(&key) {
                *tile = new;
            }
        });
    }

    /// Fills the area around a point that the drawing's lines close off, on
    /// `layer`, as one step. `color` is straight RGB; `tolerance` is how far a
    /// pixel may differ from the one tapped and still be part of the area.
    /// Returns the tiles that changed.
    pub fn fill(
        &mut self,
        layer: u32,
        at: [u32; 2],
        color: [u8; 3],
        opacity: f32,
        tolerance: u8,
    ) -> Vec<TileKey> {
        let (w, h) = (self.width as usize, self.height as usize);
        let [sx, sy] = at.map(|v| v as usize);
        if sx >= w || sy >= h || self.layer(layer).is_none() {
            return Vec::new();
        }
        // The drawing as it looks on white.
        let mut seen = vec![[255u8; 4]; w * h];
        for (i, pixel) in seen.iter_mut().enumerate() {
            let (x, y) = ((i % w) as u32, (i / w) as u32);
            for l in self.layers().iter().filter(|l| l.props.visible) {
                *pixel = composite(l.pixel(x, y), l.props.opacity, l.props.blend, *pixel);
            }
        }
        let seed = seen[sy * w + sx];
        let same = |p: Rgba| p.iter().zip(seed).all(|(a, b)| a.abs_diff(b) <= tolerance);
        let mut area = vec![false; w * h];
        let mut todo = vec![(sx, sy)];
        while let Some((x, y)) = todo.pop() {
            let row = y * w;
            if area[row + x] || !same(seen[row + x]) {
                continue;
            }
            let mut left = x;
            while left > 0 && same(seen[row + left - 1]) {
                left -= 1;
            }
            let mut right = x;
            while right + 1 < w && same(seen[row + right + 1]) {
                right += 1;
            }
            area[row + left..=row + right].fill(true);
            for ny in [y.checked_sub(1), (y + 1 < h).then_some(y + 1)]
                .into_iter()
                .flatten()
            {
                // One seed for each run that can be reached in the next row.
                let mut open = false;
                for nx in left..=right {
                    let fits = !area[ny * w + nx] && same(seen[ny * w + nx]);
                    if fits && !open {
                        todo.push((nx, ny));
                    }
                    open = fits;
                }
            }
        }
        // One pixel more, under the soft edge of the lines around.
        let grown: Vec<bool> = (0..w * h)
            .map(|i| {
                area[i]
                    || (i % w > 0 && area[i - 1])
                    || (i % w + 1 < w && area[i + 1])
                    || (i >= w && area[i - w])
                    || (i + w < w * h && area[i + w])
            })
            .collect();
        let t = TILE;
        let mut keys = BTreeSet::new();
        for (i, &fill) in grown.iter().enumerate() {
            if fill {
                keys.insert(((i % w / t) as u32, (i / w / t) as u32));
            }
        }
        let keys: Vec<TileKey> = keys.into_iter().collect();
        let a = (opacity.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let ink = [
            mul255(color[0], a),
            mul255(color[1], a),
            mul255(color[2], a),
            a,
        ];
        self.edit(layer, &keys, |(tx, ty), tile| {
            for y in 0..t.min(h - ty as usize * t) {
                for x in 0..t.min(w - tx as usize * t) {
                    let i = (ty as usize * t + y) * w + tx as usize * t + x;
                    if grown[i] {
                        let old = tile.pixel(x, y);
                        let new = if area[i] {
                            over(ink, old)
                        } else {
                            // Slip the colour under the line's edge.
                            over(old, ink)
                        };
                        tile.set_pixel(x, y, new);
                    }
                }
            }
        });
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: Rgba = [10, 20, 30, 255];

    fn square(doc: &mut Document, at: u32, side: u32) {
        doc.edit(0, &[(0, 0)], |_, t| {
            for i in at..=at + side {
                for (x, y) in [(i, at), (i, at + side), (at, i), (at + side, i)] {
                    t.set_pixel(x as usize, y as usize, INK);
                }
            }
        });
    }

    #[test]
    fn filling_stays_inside_the_lines_and_can_be_undone() {
        let mut d = Document::new(200, 200);
        square(&mut d, 20, 60);
        d.fill(0, [50, 50], [255, 0, 0], 1.0, 16);
        let paint = |d: &Document, x, y| d.layers()[0].pixel(x, y);
        assert_eq!(paint(&d, 50, 50), [255, 0, 0, 255]);
        assert_eq!(paint(&d, 21, 79), [255, 0, 0, 255]);
        assert_eq!(paint(&d, 20, 50), INK, "the line stays on top");
        assert_eq!(paint(&d, 10, 10), [0; 4]);
        d.undo().unwrap();
        assert_eq!(paint(&d, 50, 50), [0; 4]);
    }

    #[test]
    fn lifted_paint_moves_scales_and_deletes() {
        let mut d = Document::new(600, 400);
        square(&mut d, 20, 20);
        let outline = [[10.0, 10.0], [60.0, 10.0], [60.0, 60.0], [10.0, 60.0]];
        assert!(
            d.lift(0, &[[100.0, 100.0], [120.0, 100.0], [110.0, 120.0]])
                .is_none()
        );
        let lift = d.lift(0, &outline).unwrap();

        let how = Move {
            offset: [300.0, 0.0],
            ..Move::default()
        };
        let moved = d.moved(&lift, Some(how));
        assert_eq!(d.layers()[0].pixel(20, 20), INK, "only a preview so far");
        d.replace(0, moved);
        assert_eq!(d.layers()[0].pixel(20, 20), [0; 4]);
        assert_eq!(d.layers()[0].pixel(320, 20), INK);
        assert_eq!(d.layers()[0].pixel(340, 40), INK);
        d.undo().unwrap();
        assert_eq!(d.layers()[0].pixel(20, 20), INK);
        assert_eq!(d.layers()[0].pixel(320, 20), [0; 4]);

        // Twice the size about the centre of the outline, (35, 35).
        let big = d.moved(
            &lift,
            Some(Move {
                scale: 2.0,
                ..Move::default()
            }),
        );
        d.replace(0, big);
        assert!(d.layers()[0].pixel(5, 35)[3] > 100);
        d.undo().unwrap();

        let gone = d.moved(&lift, None);
        d.replace(0, gone);
        assert!(d.layers()[0].keys().is_empty());
    }
}
