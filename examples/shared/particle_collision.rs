// Common to the rain and snow compute pages. The orthographic pass records
// world coordinates on the same XZ grid the subsequent dispatch samples.
use three_rs::materials::Blending;
use three_rs::nodes::tsl::{hash, instance_index, position_world, texture_uv};
use three_rs::nodes::{ComputeFlow, NodeRef};
use three_rs::renderer::RenderTargetOptions;
use three_rs::testing::DeterministicRandom;
use three_rs::{
    MeshBasicNodeMaterial, OrthographicCamera, RenderTarget, Renderer, Scene, TextureFilter,
    TextureType, Vector3,
};

pub struct Collision {
    pub camera: OrthographicCamera,
    target: RenderTarget,
    material: Option<MeshBasicNodeMaterial>,
}

impl Collision {
    pub fn new(height_only: bool) -> Self {
        let mut camera = OrthographicCamera::new(-50., 50., 50., -50., 0.1, 50.);
        camera.object.position.y = 50.;
        camera.look_at(&Vector3::ZERO);
        if !height_only {
            camera.object.layers.disable_all();
        }
        camera.object.layers.enable(1);

        let mut options = RenderTargetOptions::default();
        options.texture_type = TextureType::HalfFloat;
        options.min_filter = TextureFilter::Nearest;
        options.mag_filter = TextureFilter::Nearest;
        let target = RenderTarget::new_with_options(1024, 1024, options).unwrap();
        let mut material = MeshBasicNodeMaterial::new();
        if height_only {
            target.set_red_format();
            material.blending = Blending::No;
            material.fog = false;
            material.color_node = Some(position_world().y());
        } else {
            material.color_node = Some(position_world());
        }
        target.texture().set_generate_mipmaps(false);
        Self {
            camera,
            target,
            material: Some(material),
        }
    }

    pub fn sample(&self, position: &NodeRef) -> NodeRef {
        texture_uv(&self.target.texture(), position.xz().add(50.).div(100.))
    }

    pub fn update(&mut self, renderer: &mut Renderer, scene: &mut Scene, particles: &ComputeFlow) {
        // Keep the override material's identity stable between frames.
        std::mem::swap(&mut scene.override_material, &mut self.material);
        renderer.set_render_target(Some(self.target.clone()));
        renderer.render(scene, &mut self.camera);
        renderer.compute(particles).unwrap();
        std::mem::swap(&mut scene.override_material, &mut self.material);
        renderer.set_render_target(None);
    }
}

pub fn seeds() -> (NodeRef, NodeRef, NodeRef, f64) {
    let mut rng = DeterministicRandom::new();
    // Five draws precede computeInit in the deterministic inspector run.
    // NodeBuilder.generateConst uses Math.round for uint literals.
    rng.skip(5);
    let mut rand = || hash(instance_index().add((rng.next() * 0xff_ffff as f64).round() as u32));
    (hash(instance_index()), rand(), rand(), rng.next())
}
