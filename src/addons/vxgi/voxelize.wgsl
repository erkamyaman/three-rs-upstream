// VXGIVolume. One work item per split triangle. Project along the dominant
// normal, intersect against conservative pixel squares, then cover the
// triangle's depth interval at each accepted 2x2x2 sub-voxel.
struct Frame {
    cornerVoxel: vec4f,
    grid: vec4u,
    counts: vec4u,
    trace: vec4f,
    occlusion: vec4f,
    intensity: vec4f,
    lightPosition: vec4f,
    lightDirection: vec4f,
    lightColor: vec4f,
    shadow: vec4f,
    shadowMatrix: mat4x4f,
    projectionInverse: mat4x4f,
    world: mat4x4f,
}
struct Triangle {
    a: vec4f, b: vec4f, c: vec4f, albedo: vec4f, emission: vec4f,
}
@group(0) @binding(0) var<uniform> params: Frame;
@group(0) @binding(1) var<storage, read> triangles: array<Triangle>;
@group(0) @binding(2) var<storage, read_write> coverage: array<atomic<u32>>;
@group(0) @binding(3) var<storage, read_write> owners: array<atomic<u32>>;
@group(0) @binding(4) var dstOpacity: texture_storage_3d<rgba8unorm, write>;
@group(0) @binding(5) var srcMip: texture_3d<f32>;
@group(0) @binding(6) var dstRadiance: texture_storage_3d<rgba16float, write>;

fn linearIndex(id: vec3u) -> u32 {
    return id.x + params.grid.x * (id.y + params.grid.y * id.z);
}

fn project(p: vec3f, useZ: bool, useY: bool) -> vec3f {
    return select(select(p.yzx, p.zxy, useY), p, useZ);
}

fn edge(a: vec2f, b: vec2f, orientation: f32, p: vec2f) -> bool {
    let n = vec2f(a.y - b.y, b.x - a.x) * orientation;
    return dot(n, p - a) + 0.5 * (abs(n.x) + abs(n.y)) >= 0.0;
}

@compute @workgroup_size(64)
fn voxelize(@builtin(global_invocation_id) id: vec3u) {
    let index = id.x;
    if (index >= params.counts.x) { return; }
    let face = triangles[index];
    let inv = 2.0 / params.cornerVoxel.w;
    let a = (face.a.xyz - params.cornerVoxel.xyz) * inv;
    let b = (face.b.xyz - params.cornerVoxel.xyz) * inv;
    let c = (face.c.xyz - params.cornerVoxel.xyz) * inv;
    let n = cross(b-a, c-a);
    let an = abs(n);
    let z = an.z >= max(an.x, an.y);
    let y = !z && an.y >= an.x;
    let q = project(a,z,y);
    let r = project(b,z,y);
    let s = project(c,z,y);
    let nq = project(n,z,y);
    if (nq.z == 0.0) { return; }
    let orientation = sign(nq.z);
    let span = 0.5 * (abs(nq.x) + abs(nq.y)) / abs(nq.z);
    let lim = vec3i(project(vec3f(params.grid.xyz * 2u), z, y)) - 1;
    let lo = min(q,min(r,s));
    let hi = max(q,max(r,s));
    let start = max(vec3i(floor(lo)), vec3i(0));
    let end = min(vec3i(floor(hi)), lim);
    for (var i = start.x; i <= end.x; i++) {
        for (var j = start.y; j <= end.y; j++) {
            let p = vec2f(f32(i),f32(j)) + 0.5;
            if (!edge(q.xy,r.xy,orientation,p) || !edge(r.xy,s.xy,orientation,p) || !edge(s.xy,q.xy,orientation,p)) { continue; }
            let w = q.z - (nq.x * (p.x-q.x) + nq.y * (p.y-q.y)) / nq.z;
            let last = min(i32(floor(min(w + span, hi.z))),lim.z);
            for (var k=max(i32(floor(max(w-span,lo.z))),0); k<=last; k++) {
                let pos = vec3u(select(select(vec3i(k,i,j),vec3i(j,k,i),y),vec3i(i,j,k),z));
                let bit = (pos.x & 1u) | ((pos.y & 1u)<<1u) | ((pos.z & 1u)<<2u);
                let voxel = linearIndex(pos / 2u);
                atomicOr(&coverage[voxel], 1u<<bit);
                // The JS kernel keeps the last triangle to touch a cell.
                // Make that write atomic. At seams, scheduling can still
                // select a different face even on two runs of the same GPU.
                atomicStore(&owners[voxel], index+1u);
            }
        }
    }
}

fn covered(bits:u32, masks:vec4u) -> f32 {
    let flags = select(vec4f(0),vec4f(0.25),(vec4u(bits) & masks) != vec4u(0));
    return dot(flags,vec4f(1));
}

@compute @workgroup_size(4,4,4)
fn resolve(@builtin(global_invocation_id) id:vec3u) {
    if (any(id>=params.grid.xyz)) {return;}
    let bits=atomicLoad(&coverage[linearIndex(id)]);
    textureStore(dstOpacity,id,vec4f(
        covered(bits,vec4u(3,12,48,192)),
        covered(bits,vec4u(5,10,80,160)),
        covered(bits,vec4u(17,34,68,136)),
        f32(countOneBits(bits))*0.125
    ));
}

fn combine(a:f32,b:f32)->f32 {
    return 1.-(1.-a)*(1.-b);
}

fn child(id:vec3u, i:u32) -> vec4f {
    return textureLoad(srcMip,id*2u+vec3u(i&1u,(i>>1u)&1u,i>>2u),0);
}

// Opacity along an axis is a union of successive children in each
// column. Only the occupancy and radiance are arithmetic means.
@compute @workgroup_size(4,4,4)
fn opacityMip(@builtin(global_invocation_id) id:vec3u) {
    if (any(id>=textureDimensions(dstOpacity))) {return;}
    var v:array<vec4f,8>;
    var occupancy=0.;
    for(var i=0u;i<8u;i++){
        v[i]=child(id,i);
        occupancy+=v[i].w;
    }
    var sum=vec3f(0.);
    for(var a=0u;a<2u;a++){
        for(var b=0u;b<2u;b++){
            let x=2u*a+4u*b;
            let y=a+4u*b;
            let z=a+2u*b;
            sum+=vec3f(combine(v[x].x,v[x+1u].x),combine(v[y].y,v[y+2u].y),combine(v[z].z,v[z+4u].z));
        }
    }
    textureStore(dstOpacity,id,vec4f(sum*0.25,occupancy*0.125));
}

@compute @workgroup_size(4,4,4)
fn radianceMip(@builtin(global_invocation_id) id:vec3u) {
    if (any(id>=textureDimensions(dstRadiance))) {return;}
    var sum=vec4f(0.);
    for(var i=0u;i<8u;i++) {sum+=child(id,i);}
    textureStore(dstRadiance,id,sum*0.125);
}
