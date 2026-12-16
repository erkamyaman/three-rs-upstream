//! GPU light-probe volumes, after examples/jsm/lighting/LightProbeGrid.js.
//! Each probe integrates a captured cubemap over a Fibonacci sphere. One
//! compute invocation accumulates the nine SH coefficients in f32 and packs
//! them into the same seven padded RGBA16F slabs as Three's two raster passes.
//! This keeps all radiance data on the device, including during a rebake.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use crate::error::Error;
use crate::math::SphericalHarmonics3;
use crate::nodes::node::SettableValue;
use crate::nodes::tsl::{
    cube_texture_level, float, if_then, instance_index, int, loop_n, normal_world, position_world,
    sh_irradiance, smoothstep, storage_texture_3d, texture_3d_sampled, texture_store, to_const,
    to_var, to_varying, uint, uniform_settable, vec3, vec3_join, vec3s, vec4_join,
};
use crate::nodes::{ComputeFlow, NodeRef, Type};
use crate::{
    sphere_geometry, CubeCamera, CubeRenderTarget, CubeTexture, Data3DTexture, InstancedMesh,
    LightProbe, Matrix4, MeshBasicNodeMaterial, ObjectRef, Renderer, Scene, TextureType, Vector3,
};

const SAMPLES: i64 = 512;

fn projector(cube: &CubeTexture, atlas: &Data3DTexture, nz: u32) -> (ComputeFlow, SettableValue) {
    let (cell, location) = uniform_settable(Type::Vec3, vec![0.; 3]);
    let coefficients: [NodeRef; 9] = std::array::from_fn(|_| to_var(None, vec3s(0.)));
    let mut body = coefficients.to_vec();
    body.push(loop_n("i", int(SAMPLES), |i| {
        let f = i.to(Type::F32);
        let y = to_const(None, float(1.).sub(f.mul(2.).add(1.).div(SAMPLES as f64)));
        let r = y.mul(&y).one_minus().max(0.).sqrt();
        let phi = f.mul(std::f64::consts::PI * (3. - 5_f64.sqrt()));
        let dir = to_const(None, vec3_join(vec![r.mul(phi.cos()), y, r.mul(phi.sin())]));
        let radiance = to_const(None, cube_texture_level(cube, dir.clone(), float(0.)).xyz());
        let (x, y, z) = (dir.x(), dir.y(), dir.z());
        let basis = [
            float(0.282095),
            y.mul(0.488603),
            z.mul(0.488603),
            x.mul(0.488603),
            x.mul(&y).mul(1.092548),
            y.mul(&z).mul(1.092548),
            z.mul(&z).mul(3.).sub(1.).mul(0.315392),
            x.mul(&z).mul(1.092548),
            x.mul(&x).sub(y.mul(&y)).mul(0.546274),
        ];
        coefficients
            .iter()
            .zip(basis)
            .map(|(c, b)| c.add_assign(radiance.mul(b)))
            .collect()
    }));
    let c = coefficients.map(|v| v.mul(4. * std::f64::consts::PI / SAMPLES as f64));
    let pack = |a, b| vec4_join(vec![a, b]);
    let groups = [
        pack(c[0].xyz(), c[1].x()),
        pack(c[1].yz(), c[2].xy()),
        pack(c[2].z(), c[3].xyz()),
        pack(c[4].xyz(), c[5].x()),
        pack(c[5].yz(), c[6].xy()),
        pack(c[6].z(), c[7].xyz()),
        pack(c[8].xyz(), float(0.)),
    ];
    let storage = storage_texture_3d(atlas);
    for (t, value) in groups.into_iter().enumerate() {
        let base = cell.z().add((t * (nz as usize + 2) + 1) as f64);
        let store = |z| {
            texture_store(
                &storage,
                to_const(None, vec3_join(vec![cell.xy(), z])),
                value.clone(),
            )
        };
        body.push(store(base.clone()));
        // Duplicate boundary slices so trilinear filtering never mixes bands.
        body.push(if_then(cell.z().equal(0.), vec![store(base.sub(1.))]));
        body.push(if_then(
            cell.z().equal((nz - 1) as f64),
            vec![store(base.add(1.))],
        ));
    }
    let mut flow = ComputeFlow::new(body, 1);
    flow.workgroup_size = [1, 1, 1];
    flow.name = Some("LightProbeGrid projection".into());
    (flow, location)
}

