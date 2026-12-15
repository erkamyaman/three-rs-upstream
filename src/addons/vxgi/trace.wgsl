// VXGIConeTracer. Radiance is premultiplied by occupied sub-voxel count.
// Direction-weighted opacity and distance-limited AO accumulate separately.
@group(0) @binding(10) var linearSampler: sampler;
@group(0) @binding(11) var opacity: texture_3d<f32>;
@group(0) @binding(12) var radiance: texture_3d<f32>;

fn intersect(origin:vec3f,dir:vec3f) -> vec2f {
    let inv=1./select(dir,vec3f(1e-6),abs(dir)<vec3f(1e-6));
    let lo=params.cornerVoxel.xyz;
    let hi=lo+vec3f(params.grid.xyz)*params.cornerVoxel.w;
    let a=(lo-origin)*inv;
    let b=(hi-origin)*inv;
    let near=min(a,b);
    let far=max(a,b);
    return vec2f(max(max(near.x,near.y),max(near.z,0.)),min(min(far.x,far.y),far.z));
}

fn volumeUv(pos:vec3f) -> vec3f {
    return (pos-params.cornerVoxel.xyz)/(vec3f(params.grid.xyz)*params.cornerVoxel.w);
}

fn direction(n:vec3f, a:f32,b:f32) -> vec3f {
    let up=select(vec3f(1.,0.,0.),vec3f(0.,1.,0.),abs(n.y)<0.99);
    let t=normalize(cross(n,up));
    let bitangent=cross(n,t);
    let phi=b*6.283185307179586;
    return normalize(t*(cos(phi)*sqrt(a))+bitangent*(sin(phi)*sqrt(a))+n*sqrt(1.-a));
}

fn traceCone(origin:vec3f,dir:vec3f,tanHalf:f32,limit:f32,shadowOnly:bool) -> vec4f {
    let voxel=params.cornerVoxel.w;
    let span=intersect(origin,dir);
    var t=max(span.x,voxel);
    let stop=min(limit,span.y);
    let weights=dir*dir;
    let scale=params.trace.x;
    let falloff=select(0.,1./max(1e-6,params.occlusion.x),params.occlusion.x>0.);
    var color=vec3f(0);
    var alpha=0.;
    var ao=0.;
    for (var s=0;s<select(128,256,shadowOnly);s++) {
        if(t>=stop || alpha>=0.98){break;}
        let diameter=max(t*2.*tanHalf,voxel);
        let lod=clamp(log2(diameter/voxel),0.,f32(params.grid.w));
        let uvw=volumeUv(origin+dir*t);
        let op=textureSampleLevel(opacity,linearSampler,uvw,lod);
        let a=1.-pow(1.-clamp(dot(op.xyz,weights),0.,1.),scale);
        let weight=a*(1.-alpha);
        if(!shadowOnly){
            let r=sampleRadiance(uvw,lod,dir);
            color+=(r.rgb/max(1e-4,r.a))*weight;
        }
        alpha+=weight;
        ao+=a*(1.-ao)/(1.+t*falloff);
        t+=voxel*exp2(lod)*scale;
    }
    return vec4f(color,select(ao,alpha,shadowOnly));
}
