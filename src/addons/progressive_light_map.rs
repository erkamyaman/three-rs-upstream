//! GPU progressive light maps from Three's `ProgressiveLightMapGPU.js`.
//! Two half-float targets (the addon's mobile format) alternate as history
//! and destination. The material samples the second target on every frame.

use crate::materials::Side;
use crate::nodes::node::SettableValue;
use crate::nodes::tsl::{
    float, mix, output_property, texture_uv, uniform_settable, uv, uv1, vec2, vec4_join,
};
use crate::nodes::{NodeRef, Type};
use crate::renderer::RenderTargetOptions;
use crate::{
    plane_geometry, Color, Error, Group, Mesh, MeshBasicNodeMaterial, MeshPhongNodeMaterial,
    ObjectRef, PerspectiveCamera, RenderTarget, Renderer, Scene, Texture, TextureType,
};
use std::rc::Rc;

struct Pass {
    group: ObjectRef,
    blur: ObjectRef,
    receivers: Vec<ObjectRef>,
}

/// Accumulates lit, shadowed surfaces into a padded UV atlas. Source meshes
/// keep their scene parents. UV-space copies share the geometry and follow
/// each source's world transform, even if the original parent moves.
pub struct ProgressiveLightMap {
    scene: Scene,
    sources: Vec<ObjectRef>,
    targets: [RenderTarget; 2],
    passes: [Pass; 2],
    active: usize,
    blend: SettableValue,
}

fn invalid(reason: &str) -> Error {
    Error::UnsupportedFormat {
        what: "progressive light map",
        value: reason.into(),
    }
}

impl ProgressiveLightMap {
    /// Give each single-material mesh a tile. Requires position, UV and
    /// normal attributes. The dedicated baking lights move to a private scene.
    pub fn new(
        renderer: &mut Renderer,
        resolution: u32,
        meshes: &[ObjectRef],
        lights: &[ObjectRef],
    ) -> Result<Self, Error> {
        if resolution == 0 || meshes.is_empty() {
            return Err(invalid("empty atlas"));
        }
        if lights.iter().any(|l| l.borrow().light().is_none()) {
            return Err(invalid("expected a light"));
        }
        for source in meshes {
            let obj = source.borrow();
            let mesh = obj.mesh().ok_or_else(|| invalid("expected a mesh"))?;
            if mesh.material.is_none() {
                return Err(invalid("expected a single material"));
            }
            let attr = |name| {
                mesh.geometry
                    .get_attribute(name)
                    .ok_or_else(|| invalid("missing geometry attribute"))
            };
            let n = attr("position")?.count();
            if attr("normal")?.count() != n
                || attr("uv")?.count() != n
                || attr("uv")?.item_size != 2
            {
                return Err(invalid("inconsistent geometry attributes"));
            }
        }
        let target = || {
            let options = RenderTargetOptions {
                texture_type: TextureType::HalfFloat,
                ..Default::default()
            };
            RenderTarget::new_with_options(resolution, resolution, options)
        };
        let targets = [target()?, target()?];
        for target in &targets {
            renderer.init_render_target(target);
        }
        targets[1].texture().set_channel(1);
        let scene = Scene::new();
        for light in lights {
            scene.node.attach(light);
        }
        // potpack's equal-square case fills rows left-to-right. Its start
        // width rounds *up* before dividing by the padded tile size.
        let padding = 3. / f64::from(resolution);
        let size = 1. + padding * 2.;
        let start = (meshes.len() as f64 * size * size / 0.95).sqrt().ceil();
        let cols = (((start / size).floor() as usize).max(1)).min(meshes.len());
        let rows = meshes.len().div_ceil(cols);
        for (index, source) in meshes.iter().enumerate() {
            let mut object = source.borrow_mut();
            let mesh = object.mesh_mut().unwrap();
            let geometry = Rc::make_mut(&mut mesh.geometry);
            let mut coords = geometry.get_attribute("uv").unwrap().clone();
            for i in 0..coords.count() {
                let x = (coords.get_x(i) + (index % cols) as f64 * size + padding)
                    / (cols as f64 * size);
                let y = (coords.get_y(i) + (index / cols) as f64 * size + padding)
                    / (rows as f64 * size);
                coords.set_xy(i, x, 1. - y);
            }
            geometry.set_attribute("uv1", coords);
            mesh.material.as_mut().unwrap().light_map = Some(targets[1].texture());
            object.render_order = 1000. + (lights.len() + index) as f64;
            object.cast_shadow = true;
            object.receive_shadow = true;
        }
        let (window, blend) = uniform_settable(Type::F32, vec![100.]);
        let passes = [0, 1].map(|index| {
            let previous = targets[1 - index].texture();
            let group = Group::new();
            let blur = blur_plane(&previous, resolution);
            group.add(&blur);
            let mut uv_material = MeshPhongNodeMaterial::phong(Color::from_hex(0xffffff));
            uv_material.vertex_node = Some(clip_position(uv1().flip_y()));
            uv_material.output_node = Some(mix(
                texture_uv(&previous, uv1()),
                output_property(),
                float(1.).div(window.clone()),
            ));
            let receivers = meshes
                .iter()
                .map(|source| {
                    let object = source.borrow();
                    let receiver =
                        Mesh::new(object.mesh().unwrap().geometry.clone(), uv_material.clone());
                    {
                        let mut copy = receiver.borrow_mut();
                        copy.matrix_auto_update = false;
                        copy.frustum_culled = false;
                        copy.cast_shadow = true;
                        copy.receive_shadow = true;
                        copy.render_order = object.render_order;
                    }
                    group.add(&receiver);
                    receiver
                })
                .collect();
            scene.add(&group);
            Pass {
                group,
                blur,
                receivers,
            }
        });
        Ok(Self {
            scene,
            sources: meshes.to_vec(),
            targets,
            passes,
            active: 1,
            blend,
        })
    }

