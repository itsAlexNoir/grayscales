//! Study aids worked out on the CPU: shape styles and colour groups, keeping
//! the eye on the subject, the one-page study sheet and the live camera filter.

use crate::{Edges, Studio, average};
use gs_analysis::{self as analysis, Candidate, Gray, Measure, Reach};
use gs_render::Renderer;

/// Shapes are worked out on a copy no larger than this.
const SHAPE_SIDE: usize = 1024;
/// White space around the pictures of a study sheet, in pixels.
const GUTTER: usize = 24;

/// What happens to everything outside the subject.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Background {
    Keep,
    /// Replaced by white.
    Remove,
    /// Blurred, as by a wide lens aperture.
    Blur,
}

impl Background {
    pub fn of(n: u32) -> Background {
        match n {
            1 => Background::Remove,
            2 => Background::Blur,
            _ => Background::Keep,
        }
    }
}

/// How much each canvas pixel belongs to the subject, 0 to 255.
pub(crate) struct Focused {
    pub mode: Background,
    pub mask: Vec<u8>,
}

/// A mask of any size stretched over the canvas.
fn stretched(mask: &[u8], from: (usize, usize), to: (usize, usize)) -> Vec<u8> {
    let at = |x: usize, y: usize| mask[y * from.0 + x] as f32;
    let mut out = Vec::with_capacity(to.0 * to.1);
    for y in 0..to.1 {
        let fy = ((y as f32 + 0.5) * from.1 as f32 / to.1 as f32 - 0.5).max(0.0);
        let (y0, dy) = (fy as usize, fy.fract());
        let y1 = (y0 + 1).min(from.1 - 1);
        for x in 0..to.0 {
            let fx = ((x as f32 + 0.5) * from.0 as f32 / to.0 as f32 - 0.5).max(0.0);
            let (x0, dx) = (fx as usize, fx.fract());
            let x1 = (x0 + 1).min(from.0 - 1);
            let upper = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * dx;
            let lower = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * dx;
            out.push((upper + (lower - upper) * dy + 0.5) as u8);
        }
    }
    out
}

/// Circles with soft rims about each point.
fn circles(points: &[[f32; 2]], radius: f32, (w, h): (usize, usize)) -> Vec<u8> {
    let soft = (radius * 0.4).max(1.0);
    let mut out = vec![0u8; w * h];
    for &[cx, cy] in points {
        let reach = radius + soft;
        let rows = (cy - reach).max(0.0) as usize..((cy + reach).max(0.0) as usize + 1).min(h);
        for y in rows {
            let columns =
                (cx - reach).max(0.0) as usize..((cx + reach).max(0.0) as usize + 1).min(w);
            for x in columns {
                let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                let cover = ((radius + soft - d) / soft).clamp(0.0, 1.0);
                let value = &mut out[y * w + x];
                *value = (*value).max((cover * 255.0) as u8);
            }
        }
    }
    out
}

/// The photo with its background treated as `focused` says.
pub(crate) fn apply(photo: &[u8], focused: &Focused, (w, h): (usize, usize)) -> Vec<u8> {
    let background: Vec<u8> = match focused.mode {
        Background::Keep => return photo.to_vec(),
        Background::Remove => vec![255; photo.len()],
        Background::Blur => {
            // Blur a smaller copy: much quicker, and no different to see.
            let (small, (sw, sh)) = average(photo, w, h, 4);
            let sigma = w.max(h) as f32 / 320.0;
            let planes: Vec<Vec<u8>> = (0..3)
                .map(|c| {
                    let plane = Gray {
                        width: sw,
                        height: sh,
                        data: small.iter().skip(c).step_by(4).copied().collect(),
                    };
                    stretched(&analysis::blur(&plane, sigma).data, (sw, sh), (w, h))
                })
                .collect();
            (0..w * h)
                .flat_map(|i| [planes[0][i], planes[1][i], planes[2][i], 255])
                .collect()
        }
    };
    let mut out = photo.to_vec();
    for (i, (pixel, behind)) in out
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(background.as_chunks::<4>().0)
        .enumerate()
    {
        let m = focused.mask[i] as u32;
        for c in 0..3 {
            pixel[c] = ((pixel[c] as u32 * m + behind[c] as u32 * (255 - m) + 127) / 255) as u8;
        }
    }
    out
}

