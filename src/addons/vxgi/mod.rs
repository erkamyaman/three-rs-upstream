//! Voxel cone tracing from the two three.js VXGI pages. Static mesh geometry
//! is voxelized once, a moving point or directional source re-injects light,
//! and the camera samples the volume on each frame. This subset implements
//! isotropic and directional radiance, one shadowed emitter and standard perspective depth.
mod collect;
mod volume;

use crate::lights::{LightKind, LightObject};
use crate::nodes::frame::{register_texture_update, texture_update};
use crate::nodes::tsl::texture_uv;
use crate::nodes::{NodeRef, NodeUpdate, NodeUpdateType};
use crate::renderer::{Renderer, SceneRef};
use crate::textures::{DepthTexture, Texture};
use crate::{ObjectRef, PerspectiveCamera};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Optional volume inspection in place of the normal GI screen pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VoxelView {
    /// Trace the visible surfaces.
    #[default]
    Off,
    /// Show the first occupied voxel's radiance.
    Radiance,
    /// Show coverage from the three axis projections.
    Opacity,
}

/// Runtime controls. Geometry invalidation is explicit via [VxgiNode::rebuild].
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// Number of cones traced at each surface.
    pub cones: u32,
    /// Full cone angle in degrees.
    pub cone_angle: f32,
    /// Fraction of a mip texel advanced per step.
    pub step_scale: f32,
    /// World-space limit, or zero for the volume boundary.
    pub max_distance: f32,
    /// Initial normal offset in voxels.
    pub normal_offset: f32,
    /// Ambient occlusion falloff distance.
    pub ao_distance: f32,
    /// Ambient occlusion exponent.
    pub ao_intensity: f32,
    /// Minimum visibility after occlusion.
    pub min_visibility: f32,
    /// Scale the gathered indirect light.
    pub gi_intensity: f32,
    /// Indirect iterations after direct injection.
    pub bounces: u32,
    /// Composite six viewing directions separately in higher mips.
    pub directional_radiance: bool,
    /// Rotate the cones over a 64-frame sequence.
    pub temporal: bool,
    /// Show a slice of the voxel hierarchy.
    pub debug: VoxelView,
    /// Mip level for the debug view.
    pub debug_level: f32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            cones: 3,
            cone_angle: 40.,
            step_scale: 0.5,
            max_distance: 0.,
            normal_offset: 1.5,
            ao_distance: 1.,
            ao_intensity: 1.,
            min_visibility: 0.,
            gi_intensity: 1.,
            bounces: 1,
            directional_radiance: false,
            temporal: true,
            debug: VoxelView::Off,
            debug_level: 0.,
        }
    }
}

#[derive(Default, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Frame {
    corner_voxel: [f32; 4],
    grid: [u32; 4],
    counts: [u32; 4],
    trace: [f32; 4],
    occlusion: [f32; 4],
    intensity: [f32; 4],
    light_position: [f32; 4],
    light_direction: [f32; 4],
    light_color: [f32; 4],
    shadow: [f32; 4],
    shadow_matrix: [f32; 16],
    projection_inverse: [f32; 16],
    world: [f32; 16],
}

// The camera, time and final screen controls never invalidate a static bake.
#[derive(PartialEq, Clone, Copy)]
struct Lighting {
    data: [[f32; 4]; 4],
    matrix: [f32; 16],
    step: f32,
    max_distance: f32,
    bounces: u32,
    has_map: bool,
    directional: bool,
}
impl Lighting {
    fn new(frame: &Frame, has_map: bool, bounces: u32) -> Self {
        Self {
            data: [
                frame.light_position,
                frame.light_direction,
                frame.light_color,
                frame.shadow,
            ],
            matrix: frame.shadow_matrix,
            step: frame.trace[0],
            max_distance: frame.trace[1],
            bounces,
            has_map,
            directional: frame.intensity[2] != 0.,
        }
    }
}

struct State {
    depth: DepthTexture,
    normal: Texture,
    camera: Rc<RefCell<PerspectiveCamera>>,
    scene: SceneRef,
    model: ObjectRef,
    light: ObjectRef,
    resolution: u32,
    ao: Texture,
    gi: Texture,
    settings: Cell<Settings>,
    volume: RefCell<Option<volume::Volume>>,
    lighting_dirty: Cell<bool>,
}

