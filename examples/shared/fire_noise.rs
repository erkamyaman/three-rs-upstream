// WGSL equivalent of examples/jsm/tsl/math/curlNoise.js. Preserve the
// different permutations and remaps of all three vector-noise components.
use std::rc::Rc;
use three_rs::nodes::code::CodeDef;
use three_rs::nodes::tsl::{call_wgsl, code, wgsl_fn};
use three_rs::nodes::NodeRef;

#[derive(Clone)]
pub struct Noise {
    simplex: Rc<CodeDef>,
    vector: Rc<CodeDef>,
}
impl Noise {
    pub fn new() -> Self {
        let permute = wgsl_fn(
            r#"
fn firePermute(x:vec4<f32>) -> vec4<f32> {
    let p = x * x * 34.0 + x;
    return p - 289.0 * floor(p / 289.0);
}"#,
            vec![],
        );
        let simplex = wgsl_fn(
            r#"
fn fireSimplex(v:vec3<f32>) -> f32 {
    let c=vec2f(1.0/6.0, 1.0/3.0);
    var i=floor(v + vec3f(dot(v,c.yyy)));
    let x0=v-i + vec3f(dot(i,c.xxx));
    let g=step(x0.yzx,x0);
    let l=vec3f(1.0)-g;
    let i1=min(g,l.zxy);
    let i2=max(g,l.zxy);
    let x1=x0-i1+c.xxx;
    let x2=x0-i2+c.yyy;
    let x3=x0-vec3f(0.5);
    i=i-289.0*floor(i/289.0);
    let p=firePermute(firePermute(firePermute(i.zzzz + vec4f(0.0,i1.z,i2.z,1.0))
              + i.yyyy + vec4f(0.0,i1.y,i2.y,1.0)) + i.xxxx + vec4f(0.0,i1.x,i2.x,1.0));
    let ns=0.142857142857*vec3f(2.0,0.5,1.0) - vec3f(0.0,1.0,0.0);
    let j=p-49.0*floor(p*ns.z*ns.z);
    let xx=floor(j*ns.z);
    let x=xx*ns.x+ns.yyyy;
    let y=floor(j-7.0*xx)*ns.x+ns.yyyy;
    let h=vec4f(1.0)-abs(x)-abs(y);
    let b0=vec4f(x.xy,y.xy);
    let b1=vec4f(x.zw,y.zw);
    let sh=-step(h,vec4f(0.0));
    let a0=b0.xzyw+(floor(b0)*2.0+vec4f(1.0)).xzyw*sh.xxyy;
    let a1=b1.xzyw+(floor(b1)*2.0+vec4f(1.0)).xzyw*sh.zzww;
    let p0=normalize(vec3f(a0.xy,h.x));
    let p1=normalize(vec3f(a0.zw,h.y));
    let p2=normalize(vec3f(a1.xy,h.z));
    let p3=normalize(vec3f(a1.zw,h.w));
    let m=max(vec4f(0.6)-vec4f(dot(x0,x0),dot(x1,x1),dot(x2,x2),dot(x3,x3)),vec4f(0.));
    return 0.5+12.0*dot(m*m*m,vec4f(dot(p0,x0),dot(p1,x1),dot(p2,x2),dot(p3,x3)));
}"#,
            vec![code(&permute)],
        );
        let vector = wgsl_fn(
            r#"
fn fireNoise3(p:vec3<f32>) -> vec3<f32> {
    return vec3f(fireSimplex(p*2.0-vec3f(1.0)),
        fireSimplex(p.yzx+vec3f(-19.1,33.4,47.2))*2.0-1.0,
        fireSimplex((p.zxy+vec3f(74.2,-124.5,99.4))*2.0-vec3f(1.0)));
}"#,
            vec![code(&simplex)],
        );
        Self { simplex, vector }
    }
    pub fn simplex(&self, p: NodeRef) -> NodeRef {
        call_wgsl(&self.simplex, vec![("v", p)])
    }
    pub fn vector(&self, p: NodeRef) -> NodeRef {
        call_wgsl(&self.vector, vec![("p", p)])
    }
}
