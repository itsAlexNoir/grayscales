//! C interface used by the iOS app. See `include/gs.h`.

#[cfg(target_vendor = "apple")]
mod apple {
    use gs_analysis::Measure;
    use gs_brush::Sample;
    use gs_studio::{
        Adjust, GridKind, GridSettings, Screen, Settings, Studio, outline_of, palette_of, view_of,
    };
    use std::ffi::{CStr, c_char, c_void};
    use std::path::Path;
    use std::ptr::null_mut;

    pub struct GsCanvas {
        studio: Studio,
        screen: Screen,
    }

    #[repr(C)]
    pub struct GsSample {
        x: f32,
        y: f32,
        pressure: f32,
        time_ms: f64,
    }

    #[repr(C)]
    pub struct GsSettings {
        view: u32,
        groups: u32,
        fitted: bool,
        sigma: f32,
        lightness: bool,
        outline: u32,
        outline_width: f32,
        palette: u32,
        selected: i32,
        isolate: bool,
        r: u8,
        g: u8,
        b: u8,
        brightness: f32,
        contrast: f32,
        saturation: f32,
        flip: bool,
    }

    #[repr(C)]
    pub struct GsInfo {
        count: u32,
        cuts: [u16; 11],
        colours: [u8; 36],
        histogram: [u32; 256],
    }

    #[repr(C)]
    pub struct GsPick {
        r: u8,
        g: u8,
        b: u8,
        value: u8,
        group: u32,
    }

    #[repr(C)]
    pub struct GsGrid {
        kind: u32,
        cols: u32,
        rows: u32,
        squares: u32,
        r: u8,
        g: u8,
        b: u8,
        opacity: f32,
        width: f32,
        diagonals: bool,
        labels: bool,
        zoom: bool,
        hide: bool,
    }

    #[repr(C)]
    pub struct GsBrush {
        size: f32,
        opacity: f32,
        r: u8,
        g: u8,
        b: u8,
        erase: bool,
    }

