//! Documents made of sparse tiled layers, with copy-on-write undo.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

pub const TILE: usize = 256;
pub const TILE_BYTES: usize = TILE * TILE * 4;

/// Premultiplied RGBA8.
pub type Rgba = [u8; 4];
pub type TileKey = (u32, u32);

#[derive(Clone)]
pub struct Tile(pub Box<[u8]>);

impl Default for Tile {
    fn default() -> Self {
        Tile(vec![0; TILE_BYTES].into_boxed_slice())
    }
}

impl Tile {
    pub fn pixel(&self, x: usize, y: usize) -> Rgba {
        let i = (y * TILE + x) * 4;
        [self.0[i], self.0[i + 1], self.0[i + 2], self.0[i + 3]]
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, p: Rgba) {
        let i = (y * TILE + x) * 4;
        self.0[i..i + 4].copy_from_slice(&p);
    }

    pub fn is_empty(&self) -> bool {
        self.0.as_chunks::<4>().0.iter().all(|p| p[3] == 0)
    }
}

/// `v * a / 255`, rounded.
pub fn mul255(v: u8, a: u8) -> u8 {
    let t = v as u32 * a as u32 + 128;
    ((t + (t >> 8)) >> 8) as u8
}

/// Premultiplied source-over.
pub fn over(src: Rgba, dst: Rgba) -> Rgba {
    let k = 255 - src[3];
    std::array::from_fn(|i| src[i].saturating_add(mul255(dst[i], k)))
}

#[derive(Default)]
pub struct Layer {
    tiles: HashMap<TileKey, Arc<Tile>>,
}

impl Layer {
    pub fn tile(&self, key: TileKey) -> Option<&Tile> {
        self.tiles.get(&key).map(|t| &**t)
    }

    /// A tile that can be kept after the document changes, without copying it.
    pub fn shared_tile(&self, key: TileKey) -> Option<Arc<Tile>> {
        self.tiles.get(&key).cloned()
    }

    /// The tiles that hold paint.
    pub fn keys(&self) -> Vec<TileKey> {
        self.tiles.keys().copied().collect()
    }

    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    pub fn pixel(&self, x: u32, y: u32) -> Rgba {
        let t = TILE as u32;
        self.tile((x / t, y / t)).map_or([0; 4], |tile| {
            tile.pixel((x % t) as usize, (y % t) as usize)
        })
    }
}

type Change = (usize, TileKey, Option<Arc<Tile>>);

pub struct Document {
    pub width: u32,
    pub height: u32,
    layers: Vec<Layer>,
    undo: VecDeque<Vec<Change>>,
    redo: Vec<Vec<Change>>,
    /// Upper bound on undo steps, which also bounds undo memory.
    pub max_undo: usize,
}

impl Document {
    pub fn new(width: u32, height: u32) -> Self {
        Document {
            width,
            height,
            layers: vec![Layer::default()],
            undo: VecDeque::new(),
            redo: Vec::new(),
            max_undo: 50,
        }
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    pub fn add_layer(&mut self) -> usize {
        self.layers.push(Layer::default());
        self.layers.len() - 1
    }

    /// Puts back a tile that was saved. Not an undo step.
    pub fn restore(&mut self, layer: usize, key: TileKey, tile: Tile) {
        self.layers[layer].tiles.insert(key, Arc::new(tile));
    }

    /// Edits the listed tiles of one layer as a single undo step.
    pub fn edit(&mut self, layer: usize, keys: &[TileKey], mut f: impl FnMut(TileKey, &mut Tile)) {
        if keys.is_empty() {
            return;
        }
        let tiles = &mut self.layers[layer].tiles;
        let mut changes = Vec::with_capacity(keys.len());
        for &key in keys {
            let before = tiles.get(&key).cloned();
            let slot = tiles.entry(key).or_default();
            f(key, Arc::make_mut(slot));
            if slot.is_empty() {
                tiles.remove(&key);
            }
            changes.push((layer, key, before));
        }
        self.redo.clear();
        self.undo.push_back(changes);
        while self.undo.len() > self.max_undo {
            self.undo.pop_front();
        }
    }

    fn swap(&mut self, changes: &mut [Change]) {
        for (layer, key, stored) in changes {
            let tiles = &mut self.layers[*layer].tiles;
            let current = match stored.take() {
                Some(t) => tiles.insert(*key, t),
                None => tiles.remove(key),
            };
            *stored = current;
        }
    }

    /// Returns the tiles that changed, or `None` if there was nothing to undo.
    pub fn undo(&mut self) -> Option<Vec<TileKey>> {
        let mut changes = self.undo.pop_back()?;
        self.swap(&mut changes);
        let keys = changes.iter().map(|c| c.1).collect();
        self.redo.push(changes);
        Some(keys)
    }

    pub fn redo(&mut self) -> Option<Vec<TileKey>> {
        let mut changes = self.redo.pop()?;
        self.swap(&mut changes);
        let keys = changes.iter().map(|c| c.1).collect();
        self.undo.push_back(changes);
        Some(keys)
    }
}

/// Grid layout in image pixels.
#[derive(Clone, Copy, Debug)]
pub enum Grid {
    /// A fixed number of columns and rows that fill the image.
    Divisions { cols: u32, rows: u32 },
    /// True square cells, centred so that partial cells are equal on both sides.
    Square { cell: f32 },
}

impl Grid {
    /// Where the lines go, as (origin, spacing): vertical lines are at
    /// `origin.0 + i * spacing.0`, horizontal ones at `origin.1 + i * spacing.1`.
    pub fn cells(self, width: u32, height: u32) -> ([f32; 2], [f32; 2]) {
        let (w, h) = (width as f32, height as f32);
        match self {
            Grid::Divisions { cols, rows } => {
                ([0.0, 0.0], [w / cols.max(1) as f32, h / rows.max(1) as f32])
            }
            Grid::Square { cell } => {
                let cell = cell.max(1.0);
                // Share what is left over between the two sides.
                let start = |len: f32| (len - (len / cell).floor() * cell) / 2.0;
                ([start(w), start(h)], [cell, cell])
            }
        }
    }