/// A picture simplified into `groups` grays, as the value view shows it.
fn grays(rgba: &[u8], w: usize, h: usize, groups: usize, sigma: f32, measure: Measure) -> Vec<u8> {
    let gray = analysis::blur(&analysis::to_gray(rgba, w, h, measure), sigma);
    let cuts = analysis::otsu_cuts(&analysis::histogram(&gray), groups);
    let palette = analysis::gray_palette(cuts.len() + 1);
    analysis::group(&gray, &cuts)
        .iter()
        .flat_map(|&g| {
            let v = palette[g as usize];
            [v, v, v, 255]
        })
        .collect()
}

/// A camera frame shown in values. `simplify` is the blur as a share of the
/// frame's longer side.
pub fn filter_frame(
    rgba: &[u8],
    width: usize,
    height: usize,
    groups: usize,
    simplify: f32,
    measure: Measure,
) -> Vec<u8> {
    assert_eq!(rgba.len(), width * height * 4);
    let sigma = simplify.clamp(0.0, 0.05) * width.max(height) as f32;
    grays(rgba, width, height, groups.clamp(2, 12), sigma, measure)
}

/// A painting checked against the reference; every picture is `width` x `height`.
pub struct Checked {
    pub width: usize,
    pub height: usize,
    /// The photo of the painting, straightened. RGBA.
    pub straightened: Vec<u8>,
    pub comparison: analysis::Comparison,
}

struct ValueGroups {
    groups: Vec<u8>,
    /// The simplified values the groups are cut from.
    shapes: Gray,
    reference: Vec<u8>,
    gray: Gray,
    cuts: Vec<u16>,
    width: usize,
    height: usize,
    sigma: f32,
}

/// An RGBA picture with each channel blurred.
fn smoothed(rgba: &[u8], w: usize, h: usize, sigma: f32) -> Vec<u8> {
    let planes: Vec<Vec<u8>> = (0..3)
        .map(|c| {
            let plane = Gray {
                width: w,
                height: h,
                data: rgba.iter().skip(c).step_by(4).copied().collect(),
            };
            analysis::blur(&plane, sigma).data
        })
        .collect();
    (0..w * h)
        .flat_map(|i| [planes[0][i], planes[1][i], planes[2][i], 255])
        .collect()
}

/// An RGBA picture made from the reference, and what was found in making it.
pub struct Picture {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub found: [f32; 4],
}

impl Picture {
    fn whole(rgba: Vec<u8>, width: usize, height: usize) -> Picture {
        Picture {
            rgba,
            width,
            height,
            found: [0.0; 4],
        }
    }
}

/// The gray of paper that is `percent` of white, unless it is white.
fn toned(percent: u8) -> Option<u8> {
    (1..100)
        .contains(&percent)
        .then(|| (percent as u32 * 255 / 100) as u8)
}

/// What bare paper looks like, white or toned.
pub fn paper_colour(percent: u8) -> [u8; 3] {
    toned(percent).map_or([246, 246, 243], |g| [g; 3])
}

/// What a set is made of, which decides how it covers a picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SetKind {
    Markers,
    /// Pencils and charcoal.
    Dry,
    /// Paint that covers, such as acrylic.
    Opaque,
    Watercolour,
}

impl SetKind {
    pub fn of(n: u32) -> SetKind {
        match n {
            1 => SetKind::Dry,
            2 => SetKind::Opaque,
            3 => SetKind::Watercolour,
            _ => SetKind::Markers,
        }
    }
}

