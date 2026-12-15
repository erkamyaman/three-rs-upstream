fn toyImage(coord: vec2<f32>, resolution: vec2<f32>, seconds: f32) -> vec4<f32> {
    let fragCoord = vec2f(coord.x, resolution.y - coord.y);
    let uv = fragCoord / resolution;
    let p = uv * 6.;
    let warp = vec2f(moving(p, seconds), moving(p + 100., seconds));
    let water = mix(vec3f(.4,.6,1.), vec3f(.1,.2,1.), moving(p + warp, seconds));
    let firePos = fragCoord / resolution.x - vec2f(0., seconds * .3125);
    let flame = fire(firePos, 1. - uv.y);
    let blend = sin((seconds * .3 + .75) * 6.283185307179586) * .5 + .5;
    return mix(vec4f(water, 1.), flame, blend);
}

// Water noise from the page's first input (ShaderToy Mt2SzR).
fn lattice(p: vec2f) -> f32 {
    return fract(sin(p.x + p.y * 10000.) * 10000.);
}

fn octave(p: vec2f) -> f32 {
    let w = smoothstep(vec2f(0.), vec2f(1.), fract(p));
    let a = floor(p);
    let b = ceil(p);
    let low = mix(lattice(a), lattice(vec2f(b.x,a.y)), w.x);
    let high = mix(lattice(vec2f(a.x,b.y)), lattice(b), w.x);
    return mix(low, high, w.y);
}

fn fractal(p: vec2f) -> f32 {
    var val = 0.;
    for (var i=0u; i<5u; i++) {
        let f = f32(1u << i);
        val += octave(p * f) / f;
    }
    return val / 1.9375;
}

fn moving(p: vec2f, t: f32) -> f32 {
    return fractal(p + vec2f(fractal(p + t), fractal(p - t)));
}

// Five octaves of gradient noise from the second input (ShaderToy 3tcBzH).
fn cell(v: vec2f) -> f32 {
    return fract(sin(dot(v, vec2f(12.9898,78.233))) * 43758.5453);
}

fn fire(pos: vec2f, gradient: f32) -> vec4f {
    var n = 0.;
    var f = 10.;
    var amp = 1.;
    for (var i=0u; i<5u; i++) {
        let v = pos * f;
        let t = fract(v);
        let w = t * t * (3. - 2. * t);
        let a = floor(v);
        let b = floor(v + 1.);
        let low = mix(cell(a), cell(vec2f(b.x,a.y)), w.x);
        let high = mix(cell(vec2f(a.x,b.y)), cell(b), w.x);
        n += mix(low, high, w.y) * amp;
        f *= 2.;
        amp *= .5;
    }
    let edges = smoothstep(vec3f(0.), vec3f(n / 1.9375), gradient - vec3f(0.,.2,.4));
    let bright = vec4f(1., .65, .1, .25);
    let dark = vec4f(1., 0., .15, .0625);
    let band = mix(bright, dark, edges.x - edges.y);
    return mix(band, mix(bright, dark, .5), edges.y - edges.z) * edges.x;
}
