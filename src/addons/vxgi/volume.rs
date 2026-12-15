//! Storage textures need independent views for each explicitly generated
//! 3D mip, which the TSL texture path does not expose. Keep those views,
//! the atomics and all cone tracing on the renderer's WebGPU device.
use super::collect::Grid;
use super::Frame;
use crate::renderer::Renderer;
use crate::textures::Texture;
use wgpu::util::DeviceExt;
use wgpu::{BindingResource as Resource, Device, TextureFormat as Format, TextureView as View};

const KERNELS: &str = concat!(
    include_str!("voxelize.wgsl"),
    "\n",
    include_str!("trace.wgsl"),
    "\n",
    include_str!("lighting.wgsl"),
    "\n",
    include_str!("directional.wgsl"),
    "\n",
    include_str!("screen.wgsl")
);

struct Mips {
    texture: wgpu::Texture,
    levels: Vec<View>,
    all: View,
}

impl Mips {
    fn new(device: &Device, size: [u32; 3], levels: u32, format: Format, label: &str) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: size[2],
            },
            dimension: wgpu::TextureDimension::D3,
            mip_level_count: levels,
            sample_count: 1,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let all = texture.create_view(&Default::default());
        let levels = (0..levels)
            .map(|level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        Self {
            texture,
            all,
            levels,
        }
    }
}

