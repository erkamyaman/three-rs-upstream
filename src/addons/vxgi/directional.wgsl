// Six blocks along X, one for each signed travel axis (+X,-X,+Y,-Y,+Z,-Z).
// Level one rejects backfacing radiance using the same 8-bit normal encoding
// as VXGIVolume. Later levels composite the near child before the far child.
fn directionalChild(id:vec3u,side:u32,first:bool) -> vec4f {
    if (first) {
        let index=linearIndex(id);
        let owner=atomicLoad(&owners[index]);
        if(owner==0u){return vec4f(0.);}
        let tri=triangles[owner-1u];
        let n=normalize(cross(tri.b.xyz-tri.a.xyz,tri.c.xyz-tri.a.xyz));
        let normal=select(n,-n,tri.albedo.w==1.);
        let packed=unpack4x8unorm(pack4x8unorm(vec4f(normal*0.5+0.5,1.))).xyz;
        let incidence=(packed[side/2u]*2.-1.)*select(-1.,1.,(side&1u)!=0u);
        return textureLoad(srcMip,id,0)*smoothstep(0.,0.3,incidence);
    }
    let block=vec3u(side*textureDimensions(opacity).x,0u,0u);
    return textureLoad(srcMip,id+block,0);
}

fn offset(i:u32)->vec3u{
    return vec3u(i&1u,(i>>1u)&1u,(i>>2u)&1u);
}

@compute @workgroup_size(4,4,4)
fn directionalMip(@builtin(global_invocation_id) id:vec3u) {
    let size=textureDimensions(opacity);
    let halfSize=size/2u;
    if(any(id>=halfSize)){return;}
    let first=all(size==params.grid.xyz);
    let base=id*2u;
    for(var side=0u;side<6u;side++){
        let axis=side/2u;
        var color=vec4f(0.);
        for(var i=0u;i<8u;i++){
            if(((i>>axis)&1u)!=(side&1u)){continue;}
            let front=base+offset(i);
            let back=base+offset(i^(1u<<axis));
            let visibility=1.-textureLoad(opacity,front,0)[axis];
            color+=directionalChild(front,side,first);
            color+=directionalChild(back,side,first)*visibility;
        }
        textureStore(dstRadiance,id+vec3u(side*halfSize.x,0u,0u),color*0.25);
    }
}

@group(0) @binding(18) var directional:texture_3d<f32>;

fn sampleRadiance(uvw:vec3f,lod:f32,dir:vec3f)->vec4f{
    if(params.intensity.z==0.){
        return textureSampleLevel(radiance,linearSampler,uvw,lod);
    }
    if(lod<1.){
        return textureSampleLevel(radiance,linearSampler,uvw,0.);
    }
    let level=lod-1.;
    let halfTexel=exp2(ceil(level))/f32(params.grid.x);
    let u=clamp(uvw.x,halfTexel,1.-halfTexel);
    let weights=dir*dir;
    var result=vec4f(0.);
    for(var axis=0u;axis<3u;axis++){
        let block=f32(axis*2u)+select(0.,1.,dir[axis]<0.);
        let coord=vec3f((block+u)/6.,uvw.yz);
        result+=textureSampleLevel(directional,linearSampler,coord,level)*weights[axis];
    }
    return result;
}
