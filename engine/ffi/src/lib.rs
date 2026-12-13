//! C interface used by the iOS app. See `include/gs.h`.

#[cfg(target_vendor = "apple")]
mod apple {
    use gs_analysis::Measure;
    use gs_studio::{
        Adjust, Blend, Brush, Candidate, GridKind, GridSettings, Kind, MAX_LAYERS, MaterialSet,
        Pattern, Props, Sample, Screen, SetKind, Settings, Studio, outline_of, palette_of, view_of,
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
        tilt: f32,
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
        fade_reference: f32,
        /// Edge style of the value shapes; view 3 groups by colour.
        edges: u32,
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
        kind: u32,
        pattern: u32,
        smoothing: f32,
        curve: f32,
        mirror_x: bool,
        mirror_y: bool,
        straight: bool,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct GsLayer {
        id: u32,
        visible: bool,
        opacity: f32,
        blend: u32,
        clip: bool,
        locked: bool,
    }

    #[repr(C)]
    pub struct GsLayers {
        count: u32,
        active: u32,
        layers: [GsLayer; MAX_LAYERS],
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

    /// Waits until the study is on disk.
    ///
    /// # Safety
    /// `canvas` must be null or live.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_flush(canvas: *const GsCanvas) {
        if let Some(c) = unsafe { canvas.as_ref() } {
            c.studio.flush();
        }
    }

    /// The test picture, to show what the app does before there is a study.
    ///
    /// # Safety
    /// `rgba` must hold `width * height * 4` bytes.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_sample_picture(width: u32, height: u32, rgba: *mut u8) {
        if rgba.is_null() || width == 0 || height == 0 {
            return;
        }
        let picture = gs_studio::test_image(width, height);
        unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), rgba, picture.len()) };
    }

    /// Writes every study under `studies` into `file`. Returns how many, or -1.
    /// Pass the open canvas, or null, so that its latest paint is included.
    ///
    /// # Safety
    /// `canvas` must be null or live, and the paths C strings.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_backup(
        canvas: *const GsCanvas,
        studies: *const c_char,
        file: *const c_char,
    ) -> i32 {
        if let Some(c) = unsafe { canvas.as_ref() } {
            c.studio.flush();
        }
        let (Ok(studies), Ok(file)) = (
            unsafe { CStr::from_ptr(studies) }.to_str(),
            unsafe { CStr::from_ptr(file) }.to_str(),
        ) else {
            return -1;
        };
        gs_studio::backup(Path::new(studies), Path::new(file)).map_or(-1, |n| n as i32)
    }

    /// Adds the studies in `file` that are not there yet. Returns how many, or
    /// -1 for a file that is not a whole backup.
    ///
    /// # Safety
    /// The paths must be C strings.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_restore(file: *const c_char, studies: *const c_char) -> i32 {
        let (Ok(file), Ok(studies)) = (
            unsafe { CStr::from_ptr(file) }.to_str(),
            unsafe { CStr::from_ptr(studies) }.to_str(),
        ) else {
            return -1;
        };
        gs_studio::restore(Path::new(file), Path::new(studies)).map_or(-1, |n| n as i32)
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
                tilt: s.tilt,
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
            fade_reference: s.fade_reference,
            edges: gs_studio::edges_of(s.edges),
            by_colour: s.view == 3,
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

    /// The layers, bottom first.
    ///
    /// # Safety
    /// `canvas` must be null or live, and `out` writable.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_layers(canvas: *const GsCanvas, out: *mut GsLayers) {
        let (Some(c), Some(out)) = (unsafe { canvas.as_ref() }, unsafe { out.as_mut() }) else {
            return;
        };
        let mut layers = [GsLayer::default(); MAX_LAYERS];
        for (slot, layer) in layers.iter_mut().zip(c.studio.doc.layers()) {
            let p = layer.props;
            *slot = GsLayer {
                id: layer.id,
                visible: p.visible,
                opacity: p.opacity,
                blend: p.blend as u32,
                clip: p.clip,
                locked: p.locked,
            };
        }
        *out = GsLayers {
            count: c.studio.doc.layers().len() as u32,
            active: c.studio.active_layer(),
            layers,
        };
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_layer_action(canvas: *mut GsCanvas, action: u32) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.layer_action(&mut c.screen.renderer, action);
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_select_layer(canvas: *mut GsCanvas, id: u32) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.select_layer(id);
        }
    }

    /// Changes the looks and lock of the active layer; `layer.id` is ignored.
    ///
    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_layer_props(canvas: *mut GsCanvas, layer: GsLayer) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.set_layer_props(Props {
                visible: layer.visible,
                opacity: layer.opacity,
                blend: Blend::of(layer.blend),
                clip: layer.clip,
                locked: layer.locked,
            });
        }
    }

    /// Puts another picture under the drawing.
    ///
    /// # Safety
    /// See the note above; `rgba` must hold `width * height * 4` bytes.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_replace_reference(
        canvas: *mut GsCanvas,
        rgba: *const u8,
        width: u32,
        height: u32,
    ) {
        let Some(c) = (unsafe { canvas.as_mut() }) else {
            return;
        };
        if !rgba.is_null() {
            let len = width as usize * height as usize * 4;
            let photo = unsafe { std::slice::from_raw_parts(rgba, len) };
            c.studio
                .replace_reference(&mut c.screen.renderer, photo, width, height);
        }
    }

    /// Extends the outline of a selection.
    ///
    /// # Safety
    /// See the note above; `samples` must point to `count` samples.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_trace_selection(
        canvas: *mut GsCanvas,
        samples: *const GsSample,
        count: usize,
    ) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            let points: Vec<_> = unsafe { convert(c, samples, count) }
                .iter()
                .map(|s| [s.x, s.y])
                .collect();
            c.studio.trace_selection(&c.screen.renderer, &points);
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_lift_selection(canvas: *mut GsCanvas) -> bool {
        unsafe { canvas.as_mut() }.is_some_and(|c| c.studio.lift_selection(&c.screen.renderer))
    }

    /// Drags the lifted paint and sets its size and angle. Surface pixels.
    ///
    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_drag_selection(
        canvas: *mut GsCanvas,
        from_x: f32,
        from_y: f32,
        to_x: f32,
        to_y: f32,
        scale: f32,
        turn: f32,
    ) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            let size = c.screen.size();
            let from = c.studio.to_canvas([from_x, from_y], size);
            let to = c.studio.to_canvas([to_x, to_y], size);
            c.studio
                .drag_selection(&c.screen.renderer, from, to, scale, turn);
        }
    }

    /// 0 keeps the lifted paint where it is, 1 deletes it, 2 puts it back.
    ///
    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_finish_selection(canvas: *mut GsCanvas, how: u32) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio
                .finish_selection(&c.screen.renderer, gs_studio::Finish::of(how));
        }
    }

    /// 0 with no selection, 1 while outlining, 2 with paint lifted.
    ///
    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_selection_state(canvas: *const GsCanvas) -> u32 {
        unsafe { canvas.as_ref() }.map_or(0, |c| c.studio.selection_state())
    }

    /// Fills the closed area at a surface point with the brush's colour.
    ///
    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_fill(canvas: *mut GsCanvas, x: f32, y: f32) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            let size = c.screen.size();
            let [x, y] = c.studio.to_canvas([x, y], size);
            c.studio.fill(&c.screen.renderer, x, y);
        }
    }

    /// Writes the study as a layered Photoshop file.
    ///
    /// # Safety
    /// See the note above; `path` must be a C string.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_export_psd(canvas: *const GsCanvas, path: *const c_char) -> bool {
        let Some(c) = (unsafe { canvas.as_ref() }) else {
            return false;
        };
        if path.is_null() {
            return false;
        }
        let path = unsafe { std::ffi::CStr::from_ptr(path) };
        path.to_str()
            .is_ok_and(|path| std::fs::write(path, c.studio.psd()).is_ok())
    }

    /// Moves the view with two fingers, in surface pixels.
    ///
    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_navigate(
        canvas: *mut GsCanvas,
        from_x: f32,
        from_y: f32,
        to_x: f32,
        to_y: f32,
        zoom: f32,
        turn: f32,
    ) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            let size = c.screen.size();
            c.studio
                .navigate(size, [from_x, from_y], [to_x, to_y], zoom, turn);
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_settle(canvas: *mut GsCanvas) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            let size = c.screen.size();
            c.studio.settle(size);
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_reset_view(canvas: *mut GsCanvas) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.reset_camera();
        }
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
            let brush = Brush {
                kind: Kind::of(b.kind),
                pattern: Pattern::of(b.pattern),
                size: b.size,
                opacity: b.opacity,
                color: [b.r, b.g, b.b],
                smoothing: b.smoothing,
                curve: b.curve,
                erase: b.erase,
                mirror: [b.mirror_x, b.mirror_y],
                ..Brush::default()
            };
            c.studio.set_brush(brush, b.straight);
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
            c.studio.undo(&mut c.screen.renderer, redo);
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_trim_memory(canvas: *mut GsCanvas) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.trim_memory();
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

    /// Treats what lies outside a subject mask: `mask` holds one byte for each
    /// of `width * height`, over the whole canvas. Mode 0 keeps the background,
    /// 1 whitens it, 2 blurs it.
    ///
    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_set_subject(
        canvas: *mut GsCanvas,
        mask: *const u8,
        width: u32,
        height: u32,
        mode: u32,
    ) {
        let Some(c) = (unsafe { canvas.as_mut() }) else {
            return;
        };
        if !mask.is_null() {
            let len = width as usize * height as usize;
            let mask = unsafe { std::slice::from_raw_parts(mask, len) };
            c.studio.set_subject(
                &mut c.screen.renderer,
                mask,
                width,
                height,
                gs_studio::Background::of(mode),
            );
        }
    }

    /// Keeps only what is near tapped points; this adds one, in surface
    /// pixels, with `radius` in canvas pixels.
    ///
    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_add_focus_point(
        canvas: *mut GsCanvas,
        x: f32,
        y: f32,
        radius: f32,
        mode: u32,
    ) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            let size = c.screen.size();
            let point = c.studio.to_canvas([x, y], size);
            c.studio.add_focus_point(
                &mut c.screen.renderer,
                point,
                radius,
                gs_studio::Background::of(mode),
            );
        }
    }

    /// # Safety
    /// See the note above.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_clear_background(canvas: *mut GsCanvas) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.clear_background(&mut c.screen.renderer);
        }
    }

    /// The photo as imported, `width * height * 4` bytes of RGBA.
    ///
    /// # Safety
    /// `canvas` must be null or live, and `rgba` large enough.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_photo(canvas: *const GsCanvas, rgba: *mut u8) -> bool {
        let Some(c) = (unsafe { canvas.as_ref() }) else {
            return false;
        };
        let photo = c.studio.original();
        unsafe { std::ptr::copy_nonoverlapping(photo.as_ptr(), rgba, photo.len()) };
        true
    }

    /// The size of the study sheet, and its pixels if `rgba` is not null.
    ///
    /// # Safety
    /// `canvas` must be null or live, `width` and `height` writable, and `rgba`
    /// null or large enough for the size reported.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_study_sheet(
        canvas: *const GsCanvas,
        width: *mut u32,
        height: *mut u32,
        rgba: *mut u8,
    ) {
        let Some(c) = (unsafe { canvas.as_ref() }) else {
            return;
        };
        let (page, w, h) = c.studio.study_sheet();
        unsafe {
            *width = w;
            *height = h;
            if !rgba.is_null() {
                std::ptr::copy_nonoverlapping(page.as_ptr(), rgba, page.len());
            }
        }
    }

    /// Writes a camera frame in values to `out`. Needs no canvas.
    ///
    /// # Safety
    /// `rgba` and `out` must hold `width * height * 4` bytes.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_filter_frame(
        rgba: *const u8,
        width: u32,
        height: u32,
        groups: u32,
        simplify: f32,
        lightness: bool,
        out: *mut u8,
    ) {
        if rgba.is_null() || out.is_null() || width == 0 || height == 0 {
            return;
        }
        let len = width as usize * height as usize * 4;
        let frame = unsafe { std::slice::from_raw_parts(rgba, len) };
        let measure = if lightness {
            Measure::Lightness
        } else {
            Measure::Luma
        };
        let shown = gs_studio::filter_frame(
            frame,
            width as usize,
            height as usize,
            groups as usize,
            simplify,
            measure,
        );
        unsafe { std::ptr::copy_nonoverlapping(shown.as_ptr(), out, len) };
    }

    /// The size of each picture `gs_check` writes.
    ///
    /// # Safety
    /// `canvas` must be null or live, and `width` and `height` writable.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_check_size(
        canvas: *const GsCanvas,
        width: *mut u32,
        height: *mut u32,
    ) {
        if let Some(c) = unsafe { canvas.as_ref() } {
            let (w, h) = c.studio.check_size();
            unsafe {
                *width = w as u32;
                *height = h as u32;
            }
        }
    }

    /// Compares a photo of the painting with the reference. Writes four RGBA
    /// pictures one after another: the photo straightened, the reference in
    /// values, the painting in values, and where they differ. `shares` receives
    /// how much of the picture is too light and too dark, 0 to 1.
    ///
    /// # Safety
    /// `canvas` must be live, `work` hold `width * height` RGBA pixels,
    /// `corners` hold eight floats (x and y from top left, clockwise), `out`
    /// four pictures of the size `gs_check_size` gives, and `shares` two floats.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_check(
        canvas: *const GsCanvas,
        work: *const u8,
        width: u32,
        height: u32,
        corners: *const f32,
        out: *mut u8,
        shares: *mut f32,
    ) -> bool {
        let Some(c) = (unsafe { canvas.as_ref() }) else {
            return false;
        };
        if work.is_null()
            || corners.is_null()
            || out.is_null()
            || shares.is_null()
            || width == 0
            || height == 0
        {
            return false;
        }
        let (width, height) = (width as usize, height as usize);
        let work = unsafe { std::slice::from_raw_parts(work, width * height * 4) };
        let corners = unsafe { std::slice::from_raw_parts(corners, 8) };
        let corners = std::array::from_fn(|i| [corners[i * 2], corners[i * 2 + 1]]);
        let checked = c.studio.check(work, width, height, corners);
        let pictures = [
            &checked.straightened,
            &checked.comparison.reference,
            &checked.comparison.work,
            &checked.comparison.difference,
        ];
        let len = checked.width * checked.height * 4;
        for (i, picture) in pictures.iter().enumerate() {
            unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), out.add(i * len), len) };
        }
        unsafe {
            *shares = checked.comparison.too_light;
            *shares.add(1) = checked.comparison.too_dark;
        }
        true
    }

    /// Writes step `step` of the painting plan: two RGBA pictures of the size
    /// `gs_check_size` gives, the sheet with what to paint now and the sheet
    /// after it, and in `tone` the gray it lays down. Returns the number of values
    /// in the plan, or 0 past the end.
    ///
    /// # Safety
    /// `canvas` must be null or live, `out` hold two such pictures and `tone`
    /// be writable.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_plan_step(
        canvas: *const GsCanvas,
        step: u32,
        dark_first: bool,
        paper: u32,
        out: *mut u8,
        tone: *mut u8,
        chalk: *mut bool,
    ) -> u32 {
        let Some(c) = (unsafe { canvas.as_ref() }) else {
            return 0;
        };
        if out.is_null() || tone.is_null() || chalk.is_null() {
            return 0;
        }
        let paper = paper.min(100) as u8;
        let Some((values, plan)) = c.studio.plan_step(step as usize, dark_first, paper) else {
            return 0;
        };
        let len = plan.now.len();
        unsafe {
            std::ptr::copy_nonoverlapping(plan.now.as_ptr(), out, len);
            std::ptr::copy_nonoverlapping(plan.after.as_ptr(), out.add(len), len);
            *tone = plan.tone;
            *chalk = plan.chalk;
        }
        values as u32
    }

    /// Writes the picture of the white to keep, of the size `gs_check_size`
    /// gives. Returns the number of small highlights ringed, or -1.
    ///
    /// # Safety
    /// `canvas` must be null or live, and `out` hold such a picture.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_whites(canvas: *const GsCanvas, out: *mut u8) -> i32 {
        let Some(c) = (unsafe { canvas.as_ref() }) else {
            return -1;
        };
        if out.is_null() {
            return -1;
        }
        let (picture, count) = c.studio.whites();
        unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), out, picture.len()) };
        count as i32
    }

    /// One of the pictures for working on paper. `kind` 0: edges; 1: warm and
    /// cool; 2: outlines to transfer (`a` pale, `b` mirrored); 3: value sketch
    /// number `a` of a crop of shape `aspect` (0 the picture's own). Pass no
    /// `rgba` to learn the size. `found` receives four numbers: the shares warm
    /// and cool, or the sketch's crop as left, top, width, height.
    ///
    /// # Safety
    /// `canvas` must be null or live, `width` and `height` writable, `found`
    /// hold four floats and `rgba` be null or large enough.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_paper_picture(
        canvas: *const GsCanvas,
        kind: u32,
        a: u32,
        b: u32,
        aspect: f32,
        width: *mut u32,
        height: *mut u32,
        found: *mut f32,
        rgba: *mut u8,
    ) {
        let Some(c) = (unsafe { canvas.as_ref() }) else {
            return;
        };
        if width.is_null() || height.is_null() || found.is_null() {
            return;
        }
        let picture = match kind {
            0 => c.studio.edge_map(),
            1 => c.studio.warm_cool(),
            2 => c.studio.outline_sheet(a != 0, b != 0),
            _ => c.studio.sketch(a as usize, aspect),
        };
        unsafe {
            *width = picture.width as u32;
            *height = picture.height as u32;
            std::ptr::copy_nonoverlapping(picture.found.as_ptr(), found, 4);
            if !rgba.is_null() {
                std::ptr::copy_nonoverlapping(picture.rgba.as_ptr(), rgba, picture.rgba.len());
            }
        }
    }

    /// Grid squares of `cell` cm on a drawing `width` x `height` cm; all 0 to
    /// count squares again.
    ///
    /// # Safety
    /// `canvas` must be null or live.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_set_real_cell(
        canvas: *mut GsCanvas,
        cell: f32,
        width: f32,
        height: f32,
    ) {
        if let Some(c) = unsafe { canvas.as_mut() } {
            c.studio.set_real_cell(cell, width, height);
        }
    }

    /// Writes a part of the canvas, paint included, as a new study in `folder`.
    ///
    /// # Safety
    /// `canvas` must be null or live and `folder` a C string.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_cut_into(
        canvas: *const GsCanvas,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        folder: *const c_char,
    ) -> bool {
        let Some(c) = (unsafe { canvas.as_ref() }) else {
            return false;
        };
        let Ok(folder) = unsafe { CStr::from_ptr(folder) }.to_str() else {
            return false;
        };
        let rect = [left, top, left + width, top + height];
        c.studio.cut_into(rect, Path::new(folder)).unwrap_or(false)
    }

    /// The A4 pages a drawing of this size in cm takes to transfer.
    ///
    /// # Safety
    /// The three pointers must be writable.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_transfer_pages(
        width: f32,
        height: f32,
        columns: *mut u32,
        rows: *mut u32,
        landscape: *mut bool,
    ) {
        if columns.is_null() || rows.is_null() || landscape.is_null() {
            return;
        }
        let (turned, c, r) = gs_studio::transfer_pages(width, height);
        unsafe {
            *columns = c;
            *rows = r;
            *landscape = turned;
        }
    }

    /// `n` colours of three bytes, with the swatch each belongs to.
    ///
    /// # Safety
    /// `colours` must hold `3 * n` bytes and `swatches` `n` numbers.
    unsafe fn candidates(colours: *const u8, swatches: *const u32, n: u32) -> Vec<Candidate> {
        if colours.is_null() || swatches.is_null() {
            return Vec::new();
        }
        let colours = unsafe { std::slice::from_raw_parts(colours, n as usize * 3) };
        let swatches = unsafe { std::slice::from_raw_parts(swatches, n as usize) };
        colours
            .as_chunks::<3>()
            .0
            .iter()
            .zip(swatches)
            .map(|(&colour, &swatch)| Candidate { swatch, colour })
            .collect()
    }

    /// Writes `text` and a final zero, if `capacity` bytes are enough.
    ///
    /// # Safety
    /// `out` must hold `capacity` bytes.
    unsafe fn write_text(text: &str, out: *mut u8, capacity: u32) -> bool {
        if out.is_null() || text.len() >= capacity as usize {
            return false;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(text.as_ptr(), out, text.len());
            *out.add(text.len()) = 0;
        }
        true
    }

    /// The reference seen through a set of materials. `kind` is 0 markers,
    /// 1 pencils or charcoal, 2 opaque paint, 3 watercolour; `paper` its tone
    /// as a percentage of white, or -1 if it may not stay bare; `limit` the most
    /// swatches to use, or 0. Writes the reference and the redrawn picture, each
    /// of the size `gs_check_size` gives, and the report as JSON.
    ///
    /// # Safety
    /// `canvas` must be null or live, the set as `candidates` requires, `out`
    /// hold two pictures and `report` `capacity` bytes.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_materials(
        canvas: *const GsCanvas,
        colours: *const u8,
        swatches: *const u32,
        n: u32,
        kind: u32,
        paper: i32,
        limit: u32,
        out: *mut u8,
        report: *mut u8,
        capacity: u32,
    ) -> bool {
        let Some(c) = (unsafe { canvas.as_ref() }) else {
            return false;
        };
        if out.is_null() {
            return false;
        }
        let set = MaterialSet {
            candidates: unsafe { candidates(colours, swatches, n) },
            kind: SetKind::of(kind),
            paper: (paper >= 0).then(|| paper.min(100) as u8),
        };
        let seen = c.studio.materials(&set, limit as usize);
        let len = seen.reference.len();
        unsafe {
            std::ptr::copy_nonoverlapping(seen.reference.as_ptr(), out, len);
            std::ptr::copy_nonoverlapping(seen.redrawn.rgba.as_ptr(), out.add(len), len);
            write_text(&seen.report(), report, capacity)
        }
    }

    /// How to mix a colour from paints, as JSON. `water` is the paper's tone for
    /// paints thinned with water, or -1. Needs no canvas.
    ///
    /// # Safety
    /// The paints as `candidates` requires, and `report` of `capacity` bytes.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_mix(
        colours: *const u8,
        swatches: *const u32,
        n: u32,
        water: i32,
        r: u8,
        g: u8,
        b: u8,
        report: *mut u8,
        capacity: u32,
    ) -> bool {
        let paints = unsafe { candidates(colours, swatches, n) };
        let water = (water >= 0).then(|| water.min(100) as u8);
        match gs_studio::mix_report(&paints, water, [r, g, b]) {
            Some(text) => unsafe { write_text(&text, report, capacity) },
            None => false,
        }
    }

    /// The colour of a swatch at a point of a photo, corrected by the white
    /// paper at another unless `white_x` is negative.
    ///
    /// # Safety
    /// `rgba` must hold `width * height * 4` bytes and `out` three.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_swatch_colour(
        rgba: *const u8,
        width: u32,
        height: u32,
        x: f32,
        y: f32,
        white_x: f32,
        white_y: f32,
        out: *mut u8,
    ) {
        if rgba.is_null() || out.is_null() || width == 0 || height == 0 {
            return;
        }
        let (width, height) = (width as usize, height as usize);
        let picture = unsafe { std::slice::from_raw_parts(rgba, width * height * 4) };
        let white = (white_x >= 0.0).then_some([white_x, white_y]);
        let colour = gs_studio::swatch_colour(picture, width, height, [x, y], white);
        unsafe { std::ptr::copy_nonoverlapping(colour.as_ptr(), out, 3) };
    }

    /// The tone of a sheet photographed with white paper beside it, as a
    /// percentage of white, or 100.
    ///
    /// # Safety
    /// `rgba` must hold `width * height * 4` bytes.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn gs_paper_tone(rgba: *const u8, width: u32, height: u32) -> u32 {
        if rgba.is_null() || width == 0 || height == 0 {
            return 100;
        }
        let (width, height) = (width as usize, height as usize);
        let picture = unsafe { std::slice::from_raw_parts(rgba, width * height * 4) };
        gs_studio::paper_tone(picture, width, height) as u32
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