/// Keep the node alive while either screen-space output is in use.
pub struct VxgiNode(Rc<State>);
impl VxgiNode {
    /// The pre-pass should output RGB-packed view normals and regular depth.
    /// Pass the mesh subtree to voxelize separately to omit the sky.
    /// Resolution is limited to 8..=128 along the longest axis to bound
    /// the cubic storage used by the volume and its six-direction mip chain.
    pub fn new(
        depth: &DepthTexture,
        normal: &Texture,
        scene: SceneRef,
        camera: Rc<RefCell<PerspectiveCamera>>,
        model: ObjectRef,
        light: ObjectRef,
        resolution: u32,
    ) -> Self {
        assert!(
            (8..=128).contains(&resolution),
            "VXGI resolution must be in 8..=128"
        );
        let state = Rc::new(State {
            depth: depth.clone(),
            normal: normal.clone(),
            scene,
            camera,
            model,
            light,
            resolution,
            ao: Texture::render_target(1, 1, wgpu::TextureFormat::Rgba8Unorm),
            gi: Texture::render_target(1, 1, wgpu::TextureFormat::Rgba16Float),
            settings: Cell::new(Settings::default()),
            volume: RefCell::new(None),
            lighting_dirty: Cell::new(false),
        });
        register_texture_update(state.ao.id(), &state);
        register_texture_update(state.gi.id(), &state);
        Self(state)
    }
    /// Sample ambient visibility.
    pub fn ao(&self, uv: NodeRef) -> NodeRef {
        texture_uv(&self.0.ao, uv).x()
    }
    /// Sample diffuse irradiance in scene-linear space.
    pub fn gi(&self, uv: NodeRef) -> NodeRef {
        texture_uv(&self.0.gi, uv).rgb()
    }
    /// Current trace and lighting parameters.
    pub fn settings(&self) -> Settings {
        self.0.settings.get()
    }
    /// Apply controls on the next frame.
    pub fn set_settings(&self, s: Settings) {
        assert!((1..=64).contains(&s.cones) && s.step_scale > 0. && s.bounces <= 8);
        self.0.settings.set(s);
    }
    /// Invalidate geometry and lighting after mesh or material edits.
    pub fn rebuild(&self) {
        self.0.volume.borrow_mut().take();
    }
    /// Invalidate just the illumination after changing shadow casters.
    pub fn relight(&self) {
        self.0.lighting_dirty.set(true);
    }
    /// The allocated volume dimensions and number of split triangles.
    pub fn grid(&self) -> Option<([u32; 3], u32)> {
        self.0.volume.borrow().as_ref().map(|v| {
            let [x, y, z, _] = v.frame.grid;
            ([x, y, z], v.frame.counts[0])
        })
    }
}

impl State {
    fn light_uniforms(&self, renderer: &Renderer, frame: &mut Frame) -> Option<wgpu::Texture> {
        let object = self.light.borrow();
        let light = object.light().expect("VXGI requires an analytic light");
        assert!(matches!(
            light.kind,
            LightKind::Point | LightKind::Directional
        ));
        let p = LightObject::world_position(&object.matrix_world);
        let mut d = p;
        d.sub(&light.target_world_position()).normalize();
        let mut color = light.light.color;
        color.multiply_scalar(light.light.intensity);
        frame.light_position = [
            p.x as f32,
            p.y as f32,
            p.z as f32,
            if light.kind == LightKind::Point {
                1.
            } else {
                0.
            },
        ];
        frame.light_direction = [d.x as f32, d.y as f32, d.z as f32, light.distance as f32];
        frame.light_color = [
            color.r as f32,
            color.g as f32,
            color.b as f32,
            light.decay as f32,
        ];
        if !renderer.shadow_map_enabled || !object.cast_shadow {
            return None;
        }
        let shadow = light.shadow.as_ref()?;
        frame.shadow = [
            shadow.bias as f32,
            shadow.camera.near() as f32,
            shadow.camera.far() as f32,
            0.,
        ];
        frame.shadow_matrix = shadow.matrix.elements.map(|x| x as f32);
        // The renderer sorts the active lights by object id.
        let mut index = 0;
        let layers = self.camera.borrow().node.borrow().layers;
        self.scene.borrow().node.traverse_visible(&mut |node| {
            let candidate = node.borrow();
            if candidate.light().is_some()
                && candidate.id < object.id
                && layers.test(&candidate.layers)
            {
                index += 1
            }
        });
        renderer.shadow_depth(index)
    }
}

impl NodeUpdate for State {
    fn update_before_type(&self) -> NodeUpdateType {
        NodeUpdateType::Frame
    }
    fn update_before(&self, renderer: &mut Renderer) -> bool {
        // The pre-pass must never consume its own result.
        if let Some(pass) = texture_update(self.normal.id()) {
            let mut r = renderer.save_state();
            r.context_ao = None;
            r.update_before_node(&pass);
        }
        let mut volume = self.volume.borrow_mut();
        let v = volume.get_or_insert_with(|| {
            volume::Volume::new(
                renderer.device(),
                collect::Grid::new(&self.model, self.resolution),
            )
        });
        let f = &mut v.frame;
        let s = self.settings.get();
        f.counts[1] = s.cones;
        f.counts[2] = if s.temporal {
            (renderer.node_frame().frame_id % 64) as u32
        } else {
            0
        };
        f.counts[3] = s.debug as u32;
        f.trace = [
            s.step_scale,
            if s.max_distance > 0. {
                s.max_distance
            } else {
                1e10
            },
            s.cone_angle,
            s.normal_offset,
        ];
        f.occlusion = [s.ao_distance, s.ao_intensity, s.min_visibility, 0.];
        f.intensity = [
            s.gi_intensity,
            s.debug_level,
            if s.directional_radiance && f.grid[3] > 0 {
                1.
            } else {
                0.
            },
            0.,
        ];
        let camera = self.camera.borrow();
        f.projection_inverse = camera.projection_matrix_inverse.elements.map(|x| x as f32);
        f.world = camera.node.borrow().matrix_world.elements.map(|x| x as f32);
        let shadow = self.light_uniforms(renderer, f);
        v.render(renderer, shadow, self);
        true
    }
}
