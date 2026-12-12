//! Draws the same pen strokes with each brush and compares the picture with the
//! one kept in `testdata`. After a deliberate change to the brushes, keep the
//! new picture with `UPDATE_GOLDEN=1 cargo test -p gs-studio --test brushes`.

use gs_render::headless;
use gs_studio::{Brush, Kind, Pattern, Sample, Studio, View};

const W: u32 = 320;
const H: u32 = 240;

#[test]
fn brushes_draw_as_they_did() {
    let mut studio = Studio::new(vec![255; (W * H * 4) as usize], W, H);
    studio.settings.view = View::Colour;
    let (device, queue) = pollster::block_on(headless()).expect("no GPU");
    let mut renderer = studio.renderer(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    studio.analyse(&mut renderer);

    let brushes = [
        (Kind::Ink, Pattern::Solid),
        (Kind::Pencil, Pattern::Solid),
        (Kind::Marker, Pattern::Solid),
        (Kind::Airbrush, Pattern::Solid),
        (Kind::Ink, Pattern::Dashed),
        (Kind::Ink, Pattern::Dotted),
    ];
    for (row, (kind, pattern)) in brushes.into_iter().enumerate() {
        studio.set_brush(
            Brush {
                kind,
                pattern,
                size: 24.0,
                color: [0, 0, 0],
                ..Brush::default()
            },
            false,
        );
        // A wave pressed harder towards the middle.
        let samples: Vec<Sample> = (0..=40)
            .map(|i| {
                let t = i as f32 / 40.0;
                Sample {
                    x: 20.0 + 280.0 * t,
                    y: 22.0 + 39.0 * row as f32 + 10.0 * (t * 12.0).sin(),
                    pressure: Some(0.15 + 0.85 * (1.0 - (2.0 * t - 1.0).abs())),
                    tilt: 0.0,
                    time_ms: 8.0 * f64::from(i),
                }
            })
            .collect();
        studio.draw(&renderer, &samples);
        studio.end_stroke(&renderer);
    }
    // Black ink on white: one channel tells all.
    let drawn: Vec<u8> = studio
        .snapshot(&renderer)
        .unwrap()
        .iter()
        .step_by(4)
        .copied()
        .collect();

    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../testdata/brushes.lz4");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(file, lz4_flex::compress_prepend_size(&drawn)).unwrap();
        let mut pgm = format!("P5 {W} {H} 255\n").into_bytes();
        pgm.extend(&drawn);
        std::fs::write(std::env::temp_dir().join("brushes.pgm"), pgm).unwrap();
        return;
    }
    let kept = std::fs::read(file).expect("no kept picture");
    let kept = lz4_flex::decompress_size_prepended(&kept).unwrap();
    assert_eq!(kept.len(), drawn.len());
    // GPUs round differently; a changed brush moves many pixels a long way.
    let off = kept
        .iter()
        .zip(&drawn)
        .filter(|(a, b)| a.abs_diff(**b) > 16)
        .count();
    assert!(off < drawn.len() / 500, "{off} pixels differ");
}
