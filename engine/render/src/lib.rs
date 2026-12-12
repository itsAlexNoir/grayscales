//! GPU rendering with wgpu: value analysis, live strokes and compositing.
//!
//! The document on the CPU stays the source of truth. The GPU holds a copy of
//! the committed paint, plus the coverage of the stroke in progress.

pub use gs_analysis::Adjust;
use gs_analysis::Measure;
pub use gs_brush::{Stamp, Tip};
pub use gs_core::{Blend, Props, Tile};
use gs_core::{Layer, MAX_LAYERS, TILE, TILE_BYTES, TileKey};

const VALUE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
const COLOUR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const MAX_CUTS: usize = 16;
const MAX_COLOURS: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Colour,
    Gray,
    Values,
}

/// How the grid over the reference looks.
#[derive(Clone, Copy, Debug)]
pub struct GridStyle {
    /// Canvas pixels: the first line, and the distance between lines.
    pub origin: [f32; 2],
    pub spacing: [f32; 2],
    pub color: [u8; 3],
    pub opacity: f32,
    /// Line width in target pixels, so it looks the same at any scale.
    pub width: f32,
    pub diagonals: bool,
    /// Target pixels per pixel of the label font; 0 for no labels.
    pub label_size: f32,
}

/// One cell singled out from the rest of the reference.
#[derive(Clone, Copy, Debug)]
pub struct Focus {
    /// [left, top, right, bottom] in canvas pixels.
    pub rect: [f32; 4],
    /// How far everything else fades into the background, 0 to 1.
    pub fade: f32,
}

/// How the lines between value groups are shown.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Outline {
    #[default]
    Off,
    /// Over the values.
    Over,
    /// Dark lines alone on white.
    Lines,
    /// Light lines alone on black.
    Inverted,
}

/// One value group singled out.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Selection {
    pub group: u32,
    pub color: [u8; 3],
    /// Hide the other groups instead of colouring this one.
    pub isolate: bool,
}

/// The less common choices about a frame. The default changes nothing.
#[derive(Clone, Copy, Default)]
pub struct Look<'a> {
    pub adjust: Adjust,
    /// A colour for each value group, darkest first. Empty: even grays.
    pub palette: &'a [[u8; 3]],
    pub selection: Option<Selection>,
    pub outline: Outline,
    /// Outline width in target pixels.
    pub outline_width: f32,
    /// Mirror the picture left to right.
    pub flip: bool,
    /// Turn of the canvas about its top-left corner, in radians, clockwise on
    /// screen.
    pub rotation: f32,
    /// How each layer of paint is shown, bottom first. Empty: all as they are.
    pub layers: &'a [Props],
    /// The layer the stroke in progress belongs to.
    pub active: usize,
    /// How far the reference fades to white, 0 to 1.
    pub fade_reference: f32,
}

/// What to show. Everything here is cheap to change.
pub struct Frame<'a> {
    /// Where the canvas's top-left corner goes on the target, and its scale.
    pub origin: [f32; 2],
    pub scale: f32,
    pub view: View,
    pub cuts: &'a [u16],
    pub look: Look<'a>,
    pub grid: Option<GridStyle>,
    pub focus: Option<Focus>,
    pub brush_color: [u8; 3],
    pub brush_opacity: f32,
    pub erase: bool,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameUniform {
    view: [f32; 4],
    canvas: [f32; 4],
    brush: [f32; 4],
    misc: [f32; 4],
    value_scale: [f32; 4],
    cuts: [f32; MAX_CUTS],
    grid: [f32; 4],
    grid_color: [f32; 4],
    grid_style: [f32; 4],
    focus: [f32; 4],
    focus_style: [f32; 4],
    adjust: [f32; 4],
    select: [f32; 4],
    select_color: [f32; 4],
    palette: [[f32; 4]; MAX_COLOURS],
    layers: [[f32; 4]; MAX_LAYERS],
    layer_info: [f32; 4],
}

struct Values {
    block: u32,
    targets: [wgpu::Texture; 2],
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
    photo: wgpu::Texture,
    paint: wgpu::Texture,
    stroke: wgpu::Texture,
    predicted: wgpu::Texture,
    values: Values,
    value_pipeline: wgpu::RenderPipeline,
    blur_pipeline: wgpu::RenderPipeline,
    stamp_pipeline: wgpu::RenderPipeline,
    /// For brushes whose overlapping stamps add up.
    build_pipeline: wgpu::RenderPipeline,
    paint_layers: u32,
    display_pipeline: wgpu::RenderPipeline,
    display_shader: wgpu::ShaderModule,
    output: wgpu::TextureFormat,
    frame_buffer: wgpu::Buffer,
    canvas_buffer: wgpu::Buffer,
    sampler: wgpu::Sampler,
}

