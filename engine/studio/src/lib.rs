//! What every front end shares: the photo, the document, settings and the
//! stroke in progress. All coordinates here are canvas pixels.

mod backup;
mod store;
mod study;
mod thumb;
mod tools;

pub use backup::{backup, restore};
pub use gs_analysis::{
    A4, Candidate, PAGE_MARGIN, PAGE_OVERLAP, paper_tone, swatch_colour, transfer_pages,
};
pub use gs_brush::{Brush, Kind, Pattern, Sample};
pub use gs_core::{Blend, MAX_LAYERS, Move, Props};
pub use gs_render::{Adjust, Outline, View};
pub use study::{
    Background, Checked, MaterialSet, Materials, Picture, SetKind, filter_frame, mix_report,
    paper_colour,
};
pub use tools::Finish;

use gs_analysis::{self as analysis, Measure};
use gs_brush::Stroke;
use gs_core::{Changed, Document, Grid, TILE, Tile, TileKey};
use gs_render::{Focus, Frame, GridStyle, Look, Renderer, Selection};
use std::path::Path;
use store::Store;

/// Thresholds are fitted on a copy no larger than this.
const SAMPLE_SIDE: usize = 512;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub view: View,
    pub groups: usize,
    pub fitted: bool,
    /// Simplification: blur standard deviation in canvas pixels.
    pub sigma: f32,
    pub measure: Measure,
    pub outline: Outline,
    /// Outline width in screen pixels.
    pub outline_width: f32,
    pub palette: Palette,
    /// A value group to single out, 0 the darkest.
    pub selected: Option<u32>,
    /// Show the selected group alone instead of colouring it.
    pub isolate: bool,
    pub selection_color: [u8; 3],
    pub adjust: Adjust,
    pub flip: bool,
    /// How far the photo fades to white, for tracing or a blank page.
    pub fade_reference: f32,
    /// How the edges of value shapes are drawn.
    pub edges: Edges,
    /// In the value view, group by colour instead of by value.
    pub by_colour: bool,
}

/// The character of the shapes in the value view.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edges {
    /// Rounded off by blurring.
    Soft,
    /// Where they are in the photo, with small shapes removed.
    Hard,
    /// Small shapes removed, then edges smoothed into curves.
    Curved,
    /// Squared off.
    Blocky,
}

pub fn edges_of(n: u32) -> Edges {
    match n {
        1 => Edges::Hard,
        2 => Edges::Curved,
        3 => Edges::Blocky,
        _ => Edges::Soft,
    }
}

/// The colours the value groups are shown in.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Palette {
    Grays,
    Sepia,
    Cool,
    /// Distinct hues, for telling groups apart.
    Hues,
}

impl Palette {
    /// `n` colours, darkest group first.
    pub fn colours(self, n: usize) -> Vec<[u8; 3]> {
        const HUES: [[u8; 3]; 12] = [
            [30, 20, 60],
            [60, 40, 130],
            [30, 90, 170],
            [20, 130, 150],
            [40, 150, 90],
            [120, 170, 50],
            [200, 170, 40],
            [230, 130, 40],
            [210, 70, 70],
            [230, 130, 170],
            [180, 210, 240],
            [250, 250, 220],
        ];
        let last = n.saturating_sub(1).max(1);
        let ramp = |dark: [u8; 3], light: [u8; 3]| {
            (0..n)
                .map(|i| {
                    std::array::from_fn(|c| {
                        let (a, b) = (dark[c] as usize, light[c] as usize);
                        (a + (b - a) * i / last) as u8
                    })
                })
                .collect()
        };
        match self {
            Palette::Grays => ramp([0; 3], [255; 3]),
            Palette::Sepia => ramp([40, 26, 13], [250, 240, 220]),
            Palette::Cool => ramp([12, 20, 45], [225, 238, 250]),
            Palette::Hues => (0..n).map(|i| HUES[i * 11 / last]).collect(),
        }
    }
}

/// What the eyedropper found.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pick {
    pub rgb: [u8; 3],
    /// Value of that colour, 0 to 100.
    pub value: u8,
    /// The value group shown there.
    pub group: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GridKind {
    Off,
    /// A chosen number of columns and rows.
    Divisions,
    /// True squares.
    Squares,
}

/// The grid over the reference. Changing it needs no new analysis.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GridSettings {
    pub kind: GridKind,
    pub cols: u32,
    pub rows: u32,
    /// For squares: how many fit along the image's shorter side.
    pub squares: u32,
    pub color: [u8; 3],
    pub opacity: f32,
    /// Line width in screen pixels.
    pub width: f32,
    pub diagonals: bool,
    /// Names each cell: letters across, numbers down.
    pub labels: bool,
    /// With a cell in focus: fill the screen with it.
    pub zoom: bool,
    /// With a cell in focus: hide the others instead of dimming them.
    pub hide: bool,
}

impl Default for GridSettings {
    fn default() -> Self {
        GridSettings {
            kind: GridKind::Off,
            cols: 3,
            rows: 3,
            squares: 6,
            color: [255, 210, 0],
            opacity: 1.0,
            width: 2.0,
            diagonals: false,
            labels: false,
            zoom: true,
            hide: false,
        }
    }
}

/// Screen pixels per pixel of the label font.
const LABEL_SIZE: f32 = 4.0;

impl Default for Settings {
    fn default() -> Self {
        Settings {
            view: View::Values,
            groups: 3,
            fitted: true,
            sigma: 3.0,
            measure: Measure::Lightness,
            outline: Outline::Off,
            outline_width: 2.0,
            palette: Palette::Grays,
            selected: None,
            isolate: false,
            selection_color: [255, 70, 50],
            adjust: Adjust::default(),
            flip: false,
            fade_reference: 0.0,
            edges: Edges::Soft,
            by_colour: false,
        }
    }
}

/// The apps pass choices as numbers, in the order the variants are declared.
pub fn view_of(n: u32) -> View {
    match n {
        0 => View::Colour,
        1 => View::Gray,
        _ => View::Values,
    }
}

pub fn outline_of(n: u32) -> Outline {
    match n {
        1 => Outline::Over,
        2 => Outline::Lines,
        3 => Outline::Inverted,
        _ => Outline::Off,
    }
}

pub fn palette_of(n: u32) -> Palette {
    match n {
        1 => Palette::Sepia,
        2 => Palette::Cool,
        3 => Palette::Hues,
        _ => Palette::Grays,
    }
}

impl Settings {
    /// The same settings, held within what the engine supports.
    pub fn clamped(self) -> Self {
        Settings {
            groups: self.groups.clamp(2, 12),
            sigma: self.sigma.clamp(0.0, 45.0),
            outline_width: self.outline_width.clamp(1.0, 12.0),
            fade_reference: self.fade_reference.clamp(0.0, 1.0),
            adjust: Adjust {
                brightness: self.adjust.brightness.clamp(-0.5, 0.5),
                contrast: self.adjust.contrast.clamp(0.5, 2.0),
                saturation: self.adjust.saturation.clamp(0.0, 2.0),
            },
            ..self
        }
    }
}

impl GridSettings {
    pub fn clamped(self) -> Self {
        GridSettings {
            cols: self.cols.clamp(1, 100),
            rows: self.rows.clamp(1, 100),
            squares: self.squares.clamp(1, 100),
            opacity: self.opacity.clamp(0.0, 1.0),
            width: self.width.clamp(0.5, 20.0),
            ..self
        }
    }
}

/// How the user has moved the canvas away from where it is fitted.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Camera {
    pub zoom: f32,
    /// Radians, clockwise on screen.
    pub rotation: f32,
    /// Target pixels.
    pub pan: [f32; 2],
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            zoom: 1.0,
            rotation: 0.0,
            pan: [0.0; 2],
        }
    }
}

/// Where the canvas is on a target: canvas pixel `(0, 0)` (after mirroring) is
/// at `origin`, and the canvas is scaled, then turned about that point.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placement {
    pub origin: [f32; 2],
    pub scale: f32,
    pub rotation: f32,
}

