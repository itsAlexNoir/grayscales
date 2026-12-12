//! Checks the GPU output against the CPU engine.

use gs_analysis::{Measure, equal_cuts, gray_palette, group, to_gray};
use gs_brush::{Brush, Kind, Sample, Stroke};
use gs_core::{Blend, Document, Props, over};
use gs_render::{
    Adjust, Focus, Frame, GridStyle, Look, Outline, Renderer, Selection, View, headless,
};

const W: u32 = 600;
const H: u32 = 400;

fn photo() -> Vec<u8> {
    (0..H)
        .flat_map(|y| (0..W).flat_map(move |x| [(x * 255 / W) as u8, (y * 255 / H) as u8, 90, 255]))
        .collect()
}

fn renderer() -> Renderer {
    let (device, queue) = pollster::block_on(headless()).expect("no GPU");
    let format = wgpu::TextureFormat::Rgba8Unorm;
    Renderer::new(device, queue, format, &photo(), W, H)
}

fn frame<'a>(view: View, cuts: &'a [u16]) -> Frame<'a> {
    Frame {
        origin: [0.0, 0.0],
        scale: 1.0,
        view,
        cuts,
        look: Default::default(),
        grid: None,
        focus: None,
        brush_color: [200, 40, 30],
        brush_opacity: 1.0,
        erase: false,
    }
}

/// How many pixels differ by more than `tolerance` in any channel.
fn differing(a: &[u8], b: &[u8], tolerance: u8) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > tolerance))
        .count()
}

fn opaque(values: impl Iterator<Item = u8>) -> Vec<u8> {
    values.flat_map(|v| [v, v, v, 255]).collect()
}

#[test]
fn gray_and_value_groups_match_the_cpu() {
    let mut r = renderer();
    for measure in [Measure::Luma, Measure::Lightness] {
        r.analyse(measure, 0.0, Default::default());
        let gray = to_gray(&photo(), W as usize, H as usize, measure);
        let shown = r.snapshot(&frame(View::Gray, &[])).unwrap();
        assert_eq!(differing(&shown, &opaque(gray.data.iter().copied()), 1), 0);

        let cuts = equal_cuts(4);
        let palette = gray_palette(4);
        let want = opaque(group(&gray, &cuts).iter().map(|&g| palette[g as usize]));
        let shown = r.snapshot(&frame(View::Values, &cuts)).unwrap();
        // A value that rounds differently at a cut may land in the next group.
        let wrong = differing(&shown, &want, 1);
        assert!(
            wrong < (W * H / 200) as usize,
            "{measure:?}: {wrong} pixels"
        );
    }
}

#[test]
fn colour_view_is_the_photo_and_strong_blur_flattens_it() {
    let mut r = renderer();
    let shown = r.snapshot(&frame(View::Colour, &[])).unwrap();
    assert_eq!(differing(&shown, &photo(), 0), 0);

    let spread = |s: &[u8]| {
        let row = &s[(W * H * 2) as usize..][..(W * 4) as usize];
        row[(W as usize - 1) * 4] as i32 - row[0] as i32
    };
    r.analyse(Measure::Luma, 0.0, Default::default());
    let sharp = spread(&r.snapshot(&frame(View::Gray, &[])).unwrap());
    r.analyse(Measure::Luma, 45.0, Default::default());
    let soft = spread(&r.snapshot(&frame(View::Gray, &[])).unwrap());
    assert!(soft > 0 && soft < sharp, "sharp {sharp}, soft {soft}");
}

