//! Desktop harness for trying the engine with a mouse. Not the product UI.
//!
//! cargo run --release -p gs-preview -- [photo.jpg]
//! cargo run --release -p gs-preview -- --snapshot out.png [photo.jpg]

use gs_analysis::Measure;
use gs_brush::Sample;
use gs_render::{Renderer, View};
use gs_studio::{GridKind, Kind, Outline, Screen, Studio, block_on, test_image};
use image::{RgbaImage, imageops};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Largest photo the preview works with.
const MAX_W: u32 = 2224;
const MAX_H: u32 = 1668;
/// Returns true if the key did something.
fn press(studio: &mut Studio, renderer: &mut Renderer, key: KeyCode) -> bool {
    let brush = &mut studio.brush;
    match key {
        KeyCode::BracketLeft => brush.size = (brush.size / 1.25).max(2.0),
        KeyCode::BracketRight => brush.size = (brush.size * 1.25).min(200.0),
        KeyCode::KeyE => brush.erase = !brush.erase,
        KeyCode::KeyC => {
            const COLOURS: [[u8; 3]; 4] =
                [[200, 40, 30], [0, 0, 0], [255, 255, 255], [30, 90, 220]];
            let i = COLOURS.iter().position(|&c| c == brush.color);
            brush.color = COLOURS[(i.unwrap_or(0) + 1) % COLOURS.len()];
        }
        KeyCode::KeyG
        | KeyCode::KeyD
        | KeyCode::KeyL
        | KeyCode::KeyH
        | KeyCode::Comma
        | KeyCode::Period
        | KeyCode::Semicolon
        | KeyCode::Quote => {
            let mut grid = studio.grid();
            match key {
                KeyCode::KeyG => {
                    grid.kind = match grid.kind {
                        GridKind::Off => GridKind::Divisions,
                        GridKind::Divisions => GridKind::Squares,
                        GridKind::Squares => GridKind::Off,
                    }
                }
                KeyCode::KeyD => grid.diagonals = !grid.diagonals,
                KeyCode::KeyL => grid.labels = !grid.labels,
                KeyCode::KeyH => grid.hide = !grid.hide,
                KeyCode::Comma => grid.cols = (grid.cols - 1).max(1),
                KeyCode::Period => grid.cols += 1,
                KeyCode::Semicolon => grid.rows = (grid.rows - 1).max(1),
                _ => grid.rows += 1,
            }
            studio.set_grid(grid);
        }
        KeyCode::KeyB => {
            studio.brush.kind = match studio.brush.kind {
                Kind::Ink => Kind::Pencil,
                Kind::Pencil => Kind::Marker,
                Kind::Marker => Kind::Airbrush,
                Kind::Airbrush => Kind::Ink,
            }
        }
        KeyCode::KeyA => studio.add_layer(renderer),
        KeyCode::KeyZ => studio.undo(renderer, false),
        KeyCode::KeyY => studio.undo(renderer, true),
        _ => {
            let s = &mut studio.settings;
            match key {
                KeyCode::Digit1 => s.view = View::Colour,
                KeyCode::Digit2 => s.view = View::Gray,
                KeyCode::Digit3 => s.view = View::Values,
                KeyCode::ArrowUp => s.groups = (s.groups + 1).min(12),
                KeyCode::ArrowDown => s.groups = (s.groups - 1).max(2),
                KeyCode::ArrowRight => s.sigma = (s.sigma + 1.5).min(45.0),
                KeyCode::ArrowLeft => s.sigma = (s.sigma - 1.5).max(0.0),
                KeyCode::KeyF => s.fitted = !s.fitted,
                KeyCode::KeyM => {
                    s.measure = match s.measure {
                        Measure::Lightness => Measure::Luma,
                        Measure::Luma => Measure::Lightness,
                    }
                }
                KeyCode::KeyO => {
                    s.outline = match s.outline {
                        Outline::Off => Outline::Over,
                        Outline::Over => Outline::Lines,
                        Outline::Lines => Outline::Inverted,
                        Outline::Inverted => Outline::Off,
                    }
                }
                _ => return false,
            }
            studio.analyse(renderer);
        }
    }
    true
}

/// The window and its GPU surface.
struct Gpu {
    window: Arc<Window>,
    screen: Screen,
}

impl Gpu {
    fn new(event_loop: &ActiveEventLoop, studio: &mut Studio) -> Result<Self> {
        let (w, h) = (studio.width, studio.height);
        let fit = (1280.0 / w as f64).min(800.0 / h as f64).min(1.0);
        let attributes = Window::default_attributes()
            .with_title("grayscales preview")
            .with_inner_size(LogicalSize::new(w as f64 * fit, h as f64 * fit));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone())?;
        let size = window.inner_size();
        let screen = Screen::new(&instance, surface, size.width, size.height, studio)?;
        Ok(Gpu { window, screen })
    }
}

struct App {
    studio: Studio,
    gpu: Option<Gpu>,
    cursor: [f32; 2],
    pressed: bool,
    start: Instant,
    failure: Option<Box<dyn std::error::Error>>,
}

