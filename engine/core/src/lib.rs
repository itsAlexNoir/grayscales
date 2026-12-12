//! Documents made of sparse tiled layers, with copy-on-write undo.

mod psd;
mod select;

pub use psd::{PsdLayer, psd};
pub use select::{Lift, Move};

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

/// How a layer mixes with what is under it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Blend {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
}

impl Blend {
    /// The variant numbered `n`, in the order they are declared.
    pub fn of(n: u32) -> Blend {
        match n {
            1 => Blend::Multiply,
            2 => Blend::Screen,
            3 => Blend::Overlay,
            _ => Blend::Normal,
        }
    }

    /// Mixes two straight colour channels, 0 to 1.
    fn mix(self, under: f32, over: f32) -> f32 {
        match self {
            Blend::Normal => over,
            Blend::Multiply => under * over,
            Blend::Screen => under + over - under * over,
            Blend::Overlay if under <= 0.5 => 2.0 * under * over,
            Blend::Overlay => 1.0 - 2.0 * (1.0 - under) * (1.0 - over),
        }
    }
}

/// The choices about a layer that are not paint. Changing them is not undone.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Props {
    pub visible: bool,
    pub opacity: f32,
    pub blend: Blend,
    /// Shows only where the layer it is clipped to has paint.
    pub clip: bool,
    /// Refuses new paint.
    pub locked: bool,
}

impl Default for Props {
    fn default() -> Self {
        Props {
            visible: true,
            opacity: 1.0,
            blend: Blend::Normal,
            clip: false,
            locked: false,
        }
    }
}

#[derive(Default)]
pub struct Layer {
    /// Stays with the layer when the order changes.
    pub id: u32,
    pub props: Props,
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

/// How to take back one change to a document.
enum Step {
    /// Put these tiles of a layer back.
    Tiles(u32, Vec<(TileKey, Option<Arc<Tile>>)>),
    Insert(usize, Layer),
    Remove(u32),
    Move(u32, usize),
    /// Several steps that are undone together, last first.
    Group(Vec<Step>),
}

impl Step {
    /// The paint this step holds on to, at most.
    fn bytes(&self) -> usize {
        match self {
            Step::Tiles(_, tiles) => tiles.iter().filter(|(_, t)| t.is_some()).count() * TILE_BYTES,
            Step::Insert(_, layer) => layer.tiles.len() * TILE_BYTES,
            Step::Remove(_) | Step::Move(..) => 0,
            Step::Group(steps) => steps.iter().map(Step::bytes).sum(),
        }
    }
}

/// What an undo, redo or layer operation altered.
#[derive(Default, Debug)]
pub struct Changed {
    /// Tiles with new contents, by layer id.
    pub tiles: Vec<(u32, TileKey)>,
    /// Layers were added, removed or reordered.
    pub layers: bool,
}

/// More layers than this would not fit the older iPads' memory.
pub const MAX_LAYERS: usize = 8;

pub struct Document {
    pub width: u32,
    pub height: u32,
    /// Bottom first. Never empty.
    layers: Vec<Layer>,
    next_id: u32,
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    /// Upper bound on undo steps.
    pub max_undo: usize,
    /// Upper bound on the paint kept for undo. The newest step is always kept.
    pub max_undo_bytes: usize,
}

impl Document {
    pub fn new(width: u32, height: u32) -> Self {
        Document {
            width,
            height,
            layers: vec![Layer::default()],
            next_id: 1,
            undo: VecDeque::new(),
            redo: Vec::new(),
            max_undo: 50,
            max_undo_bytes: 64 << 20,
        }
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// Where the layer with this id is, counted from the bottom.
    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.layers.iter().position(|l| l.id == id)
    }

    pub fn layer(&self, id: u32) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }

    pub fn set_props(&mut self, id: u32, props: Props) {
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == id) {
            layer.props = Props {
                opacity: props.opacity.clamp(0.0, 1.0),
                ..props
            };
        }
    }

    /// Replaces the layers with ones that were saved. Not an undo step. Does
    /// nothing with an empty list.
    pub fn restore_layers(&mut self, saved: &[(u32, Props)]) {
        if saved.is_empty() {
            return;
        }
        self.layers = saved
            .iter()
            .map(|&(id, props)| Layer {
                id,
                props,
                tiles: HashMap::new(),
            })
            .collect();
        self.next_id = self.layers.iter().map(|l| l.id).max().unwrap_or(0) + 1;
        self.undo.clear();
        self.redo.clear();
    }

    /// Puts back a tile that was saved. Not an undo step.
    pub fn restore(&mut self, id: u32, key: TileKey, tile: Tile) {
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == id) {
            layer.tiles.insert(key, Arc::new(tile));
        }
    }

    fn record(&mut self, step: Step) {
        self.redo.clear();
        self.undo.push_back(step);
        let mut held = self.undo_bytes();
        while self.undo.len() > self.max_undo || (held > self.max_undo_bytes && self.undo.len() > 1)
        {
            held -= self.undo.pop_front().map_or(0, |s| s.bytes());
        }
    }

    fn undo_bytes(&self) -> usize {
        self.undo.iter().map(Step::bytes).sum()
    }

    /// Forgets all but the last `keep` steps, and everything that could be redone.
    pub fn trim_history(&mut self, keep: usize) {
        self.redo = Vec::new();
        self.undo.drain(..self.undo.len().saturating_sub(keep));
        self.undo.shrink_to_fit();
    }

    /// The paint in the layers and in the history, counting shared tiles twice.
    pub fn paint_bytes(&self) -> usize {
        let layers: usize = self.layers.iter().map(|l| l.tiles.len() * TILE_BYTES).sum();
        layers + self.undo_bytes() + self.redo.iter().map(Step::bytes).sum::<usize>()
    }

    /// Changes tiles and returns the step that puts them back.
    fn paint(
        &mut self,
        at: usize,
        keys: &[TileKey],
        mut f: impl FnMut(TileKey, &mut Tile),
    ) -> Step {
        let layer = &mut self.layers[at];
        let mut before = Vec::with_capacity(keys.len());
        for &key in keys {
            before.push((key, layer.tiles.get(&key).cloned()));
            let slot = layer.tiles.entry(key).or_default();
            f(key, Arc::make_mut(slot));
            if slot.is_empty() {
                layer.tiles.remove(&key);
            }
        }
        Step::Tiles(layer.id, before)
    }

    /// Edits the listed tiles of one layer as a single undo step.
    pub fn edit(&mut self, id: u32, keys: &[TileKey], f: impl FnMut(TileKey, &mut Tile)) {
        let Some(at) = self.index_of(id) else { return };
        if !keys.is_empty() {
            let step = self.paint(at, keys, f);
            self.record(step);
        }
    }

    /// Adds an empty layer above the given one and returns its id.
    pub fn add_layer(&mut self, above: u32) -> Option<u32> {
        if self.layers.len() >= MAX_LAYERS {
            return None;
        }
        let at = self.index_of(above).map_or(self.layers.len(), |i| i + 1);
        let id = self.next_id;
        self.next_id += 1;
        self.layers.insert(
            at,
            Layer {
                id,
                ..Layer::default()
            },
        );
        self.record(Step::Remove(id));
        Some(id)
    }

    /// Adds a copy of a layer above it and returns the copy's id.
    pub fn duplicate_layer(&mut self, id: u32) -> Option<u32> {
        let at = self.index_of(id)?;
        let copy = self.add_layer(id)?;
        self.layers[at + 1].props = self.layers[at].props;
        self.layers[at + 1].tiles = self.layers[at].tiles.clone();
        Some(copy)
    }

    /// Removes a layer, unless it is the only one.
    pub fn remove_layer(&mut self, id: u32) -> bool {
        match self.index_of(id) {
            Some(at) if self.layers.len() > 1 => {
                let layer = self.layers.remove(at);
                self.record(Step::Insert(at, layer));
                true
            }
            _ => false,
        }
    }

    /// Moves a layer to a position counted from the bottom.
    pub fn move_layer(&mut self, id: u32, to: usize) -> bool {
        let Some(from) = self.index_of(id) else {
            return false;
        };
        let to = to.min(self.layers.len() - 1);
        if from == to {
            return false;
        }
        let layer = self.layers.remove(from);
        self.layers.insert(to, layer);
        self.record(Step::Move(id, from));
        true
    }

    /// Paints a layer onto the one under it and removes it. Returns the id of
    /// the lower layer.
    pub fn merge_down(&mut self, id: u32) -> Option<u32> {
        let at = self.index_of(id).filter(|&i| i > 0)?;
        let upper = &self.layers[at];
        let (props, tiles) = (upper.props, upper.tiles.clone());
        let lower = self.layers[at - 1].id;
        let keys: Vec<TileKey> = if props.visible {
            tiles.keys().copied().collect()
        } else {
            Vec::new()
        };
        let painted = self.paint(at - 1, &keys, |key, tile| {
            let from = &tiles[&key];
            for y in 0..TILE {
                for x in 0..TILE {
                    let p = composite(
                        from.pixel(x, y),
                        props.opacity,
                        props.blend,
                        tile.pixel(x, y),
                    );
                    tile.set_pixel(x, y, p);
                }
            }
        });
        let layer = self.layers.remove(at);
        self.record(Step::Group(vec![painted, Step::Insert(at, layer)]));
        Some(lower)
    }

    /// Takes a step back and returns the step that redoes it.
    fn revert(&mut self, step: Step, changed: &mut Changed) -> Step {
        match step {
            Step::Tiles(id, mut tiles) => {
                if let Some(layer) = self.layers.iter_mut().find(|l| l.id == id) {
                    for (key, stored) in &mut tiles {
                        let current = match stored.take() {
                            Some(t) => layer.tiles.insert(*key, t),
                            None => layer.tiles.remove(key),
                        };
                        *stored = current;
                        changed.tiles.push((id, *key));
                    }
                }
                Step::Tiles(id, tiles)
            }
            Step::Insert(at, layer) => {
                let id = layer.id;
                changed.layers = true;
                changed.tiles.extend(layer.tiles.keys().map(|&k| (id, k)));
                self.layers.insert(at.min(self.layers.len()), layer);
                Step::Remove(id)
            }
            Step::Remove(id) => {
                let at = self.index_of(id).expect("the history matches the layers");
                changed.layers = true;
                Step::Insert(at, self.layers.remove(at))
            }
            Step::Move(id, to) => {
                let from = self.index_of(id).expect("the history matches the layers");
                changed.layers = true;
                let layer = self.layers.remove(from);
                self.layers.insert(to, layer);
                Step::Move(id, from)
            }
            Step::Group(steps) => Step::Group(
                steps
                    .into_iter()
                    .rev()
                    .map(|s| self.revert(s, changed))
                    .collect(),
            ),
        }
    }

    /// Returns what changed, or `None` if there was nothing to undo.
    pub fn undo(&mut self) -> Option<Changed> {
        let step = self.undo.pop_back()?;
        let mut changed = Changed::default();
        let back = self.revert(step, &mut changed);
        self.redo.push(back);
        Some(changed)
    }

    pub fn redo(&mut self) -> Option<Changed> {
        let step = self.redo.pop()?;
        let mut changed = Changed::default();
        let back = self.revert(step, &mut changed);
        self.undo.push_back(back);
        Some(changed)
    }

    /// The drawing at one pixel laid over an opaque colour, as the GPU shows it.
    pub fn flatten_at(&self, x: u32, y: u32, under: Rgba) -> Rgba {
        let mut colour = under;
        // The paint that layers above are clipped to.
        let mut base = 0;
        for layer in &self.layers {
            let props = layer.props;
            let mut ink = layer.pixel(x, y);
            if !props.clip {
                base = if props.visible { ink[3] } else { 0 };
            } else {
                ink = ink.map(|v| mul255(v, base));
            }
            if props.visible {
                colour = composite(ink, props.opacity, props.blend, colour);
            }
        }
        colour
    }
}