    /// Every cell, in reading order: left to right, then top to bottom.
    pub fn all_cells(self, width: u32, height: u32) -> Vec<[f32; 4]> {
        let (origin, spacing) = self.cells(width, height);
        let spans = |o: f32, s: f32, len: f32| {
            let mut edges = vec![0.0];
            let mut line = if o > 0.5 { o } else { o + s };
            while line < len - 0.5 {
                edges.push(line);
                line += s;
            }
            edges.push(len);
            edges
        };
        let xs = spans(origin[0], spacing[0], width as f32);
        let ys = spans(origin[1], spacing[1], height as f32);
        ys.windows(2)
            .flat_map(|y| xs.windows(2).map(move |x| [x[0], y[0], x[1], y[1]]))
            .collect()
    }

    /// The cell holding a point, as [left, top, right, bottom], cut to the
    /// image. `None` outside the image.
    pub fn cell_at(self, x: f32, y: f32, width: u32, height: u32) -> Option<[f32; 4]> {
        let (w, h) = (width as f32, height as f32);
        if !(0.0..w).contains(&x) || !(0.0..h).contains(&y) {
            return None;
        }
        let (origin, spacing) = self.cells(width, height);
        let span = |v: f32, o: f32, s: f32, len: f32| {
            let start = o + ((v - o) / s).floor() * s;
            (start.max(0.0), (start + s).min(len))
        };
        let (left, right) = span(x, origin[0], spacing[0], w);
        let (top, bottom) = span(y, origin[1], spacing[1], h);
        Some([left, top, right, bottom])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(doc: &mut Document, key: TileKey, v: u8) {
        doc.edit(0, &[key], |_, t| t.set_pixel(0, 0, [v, v, v, 255]));
    }

    #[test]
    fn undo_and_redo_restore_tiles() {
        let mut d = Document::new(1024, 1024);
        paint(&mut d, (0, 0), 10);
        paint(&mut d, (0, 0), 20);
        assert_eq!(d.layers()[0].pixel(0, 0)[0], 20);
        d.undo().unwrap();
        assert_eq!(d.layers()[0].pixel(0, 0)[0], 10);
        d.undo().unwrap();
        assert_eq!(d.layers()[0].tile_count(), 0);
        assert!(d.undo().is_none());
        d.redo().unwrap();
        d.redo().unwrap();
        assert_eq!(d.layers()[0].pixel(0, 0)[0], 20);
    }

    #[test]
    fn a_new_edit_drops_redo_and_history_is_capped() {
        let mut d = Document::new(1024, 1024);
        d.max_undo = 2;
        for v in 1..=4 {
            paint(&mut d, (1, 1), v);
        }
        d.undo().unwrap();
        paint(&mut d, (1, 1), 9);
        assert!(d.redo().is_none());
        d.undo().unwrap();
        d.undo().unwrap();
        assert!(d.undo().is_none());
    }

    #[test]
    fn empty_tiles_are_freed() {
        let mut d = Document::new(512, 512);
        paint(&mut d, (0, 0), 5);
        d.edit(0, &[(0, 0)], |_, t| t.set_pixel(0, 0, [0; 4]));
        assert_eq!(d.layers()[0].tile_count(), 0);
    }

    #[test]
    fn cells_include_the_partial_ones_at_the_edges() {
        let square = Grid::Square { cell: 30.0 };
        assert_eq!(
            square.cell_at(2.0, 2.0, 100, 60),
            Some([0.0, 0.0, 5.0, 30.0])
        );
        assert_eq!(
            square.cell_at(40.0, 45.0, 100, 60),
            Some([35.0, 30.0, 65.0, 60.0])
        );
        assert_eq!(square.cell_at(100.0, 5.0, 100, 60), None);
    }

    #[test]
    fn all_cells_are_listed_in_reading_order() {
        let cells = Grid::Divisions { cols: 3, rows: 2 }.all_cells(90, 40);
        assert_eq!(cells.len(), 6);
        assert_eq!(cells[1], [30.0, 0.0, 60.0, 20.0]);
        assert_eq!(cells[3], [0.0, 20.0, 30.0, 40.0]);
        // Two partial and three whole columns.
        assert_eq!(Grid::Square { cell: 30.0 }.all_cells(100, 60).len(), 10);
    }

    #[test]
    fn square_grid_is_centred_and_divisions_fill_the_image() {
        let square = Grid::Square { cell: 30.0 }.cells(100, 60);
        assert_eq!(square, ([5.0, 0.0], [30.0, 30.0]));
        let divided = Grid::Divisions { cols: 4, rows: 3 }.cells(100, 60);
        assert_eq!(divided, ([0.0, 0.0], [25.0, 20.0]));
    }
}