fn texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    let mut usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT;
    usage |= wgpu::TextureUsages::COPY_DST;
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: extent(width, height),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// One slice for each layer of paint.
fn paint_texture(device: &wgpu::Device, width: u32, height: u32, layers: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("paint"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOUR_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
    })
}

fn extent(width: u32, height: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

fn view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor::default())
}

fn uniform(device: &wgpu::Device, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: size as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

struct PipelineSpec<'a> {
    module: &'a wgpu::ShaderModule,
    vertex: &'a str,
    fragment: &'a str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    strip: bool,
}

fn pipeline(device: &wgpu::Device, spec: PipelineSpec) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(spec.fragment),
        layout: None,
        vertex: wgpu::VertexState {
            module: spec.module,
            entry_point: Some(spec.vertex),
            compilation_options: Default::default(),
            buffers: spec.buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: if spec.strip {
                wgpu::PrimitiveTopology::TriangleStrip
            } else {
                wgpu::PrimitiveTopology::TriangleList
            },
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: spec.module,
            entry_point: Some(spec.fragment),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: spec.format,
                blend: spec.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn begin_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

impl Renderer {
    /// `photo` is RGBA8 and fixes the canvas size. `output` is the format of
    /// the target given to `render`; it must not be an sRGB format.
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        output: wgpu::TextureFormat,
        photo_rgba: &[u8],
        width: u32,
        height: u32,
    ) -> Self {
        assert_eq!(photo_rgba.len(), (width * height * 4) as usize);
        let passes = device.create_shader_module(wgpu::include_wgsl!("shaders.wgsl"));
        let stamps = device.create_shader_module(wgpu::include_wgsl!("stamp.wgsl"));
        let display = device.create_shader_module(wgpu::include_wgsl!("display.wgsl"));
        let full_screen = |module, fragment, format| PipelineSpec {
            module,
            vertex: "full",
            fragment,
            format,
            blend: None,
            buffers: &[],
            strip: false,
        };
        let value_pipeline = pipeline(&device, full_screen(&passes, "value", VALUE_FORMAT));
        let blur_pipeline = pipeline(&device, full_screen(&passes, "blur", VALUE_FORMAT));
        let display_pipeline = pipeline(&device, full_screen(&display, "show", output));
        // Keep the larger coverage, so a stroke does not build up on itself.
        let max = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        // New coverage fills part of what is left.
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrc,
            operation: wgpu::BlendOperation::Add,
        };
        let stamping = |component| {
            pipeline(
                &device,
                PipelineSpec {
                    module: &stamps,
                    vertex: "corner",
                    fragment: "cover",
                    format: VALUE_FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: component,
                        alpha: component,
                    }),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: 16,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x4],
                    })],
                    strip: true,
                },
            )
        };
        let stamp_pipeline = stamping(max);
        let build_pipeline = stamping(add);

        let photo = texture(&device, width, height, COLOUR_FORMAT);
        queue.write_texture(
            photo.as_image_copy(),
            photo_rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
            extent(width, height),
        );
        let canvas_buffer = uniform(&device, 16);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let values = Values {
            block: 1,
            targets: std::array::from_fn(|_| texture(&device, width, height, VALUE_FORMAT)),
        };
        let renderer = Renderer {
            paint: paint_texture(&device, width, height, 1),
            paint_layers: 1,
            build_pipeline,
            stroke: texture(&device, width, height, VALUE_FORMAT),
            predicted: texture(&device, width, height, VALUE_FORMAT),
            frame_buffer: uniform(&device, size_of::<FrameUniform>()),
            photo,
            values,
            value_pipeline,
            blur_pipeline,
            stamp_pipeline,
            display_pipeline,
            display_shader: display,
            output,
            canvas_buffer,
            sampler,
            width,
            height,
            device,
            queue,
        };
        renderer.clear_stroke();
        renderer
    }

    fn run_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        source: &wgpu::Texture,
        target: &wgpu::Texture,
        params: [f32; 8],
    ) {
        // A buffer per pass: writes to a shared one would all land before the passes run.
        let buffer = uniform(&self.device, 32);
        self.queue
            .write_buffer(&buffer, 0, bytemuck::cast_slice(&params));
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view(source)),
                },
            ],
        });
        let target = view(target);
        let mut pass = begin_pass(encoder, &target, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Recomputes the value image. Call when the measure or simplification
    /// changes. `sigma` is the blur's standard deviation in canvas pixels.
    pub fn analyse(&mut self, measure: Measure, sigma: f32, adjust: Adjust) {
        // Large blurs run on a smaller image: cheaper, and no different to see.
        let block = (sigma / 4.0).ceil().max(1.0) as u32;
        let (w, h) = (self.width.div_ceil(block), self.height.div_ceil(block));
        if block != self.values.block {
            self.values = Values {
                block,
                targets: std::array::from_fn(|_| texture(&self.device, w, h, VALUE_FORMAT)),
            };
        }
        let [first, second] = &self.values.targets;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let lightness = (measure == Measure::Lightness) as u32 as f32;
        self.run_pass(
            &mut encoder,
            &self.value_pipeline,
            &self.photo,
            first,
            [
                block as f32,
                lightness,
                0.0,
                0.0,
                adjust.brightness,
                adjust.contrast,
                adjust.saturation,
                0.0,
            ],
        );
        let small = sigma / block as f32;
        if small > 0.0 {
            let blur = &self.blur_pipeline;
            self.run_pass(
                &mut encoder,
                blur,
                first,
                second,
                [1.0, 0.0, small, 0.0, 0.0, 0.0, 0.0, 0.0],
            );
            self.run_pass(
                &mut encoder,
                blur,
                second,
                first,
                [0.0, 1.0, small, 0.0, 0.0, 0.0, 0.0, 0.0],
            );
        }
        self.queue.submit([encoder.finish()]);
    }

    /// Sends all the paint again, as when layers come, go or change order.
    pub fn set_layers(&mut self, layers: &[Layer]) {
        self.paint_layers = layers.len().clamp(1, MAX_LAYERS) as u32;
        // A new texture starts empty.
        self.paint = paint_texture(&self.device, self.width, self.height, self.paint_layers);
        for (index, layer) in layers.iter().enumerate() {
            self.upload_paint(index, layer, &layer.keys());
        }
    }

    /// Shows values worked out on the CPU instead of by `analyse`, until the
    /// next call of it. `block` is how many canvas pixels each value covers, and
    /// `data` holds one for each block, row by row.
    pub fn set_values(&mut self, block: u32, data: &[u8]) {
        let block = block.max(1);
        let (w, h) = (self.width.div_ceil(block), self.height.div_ceil(block));
        assert_eq!(data.len(), (w * h) as usize);
        if block != self.values.block {
            self.values = Values {
                block,
                targets: std::array::from_fn(|_| texture(&self.device, w, h, VALUE_FORMAT)),
            };
        }
        self.queue.write_texture(
            self.values.targets[0].as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w),
                rows_per_image: None,
            },
            extent(w, h),
        );
    }

    /// Replaces the photo with another of the same size. Call `analyse` after.
    pub fn set_photo(&self, photo_rgba: &[u8]) {
        assert_eq!(photo_rgba.len(), (self.width * self.height * 4) as usize);
        self.queue.write_texture(
            self.photo.as_image_copy(),
            photo_rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.width * 4),
                rows_per_image: None,
            },
            extent(self.width, self.height),
        );
    }

    /// Copies committed paint to the GPU for the given tiles of one layer.
    pub fn upload_paint(&self, index: usize, layer: &Layer, keys: &[TileKey]) {
        let blank = vec![0; TILE_BYTES];
        for &key in keys {
            let bytes = layer.tile(key).map_or(&blank[..], |tile| &tile.0);
            self.upload_tile(index, key, bytes);
        }
    }

    fn upload_tile(&self, index: usize, (tx, ty): TileKey, bytes: &[u8]) {
        let t = TILE as u32;
        let (x, y) = (tx * t, ty * t);
        if index >= self.paint_layers as usize || x >= self.width || y >= self.height {
            return;
        }
        let mut to = self.paint.as_image_copy();
        to.origin = wgpu::Origin3d {
            x,
            y,
            z: index as u32,
        };
        self.queue.write_texture(
            to,
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(t * 4),
                rows_per_image: None,
            },
            extent(t.min(self.width - x), t.min(self.height - y)),
        );
    }

    /// Shows other tiles in place of a layer's own, as while moving a part of
    /// it. `upload_paint` puts the layer's own back.
    pub fn upload_tiles(&self, index: usize, tiles: &[(TileKey, Tile)]) {
        for (key, tile) in tiles {
            self.upload_tile(index, *key, &tile.0);
        }
    }

    /// Draws more of the stroke in progress.
    pub fn add_stamps(&self, stamps: &[Stamp], tip: Tip) {
        if !stamps.is_empty() {
            self.draw_stamps(&self.stroke, stamps, tip, wgpu::LoadOp::Load);
        }
    }

    /// Replaces the guess at where the stroke goes next. Empty removes it.
    pub fn set_predicted(&self, stamps: &[Stamp], tip: Tip) {
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        self.draw_stamps(&self.predicted, stamps, tip, clear);
    }

    fn draw_stamps(
        &self,
        target: &wgpu::Texture,
        stamps: &[Stamp],
        tip: Tip,
        load: wgpu::LoadOp<wgpu::Color>,
    ) {
        // Queued writes land before the next submission, which is this one.
        self.queue.write_buffer(
            &self.canvas_buffer,
            0,
            bytemuck::cast_slice(&[
                self.width as f32,
                self.height as f32,
                tip.hardness,
                tip.grain,
            ]),
        );
        let data: Vec<[f32; 4]> = stamps
            .iter()
            .map(|s| [s.x, s.y, s.radius, s.alpha])
            .collect();
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size_of_val(&data[..]).max(16) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&buffer, 0, bytemuck::cast_slice(&data));
        let chosen = if tip.build {
            &self.build_pipeline
        } else {
            &self.stamp_pipeline
        };
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &chosen.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: self.canvas_buffer.as_entire_binding(),
            }],
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let target = view(target);
            let mut pass = begin_pass(&mut encoder, &target, load);
            pass.set_pipeline(chosen);
            pass.set_bind_group(0, &bind, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..4, 0..stamps.len() as u32);
        }
        self.queue.submit([encoder.finish()]);
    }

    /// Call once a stroke has been committed to the document, or dropped.
    pub fn clear_stroke(&self) {
        let plain = Tip {
            hardness: 1.0,
            grain: 0.0,
            build: false,
        };
        self.set_predicted(&[], plain);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        begin_pass(
            &mut encoder,
            &view(&self.stroke),
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
        );
        self.queue.submit([encoder.finish()]);
    }

    pub fn render(&self, target: &wgpu::TextureView, frame: &Frame) {
        self.render_with(&self.display_pipeline, target, frame);
    }

    fn render_with(
        &self,
        pipeline: &wgpu::RenderPipeline,
        target: &wgpu::TextureView,
        frame: &Frame,
    ) {
        fn filled<const N: usize>(values: impl Iterator<Item = f32>) -> [f32; N] {
            let mut out = [0.0; N];
            out.iter_mut().zip(values).for_each(|(o, v)| *o = v);
            out
        }
        let grid = frame.grid.unwrap_or(GridStyle {
            origin: [0.0, 0.0],
            spacing: [1.0, 1.0],
            color: [0, 0, 0],
            opacity: 0.0,
            width: 0.0,
            diagonals: false,
            label_size: 0.0,
        });
        let focus = frame.focus.unwrap_or(Focus {
            rect: [0.0; 4],
            fade: 0.0,
        });
        let block = self.values.block;
        let c = frame.brush_color;
        let rgb = |c: [u8; 3], a: f32| {
            [
                c[0] as f32 / 255.0,
                c[1] as f32 / 255.0,
                c[2] as f32 / 255.0,
                a,
            ]
        };
        let look = frame.look;
        let mut palette = [[0.0; 4]; MAX_COLOURS];
        for (slot, &colour) in palette.iter_mut().zip(look.palette) {
            *slot = rgb(colour, 1.0);
        }
        let (mode, group, colour) = match look.selection {
            Some(s) if s.isolate => (2.0, s.group, s.color),
            Some(s) => (1.0, s.group, s.color),
            None => (0.0, 0, [0; 3]),
        };
        let mut layers = [[0.0; 4]; MAX_LAYERS];
        for (i, slot) in layers.iter_mut().enumerate() {
            let p = look.layers.get(i).copied().unwrap_or_default();
            *slot = [
                p.opacity,
                p.blend as u8 as f32,
                p.clip as u8 as f32,
                p.visible as u8 as f32,
            ];
        }
        let data = FrameUniform {
            layers,
            layer_info: [
                self.paint_layers as f32,
                look.active as f32,
                look.fade_reference,
                0.0,
            ],
            view: [
                frame.origin[0],
                frame.origin[1],
                frame.scale,
                frame.view as u8 as f32,
            ],
            canvas: [
                self.width as f32,
                self.height as f32,
                frame.cuts.len().min(MAX_CUTS) as f32,
                look.outline as u8 as f32,
            ],
            brush: [
                c[0] as f32 / 255.0,
                c[1] as f32 / 255.0,
                c[2] as f32 / 255.0,
                frame.brush_opacity,
            ],
            misc: [
                frame.erase as u8 as f32,
                look.flip as u8 as f32,
                look.outline_width.max(1.0),
                look.palette.len().min(MAX_COLOURS) as f32,
            ],
            value_scale: [
                1.0 / (self.width.div_ceil(block) * block) as f32,
                1.0 / (self.height.div_ceil(block) * block) as f32,
                0.0,
                0.0,
            ],
            cuts: filled(frame.cuts.iter().map(|&v| v as f32)),
            grid: [
                grid.origin[0],
                grid.origin[1],
                grid.spacing[0],
                grid.spacing[1],
            ],
            grid_color: [
                grid.color[0] as f32 / 255.0,
                grid.color[1] as f32 / 255.0,
                grid.color[2] as f32 / 255.0,
                grid.opacity,
            ],
            grid_style: [
                grid.width,
                grid.diagonals as u8 as f32,
                frame.grid.is_some() as u8 as f32,
                grid.label_size,
            ],
            focus: focus.rect,
            focus_style: [focus.fade, look.rotation.cos(), look.rotation.sin(), 0.0],
            adjust: [
                look.adjust.brightness,
                look.adjust.contrast,
                look.adjust.saturation,
                0.0,
            ],
            select: [mode, group as f32, 0.0, 0.0],
            select_color: rgb(colour, 1.0),
            palette,
        };
        self.queue
            .write_buffer(&self.frame_buffer, 0, bytemuck::bytes_of(&data));
        let textures = [
            view(&self.photo),
            view(&self.values.targets[0]),
            self.paint.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            }),
            view(&self.stroke),
            view(&self.predicted),
        ];
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: self.frame_buffer.as_entire_binding(),
        }];
        entries.extend(
            (1..)
                .zip(&textures)
                .map(|(binding, t)| wgpu::BindGroupEntry {
                    binding,
                    resource: wgpu::BindingResource::TextureView(t),
                }),
        );
        entries.push(wgpu::BindGroupEntry {
            binding: 6,
            resource: wgpu::BindingResource::Sampler(&self.sampler),
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = begin_pass(
                &mut encoder,
                target,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            );
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
    }

    /// Shows a surface texture that has been rendered to.
    pub fn present(&self, texture: wgpu::SurfaceTexture) {
        self.queue.present(texture);
    }

    /// Waits until the GPU has finished all submitted work.
    pub fn finish(&self) -> Result<(), wgpu::PollError> {
        self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })?;
        Ok(())
    }

    /// Renders a frame the size of the canvas and reads it back as RGBA8.
    pub fn snapshot(&self, frame: &Frame) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let (w, h) = (self.width, self.height);
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent(w, h),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOUR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        if self.output == COLOUR_FORMAT {
            self.render(&view(&target), frame);
        } else {
            // A screen's format, such as BGRA: export needs its own pipeline.
            let spec = PipelineSpec {
                module: &self.display_shader,
                vertex: "full",
                fragment: "show",
                format: COLOUR_FORMAT,
                blend: None,
                buffers: &[],
                strip: false,
            };
            self.render_with(&pipeline(&self.device, spec), &view(&target), frame);
        }
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            extent(w, h),
        );
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        self.finish()?;
        rx.recv()??;
        let data = buffer.slice(..).get_mapped_range()?;
        Ok(data
            .chunks_exact(row as usize)
            .flat_map(|r| &r[..(w * 4) as usize])
            .copied()
            .collect())
    }
}

/// A device without a window, for tests, timing and snapshots.
pub async fn headless() -> Result<(wgpu::Device, wgpu::Queue), Box<dyn std::error::Error>> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = instance.request_adapter(&Default::default()).await?;
    Ok(adapter.request_device(&Default::default()).await?)
}