/// Premultiplied `ink`, at a layer's opacity and blend, over `under`.
pub fn composite(ink: Rgba, opacity: f32, blend: Blend, under: Rgba) -> Rgba {
    if ink[3] == 0 {
        return under;
    }
    if blend == Blend::Normal {
        return over(ink.map(|v| mul255(v, (opacity * 255.0 + 0.5) as u8)), under);
    }
    let unit = |v: u8| v as f32 / 255.0;
    let (a, below) = (unit(ink[3]) * opacity, unit(under[3]));
    let mut out = [0; 4];
    for i in 0..3 {
        let straight = unit(ink[i]) / unit(ink[3]);
        let backdrop = if below > 0.0 {
            unit(under[i]) / below
        } else {
            0.0
        };
        // Where there is nothing under, the ink shows as it is.
        let mixed = straight * (1.0 - below) + blend.mix(backdrop, straight) * below;
        out[i] = ((mixed * a + unit(under[i]) * (1.0 - a)).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    }
    out[3] = ((a + below * (1.0 - a)) * 255.0 + 0.5) as u8;
    out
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

    #[test]
    fn the_history_stays_within_its_memory_and_can_be_dropped() {
        let mut doc = Document::new(1024, 1024);
        doc.max_undo_bytes = 3 * TILE_BYTES;
        let id = doc.layers()[0].id;
        for shade in 1..=10 {
            doc.edit(id, &[(0, 0)], |_, t| t.set_pixel(0, 0, [shade, 0, 0, 255]));
        }
        // The first edit kept nothing, the others a tile each.
        let steps = std::iter::from_fn(|| doc.undo()).count();
        assert_eq!(steps, 3);
        assert_eq!(doc.layers()[0].pixel(0, 0), [7, 0, 0, 255]);

        while doc.redo().is_some() {}
        doc.trim_history(1);
        assert!(doc.undo().is_some());
        assert!(doc.undo().is_none());
        doc.trim_history(0);
        assert!(doc.redo().is_none());
        assert_eq!(doc.paint_bytes(), TILE_BYTES);
    }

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
    fn layers_can_be_added_removed_moved_and_taken_back() {
        let mut d = Document::new(512, 512);
        let top = d.add_layer(0).unwrap();
        d.edit(top, &[(0, 0)], |_, t| t.set_pixel(1, 1, [9, 0, 0, 255]));
        assert!(d.move_layer(top, 0));
        assert_eq!(d.index_of(top), Some(0));
        assert!(d.remove_layer(top));
        assert!(!d.remove_layer(0), "the last layer stays");
        assert!(d.undo().unwrap().layers);
        assert_eq!(d.layer(top).unwrap().pixel(1, 1), [9, 0, 0, 255]);
        d.undo().unwrap();
        assert_eq!(d.index_of(top), Some(1));
        d.undo().unwrap();
        d.undo().unwrap();
        assert_eq!(d.layers().len(), 1);
        for _ in 0..4 {
            d.redo().unwrap();
        }
        assert_eq!(d.layers().len(), 1);
        assert_eq!(d.layers()[0].id, 0);
    }

    #[test]
    fn merging_down_keeps_the_picture_and_is_one_step() {
        let mut d = Document::new(256, 256);
        d.edit(0, &[(0, 0)], |_, t| t.set_pixel(0, 0, [200, 100, 50, 255]));
        let top = d.add_layer(0).unwrap();
        d.edit(top, &[(0, 0)], |_, t| {
            t.set_pixel(0, 0, [128, 128, 128, 255])
        });
        d.set_props(
            top,
            Props {
                blend: Blend::Multiply,
                opacity: 0.5,
                ..Props::default()
            },
        );
        let shown = d.flatten_at(0, 0, [255; 4]);
        assert_eq!(d.merge_down(top), Some(0));
        assert_eq!(d.layers().len(), 1);
        assert_eq!(d.flatten_at(0, 0, [255; 4]), shown);
        d.undo().unwrap();
        assert_eq!(d.layers().len(), 2);
        assert_eq!(d.layers()[0].pixel(0, 0), [200, 100, 50, 255]);
        assert_eq!(d.flatten_at(0, 0, [255; 4]), shown);
    }

    #[test]
    fn clipped_and_hidden_layers_follow_the_one_below() {
        let mut d = Document::new(256, 256);
        d.edit(0, &[(0, 0)], |_, t| t.set_pixel(0, 0, [0, 0, 0, 255]));
        let top = d.add_layer(0).unwrap();
        d.edit(top, &[(0, 0)], |_, t| {
            t.set_pixel(0, 0, [255, 0, 0, 255]);
            t.set_pixel(1, 0, [255, 0, 0, 255]);
        });
        let clip = Props {
            clip: true,
            ..Props::default()
        };
        d.set_props(top, clip);
        assert_eq!(d.flatten_at(0, 0, [255; 4]), [255, 0, 0, 255]);
        assert_eq!(d.flatten_at(1, 0, [255; 4]), [255; 4]);
        d.set_props(
            0,
            Props {
                visible: false,
                ..Props::default()
            },
        );
        assert_eq!(d.flatten_at(0, 0, [255; 4]), [255; 4]);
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
