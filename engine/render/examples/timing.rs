//! Times GPU work at the iPad Air 3 screen size.
//! cargo run --release -p gs-render --example timing

use gs_analysis::Measure;
use gs_render::{Frame, Renderer, View, headless};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (w, h) = (2224, 1668);
    let photo: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 % 251) as u8).collect();
    let (device, queue) = pollster::block_on(headless())?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut r = Renderer::new(device.clone(), queue, format, &photo, w, h);
    let target = device
        .create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&Default::default());
    let frame = Frame {
        origin: [0.0, 0.0],
        scale: 1.0,
        view: View::Values,
        cuts: &[50, 100, 150, 200],
        look: gs_render::Look {
            outline: gs_render::Outline::Over,
            outline_width: 2.0,
            ..Default::default()
        },
        grid: None,
        focus: None,
        brush_color: [0, 0, 0],
        brush_opacity: 1.0,
        erase: false,
    };
    let r_finish = || -> Result<(), wgpu::PollError> {
        device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })?;
        Ok(())
    };
    let time = |name: &str, f: &mut dyn FnMut()| -> Result<(), wgpu::PollError> {
        const N: u32 = 20;
        f();
        r_finish()?;
        let start = Instant::now();
        for _ in 0..N {
            f();
            r_finish()?;
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / N as f64;
        println!("{name:18} {ms:6.2} ms");
        Ok(())
    };
    for sigma in [0.0, 3.0, 12.0, 45.0] {
        time(&format!("analyse sigma {sigma}"), &mut || {
            r.analyse(Measure::Lightness, sigma, Default::default())
        })?;
    }
    time("draw frame", &mut || r.render(&target, &frame))?;
    Ok(())
}
