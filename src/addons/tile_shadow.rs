//! The directional, BasicShadowMap path of the Three.js `TileShadowNode`.
//! Orthographic cameras divide the light's frustum into a top-first grid,
//! with a full-resolution depth layer for each cell.
use super::csm::render_shadow_maps;
use crate::lights::{LightShadow, ShadowCamera};
use crate::materials::{shadow_material, MeshBasicNodeMaterial};
use crate::math::{Matrix4, Vector3};
use crate::nodes::node::SettableValue;
use crate::nodes::tsl::{
    float, mix, normal_world, position_world, shadow_bias, shadow_intensity,
    shadow_map_compare_layer, shadow_normal_bias, to_const, uniform_settable, vec3_join, vec4_join,
};
use crate::nodes::{NodeRef, Type};
use crate::textures::DepthTexture;
use crate::{RenderTarget, Renderer, Scene};

struct Tile {
    shadow: LightShadow,
    matrix: SettableValue,
}

/// A directional shadow whose 2D frustum tiles occupy one GPU depth array.
pub struct TileShadowNode {
    columns: u32,
    rows: u32,
    tiles: Vec<Tile>,
    node: NodeRef,
    target: RenderTarget,
    material: Option<MeshBasicNodeMaterial>,
}

impl TileShadowNode {
    /// Allocate one depth layer per cell using the light's full map size.
    /// `index` is the position of the light in the renderer's sorted light list.
    pub fn new(index: usize, source: &LightShadow, columns: u32, rows: u32) -> Self {
        assert!(source.camera.is_orthographic() && columns > 0 && rows > 0);
        let count = columns.checked_mul(rows).expect("tile count overflow");
        let depth = DepthTexture::new_array(count);
        let target = RenderTarget::new(source.map_size.x as u32, source.map_size.y as u32);
        target.set_depth_texture(depth.clone());
        let world = position_world().add(normal_world().mul(shadow_normal_bias(index)));
        let mut tiles = Vec::with_capacity(count as usize);
        let mut visibility = float(1.);
        for layer in 0..count {
            let (transform, matrix) =
                uniform_settable(Type::Mat4, Matrix4::identity().elements.to_vec());
            let projected = transform.mul(vec4_join(vec![world.clone(), float(1.)]));
            let p = projected.xyz().div(projected.w());
            let coord = to_const(
                None,
                vec3_join(vec![
                    p.x(),
                    p.y().one_minus(),
                    p.z().add(shadow_bias(index)),
                ]),
            );
            let inside = coord
                .x()
                .greater_than_equal(0.)
                .and(coord.x().less_than_equal(1.))
                .and(coord.y().greater_than_equal(0.))
                .and(coord.y().less_than_equal(1.))
                .and(coord.z().less_than_equal(1.));
            let sample = shadow_map_compare_layer(&depth, coord.xy(), layer, coord.z());
            visibility = visibility.min(mix(
                float(1.),
                inside.select(sample, float(1.)),
                shadow_intensity(index),
            ));
            tiles.push(Tile {
                shadow: source.clone(),
                matrix,
            });
        }
        Self {
            columns,
            rows,
            tiles,
            node: visibility,
            target,
            material: Some(shadow_material(&MeshBasicNodeMaterial::new())),
        }
    }

    /// Install this graph on the original light's `shadow_node`.
    pub fn node(&self) -> NodeRef {
        self.node.clone()
    }

    /// Depth array in row-major order, with layer 0 at top left.
    pub fn depth(&self) -> DepthTexture {
        self.target.depth_texture().unwrap()
    }

    /// Tile cameras for frustum helpers and inspection.
    pub fn shadows(&self) -> impl Iterator<Item = &LightShadow> {
        self.tiles.iter().map(|tile| &tile.shadow)
    }

    /// Refit every tile to the light's current direction and orthographic bounds.
    pub fn update(&mut self, source: &LightShadow, position: Vector3, target: Vector3) {
        let ShadowCamera::Orthographic(full) = &source.camera else {
            panic!("TileShadowNode requires a directional light");
        };
        let width = (full.right - full.left) / self.columns as f64;
        let height = (full.top - full.bottom) / self.rows as f64;
        self.target
            .set_size(source.map_size.x as u32, source.map_size.y as u32);
        for (i, tile) in self.tiles.iter_mut().enumerate() {
            let left = full.left + (i as u32 % self.columns) as f64 * width;
            let top = full.top - (i as u32 / self.columns) as f64 * height;
            let shadow = &mut tile.shadow;
            shadow.map_size = source.map_size;
            shadow
                .camera
                .set_bounds(left, left + width, top, top - height);
            shadow.camera.set_near(full.near);
            shadow.camera.set_far(full.far);
            shadow.camera.update_projection_matrix();
            shadow.update_matrices(position, target);
            tile.matrix.set(shadow.matrix.elements.to_vec());
        }
    }

    /// Rasterize the casters once per tile, preserving all previously written layers.
    pub fn render_maps(&mut self, renderer: &mut Renderer, scene: &mut Scene) {
        let maps = self
            .tiles
            .iter_mut()
            .enumerate()
            .map(|(i, tile)| (&mut tile.shadow, &self.target, i as u32));
        render_shadow_maps(renderer, scene, &mut self.material, maps);
    }
}