#[test]
fn live_stroke_matches_the_committed_one() {
    let r = renderer();
    let mut doc = Document::new(W, H);
    let brush = Brush {
        size: 40.0,
        opacity: 0.6,
        ..Brush::default()
    };
    let mut stroke = Stroke::new(brush, W, H);
    let mut touched = Vec::new();
    // Crosses several tiles and both canvas edges.
    for i in 0..40 {
        let k = i as f32 / 39.0;
        touched.extend(stroke.push(Sample {
            x: -30.0 + 660.0 * k,
            y: 200.0 + 180.0 * (k * 9.0).sin(),
            pressure: Some(k),
            tilt: 0.0,
            time_ms: i as f64 * 8.0,
        }));
        r.add_stamps(&stroke.take_stamps(), stroke.brush.tip());
    }
    let shown = |erase| {
        let f = Frame {
            brush_opacity: 0.6,
            erase,
            ..frame(View::Colour, &[])
        };
        r.snapshot(&f).unwrap()
    };
    let live = shown(false);

    stroke.commit(&mut doc, 0);
    touched.sort_unstable();
    touched.dedup();
    r.upload_paint(0, &doc.layers()[0], &touched);
    r.clear_stroke();
    let committed = shown(false);

    assert!(differing(&committed, &photo(), 2) > 5000, "nothing drawn");
    assert_eq!(differing(&live, &committed, 3), 0);

    // And both agree with compositing on the CPU.
    let cpu: Vec<u8> = photo()
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .flat_map(|(i, p)| {
            let (x, y) = (i as u32 % W, i as u32 / W);
            over(doc.layers()[0].pixel(x, y), [p[0], p[1], p[2], 255])
        })
        .collect();
    assert_eq!(differing(&committed, &cpu, 1), 0);

    // Undo must clear the GPU copy too.
    let keys: Vec<_> = doc.undo().unwrap().tiles.iter().map(|t| t.1).collect();
    r.upload_paint(0, &doc.layers()[0], &keys);
    assert_eq!(differing(&shown(false), &photo(), 0), 0);
}

#[test]
fn grid_lines_and_diagonals_go_where_asked() {
    let r = renderer();
    let draw = |diagonals| {
        let grid = Some(GridStyle {
            origin: [0.0, 0.0],
            spacing: [150.0, 200.0],
            color: [0, 255, 0],
            opacity: 1.0,
            width: 2.0,
            diagonals,
            label_size: 0.0,
        });
        let f = Frame {
            grid,
            ..frame(View::Colour, &[])
        };
        r.snapshot(&f).unwrap()
    };
    let green = |s: &[u8], x: u32, y: u32| {
        let p = &s[((y * W + x) * 4) as usize..][..3];
        p == [0, 255, 0]
    };
    let plain = draw(false);
    // Four columns and two rows, and no line on the image's border.
    for x in [150, 300, 450] {
        assert!(green(&plain, x, 37), "no vertical line at {x}");
    }
    assert!(green(&plain, 37, 200));
    assert!(!green(&plain, 0, 37) && !green(&plain, 37, 0));
    assert!(!green(&plain, 75, 100));
    // The diagonals of the first cell cross at its centre.
    assert!(green(&draw(true), 75, 100));
}

#[test]
fn labels_name_the_cells_and_focus_fades_the_rest() {
    let r = renderer();
    let grid = |label_size| {
        Some(GridStyle {
            origin: [0.0, 0.0],
            spacing: [150.0, 200.0],
            color: [0, 255, 0],
            opacity: 1.0,
            width: 2.0,
            diagonals: false,
            label_size,
        })
    };
    let shot = |label_size, focus| {
        let f = Frame {
            grid: grid(label_size),
            focus,
            ..frame(View::Colour, &[])
        };
        r.snapshot(&f).unwrap()
    };
    let plain = shot(0.0, None);
    let labelled = shot(4.0, None);
    // Reads the 3 x 5 glyphs of a label back from the picture.
    let glyph = |x0: u32, y0: u32| -> Vec<String> {
        (0..5)
            .map(|row| {
                (0..3)
                    .map(|col| {
                        let (x, y) = (x0 + 3 + 4 * (1 + col) + 2, y0 + 3 + 4 * (1 + row) + 2);
                        let p = &labelled[((y * W + x) * 4) as usize..][..3];
                        if p == [0, 255, 0] { '#' } else { '.' }
                    })
                    .collect()
            })
            .collect()
    };
    let b = ["##.", "#.#", "##.", "#.#", "##."];
    let two = ["###", "..#", "###", "#..", "###"];
    // Second column, second row: B, then 2 four font pixels to the right.
    assert_eq!(glyph(150, 200), b);
    assert_eq!(glyph(150 + 16, 200), two);

    let focus = Some(Focus {
        rect: [150.0, 0.0, 300.0, 200.0],
        fade: 1.0,
    });
    let focused = shot(0.0, focus);
    let at = |s: &[u8], x: u32, y: u32| s[((y * W + x) * 4) as usize..][..3].to_vec();
    assert_eq!(at(&focused, 200, 100), at(&plain, 200, 100));
    assert_eq!(at(&focused, 400, 100), [26, 26, 26]);
    assert_eq!(at(&focused, 200, 300), [26, 26, 26]);
}