const ZOOM_RANGE: (f32, f32) = (0.25, 40.0);
/// Rotations closer than this to a quarter turn settle onto it.
const SNAP: f32 = 0.07;

fn rotate([x, y]: [f32; 2], angle: f32) -> [f32; 2] {
    let (sin, cos) = angle.sin_cos();
    [cos * x - sin * y, sin * x + cos * y]
}

/// A small picture of the study kept in `folder`, paint included, as RGBA
/// pixels with their width and height. Neither side exceeds `max_side`.
pub fn thumbnail(folder: &Path, max_side: u32) -> Option<(Vec<u8>, u32, u32)> {
    // Before reading, so that a change made meanwhile is noticed next time.
    let stamp = thumb::stamp(folder);
    if let Some(kept) = thumb::read(folder, max_side, stamp) {
        return Some(kept);
    }
    let saved = Store::read(folder)?;
    let (w, h) = (saved.width as usize, saved.height as usize);
    let mut full = saved.photo;
    let mut doc = Document::new(saved.width, saved.height);
    doc.restore_layers(&saved.layers);
    let mut painted = std::collections::HashSet::new();
    for (layer, key, tile) in saved.tiles {
        painted.insert(key);
        doc.restore(layer, key, tile);
    }
    for (tx, ty) in painted {
        let (left, top) = (tx as usize * TILE, ty as usize * TILE);
        for y in top..h.min(top.saturating_add(TILE)) {
            for x in left..w.min(left.saturating_add(TILE)) {
                let pixel = &mut full[(y * w + x) * 4..][..4];
                let photo = [pixel[0], pixel[1], pixel[2], pixel[3]];
                pixel.copy_from_slice(&doc.flatten_at(x as u32, y as u32, photo));
            }
        }
    }
    let n = w.max(h).div_ceil(max_side.max(1) as usize).max(1);
    let (small, (sw, sh)) = average(&full, w, h, n);
    thumb::write(folder, max_side, stamp, &small, sw as u32, sh as u32);
    Some((small, sw as u32, sh as u32))
}

pub struct Studio {
    pub width: u32,
    pub height: u32,
    /// RGBA8, `width` x `height`.
    pub photo: Vec<u8>,
    /// Box-reduced copy of the photo, for fitting thresholds.
    small: Vec<u8>,
    small_size: (usize, usize),
    pub doc: Document,
    pub settings: Settings,
    grid: GridSettings,
    /// The focused cell, as [left, top, right, bottom].
    focus: Option<[f32; 4]>,
    camera: Camera,
    cuts: Vec<u16>,
    /// Cuts set by hand, and the choices they were made for.
    custom: Option<Scale>,
    /// The simplified values at analysis size, and how often each occurs.
    values: analysis::Gray,
    histogram: [u32; 256],
    /// Canvas pixels to one of `values`, when they are worked out on the CPU.
    block: u32,
    /// The colour of each group when grouping by colour.
    group_colours: Vec<[u8; 3]>,
    /// The photo before any background was taken out of it.
    original: Option<Vec<u8>>,
    focused: Option<study::Focused>,
    /// Where the user has tapped to keep the picture sharp.
    focus_points: Vec<[f32; 2]>,
    /// The part about to be cropped to, as [left, top, right, bottom].
    crop: Option<[f32; 4]>,
    /// The side of a grid square in canvas pixels, when given in centimetres.
    real_cell: Option<f32>,
    pub brush: Brush,
    /// Draw straight lines from where the touch began to where it is.
    straight: bool,
    stroke: Option<Stroke>,
    line_start: Option<Sample>,
    selection: Option<tools::Selecting>,
    /// The id of the layer being drawn on.
    active: u32,
    /// Where the study is kept, if it is.
    store: Option<Store>,
}

fn shrink(rgba: &[u8], w: usize, h: usize) -> (Vec<u8>, (usize, usize)) {
    average(rgba, w, h, w.max(h).div_ceil(SAMPLE_SIDE).max(1))
}

/// Averages `n` by `n` blocks of pixels.
fn average(rgba: &[u8], w: usize, h: usize, n: usize) -> (Vec<u8>, (usize, usize)) {
    let (sw, sh) = (w.div_ceil(n), h.div_ceil(n));
    let mut out = Vec::with_capacity(sw * sh * 4);
    for y in 0..sh {
        for x in 0..sw {
            let mut sum = [0u32; 4];
            let mut count = 0;
            for yy in y * n..h.min((y + 1) * n) {
                for xx in x * n..w.min((x + 1) * n) {
                    let p = &rgba[(yy * w + xx) * 4..][..4];
                    sum.iter_mut().zip(p).for_each(|(s, &v)| *s += v as u32);
                    count += 1;
                }
            }
            out.extend(sum.map(|s| (s / count) as u8));
        }
    }
    (out, (sw, sh))
}

/// `photo` scaled to fit inside a canvas, centred on white.
fn fitted(photo: &[u8], from: (u32, u32), to: (u32, u32)) -> Vec<u8> {
    let (fw, fh) = (from.0 as f32, from.1 as f32);
    let (tw, th) = (to.0 as f32, to.1 as f32);
    let scale = (tw / fw).min(th / fh);
    let (left, top) = ((tw - fw * scale) / 2.0, (th - fh * scale) / 2.0);
    let at = |x: usize, y: usize| &photo[(y * from.0 as usize + x) * 4..][..4];
    let mut out = vec![255; (to.0 * to.1) as usize * 4];
    for (i, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = ((i % to.0 as usize) as f32 + 0.5 - left) / scale - 0.5;
        let y = ((i / to.0 as usize) as f32 + 0.5 - top) / scale - 0.5;
        if x < -0.5 || y < -0.5 || x > fw - 0.5 || y > fh - 0.5 {
            continue;
        }
        let (x, y) = (x.clamp(0.0, fw - 1.0), y.clamp(0.0, fh - 1.0));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = (
            (x0 + 1).min(from.0 as usize - 1),
            (y0 + 1).min(from.1 as usize - 1),
        );
        let (dx, dy) = (x - x0 as f32, y - y0 as f32);
        for (c, value) in pixel.iter_mut().enumerate() {
            let mix = |a: u8, b: u8, t: f32| a as f32 + (b as f32 - a as f32) * t;
            let upper = mix(at(x0, y0)[c], at(x1, y0)[c], dx);
            let lower = mix(at(x0, y1)[c], at(x1, y1)[c], dx);
            *value = (upper + (lower - upper) * dy + 0.5) as u8;
        }
    }
    out
}

impl Studio {
    pub fn new(photo: Vec<u8>, width: u32, height: u32) -> Self {
        assert_eq!(photo.len(), (width * height * 4) as usize);
        let (small, small_size) = shrink(&photo, width as usize, height as usize);
        Studio {
            width,
            height,
            original: None,
            focused: None,
            focus_points: Vec::new(),
            block: 1,
            group_colours: Vec::new(),
            photo,
            small,
            small_size,
            doc: Document::new(width, height),
            settings: Settings::default(),
            grid: GridSettings::default(),
            focus: None,
            camera: Camera::default(),
            cuts: Vec::new(),
            custom: None,
            values: analysis::Gray {
                width: 0,
                height: 0,
                data: Vec::new(),
            },
            histogram: [0; 256],
            crop: None,
            real_cell: None,
            brush: Brush::default(),
            straight: false,
            stroke: None,
            line_start: None,
            selection: None,
            active: 0,
            store: None,
        }
    }

    /// Bytes of pictures and paint held in memory, not counting the GPU's.
    pub fn held_bytes(&self) -> usize {
        self.photo.len()
            + self.original.as_ref().map_or(0, Vec::len)
            + self.small.len()
            + self.values.data.len()
            + self.doc.paint_bytes()
    }

    /// Gives memory back when the system runs short: nothing on screen changes,
    /// but only the last few strokes can still be undone.
    pub fn trim_memory(&mut self) {
        self.doc.trim_history(5);
    }

