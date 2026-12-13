//! JNI interface used by the Android app's `Engine` object.
//! Call everything from one thread.

#![cfg(target_os = "android")]

use gs_analysis::Measure;
use gs_studio::{
    Adjust, Blend, Brush, Candidate, GridKind, GridSettings, Kind, MaterialSet, Pattern, Props,
    Sample, Screen, SetKind, Settings, Studio, outline_of, palette_of, view_of,
};
use jni::JNIEnv;
use jni::objects::{JByteArray, JDoubleArray, JFloatArray, JIntArray, JObject, JString};
use jni::sys::{jboolean, jfloat, jfloatArray, jint, jintArray, jlong, jstring};
use ndk::native_window::NativeWindow;
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
};
use std::path::{Path, PathBuf};

/// The document lives as long as the app's session. The screen comes and goes
/// with the Android surface, which is destroyed whenever the app is hidden.
struct Canvas {
    studio: Studio,
    // Declared before `window`: the GPU surface must be dropped first.
    screen: Option<Screen>,
    window: Option<NativeWindow>,
}

/// # Safety
/// `handle` must be 0 or come from `create` and not have been destroyed.
unsafe fn canvas<'a>(handle: jlong) -> Option<&'a mut Canvas> {
    unsafe { (handle as *mut Canvas).as_mut() }
}

/// Runs `f` when there is a surface to draw on.
fn on_screen(handle: jlong, f: impl FnOnce(&mut Studio, &mut Screen)) {
    // SAFETY: Kotlin passes only live handles, or 0.
    if let Some(c) = unsafe { canvas(handle) }
        && let Some(screen) = &mut c.screen
    {
        f(&mut c.studio, screen);
    }
}

fn attach(c: &mut Canvas, window: NativeWindow, width: u32, height: u32) -> Option<()> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let target = wgpu::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: Some(RawDisplayHandle::Android(AndroidDisplayHandle::new())),
        raw_window_handle: RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(
            window.ptr().cast(),
        )),
    };
    // SAFETY: the window is kept in the canvas for as long as the surface.
    let surface = unsafe { instance.create_surface_unsafe(target) }.ok()?;
    c.screen = Screen::new(&instance, surface, width, height, &mut c.studio).ok();
    c.window = Some(window);
    c.screen.as_ref().map(|_| ())
}

/// `rgba` is width*height*4 bytes and starts a new study; null resumes the one
/// in `folder`, or shows a test picture.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_create<'l>(
    mut env: JNIEnv<'l>,
    _: JObject<'l>,
    rgba: JByteArray<'l>,
    width: jint,
    height: jint,
    folder: JString<'l>,
) -> jlong {
    let (width, height) = (width.max(1) as u32, height.max(1) as u32);
    let photo = if rgba.is_null() {
        None
    } else {
        match env.convert_byte_array(&rgba) {
            Ok(bytes) if bytes.len() == (width * height * 4) as usize => Some(bytes),
            _ => return 0,
        }
    };
    let folder = env
        .get_string(&folder)
        .ok()
        .map(|f| PathBuf::from(String::from(f)));
    Box::into_raw(Box::new(Canvas {
        studio: Studio::open(folder.as_deref(), photo, width, height),
        screen: None,
        window: None,
    })) as jlong
}

/// A small picture of the study in `folder` as width, height and then ARGB
/// pixels, or null. Touches no canvas, so any thread may call it.
/// How many studies were written into `file`, or -1. A `handle` of 0 is none.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_backup<'l>(
    mut env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    studies: JString<'l>,
    file: JString<'l>,
) -> jint {
    let (Ok(studies), Ok(file)) = (
        env.get_string(&studies).map(String::from),
        env.get_string(&file).map(String::from),
    ) else {
        return -1;
    };
    on_screen(handle, |studio, _| studio.flush());
    gs_studio::backup(Path::new(&studies), Path::new(&file)).map_or(-1, |n| n as jint)
}