/// A set of the artist's own materials.
pub struct MaterialSet {
    pub candidates: Vec<Candidate>,
    pub kind: SetKind,
    /// The paper's tone as a percentage of white, when it may stay bare.
    pub paper: Option<u8>,
}

/// The reference seen through a set; the pictures are `width` x `height`.
pub struct Materials {
    pub width: usize,
    pub height: usize,
    /// The reference, simplified. RGBA.
    pub reference: Vec<u8>,
    pub values: usize,
    pub redrawn: analysis::Redrawn,
    /// A grade for each value, for pencils and charcoal.
    pub scale: Vec<analysis::Grade>,
}

impl Materials {
    /// What the picture takes and lacks, for the apps to read.
    pub fn report(&self) -> String {
        let hex = |c: [u8; 3]| format!("\"{:02x}{:02x}{:02x}\"", c[0], c[1], c[2]);
        let used: Vec<String> = self
            .redrawn
            .used
            .iter()
            .map(|u| {
                format!(
                    "{{\"swatch\":{},\"candidate\":{},\"colour\":{},\"share\":{:.4},\"values\":{}}}",
                    u.swatch,
                    u.candidate,
                    hex(u.colour),
                    u.share,
                    u.values
                )
            })
            .collect();
        let gaps: Vec<String> = self
            .redrawn
            .gaps
            .iter()
            .map(|g| {
                format!(
                    "{{\"colour\":{},\"share\":{:.4},\"why\":{}}}",
                    hex(g.colour),
                    g.share,
                    g.why
                )
            })
            .collect();
        let scale: Vec<String> = self
            .scale
            .iter()
            .map(|g| {
                format!(
                    "{{\"tone\":{},\"swatch\":{},\"candidate\":{}}}",
                    g.tone, g.swatch, g.candidate
                )
            })
            .collect();
        format!(
            "{{\"values\":{},\"used\":[{}],\"gaps\":[{}],\"scale\":[{}]}}",
            self.values,
            used.join(","),
            gaps.join(","),
            scale.join(",")
        )
    }
}

/// A mixture as `analysis::mix` finds it, for the apps to read.
pub fn mix_report(paints: &[Candidate], water: Option<u8>, target: [u8; 3]) -> Option<String> {
    let mix = analysis::mix(paints, water.map(paper_colour), target)?;
    let parts: Vec<String> = mix
        .parts
        .iter()
        .map(|(swatch, n)| format!("[{swatch},{n}]"))
        .collect();
    let or_none = |s: Option<i32>| s.map_or("null".into(), |s| s.to_string());
    let [r, g, b] = mix.colour;
    Some(format!(
        "{{\"parts\":[{}],\"colour\":\"{r:02x}{g:02x}{b:02x}\",\"close\":{},\"cooler\":{},\"darker\":{},\"duller\":{}}}",
        parts.join(","),
        mix.close,
        or_none(mix.cooler),
        or_none(mix.darker),
        or_none(mix.duller)
    ))
}

impl Studio {
    /// The size of the pictures `check` returns.
    pub fn check_size(&self) -> (usize, usize) {
        let (w, h) = (self.width as usize, self.height as usize);
        let block = w.max(h).div_ceil(SHAPE_SIDE).max(1);
        (w.div_ceil(block), h.div_ceil(block))
    }

    /// Compares a photo of the painting with the reference, in the values now
    /// chosen. `corners` are those of the sheet in the photo, in its pixels:
    /// top left, top right, bottom right, bottom left.
    pub fn check(
        &self,
        work: &[u8],
        width: usize,
        height: usize,
        corners: [[f32; 2]; 4],
    ) -> Checked {
        let (reference, (w, h), block) = self.shape_copy();
        let straightened = analysis::straighten(work, width, height, corners, w, h);
        let (sigma, measure) = (self.value_sigma(block), self.settings.measure);
        let cuts = self.borders(&reference, w, h, sigma);
        let comparison = analysis::compare(&reference, &straightened, w, h, &cuts, sigma, measure);
        Checked {
            width: w,
            height: h,
            straightened,
            comparison,
        }
    }