    /// Keeps this study in `folder` from now on, replacing what was there.
    pub fn keep_in(&mut self, folder: &Path) -> std::io::Result<()> {
        // Let an earlier writer finish before its files are removed.
        self.store = None;
        let store = Store::create(folder, self.width, self.height, self.original())?;
        for layer in self.doc.layers() {
            for key in layer.keys() {
                store.tile(layer.id, key, layer.shared_tile(key));
            }
        }
        self.store = Some(store);
        self.save_layers();
        Ok(())
    }

    /// Carries on with the study kept in `folder`, if there is a readable one.
    /// Undo history is not kept.
    pub fn resume(folder: &Path) -> Option<Studio> {
        let (store, saved) = Store::open(folder)?;
        let mut studio = Studio::new(saved.photo, saved.width, saved.height);
        studio.doc.restore_layers(&saved.layers);
        for (layer, key, tile) in saved.tiles {
            studio.doc.restore(layer, key, tile);
        }
        studio.active = studio.doc.layers().last().map_or(0, |l| l.id);
        studio.custom = saved.scale.as_deref().and_then(Scale::from_bytes);
        let pixels = saved.width as usize * saved.height as usize;
        if let Some((&mode, data)) = saved.mask.as_deref().and_then(<[u8]>::split_first)
            && let Ok(mask) = lz4_flex::block::decompress(data, pixels)
            && mask.len() == pixels
        {
            let focused = study::Focused {
                mode: Background::of(mode as u32),
                mask,
            };
            let size = (saved.width as usize, saved.height as usize);
            let untouched = std::mem::take(&mut studio.photo);
            studio.photo = study::apply(&untouched, &focused, size);
            studio.original = Some(untouched);
            (studio.small, studio.small_size) = shrink(&studio.photo, size.0, size.1);
            studio.focused = Some(focused);
        }
        studio.store = Some(store);
        Some(studio)
    }

    /// Opens a study as the apps do: a new photo starts a new one; without a
    /// photo the kept one is resumed, or a test picture is used.
    pub fn open(folder: Option<&Path>, photo: Option<Vec<u8>>, width: u32, height: u32) -> Studio {
        let mut folder = folder;
        if photo.is_none()
            && let Some(kept) = folder
        {
            if let Some(studio) = Studio::resume(kept) {
                return studio;
            }
            // Never write over a study just because it cannot be read.
            if Store::exists(kept) {
                folder = None;
            }
        }
        let photo = photo.unwrap_or_else(|| test_image(width, height));
        let mut studio = Studio::new(photo, width, height);
        if let Some(folder) = folder
            && let Err(e) = studio.keep_in(folder)
        {
            eprintln!("grayscales: this study will not be saved: {e}");
        }
        studio
    }

    /// Waits until the study is on disk.
    pub fn flush(&self) {
        if let Some(store) = &self.store {
            store.flush();
        }
    }

    fn save(&self, tiles: &[(u32, TileKey)]) {
        if let Some(store) = &self.store {
            for &(id, key) in tiles {
                if let Some(layer) = self.doc.layer(id) {
                    store.tile(id, key, layer.shared_tile(key));
                }
            }
        }
    }

    fn layer_list(&self) -> Vec<(u32, Props)> {
        self.doc.layers().iter().map(|l| (l.id, l.props)).collect()
    }

    fn save_layers(&self) {
        if let Some(store) = &self.store {
            store.layers(self.layer_list());
        }
    }

    pub fn set_brush(&mut self, brush: Brush, straight: bool) {
        self.brush = Brush {
            size: brush.size.clamp(1.0, 400.0),
            opacity: brush.opacity.clamp(0.0, 1.0),
            smoothing: brush.smoothing.clamp(0.0, 0.95),
            curve: brush.curve.clamp(0.2, 5.0),
            ..brush
        };
        self.straight = straight;
    }

    pub fn active_layer(&self) -> u32 {
        self.active
    }

    pub fn select_layer(&mut self, id: u32) {
        if self.stroke.is_none() && self.selection.is_none() && self.doc.layer(id).is_some() {
            self.active = id;
        }
    }

    /// Brings the renderer and the saved study up to date after `changed`.
    fn after(&mut self, renderer: &mut Renderer, changed: Changed, before: &[u32]) {
        if self.doc.layer(self.active).is_none() {
            self.active = self.doc.layers().last().map_or(0, |l| l.id);
        }
        if changed.layers {
            if let Some(store) = &self.store {
                for &id in before {
                    if self.doc.layer(id).is_none() {
                        store.drop_layer(id);
                    }
                }
            }
            renderer.set_layers(self.doc.layers());
            self.save_layers();
        } else {
            for &(id, key) in &changed.tiles {
                if let Some(index) = self.doc.index_of(id) {
                    renderer.upload_paint(index, &self.doc.layers()[index], &[key]);
                }
            }
        }
        self.save(&changed.tiles);
    }

    /// Runs a change to the list of layers, if no stroke is in progress.
    fn restack(&mut self, renderer: &mut Renderer, f: impl FnOnce(&mut Self) -> bool) {
        if self.stroke.is_some() {
            return;
        }
        self.finish_selection(renderer, Finish::Keep);
        let before: Vec<u32> = self.doc.layers().iter().map(|l| l.id).collect();
        if f(self) {
            let tiles = self
                .doc
                .layers()
                .iter()
                .flat_map(|l| l.keys().into_iter().map(|k| (l.id, k)))
                .collect();
            let changed = Changed {
                tiles,
                layers: true,
            };
            self.after(renderer, changed, &before);
        }
    }

    pub fn add_layer(&mut self, renderer: &mut Renderer) {
        self.restack(renderer, |s| {
            s.doc.add_layer(s.active).map(|id| s.active = id).is_some()
        });
    }

    pub fn duplicate_layer(&mut self, renderer: &mut Renderer) {
        self.restack(renderer, |s| {
            s.doc
                .duplicate_layer(s.active)
                .map(|id| s.active = id)
                .is_some()
        });
    }

    pub fn remove_layer(&mut self, renderer: &mut Renderer) {
        self.restack(renderer, |s| {
            let at = s.doc.index_of(s.active).unwrap_or(0);
            let removed = s.doc.remove_layer(s.active);
            if removed {
                let next = at.saturating_sub(1).min(s.doc.layers().len() - 1);
                s.active = s.doc.layers()[next].id;
            }
            removed
        });
    }

    /// Moves the active layer up or down the stack.
    pub fn move_layer(&mut self, renderer: &mut Renderer, up: bool) {
        self.restack(renderer, |s| {
            let at = s.doc.index_of(s.active).unwrap_or(0);
            let to = if up { at + 1 } else { at.saturating_sub(1) };
            s.doc.move_layer(s.active, to)
        });
    }

    pub fn merge_down(&mut self, renderer: &mut Renderer) {
        self.restack(renderer, |s| {
            s.doc.merge_down(s.active).map(|id| s.active = id).is_some()
        });
    }

    /// The layer operations by number, as the apps ask for them: add,
    /// duplicate, remove, move up, move down, merge down.
    pub fn layer_action(&mut self, renderer: &mut Renderer, action: u32) {
        match action {
            0 => self.add_layer(renderer),
            1 => self.duplicate_layer(renderer),
            2 => self.remove_layer(renderer),
            3 => self.move_layer(renderer, true),
            4 => self.move_layer(renderer, false),
            5 => self.merge_down(renderer),
            _ => {}
        }
    }

    /// Changes the active layer's looks or lock.
    pub fn set_layer_props(&mut self, props: Props) {
        if self.selection.is_some() {
            return;
        }
        self.doc.set_props(self.active, props);
        self.save_layers();
    }

    /// Puts another picture under the drawing, fitted inside the canvas on
    /// white.
    pub fn replace_reference(
        &mut self,
        renderer: &mut Renderer,
        photo: &[u8],
        width: u32,
        height: u32,
    ) {
        if width == 0 || height == 0 || photo.len() != (width * height * 4) as usize {
            return;
        }
        self.photo = fitted(photo, (width, height), (self.width, self.height));
        self.original = None;
        self.focused = None;
        self.focus_points.clear();
        (self.small, self.small_size) =
            shrink(&self.photo, self.width as usize, self.height as usize);
        if let Some(store) = &self.store {
            store.photo(self.width, self.height, &self.photo);
            store.mask(None);
        }
        renderer.set_photo(&self.photo);
        self.analyse(renderer);
    }

