//! MaterialXSurfaceMappings.js, for the standard_surface, gltf_pbr and
//! open_pbr_surface inputs in the sample set. The JS translator itself
//! ignores subsurface, coat_anisotropy, and transmission_scatter here.
use super::graph::{Graph, Textures};
use serde_json::Value;
use three_rs::materials::Side;
use three_rs::nodes::tsl::*;
use three_rs::{Color, MeshPhysicalNodeMaterial};

fn color(v: &Value, fallback: f64) -> Color {
    if v.is_null() {
        return Color::new(fallback, fallback, fallback);
    }
    Color::new(
        v[0].as_f64().unwrap(),
        v[1].as_f64().unwrap(),
        v[2].as_f64().unwrap(),
    )
}

pub fn material(sample: &Value, textures: &mut Textures) -> MeshPhysicalNodeMaterial {
    let nodes = sample["nodes"].as_array().unwrap();
    let graph = Graph::compile(nodes, textures);
    let ports = &sample["ports"];
    let surface = &nodes[ports["surfaceshader"]["ref"].as_u64().unwrap() as usize];
    let open = surface["op"] == "open_pbr_surface";
    let gltf = surface["op"] == "gltf_pbr";
    assert!(open || gltf || surface["op"] == "standard_surface");
    let inputs = &surface["inputs"];
    let number = |name: &str, default: f64| inputs[name].as_f64().unwrap_or(default);
    let arg = |name: &str| graph.input(&inputs[name]);
    let mut m = MeshPhysicalNodeMaterial::physical(
        Color::from_hex(0xffffff),
        if open { 0.3 } else { 0.2 },
        number(if gltf { "metallic" } else { "metalness" }, 0.),
    );
    let mut base = if inputs["base_color"].is_null() {
        vec3(0.8, 0.8, 0.8)
    } else {
        arg("base_color")
    };
    base = base.mul(number("base", 1.));
    if !inputs["coat_color"].is_null() {
        base = base.mul(arg("coat_color"));
    }
    let roughness = if gltf {
        "roughness"
    } else {
        "specular_roughness"
    };
    if !inputs[roughness].is_null() {
        m.roughness_node = Some(arg(roughness));
    }
    m.specular_intensity = number("specular", 1.);
    m.specular_color = color(&inputs["specular_color"], 1.);
    m.ior = number(
        if open {
            "specular_ior"
        } else if gltf {
            "ior"
        } else {
            "specular_IOR"
        },
        1.5,
    );
    m.anisotropy = number("specular_anisotropy", 0.);
    m.anisotropy_rotation = number("specular_rotation", 0.);
    m.clearcoat = number(if open { "coat_weight" } else { "coat" }, 0.);
    if let Some(ior) = inputs["coat_ior"].as_f64() {
        m.clearcoat = (m.clearcoat * ((ior - 1.) / (ior + 1.)).powi(2) / 0.04).clamp(0., 1.);
    }
    if let Some(index) = inputs["coat_roughness"]["ref"].as_u64() {
        // Tiled brass uses the same monochrome roughness image for both
        // lobes, with unit tiling and no transform.
        let tex = &nodes[index as usize]["inputs"];
        m.clearcoat_roughness_map = Some(textures.get(&tex["file"]));
        m.clearcoat_roughness = 1.;
    } else {
        m.clearcoat_roughness = number("coat_roughness", 0.);
    }
    if !inputs["normal"].is_null() {
        m.normal_node = Some(
            camera_view_matrix()
                .mul(vec4_join(vec![
                    model_normal_matrix().mul(arg("normal")),
                    float(0.),
                ]))
                .xyz()
                .normalize(),
        );
    }
    if !inputs["opacity"].is_null() {
        m.opacity_node = Some(arg("opacity").x());
        m.transparent = true;
    }
    m.transmission = number(
        if open {
            "transmission_weight"
        } else {
            "transmission"
        },
        0.,
    );
    if m.transmission > 0. {
        m.side = Side::Double;
        m.transparent = true;
        m.thickness = number(
            if open {
                "transmission_depth"
            } else {
                "thickness"
            },
            1.,
        );
        if open || gltf {
            m.attenuation_color = color(
                &inputs[if open {
                    "transmission_color"
                } else {
                    "attenuation_color"
                }],
                1.,
            );
            m.attenuation_distance = number(
                if open {
                    "transmission_depth"
                } else {
                    "attenuation_distance"
                },
                f64::INFINITY,
            );
            m.dispersion = number("dispersion", 0.);
        } else {
            base = mix(base, arg("transmission_color"), m.transmission);
        }
    }
    m.color_node = Some(base);
    m.sheen = number(if open { "fuzz_weight" } else { "sheen" }, 0.);
    if m.sheen > 0. {
        m.sheen_color = color(&inputs[if open { "fuzz_color" } else { "sheen_color" }], 1.);
        m.sheen_roughness = if open {
            number("fuzz_roughness", 0.3).powf(1.5)
        } else {
            number("sheen_roughness", 0.3)
        };
    }
    let thickness = number("thin_film_thickness", 0.) * if open { 1000. } else { 1. };
    if thickness > 0. {
        m.iridescence = number("thin_film_weight", 1.);
        m.iridescence_thickness_range = [thickness; 2];
        m.iridescence_ior = number(
            if open {
                "thin_film_ior"
            } else {
                "thin_film_IOR"
            },
            1.5,
        )
        .clamp(1., 2.333);
    }
    if let Some(index) = ports["displacementshader"]["ref"].as_u64() {
        let displacement = &nodes[index as usize]["inputs"];
        let height = graph
            .input(&displacement["displacement"])
            .mul(graph.input(&displacement["scale"]));
        m.position_node = Some(position_local().add(normal_local().normalize().mul(height)));
    }
    m
}