    /// How much to blur before reading values off a copy `block` times smaller.
    /// Paper grain and brush hairs are not values.
    fn value_sigma(&self, block: usize) -> f32 {
        (self.settings.sigma / block as f32).max(1.5)
    }

    /// The borders between values: those of the value view, moved by hand or
    /// not.
    fn borders(&self, reference: &[u8], w: usize, h: usize, sigma: f32) -> Vec<u16> {
        let s = self.settings;
        let by_colour = s.view == gs_render::View::Values && s.by_colour;
        if !self.cuts().is_empty() && !by_colour {
            return self.cuts().to_vec();
        }
        let gray = analysis::to_gray(reference, w, h, s.measure);
        let gray = analysis::blur(&gray, sigma);
        analysis::otsu_cuts(&analysis::histogram(&gray), s.groups.clamp(2, 12))
    }

    /// The value group of each pixel of the reference, as the plan paints it.
    fn value_groups(&self) -> ValueGroups {
        let (reference, (w, h), block) = self.shape_copy();
        let sigma = self.value_sigma(block);
        let cuts = self.borders(&reference, w, h, sigma);
        let gray = analysis::to_gray(&reference, w, h, self.settings.measure);
        // The shapes of the value view; soft ones keep the floor against grain.
        let shapes = match self.settings.edges {
            Edges::Soft => analysis::blur(&gray, sigma),
            _ => self.shaped(gray.clone(), block),
        };
        ValueGroups {
            groups: analysis::group(&shapes, &cuts),
            shapes,
            reference,
            gray,
            cuts,
            width: w,
            height: h,
            sigma,
        }
    }

    /// Step `step` of painting the reference, with the number of values in the
    /// plan. `paper` is the tone of the paper as a percentage of white; below
    /// 100 the plan is for toned paper. The pictures are of the size
    /// `check_size` gives.
    pub fn plan_step(
        &self,
        step: usize,
        dark_first: bool,
        paper: u8,
    ) -> Option<(usize, analysis::Step)> {
        let v = self.value_groups();
        let values = v.cuts.len() + 1;
        match toned(paper) {
            Some(gray) => analysis::toned_step(&v.groups, values, step, gray),
            None => analysis::step(&v.groups, v.width, values, step, dark_first),
        }
        .map(|s| (values, s))
    }

    /// The white to keep on the sheet, and how many small highlights it holds.
    /// The picture is of the size `check_size` gives.
    pub fn whites(&self) -> (Vec<u8>, usize) {
        let v = self.value_groups();
        // Only grain is smoothed away, so that small lights survive.
        let light = analysis::blur(&v.gray, 1.0);
        let top = v.cuts.last().map_or(255, |&c| c.min(255) as u8);
        analysis::whites(&v.groups, &light.data, v.width, v.cuts.len() + 1, top)
    }

    /// The borders between values as lines to transfer, pale for watercolour,
    /// mirrored for rubbing through. Twice the size `check_size` gives.
    pub fn outline_sheet(&self, pale: bool, mirrored: bool) -> Picture {
        let v = self.value_groups();
        let (rgba, width, height) = analysis::outline_sheet(&v.shapes, &v.cuts, pale, mirrored);
        Picture::whole(rgba, width, height)
    }

    /// Which borders are firm, soft or lost.
    pub fn edge_map(&self) -> Picture {
        let v = self.value_groups();
        let light = analysis::blur(&v.gray, 1.5);
        Picture::whole(analysis::edge_map(&light, &v.groups), v.width, v.height)
    }

