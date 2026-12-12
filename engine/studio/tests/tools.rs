//! Selection and fill, checked on what the GPU shows.

use gs_render::{Renderer, headless};
use gs_studio::{Background, Brush, Edges, Finish, Move, Sample, Settings, Studio, View};

const W: u32 = 600;
const H: u32 = 400;

fn set_up() -> (Studio, Renderer) {
    let mut studio = Studio::new(vec![255; (W * H * 4) as usize], W, H);
    studio.settings.view = View::Colour;
    let (device, queue) = pollster::block_on(headless()).expect("no GPU");
    let mut renderer = studio.renderer(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    studio.analyse(&mut renderer);
    studio.set_brush(
        Brush {
            size: 12.0,
            color: [0, 0, 0],
            ..Brush::default()
        },
        true,
    );
    (studio, renderer)
}

fn line(studio: &mut Studio, renderer: &Renderer, from: [f32; 2], to: [f32; 2]) {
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

fn red(studio: &Studio, renderer: &Renderer, x: u32, y: u32) -> u8 {
    studio.snapshot(renderer).unwrap()[((y * W + x) * 4) as usize]
}

#[test]
fn a_selection_can_be_moved_cancelled_deleted_and_undone() {
    let (mut studio, mut renderer) = set_up();
    line(&mut studio, &renderer, [50.0, 50.0], [120.0, 50.0]);
    let outline = [[30.0, 30.0], [140.0, 30.0], [140.0, 70.0], [30.0, 70.0]];
    let aside = Move {
        offset: [300.0, 200.0],
        ..Move::default()
    };

    studio.trace_selection(&renderer, &outline);
    assert!(studio.lift_selection(&renderer));
    studio.move_selection(&renderer, aside);
    assert!(
        red(&studio, &renderer, 385, 250) < 40,
        "preview at the new place"
    );
    assert!(
        red(&studio, &renderer, 85, 50) > 220,
        "and gone from the old"
    );
    studio.finish_selection(&renderer, Finish::Cancel);
    assert!(red(&studio, &renderer, 85, 50) < 40);
    assert!(red(&studio, &renderer, 385, 250) > 220);

    studio.trace_selection(&renderer, &outline);
    assert!(studio.lift_selection(&renderer));
    studio.move_selection(&renderer, aside);
    studio.finish_selection(&renderer, Finish::Keep);
    assert!(red(&studio, &renderer, 385, 250) < 40);
    studio.undo(&mut renderer, false);
    assert!(red(&studio, &renderer, 85, 50) < 40);
    assert!(red(&studio, &renderer, 385, 250) > 220);

    studio.trace_selection(&renderer, &outline);
    assert!(studio.lift_selection(&renderer));
    studio.finish_selection(&renderer, Finish::Delete);
    assert!(red(&studio, &renderer, 85, 50) > 220);
}

#[test]
fn an_outline_round_nothing_selects_nothing() {
    let (mut studio, renderer) = set_up();
    studio.trace_selection(&renderer, &[[10.0, 10.0], [90.0, 10.0], [50.0, 90.0]]);
    assert!(!studio.lift_selection(&renderer));
    assert!(!studio.selecting());
}

#[test]
fn filling_colours_the_inside_of_a_shape() {
    let (mut studio, renderer) = set_up();
    for (from, to) in [
        ([100.0, 100.0], [300.0, 100.0]),
        ([300.0, 100.0], [300.0, 300.0]),
        ([300.0, 300.0], [100.0, 300.0]),
        ([100.0, 300.0], [100.0, 100.0]),
    ] {
        line(&mut studio, &renderer, from, to);
    }
    studio.fill(&renderer, 200.0, 200.0);
    assert!(red(&studio, &renderer, 200, 200) < 40);
    assert!(red(&studio, &renderer, 109, 109) < 40, "up to the lines");
    assert!(red(&studio, &renderer, 50, 50) > 220);
}

#[test]
fn shape_styles_colour_groups_and_backgrounds_reach_the_screen() {
    let photo: Vec<u8> = (0..H)
        .flat_map(|y| {
            (0..W).flat_map(move |x| {
                let speck = (x / 3, y / 3) == (20, 20);
                if x < W / 2 {
                    if speck {
                        [250, 250, 250, 255]
                    } else {
                        [30, 30, 30, 255]
                    }
                } else {
                    [220, 40, 40, 255]
                }
            })
        })
        .collect();
    let mut studio = Studio::new(photo, W, H);
    let (device, queue) = pollster::block_on(headless()).expect("no GPU");
    let mut renderer = studio.renderer(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    let mut settings = studio.settings;
    settings.groups = 2;
    settings.sigma = 4.0;
    let pixel = |studio: &Studio, renderer: &Renderer, x: u32, y: u32| {
        let shown = studio.snapshot(renderer).unwrap();
        shown[((y * W + x) * 4) as usize..][..3].to_vec()
    };
    for edges in [Edges::Hard, Edges::Curved, Edges::Blocky] {
        studio.set_settings(Settings { edges, ..settings });
        studio.analyse(&mut renderer);
        assert!(pixel(&studio, &renderer, 61, 61)[0] < 60, "{edges:?}");
        assert!(pixel(&studio, &renderer, 450, 200)[0] > 200, "{edges:?}");
    }
    studio.set_settings(Settings {
        by_colour: true,
        ..settings
    });
    studio.analyse(&mut renderer);
    let red = pixel(&studio, &renderer, 450, 200);
    assert!(red[0] > 180 && red[1] < 90, "{red:?}");

    studio.set_settings(Settings {
        view: View::Colour,
        ..settings
    });
    studio.analyse(&mut renderer);
    studio.set_focus_points(&mut renderer, &[[450.0, 200.0]], 40.0, Background::Remove);
    assert_eq!(pixel(&studio, &renderer, 50, 200), [255, 255, 255]);
    assert_eq!(pixel(&studio, &renderer, 450, 200), [220, 40, 40]);
    studio.set_focus_points(&mut renderer, &[], 40.0, Background::Keep);
    assert_eq!(pixel(&studio, &renderer, 50, 200), [30, 30, 30]);
}

#[test]
fn a_removed_background_comes_back_even_after_resuming() {
    let folder = std::env::temp_dir().join(format!("gs-background-{}", std::process::id()));
    let photo: Vec<u8> = (0..W * H)
        .flat_map(|i| [(i % 200) as u8, (i / W) as u8, 90, 255])
        .collect();
    let (device, queue) = pollster::block_on(headless()).expect("no GPU");
    let mut studio = Studio::new(photo.clone(), W, H);
    let mut renderer = studio.renderer(
        device.clone(),
        queue.clone(),
        wgpu::TextureFormat::Rgba8Unorm,
    );
    studio.analyse(&mut renderer);
    studio.keep_in(&folder).unwrap();

    studio.add_focus_point(&mut renderer, [100.0, 100.0], 60.0, Background::Remove);
    assert_ne!(studio.photo, photo);
    assert_eq!(studio.original(), photo);
    drop(studio);

    let mut studio = Studio::resume(&folder).expect("the study was kept");
    let mut renderer = studio.renderer(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    studio.analyse(&mut renderer);
    assert_ne!(studio.photo, photo);
    assert_eq!(studio.original(), photo);
    studio.clear_background(&mut renderer);
    assert_eq!(studio.photo, photo);
    assert_eq!(studio.original(), photo);
    std::fs::remove_dir_all(folder).unwrap();
}