impl App {
    fn paint_at_cursor(&mut self) {
        let Some(gpu) = &self.gpu else { return };
        let (sw, sh) = gpu.screen.size();
        let [x, y] = self.studio.to_canvas(self.cursor, (sw, sh));
        let sample = Sample {
            x,
            y,
            pressure: None,
            tilt: 0.0,
            time_ms: self.start.elapsed().as_secs_f64() * 1000.0,
        };
        self.studio.draw(&gpu.screen.renderer, &[sample]);
        gpu.window.request_redraw();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        match Gpu::new(event_loop, &mut self.studio) {
            Ok(gpu) => {
                gpu.window.request_redraw();
                self.gpu = Some(gpu);
            }
            Err(e) => {
                self.failure = Some(e);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(gpu) = &mut self.gpu else { return };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                if !gpu.screen.present(&self.studio) {
                    gpu.window.request_redraw();
                }
            }
            WindowEvent::Resized(size) => {
                gpu.screen.resize(size.width, size.height);
                gpu.window.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = [position.x as f32, position.y as f32];
                if self.pressed {
                    self.paint_at_cursor();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // Scrolling zooms about the mouse.
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                let size = gpu.screen.size();
                self.studio
                    .navigate(size, self.cursor, self.cursor, 1.1f32.powf(lines), 0.0);
                gpu.window.request_redraw();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.pressed = state == ElementState::Pressed;
                if self.pressed {
                    self.paint_at_cursor();
                } else {
                    self.studio.end_stroke(&gpu.screen.renderer);
                    gpu.window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return;
                };
                if key == KeyCode::Escape {
                    event_loop.exit();
                } else if key == KeyCode::KeyX {
                    // Focus the cell under the mouse, or let go of it.
                    if self.studio.is_focused() {
                        self.studio.clear_focus();
                    } else {
                        let (sw, sh) = gpu.screen.size();
                        let [x, y] = self.studio.to_canvas(self.cursor, (sw, sh));
                        self.studio.focus_at(x, y);
                    }
                    gpu.window.request_redraw();
                } else if key == KeyCode::Digit0 {
                    self.studio.reset_camera();
                    gpu.window.request_redraw();
                } else if matches!(key, KeyCode::KeyN | KeyCode::KeyP) {
                    self.studio.focus_step(key == KeyCode::KeyN);
                    gpu.window.request_redraw();
                } else if press(&mut self.studio, &mut gpu.screen.renderer, key) {
                    gpu.window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

/// Renders one picture without a window, with a sample stroke over it.
fn snapshot(studio: &mut Studio, path: &str) -> Result<()> {
    let (w, h) = (studio.width, studio.height);
    let (device, queue) = block_on(gs_render::headless())?;
    let mut renderer = studio.renderer(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    studio.analyse(&mut renderer);
    for i in 0..80 {
        let k = i as f32 / 79.0;
        let y = h as f32 * (0.85 + 0.07 * (k * 12.0).sin());
        let pressure = (k * std::f32::consts::PI).sin();
        let sample = Sample {
            x: w as f32 * (0.1 + 0.8 * k),
            y,
            pressure: Some(pressure),
            tilt: 0.0,
            time_ms: i as f64 * 8.0,
        };
        studio.draw(&renderer, &[sample]);
    }
    studio.end_stroke(&renderer);
    let pixels = studio.snapshot(&renderer)?;
    RgbaImage::from_raw(w, h, pixels)
        .ok_or("bad snapshot size")?
        .save(path)?;
    Ok(())
}

fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let out = match args.first().map(String::as_str) {
        Some("--snapshot") if args.len() >= 2 => args.drain(..2).nth(1),
        _ => None,
    };
    let photo = match args.into_iter().next() {
        Some(path) => {
            let img = image::open(path)?;
            if img.width() > MAX_W || img.height() > MAX_H {
                img.resize(MAX_W, MAX_H, imageops::FilterType::Triangle)
                    .to_rgba8()
            } else {
                img.to_rgba8()
            }
        }
        None => RgbaImage::from_raw(1000, 750, test_image(1000, 750)).ok_or("bad size")?,
    };
    let (w, h) = photo.dimensions();
    let mut studio = Studio::new(photo.into_raw(), w, h);
    if let Some(path) = out {
        return snapshot(&mut studio, &path);
    }

    println!(
        "drag: draw   1: colour  2: gray  3: values\n\
         up/down: groups   left/right: simplify   F: fitted/equal   M: L*/luma\n\
         O: outlines   G: grid   D: diagonals   L: labels   X: focus cell   N P: next, previous   H: hide others   , .: columns   ; ': rows\n\
         [ ]: brush size   B: brush   A: new layer   C: colour   E: eraser\n\
         Z: undo   Y: redo   scroll: zoom   0: fit   Esc: quit"
    );
    let event_loop = EventLoop::new()?;
    // Sleep until something happens: nothing is drawn while idle.
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        studio,
        gpu: None,
        cursor: [0.0; 2],
        pressed: false,
        start: Instant::now(),
        failure: None,
    };
    event_loop.run_app(&mut app)?;
    app.failure.map_or(Ok(()), Err)
}