    /// Warm and cool areas; `found` holds the shares of each.
    pub fn warm_cool(&self) -> Picture {
        let (reference, (w, h), block) = self.shape_copy();
        let smooth = smoothed(&reference, w, h, self.value_sigma(block));
        let (rgba, warm, cool) = analysis::warm_cool(&smooth);
        Picture {
            found: [warm, cool, 0.0, 0.0],
            ..Picture::whole(rgba, w, h)
        }
    }

    /// Value sketch `index` (0 to 3) of a crop of the shape `aspect`, or of the
    /// picture's own shape if that is 0. `found` is the crop in canvas pixels:
    /// left, top, width, height.
    pub fn sketch(&self, index: usize, aspect: f32) -> Picture {
        const VALUES: [usize; 4] = [2, 3, 4, 3];
        let (small, (w, h), block) = self.shape_copy();
        let measure = self.settings.measure;
        let gray = analysis::to_gray(&small, w, h, measure);
        let aspect = if aspect > 0.0 {
            aspect
        } else {
            w as f32 / h as f32
        };
        let index = index.min(3);
        let [left, top, cw, ch] = analysis::crops(&gray, aspect)[index];
        let cut: Vec<u8> = (top..top + ch)
            .flat_map(|y| &small[(y * w + left) * 4..(y * w + left + cw) * 4])
            .copied()
            .collect();
        // Sketches are for the big masses.
        let sigma = (cw.max(ch) as f32 / 160.0).max(self.value_sigma(block));
        let rgba = grays(&cut, cw, ch, VALUES[index], sigma, measure);
        // The canvas may not divide evenly by the block.
        let limit = [self.width, self.height, self.width, self.height];
        let found = [left, top, cw, ch].map(|v| v * block);
        Picture {
            found: std::array::from_fn(|i| (found[i] as u32).min(limit[i]) as f32),
            ..Picture::whole(rgba, cw, ch)
        }
    }

    /// The reference seen through a set of the artist's own colours.
    pub fn materials(&self, set: &MaterialSet, limit: usize) -> Materials {
        let v = self.value_groups();
        let (w, h) = (v.width, v.height);
        let smooth = smoothed(&v.reference, w, h, v.sigma);
        let paper = set.paper.map(paper_colour);
        // Opaque paint and watercolour reach colours between their swatches.
        let reach = match set.kind {
            SetKind::Markers => Reach::Swatch,
            SetKind::Dry => Reach::Value,
            SetKind::Opaque => Reach::Mix(&set.candidates, None),
            SetKind::Watercolour => Reach::Mix(&set.candidates, paper),
        };
        let redrawn = analysis::redraw(&smooth, &v.groups, &set.candidates, paper, limit, reach);
        let scale = if set.kind == SetKind::Dry {
            analysis::scale(v.cuts.len() + 1, &set.candidates, paper)
        } else {
            Vec::new()
        };
        Materials {
            width: w,
            height: h,
            reference: smooth,
            values: v.cuts.len() + 1,
            redrawn,
            scale,
        }
    }

    /// The size of the copy that shapes are worked out on, and how many canvas
    /// pixels each of its pixels covers.
    fn shape_copy(&self) -> (Vec<u8>, (usize, usize), usize) {
        let (w, h) = (self.width as usize, self.height as usize);
        let block = w.max(h).div_ceil(SHAPE_SIDE).max(1);
        let (mut small, size) = average(&self.photo, w, h, block);
        let adjust = self.settings.adjust;
        if adjust != Default::default() {
            for p in small.as_chunks_mut::<4>().0 {
                let [r, g, b] = adjust.apply([p[0], p[1], p[2]]);
                *p = [r, g, b, p[3]];
            }
        }
        (small, size, block)
    }

    /// Whether the value view comes from the CPU rather than the GPU.
    pub(crate) fn shaped_on_cpu(&self) -> bool {
        let s = self.settings;
        s.view == gs_render::View::Values && (s.by_colour || s.edges != Edges::Soft)
    }

