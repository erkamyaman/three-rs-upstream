//! A single instanced, back-to-front draw. Keeping the source data static
//! means camera rotations only have to replace the permutation of splat IDs.
use super::spz::Splat;
use three_rs::nodes::tsl::texture;
use three_rs::{
    ColorSpace, MeshBasicNodeMaterial, PerspectiveCamera, QuadMesh, Renderer, Texture, Vector3,
};
use wgpu::util::DeviceExt;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const BINS: usize = 4096;

pub struct Draw {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    view: wgpu::Buffer,
    indices: wgpu::Buffer,
    target: wgpu::TextureView,
    display: QuadMesh,
    order: Vec<u32>,
    bins: Vec<u16>,
    last: Vector3,
}

impl Draw {
    pub fn new(renderer: &Renderer, points: &[Splat]) -> Self {
        let device = renderer.device();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("SPZ"),
            source: wgpu::ShaderSource::Wgsl(include_str!("draw.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Gaussian splats"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let data = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("SPZ data"),
            contents: bytemuck::cast_slice(points),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let make = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let view = make("camera", 176, wgpu::BufferUsages::UNIFORM);
        let indices = make(
            "depth order",
            points.len() as u64 * 4,
            wgpu::BufferUsages::STORAGE,
        );
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("splat draw"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: view.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: data.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: indices.as_entire_binding(),
                },
            ],
        });
        let (w, h) = renderer.size();
        let gpu = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("splat color"),
            size: wgpu::Extent3d {
                width: w as u32,
                height: h as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let target = gpu.create_view(&Default::default());
        let image = Texture::external(gpu, ColorSpace::LinearSrgb);
        let mut material = MeshBasicNodeMaterial::new();
        // The page switches its working space to sRGB before blending.
        // Decode once here so the final canvas transfer restores that output.
        material.color_node = Some(three_rs::nodes::tsl::srgb_to_working(texture(&image)));
        let display = QuadMesh::new(material);
        Self {
            pipeline,
            bind_group,
            view,
            indices,
            target,
            display,
            order: vec![0; points.len()],
            bins: vec![0; points.len()],
            last: Vector3::new(0., 0., 0.),
        }
    }

    fn sort(&mut self, points: &[Splat], center: Vector3, radius: f64, direction: Vector3) {
        let mut counts = [0usize; BINS];
        let scale = (BINS - 1) as f64 / (2. * radius);
        let base = radius + center.dot(&direction);
        for (splat, bin) in points.iter().zip(&mut self.bins) {
            let depth = base - splat.center().dot(&direction);
            let i = BINS - 1 - ((depth * scale) as usize).min(BINS - 1);
            *bin = i as u16;
            counts[i] += 1;
        }
        let mut start = 0;
        for count in &mut counts {
            let n = *count;
            *count = start;
            start += n;
        }
        for (index, bin) in self.bins.iter().enumerate() {
            let slot = &mut counts[*bin as usize];
            self.order[*slot] = index as u32;
            *slot += 1;
        }
        self.last = direction;
    }

    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        camera: &PerspectiveCamera,
        points: &[Splat],
        center: Vector3,
        radius: f64,
        hit: Option<Vector3>,
    ) {
        let mut mv = camera.matrix_world_inverse.elements;
        let direction = Vector3::new(mv[2], mv[6], mv[10]).normalized();
        if direction.dot(&self.last) < 0.9995 {
            self.sort(points, center, radius, direction);
            renderer
                .queue()
                .write_buffer(&self.indices, 0, bytemuck::cast_slice(&self.order));
        }
        for c in &mut mv[4..12] {
            *c = -*c;
        }
        let eye = camera.node.borrow().position;
        let (w, h) = renderer.size();
        let mut u = [0f32; 44];
        u[..16].copy_from_slice(&mv.map(|x| x as f32));
        u[16..32].copy_from_slice(&camera.projection_matrix.elements.map(|x| x as f32));
        u[32..40].copy_from_slice(&[
            eye.x as f32,
            -eye.y as f32,
            -eye.z as f32,
            0.,
            w as f32,
            h as f32,
            0.,
            0.,
        ]);
        if let Some(p) = hit {
            u[40..].copy_from_slice(&[
                p.x as f32,
                -p.y as f32,
                -p.z as f32,
                (radius / 50.).max(0.0001) as f32,
            ]);
        }
        renderer
            .queue()
            .write_buffer(&self.view, 0, bytemuck::cast_slice(&u));
        let mut cmd = renderer
            .device()
            .create_command_encoder(&Default::default());
        {
            let mut draw = cmd.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ellipsoid projections"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.target,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 7. / 255.,
                            g: 8. / 255.,
                            b: 15. / 255.,
                            a: 1.,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            draw.set_pipeline(&self.pipeline);
            draw.set_bind_group(0, &self.bind_group, &[]);
            draw.draw(0..6, 0..points.len() as u32);
            if hit.is_some() {
                draw.draw(6..12, 0..1);
            }
        }
        renderer.queue().submit([cmd.finish()]);
        renderer.render_quad(&self.display);
        // The presentation quad resets the frame counters. Include the raw
        // WGPU draw and the optional marker in the same frame.
        let stats = &mut renderer.info_mut().render;
        stats.calls += 1 + u64::from(hit.is_some());
        stats.triangles += 2 * (points.len() as u64 + u64::from(hit.is_some()));
    }
}
