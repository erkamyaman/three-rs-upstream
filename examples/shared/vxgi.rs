// The same depth, packed view normal, velocity and GI graph feeds both pages.
use std::cell::RefCell;
use std::rc::Rc;
use three_rs::addons::vxgi::{VoxelView, VxgiNode};
use three_rs::nodes::display::{traa, TraaNode};
use three_rs::nodes::mrt;
use three_rs::nodes::tsl::{
    float, normal_view, pack_normal_to_rgb, screen_uv, uv, vec3_join, vec4_join,
};
use three_rs::nodes::velocity::velocity;
use three_rs::textures::TextureType;
use three_rs::{pass, ObjectRef, PassNode, PerspectiveCamera, RenderPipeline, Renderer, Scene};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Output {
    #[default]
    Combined,
    Occlusion,
    Indirect,
    Direct,
}

pub struct Pipeline {
    pub gi: VxgiNode,
    pub output: Output,
    _pre: PassNode,
    _traa: TraaNode,
    beauty: PassNode,
    direct: PassNode,
    temporal: RenderPipeline,
    raw: RenderPipeline,
    last: Option<Output>,
}

impl Pipeline {
    pub fn new(
        scene: Rc<RefCell<Scene>>,
        camera: Rc<RefCell<PerspectiveCamera>>,
        model: ObjectRef,
        emitter: ObjectRef,
        resolution: u32,
    ) -> Self {
        let mut pre = pass(scene.clone(), camera.clone());
        pre.set_transparent(false);
        pre.set_mrt(mrt(vec![
            ("output", pack_normal_to_rgb(normal_view())),
            ("velocity", velocity()),
        ]));
        for name in ["output", "depth", "velocity"] {
            let _ = pre.texture_node(name);
        }
        pre.texture().set_texture_type(TextureType::UnsignedByte);
        let gi = VxgiNode::new(
            &pre.depth_texture(),
            &pre.texture(),
            scene.clone(),
            camera.clone(),
            model,
            emitter,
            resolution,
        );
        let beauty = pass(scene.clone(), camera.clone());
        beauty.set_context_gi(gi.ao(screen_uv()), gi.gi(screen_uv()));
        let direct = pass(scene, camera.clone());
        let traa = traa(
            &beauty.texture(),
            &pre.depth_texture(),
            &pre.texture_named("velocity"),
            camera,
        );
        let mut temporal = RenderPipeline::new();
        traa.attach(&mut temporal);
        temporal.output_node = Some(traa.node());
        Self {
            gi,
            output: Output::Combined,
            _pre: pre,
            _traa: traa,
            beauty,
            direct,
            temporal,
            raw: RenderPipeline::new(),
            last: None,
        }
    }
    pub fn render(&mut self, renderer: &mut Renderer) {
        let settings = self.gi.settings();
        let output = if settings.debug != VoxelView::Off {
            Output::Indirect
        } else {
            self.output
        };
        if output == Output::Combined && settings.temporal {
            self.temporal.render(renderer);
            return;
        }
        if self.last != Some(output) {
            self.raw.output_node = Some(match output {
                Output::Combined => self.beauty.node(),
                Output::Indirect => vec4_join(vec![self.gi.gi(uv()), float(1.)]),
                Output::Occlusion => {
                    let ao = self.gi.ao(uv());
                    vec4_join(vec![vec3_join(vec![ao.clone(), ao.clone(), ao]), float(1.)])
                }
                Output::Direct => self.direct.node(),
            });
            self.last = Some(output);
        }
        self.raw.render(renderer);
    }
}