    /// Converts a point on a target of the given size to canvas pixels.
    pub fn to_canvas(&self, point: [f32; 2], target: (f32, f32)) -> [f32; 2] {
        let at = self.placement(target.0, target.1);
        let [x, y] = rotate(
            [point[0] - at.origin[0], point[1] - at.origin[1]],
            -at.rotation,
        );
        let x = x / at.scale;
        [
            if self.settings.flip {
                self.width as f32 - x
            } else {
                x
            },
            y / at.scale,
        ]
    }

    pub fn camera(&self) -> Camera {
        self.camera
    }

    pub fn reset_camera(&mut self) {
        self.camera = Camera::default();
    }

    /// Moves the canvas with two fingers: the point under `from` goes to `to`,
    /// while the canvas is scaled by `zoom` and turned by `turn` about it.
    pub fn navigate(
        &mut self,
        target: (f32, f32),
        from: [f32; 2],
        to: [f32; 2],
        zoom: f32,
        turn: f32,
    ) {
        if !(zoom.is_finite() && zoom > 0.0 && turn.is_finite()) {
            return;
        }
        let old = self.camera;
        let new_zoom = (old.zoom * zoom).clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
        let k = new_zoom / old.zoom;
        let centre = [target.0 / 2.0, target.1 / 2.0];
        // Where the camera's pivot goes under the same movement as the fingers.
        let arm = rotate(
            [
                centre[0] + old.pan[0] - from[0],
                centre[1] + old.pan[1] - from[1],
            ],
            turn,
        );
        let pi = std::f32::consts::PI;
        self.camera = Camera {
            zoom: new_zoom,
            rotation: (old.rotation + turn + pi).rem_euclid(2.0 * pi) - pi,
            pan: [
                to[0] + arm[0] * k - centre[0],
                to[1] + arm[1] * k - centre[1],
            ],
        };
        self.keep_in_sight(target);
    }

    /// Call when the fingers lift: nearly upright becomes upright.
    pub fn settle(&mut self, target: (f32, f32)) {
        let quarter = std::f32::consts::FRAC_PI_2;
        let nearest = (self.camera.rotation / quarter).round() * quarter;
        let off = nearest - self.camera.rotation;
        if off != 0.0 && off.abs() < SNAP {
            let centre = [target.0 / 2.0, target.1 / 2.0];
            self.navigate(target, centre, centre, 1.0, off);
            self.camera.rotation = nearest;
        }
    }

    /// Stops the canvas being lost off the edge of the target.
    fn keep_in_sight(&mut self, target: (f32, f32)) {
        let at = self.placement(target.0, target.1);
        let reach = (self.width as f32).hypot(self.height as f32) / 2.0 * at.scale;
        let length = self.camera.pan[0].hypot(self.camera.pan[1]);
        if length > reach {
            self.camera.pan = self.camera.pan.map(|v| v * reach / length);
        }
    }

    pub fn renderer(
        &self,
        device: wgpu::Device,
        queue: wgpu::Queue,
        output: wgpu::TextureFormat,
    ) -> Renderer {
        Renderer::new(device, queue, output, &self.photo, self.width, self.height)
    }

    /// Brings the thresholds and the GPU value image up to date. Call after
    /// creating a renderer and after changing `settings`.
    pub fn analyse(&mut self, renderer: &mut Renderer) {
        self.analyse_values();
        let s = self.settings;
        let cpu = self.shaped_on_cpu();
        let sigma = if s.view == View::Values && !cpu {
            s.sigma
        } else {
            0.0
        };
        renderer.analyse(s.measure, sigma, s.adjust);
        if cpu {
            renderer.set_values(self.block, &self.values.data);
        }
    }

    /// Brings the thresholds up to date while there is no renderer, for what
    /// is worked out from them off screen.
    pub fn analyse_without_screen(&mut self) {
        self.analyse_values();
    }

    /// The CPU half of `analyse`: thresholds and histogram.
    fn analyse_values(&mut self) {
        let s = self.settings;
        if self.shaped_on_cpu() {
            self.shape_values();
        } else {
            self.soft_values();
        }
        self.histogram = analysis::histogram(&self.values);
        self.cuts = match &self.custom {
            _ if s.view == View::Values && s.by_colour => {
                analysis::equal_cuts(self.group_colours.len())
            }
            Some(scale) if scale.fits(s) => scale.cuts.clone(),
            _ if s.fitted => analysis::otsu_cuts(&self.histogram, s.groups),
            _ => analysis::equal_cuts(s.groups),
        };
    }

    fn soft_values(&mut self) {
        let s = self.settings;
        let (w, h) = self.small_size;
        let mut small = self.small.clone();
        if s.adjust != Adjust::default() {
            for p in small.as_chunks_mut::<4>().0 {
                let [r, g, b] = s.adjust.apply([p[0], p[1], p[2]]);
                *p = [r, g, b, p[3]];
            }
        }
        let gray = analysis::to_gray(&small, w, h, s.measure);
        self.values = analysis::blur(&gray, s.sigma * w as f32 / self.width as f32);
    }

    /// Takes new settings. True if `analyse` must run before the next frame.
    pub fn set_settings(&mut self, new: Settings) -> bool {
        let new = new.clamped();
        let analysed = |s: Settings| {
            (
                (s.view, s.groups, s.fitted, s.sigma, s.measure, s.adjust),
                (s.edges, s.by_colour),
            )
        };
        let stale = analysed(new) != analysed(self.settings);
        self.settings = new;
        stale
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }

    pub fn cuts(&self) -> &[u16] {
        &self.cuts
    }

    pub fn histogram(&self) -> &[u32; 256] {
        &self.histogram
    }

    /// The colour of each value group, darkest first.
    pub fn colours(&self) -> Vec<[u8; 3]> {
        if self.settings.view == View::Values
            && self.settings.by_colour
            && !self.group_colours.is_empty()
        {
            return self.group_colours.clone();
        }
        self.settings.palette.colours(self.cuts.len() + 1)
    }

    /// Moves one border of the value scale, keeping the borders in order.
    pub fn set_cut(&mut self, index: usize, value: u16) {
        // The borders between colour groups mean nothing on their own.
        if self.settings.view == View::Values && self.settings.by_colour {
            return;
        }
        let Some(&old) = self.cuts.get(index) else {
            return;
        };
        let low = if index == 0 {
            1
        } else {
            self.cuts[index - 1] + 1
        };
        let high = self.cuts.get(index + 1).map_or(255, |&next| next - 1);
        let new = value.clamp(low, high.max(low));
        if new != old {
            self.cuts[index] = new;
            let s = self.settings;
            let scale = Scale {
                groups: s.groups,
                fitted: s.fitted,
                measure: s.measure,
                cuts: self.cuts.clone(),
            };
            if let Some(store) = &self.store {
                store.scale(Some(scale.to_bytes()));
            }
            self.custom = Some(scale);
        }
    }

    /// Goes back to the computed value scale.
    pub fn reset_cuts(&mut self) {
        self.custom = None;
        if let Some(store) = &self.store {
            store.scale(None);
        }
        self.analyse_values();
    }