    /// Advance one accumulation step. A window of one discards old light.
    pub fn update(
        &mut self,
        renderer: &mut Renderer,
        camera: &mut PerspectiveCamera,
        window: f64,
        blur_edges: bool,
    ) {
        assert!(window.is_finite() && window >= 1.);
        self.blend.set(vec![window]);
        self.passes[1 - self.active].group.borrow_mut().visible = false;
        let pass = &self.passes[self.active];
        pass.group.borrow_mut().visible = true;
        pass.blur.borrow_mut().visible = blur_edges;
        for (mesh, receiver) in self.sources.iter().zip(&pass.receivers) {
            mesh.update_world_matrix(true, false);
            let mut copy = receiver.borrow_mut();
            copy.matrix = mesh.borrow().matrix_world;
            copy.matrix_world_needs_update = true;
        }
        let previous = renderer.render_target();
        renderer.set_render_target(Some(self.targets[self.active].clone()));
        renderer.render(&self.scene, camera);
        renderer.set_render_target(previous);
        self.active = 1 - self.active;
    }

    /// Second target, sampled by the visible meshes.
    pub fn light_map(&self) -> &RenderTarget {
        &self.targets[1]
    }

    /// First target, sampled by the addon's debug view.
    pub fn debug_map(&self) -> &RenderTarget {
        &self.targets[0]
    }

    /// A double-sided plane displaying the debug light map.
    pub fn debug_plane(&self) -> ObjectRef {
        let mut material = MeshBasicNodeMaterial::new();
        material.side = Side::Double;
        material.color_node = Some(texture_uv(&self.debug_map().texture(), uv().flip_y()));
        let plane = Mesh::new(Rc::new(plane_geometry(100., 100., 1, 1)), material);
        plane.borrow_mut().position.y = 250.;
        plane
    }
}

fn clip_position(coords: NodeRef) -> NodeRef {
    vec4_join(vec![
        coords.sub(vec2(0.5, 0.5)).mul(2.),
        float(1.),
        float(1.),
    ])
}

fn blur_plane(previous: &Texture, resolution: u32) -> ObjectRef {
    let mut material = MeshBasicNodeMaterial::new();
    material.vertex_node = Some(clip_position(uv()));
    let coord = uv().flip_y();
    let p = 0.5 / f64::from(resolution);
    let taps = [
        (p, 0.),
        (0., p),
        (0., -p),
        (-p, 0.),
        (p, p),
        (-p, p),
        (p, -p),
        (-p, -p),
    ];
    let sum = taps
        .into_iter()
        .map(|(x, y)| texture_uv(previous, coord.add(vec2(x, y))))
        .reduce(|a, b| a.add(b))
        .unwrap();
    material.fragment_node = Some(sum.div(8.));
    material.depth_write = false;
    let plane = Mesh::new(Rc::new(plane_geometry(1., 1., 1, 1)), material);
    plane.borrow_mut().frustum_culled = false;
    plane
}