    /// # Safety
    /// `layer` must be a CAMetalLayer that outlives the canvas, `rgba` null or
    /// `width * height * 4` bytes, and `folder` null or a C string.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_create(
        layer: *mut c_void,
        surface_width: u32,
        surface_height: u32,
        rgba: *const u8,
        width: u32,
        height: u32,
        folder: *const c_char,
    ) -> *mut GsCanvas {
        if layer.is_null() || width == 0 || height == 0 {
            return null_mut();
        }
        let photo = (!rgba.is_null()).then(|| {
            let len = width as usize * height as usize * 4;
            unsafe { std::slice::from_raw_parts(rgba, len) }.to_vec()
        });
        let folder = (!folder.is_null())
            .then(|| unsafe { CStr::from_ptr(folder) })
            .and_then(|f| f.to_str().ok());
        let mut studio = Studio::open(folder.map(Path::new), photo, width, height);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let target = wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer);
        let Ok(surface) = (unsafe { instance.create_surface_unsafe(target) }) else {
            return null_mut();
        };
        match Screen::new(
            &instance,
            surface,
            surface_width,
            surface_height,
            &mut studio,
        ) {
            Ok(screen) => Box::into_raw(Box::new(GsCanvas { studio, screen })),
            Err(e) => {
                eprintln!("grayscales: {e}");
                null_mut()
            }
        }
    }

    /// # Safety
    /// `folder` must be a C string, `rgba` hold `max_side * max_side * 4` bytes,
    /// and `width` and `height` be writable.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_thumbnail(
        folder: *const c_char,
        max_side: u32,
        rgba: *mut u8,
        width: *mut u32,
        height: *mut u32,
    ) -> bool {
        let Ok(folder) = unsafe { CStr::from_ptr(folder) }.to_str() else {
            return false;
        };
        let Some((pixels, w, h)) = gs_studio::thumbnail(Path::new(folder), max_side) else {
            return false;
        };
        unsafe {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), rgba, pixels.len());
            *width = w;
            *height = h;
        }
        true
    }

    /// # Safety
    /// `canvas` must be null or come from `gs_create`, and not be used again.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_destroy(canvas: *mut GsCanvas) {
        if !canvas.is_null() {
            drop(unsafe { Box::from_raw(canvas) });
        }
    }

    /// Surface pixels to canvas pixels.
    ///
    /// # Safety
    /// `samples` must point to `count` samples, or `count` must be 0.
    unsafe fn convert(canvas: &GsCanvas, samples: *const GsSample, count: usize) -> Vec<Sample> {
        if samples.is_null() || count == 0 {
            return Vec::new();
        }
        let (w, h) = canvas.screen.size();
        let studio = &canvas.studio;
        unsafe { std::slice::from_raw_parts(samples, count) }
            .iter()
            .map(|s| (s, studio.to_canvas([s.x, s.y], (w, h))))
            .map(|(s, [x, y])| Sample {
                x,
                y,
                pressure: (s.pressure >= 0.0).then_some(s.pressure),
                time_ms: s.time_ms,
            })
            .collect()
    }

    // The functions below require a canvas from `gs_create` that has not been
    // destroyed, or null, which they ignore.

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_resize(canvas: *mut GsCanvas, width: u32, height: u32) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.screen.resize(width, height);
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_settings(canvas: *mut GsCanvas, s: GsSettings) {
        let Some(c) = (unsafe { canvas.as_mut() }) else {
            return;
        };
        let new = Settings {
            view: view_of(s.view),
            groups: s.groups as usize,
            fitted: s.fitted,
            sigma: s.sigma,
            measure: if s.lightness {
                Measure::Lightness
            } else {
                Measure::Luma
            },
            outline: outline_of(s.outline),
            outline_width: s.outline_width,
            palette: palette_of(s.palette),
            selected: u32::try_from(s.selected).ok(),
            isolate: s.isolate,
            selection_color: [s.r, s.g, s.b],
            adjust: Adjust {
                brightness: s.brightness,
                contrast: s.contrast,
                saturation: s.saturation,
            },
            flip: s.flip,
        };
        if c.studio.set_settings(new) {
            c.studio.analyse(&mut c.screen.renderer);
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_grid(canvas: *mut GsCanvas, g: GsGrid) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.set_grid(
                GridSettings {
                    kind: match g.kind {
                        1 => GridKind::Divisions,
                        2 => GridKind::Squares,
                        _ => GridKind::Off,
                    },
                    cols: g.cols,
                    rows: g.rows,
                    squares: g.squares,
                    color: [g.r, g.g, g.b],
                    opacity: g.opacity,
                    width: g.width,
                    diagonals: g.diagonals,
                    labels: g.labels,
                    zoom: g.zoom,
                    hide: g.hide,
                }
                .clamped(),
            );
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_focus_at(canvas: *mut GsCanvas, x: f32, y: f32) -> bool {
        let Some(c) = (unsafe { canvas.as_mut() }) else {
            return false;
        };
        let [x, y] = c.studio.to_canvas([x, y], c.screen.size());
        c.studio.focus_at(x, y)
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_focus_step(canvas: *mut GsCanvas, forward: bool) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.focus_step(forward);
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_clear_focus(canvas: *mut GsCanvas) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.clear_focus();
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_brush(canvas: *mut GsCanvas, b: GsBrush) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio
                .set_brush(b.size, b.opacity, [b.r, b.g, b.b], b.erase);
        }
    }

    /// # Safety
    /// See the note above; `samples` must point to `count` samples.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_draw(
        canvas: *mut GsCanvas,
        samples: *const GsSample,
        count: usize,
    ) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            let samples = unsafe { convert(c, samples, count) };
            if !samples.is_empty() {
                c.studio.draw(&c.screen.renderer, &samples);
            }
        }
    }

    /// # Safety
    /// See the note above; `samples` must point to `count` samples.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_predict(
        canvas: *mut GsCanvas,
        samples: *const GsSample,
        count: usize,
    ) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            let samples = unsafe { convert(c, samples, count) };
            c.studio.predict(&c.screen.renderer, &samples);
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_end_stroke(canvas: *mut GsCanvas) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.end_stroke(&c.screen.renderer);
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_cancel_stroke(canvas: *mut GsCanvas) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.cancel_stroke(&c.screen.renderer);
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_undo(canvas: *mut GsCanvas, redo: bool) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.undo(&c.screen.renderer, redo);
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_render(canvas: *mut GsCanvas) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            // A surface that was out of date has been reconfigured; try once more.
            if !c.screen.present(&c.studio) {
                c.screen.present(&c.studio);
            }
        }
    }

    /// # Safety
    /// `canvas` must be null or live, and `info` writable.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_info(canvas: *const GsCanvas, info: *mut GsInfo) {
        let (Some(c), Some(info)) = (unsafe { canvas.as_ref() }, unsafe { info.as_mut() }) else {
            return;
        };
        let cuts = c.studio.cuts();
        info.count = cuts.len().min(11) as u32;
        info.cuts = [0; 11];
        info.cuts.iter_mut().zip(cuts).for_each(|(to, &v)| *to = v);
        info.colours = [0; 36];
        let colours = c.studio.colours();
        info.colours
            .iter_mut()
            .zip(colours.iter().flatten())
            .for_each(|(to, &v)| *to = v);
        info.histogram = *c.studio.histogram();
    }

    /// # Safety
    /// `canvas` must be null or live.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_set_cut(canvas: *mut GsCanvas, index: u32, value: u16) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.set_cut(index as usize, value);
        }
    }

    /// # Safety
    /// `canvas` must be null or live.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_reset_cuts(canvas: *mut GsCanvas) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.reset_cuts();
        }
    }

    /// # Safety
    /// `canvas` must be null or live, and `pick` writable.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_pick(
        canvas: *const GsCanvas,
        x: f32,
        y: f32,
        pick: *mut GsPick,
    ) -> bool {
        let (Some(c), Some(out)) = (unsafe { canvas.as_ref() }, unsafe { pick.as_mut() }) else {
            return false;
        };
        let [x, y] = c.studio.to_canvas([x, y], c.screen.size());
        let Some(found) = c.studio.pick(x, y) else {
            return false;
        };
        let [r, g, b] = found.rgb;
        *out = GsPick {
            r,
            g,
            b,
            value: found.value,
            group: found.group,
        };
        true
    }

    /// # Safety
    /// `canvas` must be null or live.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_set_crop(
        canvas: *mut GsCanvas,
        on: bool,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
    ) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            let size = c.screen.size();
            let at = |p| c.studio.to_canvas(p, size);
            let corners = on.then(|| [at([x0, y0]), at([x1, y1])]);
            c.studio.set_crop(corners);
        }
    }

    /// # Safety
    /// `canvas` must be null or live, and `folder` a C string.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_crop_into(canvas: *const GsCanvas, folder: *const c_char) -> bool {
        let Some(c) = (unsafe { canvas.as_ref() }) else {
            return false;
        };
        unsafe { CStr::from_ptr(folder) }
            .to_str()
            .is_ok_and(|f| c.studio.crop_into(Path::new(f)).unwrap_or(false))
    }

    /// # Safety
    /// `canvas` must be null or live, and `width` and `height` writable.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_image_size(
        canvas: *const GsCanvas,
        width: *mut u32,
        height: *mut u32,
    ) {
        if let Some(c) = unsafe { canvas.as_ref() } {
            unsafe {
                *width = c.studio.width;
                *height = c.studio.height;
            }
        }
    }

    /// # Safety
    /// `canvas` must be null or live, and `width` and `height` writable.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_cell_size(
        canvas: *const GsCanvas,
        width: *mut f32,
        height: *mut f32,
    ) -> bool {
        let Some([w, h]) = (unsafe { canvas.as_ref() }).and_then(|c| c.studio.cell_size()) else {
            return false;
        };
        unsafe {
            *width = w;
            *height = h;
        }
        true
    }

    /// # Safety
    /// `canvas` must be null or live, and `rgba` hold `width * height * 4` bytes.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_export(canvas: *const GsCanvas, rgba: *mut u8) -> bool {
        let Some(c) = (unsafe { canvas.as_ref() }) else {
            return false;
        };
        let Ok(pixels) = c.studio.snapshot(&c.screen.renderer) else {
            return false;
        };
        unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), rgba, pixels.len()) };
        true
    }
}