    /// Fills `values` for the shape style or colour grouping chosen.
    pub(crate) fn shape_values(&mut self) {
        let s = self.settings;
        let (small, (w, h), block) = self.shape_copy();
        self.block = block as u32;
        if s.by_colour {
            // Colour groups are numbered; spread the numbers over the value
            // range so that the value display can tell them apart.
            let soft = s.sigma / block as f32;
            let planes: Vec<Vec<u8>> = (0..3)
                .map(|c| {
                    let plane = Gray {
                        width: w,
                        height: h,
                        data: small.iter().skip(c).step_by(4).copied().collect(),
                    };
                    analysis::blur(&plane, soft).data
                })
                .collect();
            let blurred: Vec<u8> = (0..w * h)
                .flat_map(|i| [planes[0][i], planes[1][i], planes[2][i], 255])
                .collect();
            let found = analysis::colour_groups(&blurred, s.groups);
            let n = found.colours.len().max(1);
            self.values = Gray {
                width: w,
                height: h,
                data: found
                    .labels
                    .iter()
                    .map(|&l| ((l as usize * 256 + 128) / n) as u8)
                    .collect(),
            };
            self.group_colours = found.colours;
            return;
        }
        let gray = analysis::to_gray(&small, w, h, s.measure);
        self.values = self.shaped(gray, block);
    }

    /// The character of the shapes chosen, given to a copy `block` times
    /// smaller than the canvas.
    fn shaped(&self, gray: Gray, block: usize) -> Gray {
        let s = self.settings;
        let size = s.sigma * 8.0 / block as f32;
        let area = (size * size) as usize;
        match s.edges {
            Edges::Soft => analysis::blur(&gray, s.sigma / block as f32),
            Edges::Hard => analysis::area_filter(&gray, area),
            Edges::Curved => analysis::blur(
                &analysis::area_filter(&gray, area),
                s.sigma * 1.5 / block as f32,
            ),
            Edges::Blocky => analysis::blocks(&gray, (size / 2.0).round().max(2.0) as usize),
        }
    }

    /// Recomputes the photo from the untouched one and the chosen background.
    fn refocus(&mut self, renderer: &mut Renderer) {
        let size = (self.width as usize, self.height as usize);
        // The untouched photo is only held apart while something is taken out of it.
        match &self.focused {
            Some(f) => {
                let untouched = self.original.get_or_insert_with(|| self.photo.clone());
                self.photo = apply(untouched, f, size);
            }
            None => {
                if let Some(untouched) = self.original.take() {
                    self.photo = untouched;
                }
            }
        }
        (self.small, self.small_size) = crate::shrink(&self.photo, size.0, size.1);
        renderer.set_photo(&self.photo);
        self.analyse(renderer);
    }

    fn set_focused(&mut self, renderer: &mut Renderer, focused: Option<Focused>) {
        self.focused = focused.filter(|f| f.mode != Background::Keep);
        if let Some(store) = &self.store {
            store.mask(self.focused.as_ref().map(|f| {
                let mut data = vec![f.mode as u8];
                data.extend(lz4_flex::block::compress(&f.mask));
                data
            }));
        }
        self.refocus(renderer);
    }

    /// Treats what lies outside a subject mask, as found by the system. The
    /// mask may be any size and covers the whole canvas.
    pub fn set_subject(
        &mut self,
        renderer: &mut Renderer,
        mask: &[u8],
        width: u32,
        height: u32,
        mode: Background,
    ) {
        let from = (width as usize, height as usize);
        if from.0 == 0 || from.1 == 0 || mask.len() != from.0 * from.1 {
            return;
        }
        self.focus_points.clear();
        let mask = stretched(mask, from, (self.width as usize, self.height as usize));
        self.set_focused(renderer, Some(Focused { mode, mask }));
    }

