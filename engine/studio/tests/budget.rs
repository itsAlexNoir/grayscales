//! Fails when the engine outgrows the plan's memory or speed budgets, on the
//! largest picture the apps make.

use gs_render::{Renderer, headless};
use gs_studio::{Brush, Edges, Sample, Studio, View};

const W: u32 = 2224;
const H: u32 = 1668;

fn set_up() -> (Studio, Renderer) {
    let photo = (0..W * H)
        .flat_map(|i| [(i % 251) as u8, (i / W) as u8, 90, 255])
        .collect();
    let mut studio = Studio::new(photo, W, H);
    let (device, queue) = pollster::block_on(headless()).expect("no GPU");
    let mut renderer = studio.renderer(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    studio.analyse(&mut renderer);
    (studio, renderer)
}

fn stroke(studio: &mut Studio, renderer: &Renderer, from: [f32; 2], to: [f32; 2]) {
    let sample = |[x, y]: [f32; 2]| Sample {
        x,
        y,
        pressure: None,
        tilt: 0.0,
        time_ms: 0.0,
    };
    studio.draw(renderer, &[sample(from), sample(to)]);
    studio.end_stroke(renderer);
}

/// The plan allows the app 300 MB; this leaves 80 of them to the app, its
/// screen and the system's libraries.
#[test]
fn six_drawn_layers_and_a_long_history_fit_in_memory() {
    let (mut studio, mut renderer) = set_up();
    studio.set_brush(
        Brush {
            size: 40.0,
            ..Brush::default()
        },
        false,
    );
    for layer in 0..6 {
        if layer > 0 {
            studio.add_layer(&mut renderer);
        }
        // Ordinary drawing: a few lines over part of the picture.
        for line in 0..10 {
            let y = 100.0 + 60.0 * line as f32 + 150.0 * layer as f32;
            stroke(&mut studio, &renderer, [200.0, y], [900.0, y + 40.0]);
        }
    }
    let full = (W * H * 4) as usize;
    // The photo and one slice for each layer, then four one-byte images.
    let gpu = full * 7 + (W * H * 4) as usize;
    let total = studio.held_bytes() + gpu;
    let limit = 220 << 20;
    assert!(total <= limit, "{} MiB of {}", total >> 20, limit >> 20);

    studio.trim_memory();
    assert!(studio.held_bytes() + gpu < total, "a warning frees memory");
}

/// Layered shapes must settle within 300 ms of letting go of the slider.
#[test]
#[cfg_attr(debug_assertions, ignore = "timed: run with --release")]
fn layered_shapes_are_quick_enough() {
    let (mut studio, mut renderer) = set_up();
    studio.settings.view = View::Values;
    studio.settings.sigma = 8.0;
    for edges in [Edges::Hard, Edges::Curved, Edges::Blocky] {
        studio.settings.edges = edges;
        let start = std::time::Instant::now();
        studio.analyse(&mut renderer);
        let took = start.elapsed().as_millis();
        println!("edges took {took} ms");
        assert!(took <= 300, "{took} ms");
    }
}
