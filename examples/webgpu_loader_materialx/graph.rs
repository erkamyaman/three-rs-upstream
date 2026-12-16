//! The subset of MaterialXCompileRegistry and MaterialXNodeLibrary used by
//! the pinned 37 documents. Inputs are either literals or links to an earlier
//! node from the offline XML pass. Unsupported operations fail explicitly.
use serde_json::Value;
use std::collections::HashMap;
use three_rs::loaders::TextureLoader;
use three_rs::nodes::materialx::*;
use three_rs::nodes::tsl::*;
use three_rs::nodes::{NodeRef, Type};
use three_rs::textures::Wrapping;
use three_rs::Texture;

#[derive(Default)]
pub struct Textures(HashMap<String, Texture>);
impl Textures {
    pub fn get(&mut self, file: &Value) -> Texture {
        let name = file["path"].as_str().unwrap();
        self.0
            .entry(name.to_owned())
            .or_insert_with(|| {
                let path = if name.starts_with("Images/") {
                    super::prepared().join(name)
                } else {
                    three_rs::testing::three_js_dir()
                        .join("examples")
                        .join(name)
                };
                let texture = TextureLoader::new().load(path).expect("MaterialX image");
                texture.set_flip_y(false);
                texture.set_wrapping(Wrapping::Repeat, Wrapping::Repeat);
                texture
            })
            .clone()
    }
}

fn flip(uv: NodeRef) -> NodeRef {
    vec2_join(vec![uv.x(), uv.y().one_minus()])
}

pub struct Graph(Vec<Option<NodeRef>>);
impl Graph {
    pub fn compile(nodes: &[Value], textures: &mut Textures) -> Self {
        let mut graph = Self(Vec::with_capacity(nodes.len()));
        for node in nodes {
            let n = match node["type"].as_str().unwrap() {
                "surfaceshader" | "displacementshader" => None,
                ty => {
                    let kind = match ty {
                        "color3" | "vector3" => Type::Vec3,
                        "vector2" => Type::Vec2,
                        "float" => Type::F32,
                        _ => panic!("unknown MaterialX type {ty}"),
                    };
                    let value = graph.eval(node, kind, textures);
                    Some(value.to(kind))
                }
            };
            graph.0.push(n);
        }
        graph
    }

    pub fn input(&self, v: &Value) -> NodeRef {
        if let Some(number) = v.as_f64() {
            return float(number);
        }
        if let Some(values) = v.as_array() {
            let values = values
                .iter()
                .map(|v| v.as_f64().unwrap())
                .collect::<Vec<_>>();
            return match values[..] {
                [x, y] => vec2(x, y),
                [x, y, z] => vec3(x, y, z),
                _ => panic!("invalid MaterialX constant"),
            };
        }
        let index = v["ref"].as_u64().expect("missing MaterialX input") as usize;
        let value = self.0[index].clone().expect("expected material expression");
        match v["out"].as_str().unwrap() {
            "" => value,
            "outx" => value.x(),
            "outy" => value.y(),
            "outz" => value.z(),
            out => panic!("unknown MaterialX channel {out}"),
        }
    }

    fn eval(&self, node: &Value, kind: Type, textures: &mut Textures) -> NodeRef {
        let args = &node["inputs"];
        let get = |name: &str| self.input(&args[name]);
        let op = node["op"].as_str().unwrap();
        let texcoord = || flip(uv());
        match op {
            "texcoord" => texcoord(),
            "position" => position_local(),
            "time" => mx_timer(),
            "constant" => get("value"),
            "image" | "tiledimage" => {
                // MaterialX operates in bottom-left UV space, glTF and the
                // loader's texture uploads use top-left. Apply transforms
                // between the two flips, including negative and repeated UVs.
                let mut coord = if args["texcoord"].is_null() {
                    texcoord()
                } else {
                    get("texcoord")
                };
                if op == "tiledimage" {
                    coord = mx_transform_uv(get("uvtiling"), vec2(0., 0.), coord);
                }
                let file = &args["file"];
                let tex = textures.get(file);
                let sample = texture_uv(&tex, flip(coord));
                if file["srgb"] == true {
                    mx_srgb_texture_to_lin_rec709(sample.xyz())
                } else if kind == Type::F32 {
                    sample.x()
                } else {
                    sample.xyz()
                }
            }
            "rotate2d" => mx_rotate2d(get("in"), get("amount")),
            "rotate3d" => mx_rotate3d(get("in"), get("amount"), get("axis")),
            "place2d" => mx_place2d(
                get("texcoord"),
                get("pivot"),
                get("scale"),
                get("rotate"),
                get("offset"),
                Place2dOrder::Node(get("operationorder")),
            ),
            "separate2" | "separate3" | "convert" => get("in"),
            "combine2" => vec2_join(vec![get("in1"), get("in2")]),
            "combine3" => vec3_join(vec![get("in1"), get("in2"), get("in3")]),
            "fractal3d" => {
                mx_fractal_noise_float(get("position"), get("octaves").to(Type::I32), 2., 0.5, 1.)
            }
            "normalmap" => {
                let v = get("in");
                let decoded = v.mul(2.).sub(1.);
                let safe = mix(decoded, vec3(0., 0., 1.), v.dot(&v).equal(0.).to(Type::F32));
                let scale = args["scale"].as_f64().unwrap_or(1.);
                tangent_world()
                    .mul(safe.x().mul(scale))
                    .add(bitangent_world().mul(safe.y().mul(scale)))
                    .add(normal_world_geometry().mul(safe.z()))
                    .normalize()
            }
            "heighttonormal" => mx_heighttonormal(get("in"), get("scale"), texcoord()),
            "rgbtohsv" => mx_rgbtohsv(get("in")),
            "hsvtorgb" => mx_hsvtorgb(get("in")),
            "ifgreater" => mx_ifgreater(get("value1"), get("value2"), get("in1"), get("in2")),
            "mix" => mix(get("bg"), get("fg"), get("mix")),
            "add" => mx_add(get("in1"), get("in2")),
            "subtract" => mx_subtract(get("in1"), get("in2")),
            "multiply" => mx_multiply(get("in1"), get("in2")),
            "divide" => mx_divide(get("in1"), get("in2")),
            "power" => mx_power(get("in1"), get("in2")),
            "dotproduct" => get("in1").dot(get("in2")),
            "clamp" => get("in").clamp(0., 1.),
            "max" => get("in1").max(get("in2")),
            "sin" => get("in").sin(),
            _ => panic!("unsupported MaterialX operation {op}"),
        }
    }
}