fn evaluate(atlas: &Data3DTexture, nz: u32, uvw: NodeRef) -> NodeRef {
    let padded = (nz + 2) as f64;
    let base = uvw.z().mul(nz as f64).add(1.);
    let map = texture_3d_sampled(atlas);
    let s: [NodeRef; 7] = std::array::from_fn(|i| {
        let z = base.add(padded * i as f64).div(7. * padded);
        map.sample(vec3_join(vec![uvw.xy(), z]))
    });
    let c = [
        s[0].xyz(),
        vec3_join(vec![s[0].w(), s[1].xy()]),
        vec3_join(vec![s[1].zw(), s[2].x()]),
        s[2].swizzle("yzw"),
        s[3].xyz(),
        vec3_join(vec![s[3].w(), s[4].xy()]),
        vec3_join(vec![s[4].zw(), s[5].x()]),
        s[5].swizzle("yzw"),
        s[6].xyz(),
    ];
    sh_irradiance(normal_world(), |i| c[i].clone()).max(vec3s(0.))
}

// A progressive bake may span dozens of frames. Reuse the capture target,
// cameras and projection program while the lens and face size stay fixed.
struct Capture {
    lens: (u32, f64, f64),
    camera: CubeCamera,
    flow: ComputeFlow,
    cell: SettableValue,
}

/// A regular world-space grid of order-two spherical harmonics. Populate it
/// with a direct-light bake before adding its light and optional helper.
pub struct LightProbeGrid {
    /// Irradiance light, toggled through its visible flag.
    pub light: ObjectRef,
    atlas: Data3DTexture,
    capture: RefCell<Option<Capture>>,
    center: Vector3,
    size: Vector3,
    resolution: [u32; 3],
    falloff: f64,
}

impl LightProbeGrid {
    /// Each dimension spans at least two probes. Positive falloff fades the
    /// volume beyond its bounds, allowing adjacent rooms to overlap.
    pub fn new(center: Vector3, size: Vector3, resolution: [u32; 3], falloff: f64) -> Self {
        let [nx, ny, nz] = resolution;
        assert!(resolution.iter().all(|&n| n >= 2));
        assert!(size.x > 0. && size.y > 0. && size.z > 0.);
        let depth = nz
            .checked_add(2)
            .and_then(|n| n.checked_mul(7))
            .expect("probe atlas overflow");
        let atlas = Data3DTexture::storage(nx, ny, depth);
        atlas.set_format(wgpu::TextureFormat::Rgba16Float);
        let light = LightProbe::new(SphericalHarmonics3::default(), 1.);
        // Build in material scope. The position offset and SH normal must
        // both see BackSide flips, normal maps and instance transforms.
        let volume = atlas.clone();
        let evaluate_light = crate::nodes::tsl::inline_fn(0, Type::Vec3, move |_| {
            let range = vec3(size.x, size.y, size.z);
            let min = vec3(center.x, center.y, center.z).sub(range.mul(0.5));
            let res = vec3(nx, ny, nz);
            let steps = res.sub(1.);
            let spacing = range.div(&steps);
            let pos = position_world().add(normal_world().mul(spacing).mul(0.5));
            let uvw = pos
                .sub(&min)
                .div(&range)
                .saturate()
                .mul(steps)
                .div(&res)
                .add(vec3s(0.5).div(res));
            let mut irradiance = evaluate(&volume, nz, uvw);
            if falloff > 0. {
                let outside = min
                    .sub(position_world())
                    .max(0.)
                    .add(position_world().sub(min.add(range)).max(0.));
                irradiance = irradiance.mul(smoothstep(0., falloff, outside.length()).one_minus());
            }
            irradiance
        });
        let irradiance = crate::nodes::tsl::call(&evaluate_light, Vec::new());
        light.borrow_mut().light_mut().unwrap().color_node = Some(irradiance);
        Self {
            light,
            atlas,
            capture: RefCell::new(None),
            center,
            size,
            resolution,
            falloff,
        }
    }

    /// Number of probes on each axis.
    pub fn resolution(&self) -> [u32; 3] {
        self.resolution
    }

    /// World-space location of a probe on the inclusive bounding box.
    pub fn probe_position(&self, [x, y, z]: [u32; 3]) -> Vector3 {
        let [nx, ny, nz] = self.resolution;
        assert!(x < nx && y < ny && z < nz);
        let axis = |c: f64, width: f64, i: u32, n: u32| {
            c - width * 0.5 + i as f64 * width / (n - 1) as f64
        };
        Vector3::new(
            axis(self.center.x, self.size.x, x, nx),
            axis(self.center.y, self.size.y, y, ny),
            axis(self.center.z, self.size.z, z, nz),
        )
    }

