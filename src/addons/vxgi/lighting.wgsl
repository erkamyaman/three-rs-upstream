// Inject one analytic emitter, then trace diffuse bounces back into the
// volume. The direct term remains immutable through all bounce iterations.
@group(0) @binding(7) var dstDirect: texture_storage_3d<rgba16float, write>;
@group(0) @binding(8) var cubeMap: texture_depth_cube;
@group(0) @binding(9) var planarMap: texture_depth_2d;
@group(0) @binding(13) var direct: texture_3d<f32>;

struct Surface {
    position:vec3f,
    normal:vec3f,
    albedo:vec4f,
    emissive:vec3f,
    occupied:f32,
}

fn surface(id:vec3u,index:u32,bits:u32) -> Surface {
    let tri=triangles[atomicLoad(&owners[index])-1u];
    let normal=normalize(cross(tri.b.xyz-tri.a.xyz,tri.c.xyz-tri.a.xyz));
    let position=params.cornerVoxel.xyz+(vec3f(id)+0.5)*params.cornerVoxel.w;
    return Surface(position,select(normal,-normal,tri.albedo.w==1.),tri.albedo,tri.emission.xyz,f32(countOneBits(bits))*0.125);
}

fn pointVisibility(p:vec3f) -> f32 {
    let near=params.shadow.y;
    let far=params.shadow.z;
    let d=p-params.lightPosition.xyz;
    let z=max(max(abs(d.x),abs(d.y)),abs(d.z));
    if(z<near || z>far){return 1.;}
    let depth=textureSampleLevel(cubeMap,linearSampler,normalize(d)*vec3f(1.,-1.,1.),0);
    let reference=((near-z)*far)/((far-near)*-z)+params.shadow.x;
    return select(0.,1.,reference<=depth);
}

fn sunVisibility(p:vec3f) -> f32 {
    let clip=params.shadowMatrix*vec4f(p,1.);
    let uvz=clip.xyz/clip.w;
    if(any(uvz<vec3f(0.)) || any(uvz>vec3f(1.))){return 1.;}
    let depth=textureSampleLevel(planarMap,linearSampler,vec2f(uvz.x,1.-uvz.y),0);
    return select(0.,1.,uvz.z+params.shadow.x<=depth);
}

fn emit(s:Surface,visibility:f32) -> vec4f {
    var dir=params.lightDirection.xyz;
    var att=1.;
    if(params.lightPosition.w==1.){
        let delta=params.lightPosition.xyz-s.position;
        let dist=length(delta);
        dir=delta/dist;
        att=1./max(pow(dist,params.lightColor.w),0.01);
        if(params.lightDirection.w>0.){
            let ratio=dist/params.lightDirection.w;
            let fade=clamp(1.-ratio*ratio*ratio*ratio,0.,1.);
            att*=fade*fade;
        }
    }
    let cosTheta=dot(s.normal,dir);
    let ndl=select(max(cosTheta,0.),abs(cosTheta),s.albedo.w==2.);
    let irradiance=params.lightColor.xyz*(att*ndl*visibility);
    let radianceAtVoxel=s.albedo.xyz*irradiance/3.141592653589793+s.emissive;
    return vec4f(radianceAtVoxel*s.occupied,s.occupied);
}

fn storeDirect(id:vec3u,c:vec4f){
    textureStore(dstDirect,id,c);
    textureStore(dstRadiance,id,c);
}

@compute @workgroup_size(4,4,4)
fn injectPoint(@builtin(global_invocation_id) id:vec3u) {
    if(any(id>=params.grid.xyz)){return;}
    let index=linearIndex(id);
    let bits=atomicLoad(&coverage[index]);
    var c=vec4f(0.);
    if(bits!=0u){
        let s=surface(id,index,bits);
        c=emit(s,pointVisibility(s.position+s.normal*params.cornerVoxel.w));
    }
    storeDirect(id,c);
}

@compute @workgroup_size(4,4,4)
fn injectSun(@builtin(global_invocation_id) id:vec3u) {
    if(any(id>=params.grid.xyz)){return;}
    let index=linearIndex(id);
    let bits=atomicLoad(&coverage[index]);
    var c=vec4f(0.);
    if(bits!=0u){
        let s=surface(id,index,bits);
        c=emit(s,sunVisibility(s.position+s.normal*params.cornerVoxel.w));
    }
    storeDirect(id,c);
}

// In the absence of a shadow map, the volume itself supplies occlusion.
@compute @workgroup_size(4,4,4)
fn injectCone(@builtin(global_invocation_id) id:vec3u) {
    if(any(id>=params.grid.xyz)){return;}
    let index=linearIndex(id);
    let bits=atomicLoad(&coverage[index]);
    var c=vec4f(0.);
    if(bits!=0u){
        let s=surface(id,index,bits);
        let point=params.lightPosition.w==1.;
        let delta=params.lightPosition.xyz-s.position;
        let dir=select(params.lightDirection.xyz,normalize(delta),point);
        let origin=s.position+s.normal*(params.cornerVoxel.w*1.5);
        let limit=select(1e10,length(delta),point)-params.cornerVoxel.w;
        let cone=traceCone(origin,dir,tan(radians(5.)),limit,true);
        c=emit(s,1.-cone.w);
    }
    storeDirect(id,c);
}

fn hash(index:u32)->f32 {
    let state=index*747796405u+2891336453u;
    let word=((state>>((state>>28u)+4u))^state)*277803737u;
    return f32((word>>22u)^word)*2.3283064365386963e-10;
}

@compute @workgroup_size(4,4,4)
fn bounce(@builtin(global_invocation_id) id:vec3u) {
    if(any(id>=params.grid.xyz)){return;}
    let index=linearIndex(id);
    let bits=atomicLoad(&coverage[index]);
    var color=vec4f(0.);
    if(bits!=0u){
        let s=surface(id,index,bits);
        let uvw=(vec3f(id)+0.5)/vec3f(params.grid.xyz);
        let d=textureSampleLevel(direct,linearSampler,uvw,0.);
        let offset=s.normal*(params.cornerVoxel.w*1.5);
        let rotation=hash(index);
        var sum=vec3f(0.);
        for(var i=0;i<8;i++){
            let dir=direction(s.normal,(f32(i)+0.5)/8.,fract(f32(i)*0.618034+rotation));
            sum+=traceCone(s.position+offset,dir,tan(radians(30.)),params.trace.y,false).rgb;
        }
        color=vec4f(d.rgb+(s.albedo.rgb*(sum/8.))*d.a,d.a);
    }
    textureStore(dstRadiance,id,color);
}