#[test]
fn selection_outlines_flip_and_adjustments_show() {
    let mut r = renderer();
    r.analyse(Measure::Luma, 0.0, Default::default());
    let cuts = equal_cuts(2);
    let palette = [[10, 20, 30], [200, 210, 220]];
    let shot = |r: &Renderer, look: Look| {
        let mut f = frame(View::Values, &cuts);
        f.look = look;
        r.snapshot(&f).unwrap()
    };
    let has = |image: &[u8], c: [u8; 3]| image.as_chunks::<4>().0.iter().any(|p| p[..3] == c);
    let base = Look {
        palette: &palette,
        ..Default::default()
    };
    let plain = shot(&r, base);
    assert!(has(&plain, palette[0]) && has(&plain, palette[1]));

    let chosen = Selection {
        group: 0,
        color: [255, 0, 0],
        isolate: false,
    };
    let lit = shot(
        &r,
        Look {
            selection: Some(chosen),
            ..base
        },
    );
    assert!(has(&lit, [255, 0, 0]) && !has(&lit, palette[0]) && has(&lit, palette[1]));
    let alone = Selection {
        isolate: true,
        ..chosen
    };
    let lit = shot(
        &r,
        Look {
            selection: Some(alone),
            ..base
        },
    );
    assert!(has(&lit, palette[0]) && has(&lit, [255; 3]) && !has(&lit, palette[1]));

    let lines = shot(
        &r,
        Look {
            outline: Outline::Lines,
            ..base
        },
    );
    let dark = lines
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] == 0)
        .count();
    assert!(has(&lines, [255; 3]) && dark > 0 && dark < (W * H / 20) as usize);
    let wide = shot(
        &r,
        Look {
            outline: Outline::Lines,
            outline_width: 6.0,
            ..base
        },
    );
    assert!(wide.as_chunks::<4>().0.iter().filter(|p| p[0] == 0).count() > dark * 3);

    let flipped = shot(&r, Look { flip: true, ..base });
    let row = (W * 4) as usize;
    let mirrored: Vec<u8> = plain
        .chunks_exact(row)
        .flat_map(|line| {
            line.as_chunks::<4>()
                .0
                .iter()
                .rev()
                .flatten()
                .copied()
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(differing(&flipped, &mirrored, 0) < (W * H / 200) as usize);

    let adjust = Adjust {
        brightness: 0.1,
        contrast: 1.4,
        saturation: 0.3,
    };
    let mut f = frame(View::Colour, &[]);
    f.look.adjust = adjust;
    let shown = r.snapshot(&f).unwrap();
    let want: Vec<u8> = photo()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            let [a, b, c] = adjust.apply([p[0], p[1], p[2]]);
            [a, b, c, 255]
        })
        .collect();
    assert_eq!(differing(&shown, &want, 1), 0);
}

#[test]
fn export_works_from_a_screen_format() {
    let (device, queue) = pollster::block_on(headless()).expect("no GPU");
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let r = Renderer::new(device, queue, format, &photo(), W, H);
    let shown = r.snapshot(&frame(View::Colour, &[])).unwrap();
    assert_eq!(differing(&shown, &photo(), 0), 0);
}