    /// The colour and value at a canvas position.
    pub fn pick(&self, x: f32, y: f32) -> Option<Pick> {
        if !(0.0..self.width as f32).contains(&x) || !(0.0..self.height as f32).contains(&y) {
            return None;
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        let p = &self.photo[i..i + 3];
        let rgb = self.settings.adjust.apply([p[0], p[1], p[2]]);
        let pixel = [rgb[0], rgb[1], rgb[2], 255];
        let value = analysis::to_gray(&pixel, 1, 1, self.settings.measure).data[0];
        let shown = if self.values.data.is_empty() {
            value
        } else {
            let sx = (x * self.values.width as f32 / self.width as f32) as usize;
            let sy = (y * self.values.height as f32 / self.height as f32) as usize;
            self.values.data
                [sy.min(self.values.height - 1) * self.values.width + sx.min(self.values.width - 1)]
        };
        Some(Pick {
            rgb,
            value: ((value as u32 * 100 + 127) / 255) as u8,
            group: self.cuts.iter().filter(|&&c| shown as u16 >= c).count() as u32,
        })
    }

    /// Marks the part that would be kept by cropping. `None` removes the mark.
    /// The corners may be given in any order.
    pub fn set_crop(&mut self, corners: Option<[[f32; 2]; 2]>) {
        let (w, h) = (self.width as f32, self.height as f32);
        self.crop = corners.map(|[a, b]| {
            [
                a[0].min(b[0]).clamp(0.0, w),
                a[1].min(b[1]).clamp(0.0, h),
                a[0].max(b[0]).clamp(0.0, w),
                a[1].max(b[1]).clamp(0.0, h),
            ]
        });
    }

    /// Writes the marked part, paint included, as a new study in `folder`.
    /// This study is left as it was. False if the mark is missing or tiny.
    pub fn crop_into(&self, folder: &Path) -> std::io::Result<bool> {
        match self.crop {
            Some(rect) => self.cut_into(rect, folder),
            None => Ok(false),
        }
    }

    /// As `crop_into`, for a part given as left, top, right, bottom in canvas
    /// pixels.
    pub fn cut_into(&self, rect: [f32; 4], folder: &Path) -> std::io::Result<bool> {
        let (width, height) = (self.width as f32, self.height as f32);
        let [left, top, right, bottom] = [
            rect[0].clamp(0.0, width),
            rect[1].clamp(0.0, height),
            rect[2].clamp(0.0, width),
            rect[3].clamp(0.0, height),
        ]
        .map(|v| v.round() as usize);
        let (w, h) = (right.saturating_sub(left), bottom.saturating_sub(top));
        if w < MIN_CROP || h < MIN_CROP {
            return Ok(false);
        }
        let row = self.width as usize * 4;
        let photo: Vec<u8> = (top..bottom)
            .flat_map(|y| &self.photo[y * row + left * 4..y * row + right * 4])
            .copied()
            .collect();
        let mut copy = Studio::new(photo, w as u32, h as u32);
        copy.doc.restore_layers(&self.layer_list());
        for layer in self.doc.layers() {
            for ty in 0..h.div_ceil(TILE) {
                for tx in 0..w.div_ceil(TILE) {
                    let mut tile = Tile::default();
                    for y in 0..TILE.min(h - ty * TILE) {
                        for x in 0..TILE.min(w - tx * TILE) {
                            let from = (left + tx * TILE + x, top + ty * TILE + y);
                            tile.set_pixel(x, y, layer.pixel(from.0 as u32, from.1 as u32));
                        }
                    }
                    if !tile.is_empty() {
                        copy.doc.restore(layer.id, (tx as u32, ty as u32), tile);
                    }
                }
            }
        }
        copy.keep_in(folder)?;
        copy.flush();
        Ok(true)
    }

    /// Gives grid squares a side of `cell` cm, with the picture drawn as large
    /// as fits `width` x `height` cm. All 0 goes back to counting squares.
    pub fn set_real_cell(&mut self, cell: f32, width: f32, height: f32) {
        let side = (cell > 0.0 && width > 0.0 && height > 0.0).then(|| {
            let per_pixel = (width / self.width as f32).min(height / self.height as f32);
            // Never so fine that the grid is all lines.
            (cell / per_pixel).max(4.0)
        });
        if side != self.real_cell {
            self.real_cell = side;
            self.focus = None;
        }
    }

    /// The size of a grid cell in canvas pixels, if there is a grid.
    pub fn cell_size(&self) -> Option<[f32; 2]> {
        Some(self.grid_shape()?.cells(self.width, self.height).1)
    }

    /// Whether the active layer takes paint.
    pub fn can_draw(&self) -> bool {
        self.doc
            .layer(self.active)
            .is_some_and(|l| l.props.visible && !l.props.locked)
    }

    /// Extends the stroke, starting one if needed. Does nothing on a hidden or
    /// locked layer.
    pub fn draw(&mut self, renderer: &Renderer, samples: &[Sample]) {
        let (Some(&first), Some(&last)) = (samples.first(), samples.last()) else {
            return;
        };
        if !self.can_draw() || self.selection.is_some() {
            return;
        }
        let (w, h, brush) = (self.width, self.height, self.brush);
        let start = *self.line_start.get_or_insert(first);
        let stroke = self.stroke.get_or_insert_with(|| Stroke::new(brush, w, h));
        if self.straight {
            stroke.line(start, last);
            renderer.clear_stroke();
        } else {
            for &sample in samples {
                stroke.push(sample);
            }
        }
        renderer.add_stamps(&stroke.take_stamps(), stroke.brush.tip());
    }

    /// Shows where the stroke is expected to go. Never becomes part of it.
    pub fn predict(&self, renderer: &Renderer, samples: &[Sample]) {
        if let Some(stroke) = &self.stroke
            && !self.straight
        {
            renderer.set_predicted(&stroke.predict(samples), stroke.brush.tip());
        }
    }

    pub fn end_stroke(&mut self, renderer: &Renderer) {
        self.line_start = None;
        if let Some(stroke) = self.stroke.take() {
            let keys = stroke.tiles();
            let active = self.active;
            stroke.commit(&mut self.doc, active);
            if let Some(index) = self.doc.index_of(active) {
                renderer.upload_paint(index, &self.doc.layers()[index], &keys);
            }
            renderer.clear_stroke();
            let tiles: Vec<_> = keys.into_iter().map(|k| (active, k)).collect();
            self.save(&tiles);
        }
    }

    /// Throws the stroke away, as when the system takes a touch back.
    pub fn cancel_stroke(&mut self, renderer: &Renderer) {
        self.line_start = None;
        if self.stroke.take().is_some() {
            renderer.clear_stroke();
        }
    }

    /// Undoes, or redoes. Does nothing during a stroke.
    pub fn undo(&mut self, renderer: &mut Renderer, redo: bool) {
        if self.stroke.is_some() {
            return;
        }
        // Undo while something is lifted puts it back.
        if self.selection.is_some() {
            self.finish_selection(renderer, Finish::Cancel);
            return;
        }
        let before: Vec<u32> = self.doc.layers().iter().map(|l| l.id).collect();
        let changed = if redo {
            self.doc.redo()
        } else {
            self.doc.undo()
        };
        if let Some(changed) = changed {
            self.after(renderer, changed, &before);
        }
    }

    pub fn grid(&self) -> GridSettings {
        self.grid
    }

    /// Changes the grid. A focused cell is dropped if the cells move.
    pub fn set_grid(&mut self, grid: GridSettings) {
        let cells = |g: GridSettings| (g.kind, g.cols, g.rows, g.squares);
        if cells(grid) != cells(self.grid) {
            self.focus = None;
        }
        self.grid = grid;
    }

    fn grid_shape(&self) -> Option<Grid> {
        let g = self.grid;
        Some(match g.kind {
            GridKind::Off => return None,
            GridKind::Divisions => Grid::Divisions {
                cols: g.cols,
                rows: g.rows,
            },
            GridKind::Squares => Grid::Square {
                cell: self.real_cell.unwrap_or_else(|| {
                    self.width.min(self.height) as f32 / g.squares.max(1) as f32
                }),
            },
        })
    }

    /// Focuses the cell at a point. False if there is no cell there, or only
    /// a sliver (under a quarter of a cell) at the image's edge.
    pub fn focus_at(&mut self, x: f32, y: f32) -> bool {
        self.focus = self.grid_shape().and_then(|shape| {
            shape
                .cell_at(x, y, self.width, self.height)
                .filter(|&cell| self.focusable(shape, cell))
        });
        if self.focus.is_some() {
            self.reset_camera();
        }
        self.focus.is_some()
    }

    fn focusable(&self, shape: Grid, [left, top, right, bottom]: [f32; 4]) -> bool {
        let (_, spacing) = shape.cells(self.width, self.height);
        right - left >= spacing[0] * 0.25 && bottom - top >= spacing[1] * 0.25
    }

    /// Moves the focus to the next or previous cell in reading order, going
    /// round from the last to the first. Does nothing without a focus.
    pub fn focus_step(&mut self, forward: bool) {
        let (Some(current), Some(shape)) = (self.focus, self.grid_shape()) else {
            return;
        };
        let mut cells = shape.all_cells(self.width, self.height);
        cells.retain(|&cell| self.focusable(shape, cell));
        // Match by centre, which is not upset by rounding at the edges.
        let centre = [
            (current[0] + current[2]) / 2.0,
            (current[1] + current[3]) / 2.0,
        ];
        let holds =
            |c: &[f32; 4]| (c[0]..c[2]).contains(&centre[0]) && (c[1]..c[3]).contains(&centre[1]);
        if let Some(i) = cells.iter().position(holds) {
            let step = if forward { 1 } else { cells.len() - 1 };
            self.focus = Some(cells[(i + step) % cells.len()]);
            self.reset_camera();
        }
    }

    pub fn clear_focus(&mut self) {
        self.focus = None;
    }

    pub fn is_focused(&self) -> bool {
        self.focus.is_some()
    }

    fn grid_style(&self) -> Option<GridStyle> {
        let g = self.grid;
        let (origin, spacing) = self.grid_shape()?.cells(self.width, self.height);
        Some(GridStyle {
            origin,
            spacing,
            color: g.color,
            opacity: g.opacity,
            width: g.width,
            diagonals: g.diagonals,
            label_size: if g.labels { LABEL_SIZE } else { 0.0 },
        })
    }

    /// Where the canvas sits on a target: centred and fitted, or with the
    /// focused cell filling most of it, then moved by the camera.
    pub fn placement(&self, target_width: f32, target_height: f32) -> Placement {
        let (w, h) = (self.width as f32, self.height as f32);
        // The part of the canvas to fit, and how much of the target it gets.
        let ([left, top, right, bottom], share) = match self.focus {
            Some(cell) if self.grid.zoom => (cell, 0.9),
            _ => ([0.0, 0.0, w, h], 1.0),
        };
        let scale = (target_width / (right - left)).min(target_height / (bottom - top)) * share;
        // Where that part appears once mirrored.
        let (left, right) = if self.settings.flip {
            (w - right, w - left)
        } else {
            (left, right)
        };
        let centre = [target_width / 2.0, target_height / 2.0];
        // The fitted origin, seen from the centre of the target.
        let arm = rotate(
            [-(left + right) / 2.0 * scale, -(top + bottom) / 2.0 * scale],
            self.camera.rotation,
        );
        Placement {
            origin: [
                centre[0] + self.camera.pan[0] + arm[0] * self.camera.zoom,
                centre[1] + self.camera.pan[1] + arm[1] * self.camera.zoom,
            ],
            scale: scale * self.camera.zoom,
            rotation: self.camera.rotation,
        }
    }

    /// `thicken` scales what is measured in screen pixels, for export.
    fn with_frame<T>(
        &self,
        at: Placement,
        thicken: f32,
        on_screen: bool,
        f: impl FnOnce(&Frame) -> T,
    ) -> T {
        let brush = self.stroke.as_ref().map_or(self.brush, |s| s.brush);
        let s = self.settings;
        let colours = self.colours();
        let layers: Vec<Props> = self.doc.layers().iter().map(|l| l.props).collect();
        let grid = self.grid_style().map(|g| GridStyle {
            width: g.width * thicken,
            label_size: g.label_size * thicken,
            ..g
        });
        // A crop being marked, or the focused cell. Neither is exported.
        let focus = match (self.crop, self.focus) {
            _ if !on_screen => None,
            (Some(rect), _) => Some(Focus { rect, fade: 0.65 }),
            (None, Some(rect)) => Some(Focus {
                rect,
                fade: if self.grid.hide { 1.0 } else { 0.8 },
            }),
            (None, None) => None,
        };
        f(&Frame {
            origin: at.origin,
            scale: at.scale,
            view: s.view,
            cuts: &self.cuts,
            look: Look {
                adjust: s.adjust,
                palette: &colours,
                selection: s.selected.map(|group| Selection {
                    group,
                    color: s.selection_color,
                    isolate: s.isolate,
                }),
                outline: s.outline,
                outline_width: s.outline_width * thicken,
                flip: s.flip,
                rotation: at.rotation,
                layers: &layers,
                active: self.doc.index_of(self.active).unwrap_or(0),
                fade_reference: s.fade_reference,
            },
            grid,
            focus,
            // With a selection, the live layer carries its outline.
            brush_color: match self.selection {
                Some(_) => [20, 130, 255],
                None => brush.color,
            },
            brush_opacity: match self.selection {
                // The outline is never part of an exported picture.
                Some(_) if !on_screen => 0.0,
                Some(_) => 1.0,
                None => brush.opacity,
            },
            erase: brush.erase && self.selection.is_none(),
        })
    }

    pub fn render(&self, renderer: &Renderer, target: &wgpu::TextureView, at: Placement) {
        self.with_frame(at, 1.0, true, |frame| renderer.render(target, frame));
    }

    /// The whole canvas as RGBA8, as it is shown: view, grid and drawing.
    pub fn snapshot(&self, renderer: &Renderer) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        // Lines chosen on a screen would be hairlines on a large picture.
        let thicken = (self.width.max(self.height) as f32 / 1000.0).max(1.0);
        let whole = Placement {
            origin: [0.0, 0.0],
            scale: 1.0,
            rotation: 0.0,
        };
        self.with_frame(whole, thicken, false, |frame| renderer.snapshot(frame))
    }
}