    /// Keeps only what is near the given canvas points; `radius` in canvas
    /// pixels. No points, or `Background::Keep`, shows the photo as it is.
    pub fn set_focus_points(
        &mut self,
        renderer: &mut Renderer,
        points: &[[f32; 2]],
        radius: f32,
        mode: Background,
    ) {
        if points.is_empty() {
            self.set_focused(renderer, None);
            return;
        }
        let size = (self.width as usize, self.height as usize);
        let mask = circles(points, radius.clamp(4.0, 4096.0), size);
        self.set_focused(renderer, Some(Focused { mode, mask }));
    }

    /// Adds a point, in canvas pixels, to keep the picture around.
    pub fn add_focus_point(
        &mut self,
        renderer: &mut Renderer,
        point: [f32; 2],
        radius: f32,
        mode: Background,
    ) {
        self.focus_points.push(point);
        let points = self.focus_points.clone();
        self.set_focus_points(renderer, &points, radius, mode);
    }

    /// Shows the whole photo again.
    pub fn clear_background(&mut self, renderer: &mut Renderer) {
        self.focus_points.clear();
        self.set_focused(renderer, None);
    }

    /// The photo before any background was taken out of it, as RGBA8.
    pub fn original(&self) -> &[u8] {
        self.original.as_deref().unwrap_or(&self.photo)
    }

    pub fn background(&self) -> Background {
        self.focused.as_ref().map_or(Background::Keep, |f| f.mode)
    }