/// How many studies came back from `file`, or -1.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_restore<'l>(
    mut env: JNIEnv<'l>,
    _: JObject<'l>,
    file: JString<'l>,
    studies: JString<'l>,
) -> jint {
    let (Ok(file), Ok(studies)) = (
        env.get_string(&file).map(String::from),
        env.get_string(&studies).map(String::from),
    ) else {
        return -1;
    };
    gs_studio::restore(Path::new(&file), Path::new(&studies)).map_or(-1, |n| n as jint)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_thumbnail<'l>(
    mut env: JNIEnv<'l>,
    _: JObject<'l>,
    folder: JString<'l>,
    max_side: jint,
) -> jintArray {
    let none = std::ptr::null_mut();
    let Ok(folder) = env.get_string(&folder).map(String::from) else {
        return none;
    };
    let Some((rgba, width, height)) =
        gs_studio::thumbnail(Path::new(&folder), max_side.max(1) as u32)
    else {
        return none;
    };
    let mut out = vec![width as jint, height as jint];
    out.extend(argb(&rgba));
    int_array(&env, &out)
}

/// Waits until the study is on disk.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_flush(_: JNIEnv, _: JObject, handle: jlong) {
    on_screen(handle, |studio, _| studio.flush());
}

/// The test picture as width, height and then ARGB pixels.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_samplePicture<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    width: jint,
    height: jint,
) -> jintArray {
    let (w, h) = (width.clamp(1, 2048), height.clamp(1, 2048));
    let mut out = vec![w, h];
    out.extend(argb(&gs_studio::test_image(w as u32, h as u32)));
    int_array(&env, &out)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_destroy(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
) {
    if handle != 0 {
        // SAFETY: from `create`, and Kotlin forgets the handle afterwards.
        drop(unsafe { Box::from_raw(handle as *mut Canvas) });
    }
}

/// False if the GPU cannot draw to the surface.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_attach<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    surface: JObject<'l>,
    width: jint,
    height: jint,
) -> jboolean {
    // SAFETY: a live handle, and `surface` is an android.view.Surface.
    let (Some(c), Some(window)) = (unsafe { canvas(handle) }, unsafe {
        NativeWindow::from_surface(env.get_native_interface().cast(), surface.as_raw().cast())
    }) else {
        return 0;
    };
    let (width, height) = (width.max(1) as u32, height.max(1) as u32);
    match &mut c.screen {
        Some(screen) => {
            screen.resize(width, height);
            1
        }
        None => attach(c, window, width, height).is_some() as jboolean,
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_detach(_: JNIEnv, _: JObject, handle: jlong) {
    // SAFETY: a live handle, or 0.
    if let Some(c) = unsafe { canvas(handle) } {
        if let Some(screen) = &c.screen {
            c.studio.cancel_stroke(&screen.renderer);
        }
        c.screen = None;
        c.window = None;
    }
}

/// The values are, in order: view, groups, fitted, sigma, lightness, outline,
/// outline width, palette, selected group, isolate, selection colour,
/// brightness, contrast, saturation, flip, reference fade.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_settings<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    values: JFloatArray<'l>,
) {
    let mut v = [0.0; 17];
    if env.get_float_array_region(&values, 0, &mut v).is_err() {
        return;
    }
    let [
        view,
        groups,
        fitted,
        sigma,
        lightness,
        outline,
        outline_width,
        palette,
        selected,
        isolate,
        color,
        brightness,
        contrast,
        saturation,
        flip,
        fade_reference,
        edges,
    ] = v;
    let [_, r, g, b] = (color as u32).to_be_bytes();
    let new = Settings {
        view: view_of(view as u32),
        groups: groups as usize,
        fitted: fitted != 0.0,
        sigma,
        measure: if lightness != 0.0 {
            Measure::Lightness
        } else {
            Measure::Luma
        },
        outline: outline_of(outline as u32),
        outline_width,
        palette: palette_of(palette as u32),
        selected: (selected >= 0.0).then_some(selected as u32),
        isolate: isolate != 0.0,
        selection_color: [r, g, b],
        adjust: Adjust {
            brightness,
            contrast,
            saturation,
        },
        flip: flip != 0.0,
        fade_reference,
        edges: gs_studio::edges_of(edges as u32),
        by_colour: view as u32 == 3,
    };
    // SAFETY: a live handle, or 0.
    let Some(c) = (unsafe { canvas(handle) }) else {
        return;
    };
    // Without a screen, attaching one analyses anyway.
    if c.studio.set_settings(new) {
        match &mut c.screen {
            Some(screen) => c.studio.analyse(&mut screen.renderer),
            // The step plan reads the values while the canvas is covered.
            None => c.studio.analyse_without_screen(),
        }
    }
}

fn int_array(env: &JNIEnv, values: &[jint]) -> jintArray {
    let Ok(array) = env.new_int_array(values.len() as jint) else {
        return std::ptr::null_mut();
    };
    match env.set_int_array_region(&array, 0, values) {
        Ok(()) => array.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn packed([r, g, b]: [u8; 3]) -> jint {
    i32::from_be_bytes([0, r, g, b])
}

/// The number of borders, 11 borders, 12 group colours and 256 histogram bins.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_info(
    env: JNIEnv,
    _: JObject,
    handle: jlong,
) -> jintArray {
    // SAFETY: a live handle, or 0.
    let Some(c) = (unsafe { canvas(handle) }) else {
        return std::ptr::null_mut();
    };
    let cuts = c.studio.cuts();
    let colours = c.studio.colours();
    let mut out = vec![0; 1 + 11 + 12 + 256];
    out[0] = cuts.len().min(11) as jint;
    out[1..12]
        .iter_mut()
        .zip(cuts)
        .for_each(|(to, &v)| *to = v as jint);
    out[12..24]
        .iter_mut()
        .zip(&colours)
        .for_each(|(to, &v)| *to = packed(v));
    out[24..]
        .iter_mut()
        .zip(c.studio.histogram())
        .for_each(|(to, &v)| *to = v as jint);
    int_array(&env, &out)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_setCut(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    index: jint,
    value: jint,
) {
    // SAFETY: a live handle, or 0.
    if let Some(c) = unsafe { canvas(handle) } {
        c.studio
            .set_cut(index.max(0) as usize, value.clamp(0, 255) as u16);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_resetCuts(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
) {
    // SAFETY: a live handle, or 0.
    if let Some(c) = unsafe { canvas(handle) } {
        c.studio.reset_cuts();
    }
}

/// Colour, value and group at a point in surface pixels, or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_pick(
    env: JNIEnv,
    _: JObject,
    handle: jlong,
    x: jfloat,
    y: jfloat,
) -> jintArray {
    let mut found = None;
    on_screen(handle, |studio, screen| {
        let [x, y] = studio.to_canvas([x, y], screen.size());
        found = studio.pick(x, y);
    });
    match found {
        Some(p) => int_array(&env, &[packed(p.rgb), p.value as jint, p.group as jint]),
        None => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_setCrop(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    on: jboolean,
    x0: jfloat,
    y0: jfloat,
    x1: jfloat,
    y1: jfloat,
) {
    on_screen(handle, |studio, screen| {
        let size = screen.size();
        let corners = (on != 0).then(|| {
            [
                studio.to_canvas([x0, y0], size),
                studio.to_canvas([x1, y1], size),
            ]
        });
        studio.set_crop(corners);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_cropInto<'l>(
    mut env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    folder: JString<'l>,
) -> jboolean {
    let Ok(folder) = env.get_string(&folder).map(String::from) else {
        return 0;
    };
    // SAFETY: a live handle, or 0.
    let done = unsafe { canvas(handle) }
        .is_some_and(|c| c.studio.crop_into(Path::new(&folder)).unwrap_or(false));
    done as jboolean
}

/// Grid cell width and height in image pixels, or null without a grid.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_cellSize(
    env: JNIEnv,
    _: JObject,
    handle: jlong,
) -> jfloatArray {
    let none = std::ptr::null_mut();
    // SAFETY: a live handle, or 0.
    let Some(size) = (unsafe { canvas(handle) }).and_then(|c| c.studio.cell_size()) else {
        return none;
    };
    let Ok(array) = env.new_float_array(2) else {
        return none;
    };
    match env.set_float_array_region(&array, 0, &size) {
        Ok(()) => array.into_raw(),
        Err(_) => none,
    }
}

/// The picture as shown, at full size: width, height and ARGB pixels, or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_export(
    env: JNIEnv,
    _: JObject,
    handle: jlong,
) -> jintArray {
    let mut out = None;
    on_screen(handle, |studio, screen| {
        if let Ok(rgba) = studio.snapshot(&screen.renderer) {
            let mut all = vec![studio.width as jint, studio.height as jint];
            all.extend(argb(&rgba));
            out = Some(all);
        }
    });
    out.map_or(std::ptr::null_mut(), |v| int_array(&env, &v))
}

fn argb(rgba: &[u8]) -> impl Iterator<Item = jint> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, a]| i32::from_be_bytes([a, r, g, b]))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_grid(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    kind: jint,
    cols: jint,
    rows: jint,
    squares: jint,
    color: jint,
    opacity: jfloat,
    width: jfloat,
    diagonals: jboolean,
    labels: jboolean,
    zoom: jboolean,
    hide: jboolean,
) {
    let [_, r, g, b] = (color as u32).to_be_bytes();
    // SAFETY: a live handle, or 0.
    if let Some(c) = unsafe { canvas(handle) } {
        c.studio.set_grid(
            GridSettings {
                kind: match kind {
                    1 => GridKind::Divisions,
                    2 => GridKind::Squares,
                    _ => GridKind::Off,
                },
                cols: cols.max(0) as u32,
                rows: rows.max(0) as u32,
                squares: squares.max(0) as u32,
                color: [r, g, b],
                opacity,
                width,
                diagonals: diagonals != 0,
                labels: labels != 0,
                zoom: zoom != 0,
                hide: hide != 0,
            }
            .clamped(),
        );
    }
}

/// The values are, in order: size, opacity, colour, erase, kind, pattern,
/// smoothing, pressure curve, mirror across, mirror down, straight lines.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_brush<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    values: JFloatArray<'l>,
) {
    let mut v = [0.0; 11];
    if env.get_float_array_region(&values, 0, &mut v).is_err() {
        return;
    }
    let [
        size,
        opacity,
        color,
        erase,
        kind,
        pattern,
        smoothing,
        curve,
        across,
        down,
        straight,
    ] = v;
    let [_, r, g, b] = (color as u32).to_be_bytes();
    let brush = Brush {
        kind: Kind::of(kind as u32),
        pattern: Pattern::of(pattern as u32),
        size,
        opacity,
        color: [r, g, b],
        smoothing,
        curve,
        erase: erase != 0.0,
        mirror: [across != 0.0, down != 0.0],
        ..Brush::default()
    };
    // SAFETY: a live handle, or 0.
    if let Some(c) = unsafe { canvas(handle) } {
        c.studio.set_brush(brush, straight != 0.0);
    }
}

/// The number of layers, the active id, then for each layer, bottom first: id,
/// visible, opacity in thousandths, blend, clipped, locked.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_layers(
    env: JNIEnv,
    _: JObject,
    handle: jlong,
) -> jintArray {
    // SAFETY: a live handle, or 0.
    let Some(c) = (unsafe { canvas(handle) }) else {
        return std::ptr::null_mut();
    };
    let mut out = vec![
        c.studio.doc.layers().len() as jint,
        c.studio.active_layer() as jint,
    ];
    for layer in c.studio.doc.layers() {
        let p = layer.props;
        out.extend([
            layer.id as jint,
            p.visible as jint,
            (p.opacity * 1000.0).round() as jint,
            p.blend as jint,
            p.clip as jint,
            p.locked as jint,
        ]);
    }
    int_array(&env, &out)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_layerAction(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    action: jint,
) {
    on_screen(handle, |studio, screen| {
        studio.layer_action(&mut screen.renderer, action as u32)
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_selectLayer(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    id: jint,
) {
    // SAFETY: a live handle, or 0.
    if let Some(c) = unsafe { canvas(handle) } {
        c.studio.select_layer(id as u32);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_layerProps(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    visible: jboolean,
    opacity: jfloat,
    blend: jint,
    clip: jboolean,
    locked: jboolean,
) {
    // SAFETY: a live handle, or 0.
    if let Some(c) = unsafe { canvas(handle) } {
        c.studio.set_layer_props(Props {
            visible: visible != 0,
            opacity,
            blend: Blend::of(blend as u32),
            clip: clip != 0,
            locked: locked != 0,
        });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_replaceReference<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    rgba: JByteArray<'l>,
    width: jint,
    height: jint,
) {
    let Ok(photo) = env.convert_byte_array(&rgba) else {
        return;
    };
    on_screen(handle, |studio, screen| {
        studio.replace_reference(
            &mut screen.renderer,
            &photo,
            width.max(0) as u32,
            height.max(0) as u32,
        )
    });
}

/// Samples arrive as x, y, pressure, tilt, time in milliseconds, in surface
/// pixels.
fn samples(env: &JNIEnv, data: &JDoubleArray, studio: &Studio, screen: &Screen) -> Vec<Sample> {
    let len = env.get_array_length(data).unwrap_or(0).max(0) as usize;
    let mut raw = vec![0.0; len];
    if env.get_double_array_region(data, 0, &mut raw).is_err() {
        return Vec::new();
    }
    raw.as_chunks::<5>()
        .0
        .iter()
        .map(|&[x, y, pressure, tilt, time_ms]| {
            let [x, y] = studio.to_canvas([x as f32, y as f32], screen.size());
            Sample {
                x,
                y,
                pressure: (pressure >= 0.0).then_some(pressure as f32),
                tilt: tilt as f32,
                time_ms,
            }
        })
        .collect()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_draw<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    data: JDoubleArray<'l>,
) {
    on_screen(handle, |studio, screen| {
        let new = samples(&env, &data, studio, screen);
        if !new.is_empty() {
            studio.draw(&screen.renderer, &new);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_predict<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    data: JDoubleArray<'l>,
) {
    on_screen(handle, |studio, screen| {
        let guess = samples(&env, &data, studio, screen);
        studio.predict(&screen.renderer, &guess);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_endStroke(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
) {
    on_screen(handle, |studio, screen| studio.end_stroke(&screen.renderer));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_cancelStroke(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
) {
    on_screen(handle, |studio, screen| {
        studio.cancel_stroke(&screen.renderer)
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_trimMemory(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
) {
    on_screen(handle, |studio, _| studio.trim_memory());
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_undo(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    redo: jboolean,
) {
    on_screen(handle, |studio, screen| {
        studio.undo(&mut screen.renderer, redo != 0)
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_traceSelection<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    data: JDoubleArray<'l>,
) {
    on_screen(handle, |studio, screen| {
        let points: Vec<_> = samples(&env, &data, studio, screen)
            .iter()
            .map(|s| [s.x, s.y])
            .collect();
        studio.trace_selection(&screen.renderer, &points);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_liftSelection(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
) {
    on_screen(handle, |studio, screen| {
        studio.lift_selection(&screen.renderer);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_dragSelection(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    from_x: jfloat,
    from_y: jfloat,
    to_x: jfloat,
    to_y: jfloat,
    scale: jfloat,
    turn: jfloat,
) {
    on_screen(handle, |studio, screen| {
        let from = studio.to_canvas([from_x, from_y], screen.size());
        let to = studio.to_canvas([to_x, to_y], screen.size());
        studio.drag_selection(&screen.renderer, from, to, scale, turn);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_finishSelection(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    how: jint,
) {
    on_screen(handle, |studio, screen| {
        studio.finish_selection(&screen.renderer, gs_studio::Finish::of(how.max(0) as u32));
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_selectionState(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
) -> jint {
    let mut state = 0;
    on_screen(handle, |studio, _| state = studio.selection_state() as jint);
    state
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_fill(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    x: jfloat,
    y: jfloat,
) {
    on_screen(handle, |studio, screen| {
        let [x, y] = studio.to_canvas([x, y], screen.size());
        studio.fill(&screen.renderer, x, y);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_exportPsd<'l>(
    mut env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    path: JString<'l>,
) -> jboolean {
    let Ok(path) = env.get_string(&path).map(String::from) else {
        return 0;
    };
    let mut written = false;
    on_screen(handle, |studio, _| {
        written = std::fs::write(&path, studio.psd()).is_ok();
    });
    written as jboolean
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_setSubject<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    mask: JByteArray<'l>,
    width: jint,
    height: jint,
    mode: jint,
) {
    let Ok(mask) = env.convert_byte_array(&mask) else {
        return;
    };
    on_screen(handle, |studio, screen| {
        studio.set_subject(
            &mut screen.renderer,
            &mask,
            width.max(0) as u32,
            height.max(0) as u32,
            gs_studio::Background::of(mode.max(0) as u32),
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_addFocusPoint(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    x: jfloat,
    y: jfloat,
    radius: jfloat,
    mode: jint,
) {
    on_screen(handle, |studio, screen| {
        let point = studio.to_canvas([x, y], screen.size());
        studio.add_focus_point(
            &mut screen.renderer,
            point,
            radius,
            gs_studio::Background::of(mode.max(0) as u32),
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_clearBackground(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
) {
    on_screen(handle, |studio, screen| {
        studio.clear_background(&mut screen.renderer)
    });
}

/// Width, height and ARGB pixels of the photo as imported, or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_photo(
    env: JNIEnv,
    _: JObject,
    handle: jlong,
) -> jintArray {
    let mut out = None;
    on_screen(handle, |studio, _| {
        let mut all = vec![studio.width as jint, studio.height as jint];
        all.extend(argb(studio.original()));
        out = Some(all);
    });
    out.map_or(std::ptr::null_mut(), |v| int_array(&env, &v))
}

/// Compares a photo of the painting with the reference; see `gs_check`.
/// Returns width, height, the shares too light and too dark in thousandths,
/// then four ARGB pictures.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_check<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    work: JByteArray<'l>,
    width: jint,
    height: jint,
    corners: JFloatArray<'l>,
) -> jintArray {
    let (w, h) = (width.max(0) as usize, height.max(0) as usize);
    let mut points = [0.0; 8];
    let (Ok(work), Ok(())) = (
        env.convert_byte_array(&work),
        env.get_float_array_region(&corners, 0, &mut points),
    ) else {
        return std::ptr::null_mut();
    };
    if w == 0 || h == 0 || work.len() != w * h * 4 {
        return std::ptr::null_mut();
    }
    let corners = std::array::from_fn(|i| [points[i * 2], points[i * 2 + 1]]);
    // Not `on_screen`: the check covers the canvas, so there is no surface.
    // SAFETY: Kotlin passes only live handles, or 0.
    let Some(canvas) = (unsafe { canvas(handle) }) else {
        return std::ptr::null_mut();
    };
    let checked = canvas.studio.check(&work, w, h, corners);
    let c = &checked.comparison;
    let mut all = vec![
        checked.width as jint,
        checked.height as jint,
        (c.too_light * 1000.0).round() as jint,
        (c.too_dark * 1000.0).round() as jint,
    ];
    for picture in [&checked.straightened, &c.reference, &c.work, &c.difference] {
        all.extend(argb(picture));
    }
    int_array(&env, &all)
}

/// Step `step` of the painting plan; see `gs_plan_step`. Returns width, height,
/// the number of values, the gray the step lays down and two ARGB pictures, or
/// null past the end.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_planStep(
    env: JNIEnv,
    _: JObject,
    handle: jlong,
    step: jint,
    dark_first: jboolean,
    paper: jint,
) -> jintArray {
    // Not `on_screen`: the plan covers the canvas, so there is no surface.
    // SAFETY: Kotlin passes only live handles, or 0.
    let Some(canvas) = (unsafe { canvas(handle) }) else {
        return std::ptr::null_mut();
    };
    let (w, h) = canvas.studio.check_size();
    let paper = paper.clamp(0, 100) as u8;
    let Some((values, plan)) =
        canvas
            .studio
            .plan_step(step.max(0) as usize, dark_first != 0, paper)
    else {
        return std::ptr::null_mut();
    };
    let mut all = vec![
        w as jint,
        h as jint,
        values as jint,
        plan.tone as jint,
        plan.chalk as jint,
    ];
    all.extend(argb(&plan.now));
    all.extend(argb(&plan.after));
    int_array(&env, &all)
}

/// Width, height, the number of small highlights and the picture of the white
/// to keep.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_whites(
    env: JNIEnv,
    _: JObject,
    handle: jlong,
) -> jintArray {
    // SAFETY: Kotlin passes only live handles, or 0.
    let Some(canvas) = (unsafe { canvas(handle) }) else {
        return std::ptr::null_mut();
    };
    let (w, h) = canvas.studio.check_size();
    let (picture, count) = canvas.studio.whites();
    let mut all = vec![w as jint, h as jint, count as jint];
    all.extend(argb(&picture));
    int_array(&env, &all)
}

/// Colours of three bytes with the swatch each belongs to.
fn candidates(env: &JNIEnv, colours: &JByteArray, swatches: &JIntArray) -> Vec<Candidate> {
    let (Ok(colours), Ok(n)) = (
        env.convert_byte_array(colours),
        env.get_array_length(swatches),
    ) else {
        return Vec::new();
    };
    let mut numbers = vec![0; n.max(0) as usize];
    if env.get_int_array_region(swatches, 0, &mut numbers).is_err() {
        return Vec::new();
    }
    colours
        .as_chunks::<3>()
        .0
        .iter()
        .zip(numbers)
        .map(|(&colour, swatch)| Candidate {
            swatch: swatch.max(0) as u32,
            colour,
        })
        .collect()
}

/// The reference through a set of materials; see `gs_materials`. Returns width,
/// height, the length of the report, the report's bytes, then two ARGB pictures.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_materials<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    colours: JByteArray<'l>,
    swatches: JIntArray<'l>,
    kind: jint,
    paper: jint,
    limit: jint,
) -> jintArray {
    let set = MaterialSet {
        candidates: candidates(&env, &colours, &swatches),
        kind: SetKind::of(kind.max(0) as u32),
        paper: (paper >= 0).then(|| paper.min(100) as u8),
    };
    // SAFETY: Kotlin passes only live handles, or 0.
    let Some(canvas) = (unsafe { canvas(handle) }) else {
        return std::ptr::null_mut();
    };
    let seen = canvas.studio.materials(&set, limit.max(0) as usize);
    let report = seen.report();
    let mut all = vec![
        seen.width as jint,
        seen.height as jint,
        report.len() as jint,
    ];
    all.extend(report.bytes().map(jint::from));
    all.extend(argb(&seen.reference));
    all.extend(argb(&seen.redrawn.rgba));
    int_array(&env, &all)
}

/// How to mix a colour, as JSON, or null; see `gs_mix`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_mix<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    colours: JByteArray<'l>,
    swatches: JIntArray<'l>,
    water: jint,
    target: jint,
) -> jstring {
    let paints = candidates(&env, &colours, &swatches);
    let water = (water >= 0).then(|| water.min(100) as u8);
    let [_, r, g, b] = target.to_be_bytes();
    gs_studio::mix_report(&paints, water, [r, g, b])
        .and_then(|text| env.new_string(text).ok())
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// A swatch's colour at a point of a photo (RGBA), as an ARGB number, corrected
/// by the white paper at another unless `white_x` is negative.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_swatchColour<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    rgba: JByteArray<'l>,
    width: jint,
    height: jint,
    x: jfloat,
    y: jfloat,
    white_x: jfloat,
    white_y: jfloat,
) -> jint {
    let (w, h) = (width.max(0) as usize, height.max(0) as usize);
    let Ok(rgba) = env.convert_byte_array(&rgba) else {
        return 0;
    };
    if w == 0 || h == 0 || rgba.len() != w * h * 4 {
        return 0;
    }
    let white = (white_x >= 0.0).then_some([white_x, white_y]);
    let [r, g, b] = gs_studio::swatch_colour(&rgba, w, h, [x, y], white);
    i32::from_be_bytes([255, r, g, b])
}

/// The tone of a sheet photographed beside white paper, in percent.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_paperTone<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    rgba: JByteArray<'l>,
    width: jint,
    height: jint,
) -> jint {
    let (w, h) = (width.max(0) as usize, height.max(0) as usize);
    match env.convert_byte_array(&rgba) {
        Ok(rgba) if w > 0 && h > 0 && rgba.len() == w * h * 4 => {
            gs_studio::paper_tone(&rgba, w, h) as jint
        }
        _ => 100,
    }
}

/// A picture for working on paper; see `gs_paper_picture`. Returns width,
/// height, four numbers found (in ten-thousandths for shares, pixels for a
/// crop) and the ARGB pixels.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_paperPicture(
    env: JNIEnv,
    _: JObject,
    handle: jlong,
    kind: jint,
    a: jint,
    b: jint,
    aspect: jfloat,
) -> jintArray {
    // SAFETY: Kotlin passes only live handles, or 0.
    let Some(canvas) = (unsafe { canvas(handle) }) else {
        return std::ptr::null_mut();
    };
    let studio = &canvas.studio;
    let picture = match kind {
        0 => studio.edge_map(),
        1 => studio.warm_cool(),
        2 => studio.outline_sheet(a != 0, b != 0),
        _ => studio.sketch(a.max(0) as usize, aspect),
    };
    let scale = if kind == 1 { 10_000.0 } else { 1.0 };
    let mut all = vec![picture.width as jint, picture.height as jint];
    all.extend(picture.found.map(|v| (v * scale).round() as jint));
    all.extend(argb(&picture.rgba));
    int_array(&env, &all)
}

/// Width and height of the copy of the picture that is analysed.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_checkSize(
    env: JNIEnv,
    _: JObject,
    handle: jlong,
) -> jintArray {
    // SAFETY: Kotlin passes only live handles, or 0.
    let Some(canvas) = (unsafe { canvas(handle) }) else {
        return std::ptr::null_mut();
    };
    let (width, height) = canvas.studio.check_size();
    int_array(&env, &[width as jint, height as jint])
}

/// Grid squares in centimetres; see `gs_set_real_cell`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_setRealCell(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    cell: jfloat,
    width: jfloat,
    height: jfloat,
) {
    // SAFETY: Kotlin passes only live handles, or 0.
    if let Some(canvas) = unsafe { canvas(handle) } {
        canvas.studio.set_real_cell(cell, width, height);
    }
}

/// Writes a part of the canvas, paint included, as a new study.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_cutInto<'l>(
    mut env: JNIEnv<'l>,
    _: JObject<'l>,
    handle: jlong,
    left: jfloat,
    top: jfloat,
    width: jfloat,
    height: jfloat,
    folder: JString<'l>,
) -> jboolean {
    let Ok(folder) = env.get_string(&folder) else {
        return 0;
    };
    let folder: String = folder.into();
    // SAFETY: Kotlin passes only live handles, or 0.
    let Some(canvas) = (unsafe { canvas(handle) }) else {
        return 0;
    };
    let rect = [left, top, left + width, top + height];
    let done = canvas.studio.cut_into(rect, Path::new(&folder));
    done.unwrap_or(false) as jboolean
}

/// Columns, rows and 1 for landscape: the A4 pages of a transfer sheet.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_transferPages(
    env: JNIEnv,
    _: JObject,
    width: jfloat,
    height: jfloat,
) -> jintArray {
    let (landscape, columns, rows) = gs_studio::transfer_pages(width, height);
    int_array(&env, &[columns as jint, rows as jint, landscape as jint])
}

/// Width, height and ARGB pixels of the study sheet, or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_studySheet(
    env: JNIEnv,
    _: JObject,
    handle: jlong,
) -> jintArray {
    let mut out = None;
    on_screen(handle, |studio, _| {
        let (page, width, height) = studio.study_sheet();
        let mut all = vec![width as jint, height as jint];
        all.extend(argb(&page));
        out = Some(all);
    });
    out.map_or(std::ptr::null_mut(), |v| int_array(&env, &v))
}

/// A camera frame (RGBA) in values, as ARGB pixels. Any thread may call this.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_filterFrame<'l>(
    env: JNIEnv<'l>,
    _: JObject<'l>,
    rgba: JByteArray<'l>,
    width: jint,
    height: jint,
    groups: jint,
    simplify: jfloat,
    lightness: jboolean,
) -> jintArray {
    let (w, h) = (width.max(0) as usize, height.max(0) as usize);
    let Ok(frame) = env.convert_byte_array(&rgba) else {
        return std::ptr::null_mut();
    };
    if w == 0 || h == 0 || frame.len() != w * h * 4 {
        return std::ptr::null_mut();
    }
    let measure = if lightness != 0 {
        Measure::Lightness
    } else {
        Measure::Luma
    };
    let shown = gs_studio::filter_frame(&frame, w, h, groups.max(0) as usize, simplify, measure);
    int_array(&env, &argb(&shown).collect::<Vec<_>>())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_navigate(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    from_x: jfloat,
    from_y: jfloat,
    to_x: jfloat,
    to_y: jfloat,
    zoom: jfloat,
    turn: jfloat,
) {
    on_screen(handle, |studio, screen| {
        studio.navigate(screen.size(), [from_x, from_y], [to_x, to_y], zoom, turn)
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_settle(_: JNIEnv, _: JObject, handle: jlong) {
    on_screen(handle, |studio, screen| studio.settle(screen.size()));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_resetView(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
) {
    on_screen(handle, |studio, _| studio.reset_camera());
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_focusAt(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    x: jfloat,
    y: jfloat,
) -> jboolean {
    let mut found = false;
    on_screen(handle, |studio, screen| {
        let [x, y] = studio.to_canvas([x, y], screen.size());
        found = studio.focus_at(x, y);
    });
    found as jboolean
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_clearFocus(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
) {
    // SAFETY: a live handle, or 0.
    if let Some(c) = unsafe { canvas(handle) } {
        c.studio.clear_focus();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_focusStep(
    _: JNIEnv,
    _: JObject,
    handle: jlong,
    forward: jboolean,
) {
    // SAFETY: a live handle, or 0.
    if let Some(c) = unsafe { canvas(handle) } {
        c.studio.focus_step(forward != 0);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_grayscales_app_Engine_render(_: JNIEnv, _: JObject, handle: jlong) {
    on_screen(handle, |studio, screen| {
        // A surface that was out of date has been reconfigured; try once more.
        if !screen.present(studio) {
            screen.present(studio);
        }
    });
}
