// VXGINode. Reconstruct the world-space surface from the pre-pass, then
// trace cosine-weighted cones. Screen coordinates include the pixel centre.
@group(0) @binding(14) var depthTexture:texture_depth_2d;
@group(0) @binding(15) var normalTexture:texture_2d<f32>;
@group(0) @binding(16) var giOutput:texture_storage_2d<rgba16float,write>;
@group(0) @binding(17) var aoOutput:texture_storage_2d<rgba8unorm,write>;

fn noise(p:vec2f)->f32 {
    return fract(52.9829189*fract(dot(p,vec2f(0.06711056,0.00583715))));
}

fn debugVoxel(world:vec3f)->vec3f {
    let origin=params.world[3].xyz;
    let dir=normalize(world-origin);
    let span=intersect(origin,dir);
    let limit=min(span.y,length(world-origin));
    let level=params.intensity.y;
    let texel=params.cornerVoxel.w*exp2(level);
    let size=vec3f(params.grid.xyz)*params.cornerVoxel.w/texel;
    var t=span.x;
    for (var s=0;s<512;s++) {
        if (t>=limit) {break;}
        let uvw=(floor(volumeUv(origin+dir*t)*size)+0.5)/size;
        if(params.counts.w==1u){
            let c=sampleRadiance(uvw,level,dir);
            if(c.a>0.01){return c.rgb/c.a;}
        } else {
            let o=textureSampleLevel(opacity,linearSampler,uvw,level);
            if(o.w>0.01){return o.xyz;}
        }
        t+=texel*0.25;
    }
    return vec3f(0.);
}

@compute @workgroup_size(8,8)
fn screen(@builtin(global_invocation_id) id:vec3u){
    let size=textureDimensions(depthTexture);
    if(any(id.xy>=size)){return;}
    let depth=textureLoad(depthTexture,id.xy,0);
    if(depth>=1.){
        textureStore(aoOutput,id.xy,vec4f(1.));
        textureStore(giOutput,id.xy,vec4f(1.));
        return;
    }
    let pixel=vec2f(id.xy)+0.5;
    let uv=pixel/vec2f(size);
    let clip=vec4f(vec2f(uv.x,1.-uv.y)*2.-1.,depth,1.);
    let view=params.projectionInverse*clip;
    let world=(params.world*vec4f(view.xyz/view.w,1.)).xyz;
    let normal=normalize(textureSampleLevel(normalTexture,linearSampler,uv,0.).xyz*2.-1.);
    let n=normalize((params.world*vec4f(normal,0.)).xyz);
    let shift=f32(params.counts.z)*5.588238;
    let rotation=noise(pixel+shift);
    let elevation=noise(pixel+shift+vec2f(5.588238,3.14159));
    let coneCount=params.counts.y;
    let tanHalf=tan(radians(params.trace.z*0.5));
    let origin=world+n*(params.cornerVoxel.w*params.trace.w);
    var color=vec3f(0.);
    var occluded=0.;
    for(var i=0u;i<coneCount;i++){
        let dir=direction(n,(f32(i)+elevation)/f32(coneCount),fract(f32(i)*0.618034+rotation));
        let cone=traceCone(origin,dir,tanHalf,params.trace.y,false);
        color+=cone.xyz;
        occluded+=cone.w;
    }
    color=(color/f32(coneCount))*(params.intensity.x*3.141592653589793);
    var ao=mix(params.occlusion.z,1.,pow(clamp(1.-occluded/f32(coneCount),0.,1.),params.occlusion.y));
    if(params.counts.w!=0u){
        color=debugVoxel(world);
        ao=1.;
    }
    textureStore(aoOutput,id.xy,vec4f(ao));
    textureStore(giOutput,id.xy,vec4f(color,1.));
}