/// A scale set by hand, kept with the study.
struct Scale {
    groups: usize,
    fitted: bool,
    measure: Measure,
    cuts: Vec<u16>,
}

impl Scale {
    /// A scale made for other choices would mean nothing.
    fn fits(&self, s: Settings) -> bool {
        (self.groups, self.fitted, self.measure) == (s.groups, s.fitted, s.measure)
    }

    fn to_bytes(&self) -> Vec<u8> {
        let lightness = self.measure == Measure::Lightness;
        let mut out = vec![self.groups as u8, self.fitted as u8, lightness as u8];
        out.extend(self.cuts.iter().flat_map(|c| c.to_le_bytes()));
        out
    }

    fn from_bytes(data: &[u8]) -> Option<Scale> {
        let ([groups, fitted, lightness], rest) = data.split_first_chunk::<3>()?;
        let cuts: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        let ordered = cuts.windows(2).all(|w| w[0] < w[1]) && cuts.iter().all(|&c| c < 256);
        (ordered && cuts.len() < *groups as usize).then_some(Scale {
            groups: *groups as usize,
            fitted: *fitted != 0,
            measure: if *lightness != 0 {
                Measure::Lightness
            } else {
                Measure::Luma
            },
            cuts,
        })
    }
}

/// The smallest side a crop may have.
const MIN_CROP: usize = 32;

/// A window or view that the renderer draws to.
pub struct Screen {
    device: wgpu::Device,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    pub renderer: Renderer,
}

impl Screen {
    pub fn new(
        instance: &wgpu::Instance,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
        studio: &mut Studio,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        // Some GPUs, the iOS Simulator's among them, fall just short of the defaults.
        let required_limits = wgpu::Limits::default().or_worse_values_from(&adapter.limits());
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits,
            ..Default::default()
        }))?;
        let mut config = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .ok_or("the GPU cannot draw to this surface")?;
        // Blend and show encoded values as they are, like the CPU engine.
        config.format = config.format.remove_srgb_suffix();
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 1;
        surface.configure(&device, &config);
        let mut renderer = studio.renderer(device.clone(), queue, config.format);
        studio.analyse(&mut renderer);
        // The document may already have paint, if this replaces a lost surface.
        renderer.set_layers(studio.doc.layers());
        Ok(Screen {
            device,
            surface,
            config,
            renderer,
        })
    }

    pub fn size(&self) -> (f32, f32) {
        (self.config.width as f32, self.config.height as f32)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    /// Returns false if the frame should be asked for again.
    pub fn present(&mut self, studio: &Studio) -> bool {
        use wgpu::CurrentSurfaceTexture as Next;
        let frame = match self.surface.get_current_texture() {
            Next::Success(f) | Next::Suboptimal(f) => f,
            Next::Outdated | Next::Lost => {
                self.surface.configure(&self.device, &self.config);
                return false;
            }
            _ => return true,
        };
        let (width, height) = self.size();
        let at = studio.placement(width, height);
        let target = frame.texture.create_view(&Default::default());
        studio.render(&self.renderer, &target, at);
        self.renderer.present(frame);
        true
    }
}