fn output(device: &Device, tex: &Texture, width: u32, height: u32) -> View {
    if tex.size() != (width, height) || !tex.has_gpu() {
        tex.set_size(width, height);
        tex.set_gpu(device.create_texture(&wgpu::TextureDescriptor {
            label: Some("VXGI screen output"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            dimension: wgpu::TextureDimension::D2,
            mip_level_count: 1,
            sample_count: 1,
            format: tex.format(),
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        }));
    }
    tex.with_gpu(|texture| texture.create_view(&Default::default()))
}

struct Kernel {
    name: &'static str,
    pipeline: wgpu::ComputePipeline,
}
impl Kernel {
    fn dispatch(
        &self,
        device: &Device,
        cmd: &mut wgpu::CommandEncoder,
        groups: [u32; 3],
        bindings: &[(u32, Resource<'_>)],
    ) {
        let entries: Vec<_> = bindings
            .iter()
            .map(|(binding, resource)| wgpu::BindGroupEntry {
                binding: *binding,
                resource: resource.clone(),
            })
            .collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(self.name),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut pass = cmd.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(self.name),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
    }
    fn mips(&self, device: &Device, cmd: &mut wgpu::CommandEncoder, field: &Mips, dest: u32) {
        let size = field.texture.size();
        for (i, pair) in field.levels.windows(2).enumerate() {
            let groups = [size.width, size.height, size.depth_or_array_layers]
                .map(|n| (n >> (i + 1)).div_ceil(4));
            self.dispatch(
                device,
                cmd,
                groups,
                &[
                    (5, Resource::TextureView(&pair[0])),
                    (dest, Resource::TextureView(&pair[1])),
                ],
            );
        }
    }
}

pub(super) struct Volume {
    pub frame: Frame,
    params: wgpu::Buffer,
    faces: wgpu::Buffer,
    occupancy: wgpu::Buffer,
    owners: wgpu::Buffer,
    direct: Mips,
    radiance: [Mips; 2],
    opacity: Mips,
    directional: Option<Mips>,
    sampler: wgpu::Sampler,
    voxelize: Kernel,
    resolve: Kernel,
    opacity_mip: Kernel,
    radiance_mip: Kernel,
    directional_mip: Kernel,
    inject_point: Kernel,
    inject_sun: Kernel,
    inject_cone: Kernel,
    bounce: Kernel,
    screen: Kernel,
    needs_voxelization: bool,
    previous_lighting: Option<super::Lighting>,
}

impl Volume {
    pub fn new(device: &Device, grid: Grid) -> Self {
        let limits = device.limits();
        assert!(
            std::mem::size_of_val(grid.triangles.as_slice())
                <= limits.max_storage_buffer_binding_size as usize
                && grid.triangles.len().div_ceil(64)
                    <= limits.max_compute_workgroups_per_dimension as usize,
            "VXGI split triangle count exceeds the device's storage or dispatch limits"
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("VXGI"),
            source: wgpu::ShaderSource::Wgsl(KERNELS.into()),
        });
        let kernel = |name: &'static str| Kernel {
            name,
            pipeline: device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: None,
                module: &module,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            }),
        };
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("VXGI settings"),
            size: std::mem::size_of::<Frame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let faces = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("VXGI world triangles"),
            usage: wgpu::BufferUsages::STORAGE,
            contents: if grid.triangles.is_empty() {
                &[0u8; 80]
            } else {
                bytemuck::cast_slice(&grid.triangles)
            },
        });
        let storage = |name| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(name),
                size: 4 * grid.size.into_iter().map(u64::from).product::<u64>(),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let radiance = |name| Mips::new(device, grid.size, grid.levels, Format::Rgba16Float, name);
        let [x, y, z] = grid.size;
        let [a, b, c] = grid.min;
        Self {
            frame: Frame {
                corner_voxel: [a, b, c, grid.voxel],
                grid: [x, y, z, grid.levels - 1],
                counts: [grid.triangles.len() as u32, 0, 0, 0],
                ..Default::default()
            },
            params,
            faces,
            occupancy: storage("VXGI occupancy"),
            owners: storage("VXGI triangle ids"),
            direct: Mips::new(device, grid.size, 1, Format::Rgba16Float, "VXGI direct"),
            radiance: [radiance("VXGI radiance"), radiance("VXGI ping-pong")],
            directional: None,
            opacity: Mips::new(
                device,
                grid.size,
                grid.levels,
                Format::Rgba8Unorm,
                "VXGI opacity",
            ),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            voxelize: kernel("voxelize"),
            resolve: kernel("resolve"),
            opacity_mip: kernel("opacityMip"),
            radiance_mip: kernel("radianceMip"),
            directional_mip: kernel("directionalMip"),
            inject_point: kernel("injectPoint"),
            inject_sun: kernel("injectSun"),
            inject_cone: kernel("injectCone"),
            bounce: kernel("bounce"),
            screen: kernel("screen"),
            needs_voxelization: true,
            previous_lighting: None,
        }
    }

    fn build_radiance(&self, device: &Device, cmd: &mut wgpu::CommandEncoder, index: usize) {
        let Some(field) = &self.directional else {
            self.radiance_mip
                .mips(device, cmd, &self.radiance[index], 6);
            return;
        };
        let [x, y, z, _] = self.frame.grid;
        let mut child = &self.radiance[index].levels[0];
        for (level, dst) in field.levels.iter().enumerate() {
            self.directional_mip.dispatch(
                device,
                cmd,
                [x, y, z].map(|n| (n >> (level + 1)).div_ceil(4)),
                &[
                    (0, self.params.as_entire_binding()),
                    (1, self.faces.as_entire_binding()),
                    (3, self.owners.as_entire_binding()),
                    (5, Resource::TextureView(child)),
                    (6, Resource::TextureView(dst)),
                    (11, Resource::TextureView(&self.opacity.levels[level])),
                ],
            );
            child = dst;
        }
    }

    pub fn render(
        &mut self,
        renderer: &Renderer,
        shade: Option<wgpu::Texture>,
        state: &super::State,
    ) {
        let device = renderer.device();
        let queue = renderer.queue();
        let mut cmd = device.create_command_encoder(&Default::default());
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&self.frame));
        let [x, y, z, _] = self.frame.grid;
        let groups = [x, y, z].map(|n| n.div_ceil(4));
        let base = || {
            [
                (0, self.params.as_entire_binding()),
                (1, self.faces.as_entire_binding()),
                (2, self.occupancy.as_entire_binding()),
                (3, self.owners.as_entire_binding()),
            ]
        };
        if self.needs_voxelization {
            cmd.clear_buffer(&self.occupancy, 0, None);
            cmd.clear_buffer(&self.owners, 0, None);
            if self.frame.counts[0] > 0 {
                self.voxelize.dispatch(
                    device,
                    &mut cmd,
                    [self.frame.counts[0].div_ceil(64), 1, 1],
                    &base(),
                );
            }
            self.resolve.dispatch(
                device,
                &mut cmd,
                groups,
                &[
                    (0, self.params.as_entire_binding()),
                    (2, self.occupancy.as_entire_binding()),
                    (4, Resource::TextureView(&self.opacity.levels[0])),
                ],
            );
            self.opacity_mip.mips(device, &mut cmd, &self.opacity, 4);
            self.needs_voxelization = false;
        }
        let key = super::Lighting::new(&self.frame, shade.is_some(), state.settings.get().bounces);
        // All passes are ordered. The bounce reads the old hierarchy before
        // its successor is built, so one optional scratch volume suffices.
        if key.directional && self.directional.is_none() {
            self.directional = Some(Mips::new(
                device,
                [x * 3, y / 2, z / 2],
                self.frame.grid[3],
                Format::Rgba16Float,
                "VXGI directional",
            ));
        } else if !key.directional {
            self.directional = None;
        }
        let directional = |index: usize| {
            (
                18,
                Resource::TextureView(
                    self.directional
                        .as_ref()
                        .map_or(&self.radiance[index].all, |f| &f.all),
                ),
            )
        };
        let sampling = || {
            [
                (10, Resource::Sampler(&self.sampler)),
                (11, Resource::TextureView(&self.opacity.all)),
            ]
        };
        if state.lighting_dirty.replace(false) || self.previous_lighting != Some(key) {
            let mut index = key.bounces as usize % 2;
            let view = shade.as_ref().map(|texture| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(if self.frame.light_position[3] == 1. {
                        wgpu::TextureViewDimension::Cube
                    } else {
                        wgpu::TextureViewDimension::D2
                    }),
                    ..Default::default()
                })
            });
            let mut entries = base().to_vec();
            entries.push((6, Resource::TextureView(&self.radiance[index].levels[0])));
            entries.push((7, Resource::TextureView(&self.direct.levels[0])));
            entries.push((10, Resource::Sampler(&self.sampler)));
            let inject = match view.as_ref() {
                Some(v) if self.frame.light_position[3] == 1. => {
                    entries.push((8, Resource::TextureView(v)));
                    &self.inject_point
                }
                Some(v) => {
                    entries.push((9, Resource::TextureView(v)));
                    &self.inject_sun
                }
                None => {
                    entries.push((11, Resource::TextureView(&self.opacity.all)));
                    entries.push((12, Resource::TextureView(&self.radiance[1 - index].all)));
                    entries.push(directional(1 - index));
                    &self.inject_cone
                }
            };
            inject.dispatch(device, &mut cmd, groups, &entries);
            self.build_radiance(device, &mut cmd, index);
            for _ in 0..key.bounces {
                let mut entries = base().to_vec();
                entries.extend(sampling());
                entries.push((
                    6,
                    Resource::TextureView(&self.radiance[1 - index].levels[0]),
                ));
                entries.push((12, Resource::TextureView(&self.radiance[index].all)));
                entries.push((13, Resource::TextureView(&self.direct.all)));
                entries.push(directional(index));
                self.bounce.dispatch(device, &mut cmd, groups, &entries);
                index = 1 - index;
                self.build_radiance(device, &mut cmd, index);
            }
            self.previous_lighting = Some(key);
        }
        let depth = state
            .depth
            .inner()
            .borrow()
            .gpu
            .as_ref()
            .expect("VXGI requires a rendered pre-pass")
            .create_view(&Default::default());
        let normal = state
            .normal
            .with_gpu(|gpu| gpu.create_view(&Default::default()));
        let (width, height) = state.normal.size();
        let gi = output(device, &state.gi, width, height);
        let ao = output(device, &state.ao, width, height);
        let [sampler, opacity] = sampling();
        let bindings = [
            (0, self.params.as_entire_binding()),
            sampler,
            opacity,
            (12, Resource::TextureView(&self.radiance[0].all)),
            (14, Resource::TextureView(&depth)),
            (15, Resource::TextureView(&normal)),
            (16, Resource::TextureView(&gi)),
            (17, Resource::TextureView(&ao)),
            directional(0),
        ];
        self.screen.dispatch(
            device,
            &mut cmd,
            [width.div_ceil(8), height.div_ceil(8), 1],
            &bindings,
        );
        queue.submit([cmd.finish()]);
    }
}