/// The picture on the CPU: the document laid over the photo.
fn flattened(doc: &Document) -> Vec<u8> {
    photo()
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .flat_map(|(i, p)| {
            let (x, y) = (i as u32 % W, i as u32 / W);
            doc.flatten_at(x, y, [p[0], p[1], p[2], 255])
        })
        .collect()
}

fn line_of(brush: Brush, y: f32) -> (Stroke, Vec<gs_brush::Stamp>) {
    let mut stroke = Stroke::new(brush, W, H);
    for i in 0..30 {
        stroke.push(Sample {
            x: 40.0 + 18.0 * i as f32,
            y,
            pressure: Some(0.3 + 0.02 * i as f32),
            tilt: 0.2,
            time_ms: i as f64 * 8.0,
        });
    }
    let stamps = stroke.take_stamps();
    (stroke, stamps)
}

#[test]
fn every_brush_looks_the_same_live_and_committed() {
    for kind in [Kind::Ink, Kind::Pencil, Kind::Marker, Kind::Airbrush] {
        let mut r = renderer();
        let brush = Brush {
            kind,
            size: 60.0,
            opacity: 0.8,
            ..Brush::default()
        };
        let (stroke, stamps) = line_of(brush, 200.0);
        r.add_stamps(&stamps, brush.tip());
        let f = Frame {
            brush_color: brush.color,
            brush_opacity: brush.opacity,
            ..frame(View::Colour, &[])
        };
        let live = r.snapshot(&f).unwrap();
        let mut doc = Document::new(W, H);
        stroke.commit(&mut doc, 0);
        r.set_layers(doc.layers());
        r.clear_stroke();
        let committed = r.snapshot(&f).unwrap();
        assert!(
            differing(&committed, &photo(), 2) > 2000,
            "{kind:?} drew nothing"
        );
        // Built-up coverage rounds at every stamp, on each side its own way.
        let slack = if kind == Kind::Airbrush { 12 } else { 3 };
        assert_eq!(differing(&live, &committed, slack), 0, "{kind:?}");
    }
}

#[test]
fn layers_blend_clip_and_hide_as_on_the_cpu() {
    let mut r = renderer();
    let mut doc = Document::new(W, H);
    let mut ids = vec![0];
    for _ in 0..3 {
        ids.push(doc.add_layer(*ids.last().unwrap()).unwrap());
    }
    for (i, &id) in ids.iter().enumerate() {
        let brush = Brush {
            size: 120.0,
            color: [[200, 40, 30], [40, 180, 90], [90, 90, 230], [220, 200, 40]][i],
            opacity: 0.8,
            ..Brush::default()
        };
        line_of(brush, 80.0 + 80.0 * i as f32)
            .0
            .commit(&mut doc, id);
    }
    let props = |blend, opacity, clip| Props {
        blend,
        opacity,
        clip,
        ..Props::default()
    };
    doc.set_props(ids[1], props(Blend::Multiply, 0.9, false));
    doc.set_props(ids[2], props(Blend::Screen, 0.7, true));
    doc.set_props(ids[3], props(Blend::Overlay, 1.0, false));
    r.set_layers(doc.layers());
    let shown = |r: &Renderer, doc: &Document| {
        let props: Vec<Props> = doc.layers().iter().map(|l| l.props).collect();
        let mut f = frame(View::Colour, &[]);
        f.look.layers = &props;
        r.snapshot(&f).unwrap()
    };
    assert_eq!(differing(&shown(&r, &doc), &flattened(&doc), 2), 0);

    let mut hidden = doc.layer(ids[1]).unwrap().props;
    hidden.visible = false;
    doc.set_props(ids[1], hidden);
    assert_eq!(differing(&shown(&r, &doc), &flattened(&doc), 2), 0);
}

#[test]
fn the_reference_fades_to_white_under_the_drawing() {
    let r = renderer();
    let mut f = frame(View::Colour, &[]);
    f.look.fade_reference = 1.0;
    let shown = r.snapshot(&f).unwrap();
    assert!(shown.iter().all(|&v| v == 255));
}