/// Runs a future that wgpu completes without outside help on native targets.
pub fn block_on<F: Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Waker};
    let mut future = std::pin::pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(out) = future.as_mut().poll(&mut context) {
            return out;
        }
        std::thread::yield_now();
    }
}

/// A shaded sphere on a gradient, for running without a photo.
pub fn test_image(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 - w as f32 * 0.5, y as f32 - h as f32 * 0.5);
            let r = w.min(h) as f32 * 0.32;
            let d2 = (dx * dx + dy * dy) / (r * r);
            out.extend(if d2 < 1.0 {
                let z = (1.0 - d2).sqrt();
                let lit = ((-dx / r - dy / r + z) / 3f32.sqrt()).max(0.0);
                let v = 30.0 + 210.0 * lit;
                [v as u8, (v * 0.75) as u8, (v * 0.55) as u8, 255]
            } else {
                let v = (70.0 + 130.0 * y as f32 / h as f32) as u8;
                [v, v, v.saturating_add(20), 255]
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("gs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    fn paint(studio: &mut Studio, value: u8) {
        studio
            .doc
            .edit(0, &[(0, 0)], |_, t| t.set_pixel(3, 4, [value, 0, 0, 255]));
        studio.save(&[(0, (0, 0))]);
    }

    #[test]
    fn a_study_comes_back_with_its_photo_and_paint() {
        let folder = scratch("resume");
        let photo: Vec<u8> = (0..300 * 200 * 4).map(|i| (i % 251) as u8).collect();
        let mut studio = Studio::open(Some(&folder), Some(photo.clone()), 300, 200);
        paint(&mut studio, 10);
        paint(&mut studio, 20);
        drop(studio);

        let back = Studio::open(Some(&folder), None, 64, 64);
        assert_eq!((back.width, back.height), (300, 200));
        assert_eq!(back.photo, photo);
        assert_eq!(back.doc.layers()[0].pixel(3, 4), [20, 0, 0, 255]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn undone_paint_stays_gone_and_a_new_photo_starts_clean() {
        let folder = scratch("clean");
        let mut studio = Studio::open(Some(&folder), None, 300, 200);
        paint(&mut studio, 10);
        let changed = studio.doc.undo().unwrap();
        studio.save(&changed.tiles);
        studio.flush();
        assert!(
            Studio::resume(&folder).unwrap().doc.layers()[0]
                .keys()
                .is_empty()
        );

        paint(&mut studio, 10);
        drop(studio);
        let other = Studio::open(Some(&folder), Some(vec![9; 40 * 40 * 4]), 40, 40);
        drop(other);
        let back = Studio::resume(&folder).unwrap();
        assert_eq!(back.width, 40);
        assert!(back.doc.layers()[0].keys().is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_damaged_file_is_not_resumed() {
        let folder = scratch("damaged");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("photo"),
            b"GSP1\xff\xff\xff\xff\xff\xff\xff\xffnonsense",
        )
        .unwrap();
        assert!(Studio::resume(&folder).is_none());
        let before = std::fs::read(folder.join("photo")).unwrap();
        drop(Studio::open(Some(&folder), None, 32, 32));
        assert_eq!(std::fs::read(folder.join("photo")).unwrap(), before);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Left half dark, right half light.
    fn halves(w: u32, h: u32) -> Vec<u8> {
        (0..h)
            .flat_map(|_| (0..w).map(move |x| if x < w / 2 { 40 } else { 220 }))
            .flat_map(|v| [v, v, v, 255])
            .collect()
    }

    fn two_groups(studio: &mut Studio) {
        studio.set_settings(Settings {
            groups: 2,
            sigma: 0.0,
            ..studio.settings
        });
        studio.analyse_values();
    }

    #[test]
    fn a_hand_set_scale_is_kept_until_reset_and_only_where_it_fits() {
        let folder = scratch("scale");
        let mut studio = Studio::open(Some(&folder), Some(halves(64, 64)), 64, 64);
        two_groups(&mut studio);
        let fitted = studio.cuts().to_vec();
        studio.set_cut(0, 250);
        assert_eq!(studio.cuts(), [250]);
        drop(studio);

        let mut back = Studio::resume(&folder).unwrap();
        two_groups(&mut back);
        assert_eq!(back.cuts(), [250]);
        back.set_settings(Settings {
            groups: 3,
            ..back.settings
        });
        back.analyse_values();
        assert_ne!(back.cuts(), [250]);
        two_groups(&mut back);
        back.reset_cuts();
        assert_eq!(back.cuts(), fitted);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn borders_of_the_scale_cannot_cross() {
        let mut studio = Studio::new(test_image(200, 100), 200, 100);
        studio.settings.groups = 4;
        studio.settings.fitted = false;
        studio.analyse_values();
        studio.set_cut(1, 0);
        assert_eq!(studio.cuts(), [64, 65, 192]);
        studio.set_cut(1, 999);
        assert_eq!(studio.cuts(), [64, 191, 192]);
    }

    #[test]
    fn the_eyedropper_reads_colour_value_and_group_through_a_flip() {
        let mut studio = Studio::new(halves(100, 50), 100, 50);
        two_groups(&mut studio);
        let dark = studio.pick(10.0, 10.0).unwrap();
        let light = studio.pick(90.0, 10.0).unwrap();
        assert_eq!((dark.rgb, dark.group, light.group), ([40; 3], 0, 1));
        assert!(dark.value < 25 && light.value > 80);
        assert_eq!(studio.pick(-1.0, 10.0), None);
        studio.settings.flip = true;
        let [x, y] = studio.to_canvas([10.0, 10.0], (100.0, 50.0));
        assert_eq!(studio.pick(x, y).unwrap().group, 1);
    }

    #[test]
    fn grid_squares_can_be_given_in_centimetres() {
        let mut studio = Studio::new(halves(600, 400), 600, 400);
        studio.set_grid(GridSettings {
            kind: GridKind::Squares,
            ..Default::default()
        });
        // 600 pixels drawn 30 cm wide: 2 cm is 40 pixels.
        studio.set_real_cell(2.0, 30.0, 25.0);
        assert_eq!(studio.cell_size(), Some([40.0, 40.0]));
        studio.set_real_cell(0.0, 0.0, 0.0);
        assert!(studio.cell_size().unwrap()[0] > 40.0);
    }

    #[test]
    fn cropping_makes_a_new_study_and_leaves_the_old_one() {
        let folder = scratch("crop");
        let mut studio = Studio::new(halves(600, 400), 600, 400);
        studio
            .doc
            .edit(0, &[(1, 1)], |_, t| t.set_pixel(4, 5, [9, 0, 0, 255]));
        assert!(!studio.crop_into(&folder).unwrap());
        studio.set_crop(Some([[500.0, 400.0], [200.0, 200.0]]));
        assert!(studio.crop_into(&folder).unwrap());
        let cut = Studio::resume(&folder).unwrap();
        assert_eq!((cut.width, cut.height, studio.width), (300, 200, 600));
        // Paint at (260, 261) moves with the picture.
        assert_eq!(cut.doc.layers()[0].pixel(60, 61), [9, 0, 0, 255]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn palettes_run_from_dark_to_light() {
        for palette in [Palette::Grays, Palette::Sepia, Palette::Cool, Palette::Hues] {
            for n in 1..=12 {
                let colours = palette.colours(n);
                let sum = |c: &[u8; 3]| c.iter().map(|&v| v as u32).sum::<u32>();
                assert_eq!(colours.len(), n);
                assert!(sum(&colours[0]) <= sum(&colours[n - 1]));
            }
        }
    }

    #[test]
    fn a_thumbnail_is_small_and_shows_the_paint() {
        let folder = scratch("thumbnail");
        let mut studio = Studio::open(Some(&folder), Some(vec![255; 600 * 300 * 4]), 600, 300);
        studio.doc.edit(0, &[(0, 0)], |_, tile| {
            for y in 0..6 {
                for x in 0..6 {
                    tile.set_pixel(x, y, [0, 0, 0, 255]);
                }
            }
        });
        studio.save(&[(0, (0, 0))]);
        studio.flush();
        let (pixels, w, h) = thumbnail(&folder, 100).unwrap();
        assert_eq!((w, h), (100, 50));
        assert_eq!(pixels[..4], [0, 0, 0, 255]);
        assert_eq!(pixels[4..8], [255, 255, 255, 255]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn shrinking_averages_blocks_including_the_ragged_edge() {
        let rgba: Vec<u8> = (0..1030 * 2)
            .flat_map(|i| [(i % 2 * 100) as u8, 0, 0, 255])
            .collect();
        let (out, size) = shrink(&rgba, 1030, 2);
        assert_eq!(size, (344, 1));
        assert_eq!(out.len(), 344 * 4);
        // The first block holds 0, 100, 0 in each of its two rows.
        assert_eq!(out[0], 33);
    }

    #[test]
    fn focusing_zooms_to_the_cell_until_the_cells_change() {
        let mut studio = Studio::new(vec![0; 300 * 300 * 4], 300, 300);
        assert!(!studio.focus_at(10.0, 10.0), "there is no grid yet");
        let grid = GridSettings {
            kind: GridKind::Divisions,
            ..studio.grid()
        };
        studio.set_grid(grid);
        assert!(studio.focus_at(150.0, 150.0));
        let at = studio.placement(1000.0, 1000.0);
        assert_eq!((at.origin, at.scale), ([-850.0, -850.0], 9.0));
        // Looks may change without losing the cell; the layout may not.
        studio.set_grid(GridSettings {
            labels: true,
            ..grid
        });
        assert!(studio.is_focused());
        studio.set_grid(GridSettings { cols: 4, ..grid });
        assert!(!studio.is_focused());
    }

    #[test]
    fn stepping_walks_the_cells_and_wraps_around() {
        // Square cells of 100 with slivers of 5 at each side.
        let mut studio = Studio::new(vec![0; 310 * 200 * 4], 310, 200);
        studio.set_grid(GridSettings {
            kind: GridKind::Squares,
            squares: 2,
            ..studio.grid()
        });
        assert!(studio.focus_at(50.0, 50.0));
        let first = studio.focus;
        studio.focus_step(false);
        assert_eq!(studio.focus, Some([205.0, 100.0, 305.0, 200.0]));
        studio.focus_step(true);
        assert_eq!(studio.focus, first);
        for _ in 0..3 {
            studio.focus_step(true);
        }
        assert_eq!(studio.focus, Some([5.0, 100.0, 105.0, 200.0]));
    }

    #[test]
    fn layers_are_saved_and_an_old_study_still_opens() {
        let folder = scratch("layers");
        let mut studio = Studio::open(Some(&folder), Some(vec![255; 64 * 64 * 4]), 64, 64);
        paint(&mut studio, 10);
        let top = studio.doc.add_layer(0).unwrap();
        studio
            .doc
            .edit(top, &[(0, 0)], |_, t| t.set_pixel(1, 1, [0, 7, 0, 255]));
        let props = Props {
            opacity: 0.5,
            blend: Blend::Multiply,
            locked: true,
            ..Props::default()
        };
        studio.doc.set_props(top, props);
        studio.save(&[(top, (0, 0))]);
        studio.save_layers();
        studio.flush();

        let back = Studio::resume(&folder).unwrap();
        assert_eq!(back.layer_list(), [(0, Props::default()), (top, props)]);
        assert_eq!(back.doc.layer(top).unwrap().pixel(1, 1), [0, 7, 0, 255]);
        assert_eq!(back.active_layer(), top);
        assert!(!back.can_draw(), "the top layer is locked");

        // A study from before layers has no list and keeps its drawing.
        drop(back);
        std::fs::remove_file(folder.join("layers")).unwrap();
        let old = Studio::resume(&folder).unwrap();
        assert_eq!(old.layer_list(), [(0, Props::default())]);
        assert_eq!(old.doc.layers()[0].pixel(3, 4), [10, 0, 0, 255]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_thumbnail_is_kept_until_the_study_changes() {
        let folder = std::env::temp_dir().join(format!("gs-thumb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let photo = vec![200; 64 * 48 * 4];
        drop(Studio::open(Some(&folder), Some(photo), 64, 48));
        let first = thumbnail(&folder, 32).unwrap();
        assert_eq!((first.1, first.2), (32, 24));
        assert!(folder.join("thumb32").is_file());
        assert_eq!(thumbnail(&folder, 32).unwrap(), first);
        // A damaged copy is made again.
        std::fs::write(folder.join("thumb32"), b"GST1rubbish").unwrap();
        assert_eq!(thumbnail(&folder, 32).unwrap(), first);
        // New paint on disk is noticed.
        std::fs::write(
            folder.join("paint/0_0"),
            lz4_flex::block::compress(&vec![255; gs_core::TILE_BYTES]),
        )
        .unwrap();
        assert_ne!(thumbnail(&folder, 32).unwrap().0, first.0);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_new_reference_is_fitted_on_white() {
        let grey = vec![[100, 100, 100, 255]; 50 * 50].concat();
        let out = fitted(&grey, (50, 50), (200, 100));
        let pixel = |x: usize, y: usize| out[(y * 200 + x) * 4];
        assert_eq!(
            (pixel(10, 50), pixel(100, 50), pixel(190, 50)),
            (255, 100, 255)
        );
    }

    #[test]
    fn canvas_is_centred_and_fitted() {
        let studio = Studio::new(vec![0; 200 * 100 * 4], 200, 100);
        let at = studio.placement(400.0, 400.0);
        assert_eq!((at.origin, at.scale), ([0.0, 100.0], 2.0));
    }

    #[test]
    fn pinching_keeps_the_point_under_the_fingers_there() {
        let mut studio = Studio::new(vec![0; 200 * 100 * 4], 200, 100);
        let target = (400.0, 400.0);
        for flip in [false, true] {
            studio.settings.flip = flip;
            studio.reset_camera();
            let held = studio.to_canvas([120.0, 180.0], target);
            studio.navigate(target, [120.0, 180.0], [150.0, 160.0], 1.7, 0.6);
            studio.navigate(target, [150.0, 160.0], [90.0, 260.0], 1.2, -1.9);
            let now = studio.to_canvas([90.0, 260.0], target);
            assert!(
                (now[0] - held[0]).abs() < 0.01 && (now[1] - held[1]).abs() < 0.01,
                "{held:?} moved to {now:?}"
            );
        }
    }

    #[test]
    fn the_view_is_bounded_and_settles_upright() {
        let mut studio = Studio::new(vec![0; 200 * 100 * 4], 200, 100);
        let target = (400.0, 400.0);
        let centre = [200.0, 200.0];
        studio.navigate(target, centre, centre, 1000.0, 0.03);
        assert_eq!(studio.camera().zoom, ZOOM_RANGE.1);
        studio.settle(target);
        assert_eq!(studio.camera().rotation, 0.0);
        studio.reset_camera();
        studio.navigate(target, [0.0, 0.0], [90_000.0, 0.0], 1.0, 0.0);
        let reach = 200f32.hypot(100.0);
        assert!(studio.camera().pan[0] <= reach + 0.01);
        studio.navigate(target, centre, centre, f32::NAN, 0.0);
        assert!(studio.camera().pan[0].is_finite());
    }
}