    /// One page with the photo, a two-value notan, three values and six values:
    /// RGBA8 with its width and height.
    pub fn study_sheet(&self) -> (Vec<u8>, u32, u32) {
        let (small, (w, h), block) = self.shape_copy();
        let sigma = self.settings.sigma / block as f32;
        let measure = self.settings.measure;
        let panels = [
            small.clone(),
            grays(&small, w, h, 2, sigma.max(2.0), measure),
            grays(&small, w, h, 3, sigma, measure),
            grays(&small, w, h, 6, sigma, measure),
        ];
        let (pw, ph) = (w * 2 + GUTTER * 3, h * 2 + GUTTER * 3);
        let mut page = vec![255u8; pw * ph * 4];
        for (i, panel) in panels.iter().enumerate() {
            let left = GUTTER + (i % 2) * (w + GUTTER);
            let top = GUTTER + (i / 2) * (h + GUTTER);
            for y in 0..h {
                let to = ((top + y) * pw + left) * 4;
                page[to..to + w * 4].copy_from_slice(&panel[y * w * 4..(y + 1) * w * 4]);
            }
        }
        (page, pw as u32, ph as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_background_is_white_and_the_subject_untouched() {
        let photo = [10u8, 20, 30, 255].repeat(100);
        let focused = Focused {
            mode: Background::Remove,
            mask: circles(&[[2.0, 2.0]], 2.0, (10, 10)),
        };
        let out = apply(&photo, &focused, (10, 10));
        assert_eq!(&out[(2 * 10 + 2) * 4..][..4], [10, 20, 30, 255]);
        assert_eq!(&out[(9 * 10 + 9) * 4..][..4], [255, 255, 255, 255]);
    }

    #[test]
    fn the_sheet_holds_four_pictures() {
        let studio = Studio::new(vec![80; 40 * 30 * 4], 40, 30);
        let (page, w, h) = studio.study_sheet();
        assert_eq!((w, h), (152, 132));
        assert_eq!(page.len(), 152 * 132 * 4);
        assert_eq!(page[0], 255);
        assert_eq!(page[(GUTTER * 152 + GUTTER) * 4], 80);
    }

    #[test]
    fn a_camera_frame_comes_back_in_the_grays_asked_for() {
        let frame: Vec<u8> = (0..64 * 48)
            .flat_map(|i| {
                let v = if i % 64 < 32 { 30 } else { 220 };
                [v, v, v, 255]
            })
            .collect();
        let out = filter_frame(&frame, 64, 48, 2, 0.0, Measure::Luma);
        assert_eq!(out[0], 0);
        assert_eq!(out[40 * 4], 255);
    }

    #[test]
    fn a_photo_of_the_reference_itself_checks_out() {
        let photo = crate::test_image(400, 300);
        let studio = Studio::open(None, Some(photo.clone()), 400, 300);
        let corners = [[0.0, 0.0], [400.0, 0.0], [400.0, 300.0], [0.0, 300.0]];
        let checked = studio.check(&photo, 400, 300, corners);
        assert_eq!((checked.width, checked.height), studio.check_size());
        assert!(checked.comparison.too_light < 0.01);
        assert!(checked.comparison.too_dark < 0.01);
        // A blank sheet is wrong wherever the reference is not white.
        let blank = vec![255; 400 * 300 * 4];
        assert!(studio.check(&blank, 400, 300, corners).comparison.too_light > 0.2);
    }

    #[test]
    fn a_plan_has_a_step_for_each_value_to_be_painted() {
        let studio = Studio::open(None, Some(crate::test_image(400, 300)), 400, 300);
        let (values, _) = studio.plan_step(0, false, 100).unwrap();
        assert!(studio.plan_step(values - 2, false, 100).is_some());
        assert!(studio.plan_step(values - 1, false, 100).is_none());
        assert!(studio.plan_step(values - 1, true, 100).is_some());
    }

    #[test]
    fn a_plan_has_the_edges_chosen() {
        let mut studio = Studio::open(None, Some(crate::test_image(400, 300)), 400, 300);
        let soft = studio.plan_step(0, false, 100).unwrap().1.after;
        let mut settings = studio.settings();
        settings.edges = Edges::Blocky;
        settings.sigma = 8.0;
        studio.set_settings(settings);
        studio.analyse_without_screen();
        assert_ne!(studio.plan_step(0, false, 100).unwrap().1.after, soft);
    }

    #[test]
    fn a_set_redraws_the_reference_and_says_what_it_takes() {
        let studio = Studio::open(None, Some(crate::test_image(400, 300)), 400, 300);
        let grays = |v: &[u8]| {
            v.iter()
                .enumerate()
                .map(|(i, &g)| Candidate {
                    swatch: i as u32,
                    colour: [g; 3],
                })
                .collect()
        };
        let set = MaterialSet {
            candidates: grays(&[40, 110, 180]),
            kind: SetKind::Dry,
            paper: Some(100),
        };
        let seen = studio.materials(&set, 0);
        assert_eq!((seen.width, seen.height), studio.check_size());
        assert_eq!(seen.scale.len(), seen.values);
        assert!(!seen.redrawn.used.is_empty());
        assert!(seen.report().starts_with("{\"values\":"));
        assert!(
            mix_report(&grays(&[0, 255]), None, [128; 3])
                .unwrap()
                .contains("parts")
        );
        assert!(studio.plan_step(0, false, 50).is_some());
        assert_eq!(studio.whites().0.len(), seen.reference.len());
    }

    #[test]
    fn the_paper_aids_cover_the_picture() {
        let studio = Studio::open(None, Some(crate::test_image(400, 300)), 400, 300);
        let (w, h) = studio.check_size();
        let lines = studio.outline_sheet(true, false);
        assert_eq!((lines.width, lines.height), (w * 2, h * 2));
        assert_eq!(studio.edge_map().rgba.len(), w * h * 4);
        assert_eq!(studio.warm_cool().rgba.len(), w * h * 4);
        for i in 0..4 {
            let sketch = studio.sketch(i, 0.75);
            assert_eq!(sketch.rgba.len(), sketch.width * sketch.height * 4);
            let [left, top, cw, ch] = sketch.found;
            assert!(left + cw <= 400.0 && top + ch <= 300.0);
            assert!((cw / ch - 0.75).abs() < 0.02);
        }
    }
}