    /// Project every probe of a static scene. Remove any other baked volumes
    /// and debug helpers before this pass to avoid indirect feedback.
    pub fn bake(
        &self,
        renderer: &mut Renderer,
        scene: &mut Scene,
        cubemap_size: u32,
        near: f64,
        far: f64,
    ) -> Result<(), Error> {
        self.bake_range(
            renderer,
            scene,
            cubemap_size,
            near,
            far,
            0..self.resolution.iter().product(),
        )
    }

    /// Bake part of the grid in Three's X-fastest, then Z, then Y order.
    /// Coefficients outside the range retain their previous values.
    pub fn bake_range(
        &self,
        renderer: &mut Renderer,
        scene: &mut Scene,
        cubemap_size: u32,
        near: f64,
        far: f64,
        range: Range<u32>,
    ) -> Result<(), Error> {
        let [nx, ny, nz] = self.resolution;
        if range.start > range.end || range.end > nx * ny * nz {
            return Err(Error::Object {
                reason: "Invalid light probe range".into(),
            });
        }
        if range.is_empty() {
            return Ok(());
        }
        let lens = (cubemap_size, near, far);
        let mut capture = self.capture.try_borrow_mut().map_err(|_| Error::Object {
            reason: "Recursive light probe bake".into(),
        })?;
        if capture.as_ref().is_none_or(|c| c.lens != lens) {
            let target = CubeRenderTarget::new(cubemap_size, TextureType::HalfFloat)?;
            target.texture.set_generate_mipmaps(false);
            let (flow, cell) = projector(&target.texture, &self.atlas, nz);
            let camera = CubeCamera::new(near, far, target);
            *capture = Some(Capture {
                lens,
                camera,
                flow,
                cell,
            });
        }
        let Capture {
            camera, flow, cell, ..
        } = capture.as_mut().unwrap();
        let visible = self.light.borrow().visible;
        self.light.borrow_mut().visible = false;
        let mut renderer = renderer.save_state();
        renderer.auto_clear = true;
        let result = renderer.with_static_shadows(|renderer| {
            for index in range {
                let (x, y, z) = (index % nx, index / (nx * nz), index / nx % nz);
                camera.node.borrow_mut().position = self.probe_position([x, y, z]);
                camera.update(renderer, scene);
                cell.set(vec![x as f64, y as f64, z as f64]);
                renderer.compute(flow)?;
            }
            Ok(())
        });
        self.light.borrow_mut().visible = visible;
        result
    }

    /// Freeze all seven packed SH bands in a separate GPU volume. Use this
    /// light during the next pass so each capture sees the same prior bounce,
    /// even when that pass spans several frames.
    pub fn snapshot(&self, renderer: &mut Renderer) -> Result<Self, Error> {
        let result = Self::new(self.center, self.size, self.resolution, self.falloff);
        result
            .light
            .borrow_mut()
            .light_mut()
            .unwrap()
            .light
            .intensity = self.light.borrow().light().unwrap().light.intensity;
        let [nx, ny, nz] = self.resolution;
        let i = instance_index();
        let coord = to_const(
            None,
            vec3_join(vec![
                i.modulo(uint(nx)),
                i.div(uint(nx)).modulo(uint(ny)),
                i.div(uint(nx * ny)),
            ]),
        );
        let bands = crate::nodes::tsl::texture_3d_load(&self.atlas, coord.clone());
        let write = texture_store(&storage_texture_3d(&result.atlas), coord, bands);
        renderer.compute(&ComputeFlow::new(
            vec![write],
            (nx * ny * (nz + 2) * 7) as usize,
        ))?;
        Ok(result)
    }

    /// One debug sphere per cell, evaluated at the probe's exact coordinates.
    pub fn helper(&self, radius: f64) -> ObjectRef {
        let [nx, ny, nz] = self.resolution;
        let i = instance_index();
        let cell = vec3_join(vec![
            i.modulo(uint(nx)),
            i.div(uint(nx)).modulo(uint(ny)),
            i.div(uint(nx * ny)),
        ]);
        let uvw = to_varying(None, cell.add(0.5).div(vec3(nx, ny, nz)));
        let mut material = MeshBasicNodeMaterial::new();
        material.fragment_node = Some(vec4_join(vec![evaluate(&self.atlas, nz, uvw), float(1.)]));
        let geometry = Rc::new(sphere_geometry(radius, 16, 16));
        let node = InstancedMesh::new(geometry, material, (nx * ny * nz) as usize);
        let mut matrix = Matrix4::identity();
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let p = self.probe_position([x, y, z]);
                    matrix.make_translation(p.x, p.y, p.z);
                    node.borrow_mut()
                        .set_matrix_at((x + nx * (y + ny * z)) as usize, &matrix);
                }
            }
        }
        node
    }
}
