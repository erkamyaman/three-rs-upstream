// Project the covariance into the camera's image plane. Coordinates are local
// to the SPZ, including the half turn about X in the lion example.
struct View {
    mv:mat4x4f,
    proj:mat4x4f,
    eye:vec4f,
    size:vec4f,
    hit:vec4f,
}
struct Gaussian {
    p:vec3f, color:u32,
    a:vec4f, b:vec2f, coeff:array<u32,6>
}
@group(0) @binding(0) var<uniform> view:View;
@group(0) @binding(1) var<storage,read> data:array<Gaussian>;
@group(0) @binding(2) var<storage,read> order:array<u32>;

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) uv:vec2f,
    @location(1) rgba:vec4f,
}

fn coefficient(s: Gaussian, j:u32) -> f32 {
    return (f32((s.coeff[j/4u]>>((j%4u)*8u))&255u)-128.) / 128.;
}

fn harmonics(g:Gaussian) -> vec3f {
    let d=normalize(g.p-view.eye.xyz);
    let x=d.x; let y=d.y; let z=d.z;
    let weights=array<f32,8>(
        -.4886025*y, .4886025*z, -.4886025*x,
        1.0925484*x*y, -1.0925484*y*z, .3153915*(2.*z*z-x*x-y*y),
        -1.0925484*x*z, .5462742*(x*x-y*y));
    var c=vec3f(0.);
    for(var i=0u;i<8u;i++){
        let j=i*3u;
        c+=weights[i]*vec3f(coefficient(g,j),coefficient(g,j+1u),coefficient(g,j+2u));
    }
    return c;
}

@vertex fn vs(@builtin(vertex_index) v:u32, @builtin(instance_index) i:u32) -> Out {
    let corners=array<vec2f,6>(vec2f(-2.,-2.),vec2f(2.,-2.),vec2f(2.,2.),vec2f(-2.,-2.),vec2f(2.,2.),vec2f(-2.,2.));
    if v>=6u {
        let viewPoint=view.mv*vec4f(view.hit.xyz,1.);
        let q=corners[v-6u];
        return Out(view.proj*(viewPoint+vec4f(.5*view.hit.w*q,0.,0.)), q, vec4f(1.,0.,0.,-1.));
    }
    let g=data[order[i]];
    let p=view.mv*vec4f(g.p,1.);
    let clip=view.proj*p;
    var o:Out;
    o.clip=vec4f(2.,2.,2.,1.);
    if (p.z>=-.01 || abs(clip.z)>clip.w || any(abs(clip.xy)>vec2f(1.4*clip.w))) {return o;}

    o.uv=corners[v];
    let m=mat3x3f(view.mv[0].xyz,view.mv[1].xyz,view.mv[2].xyz);
    let cov=mat3x3f(g.a.xyz,vec3f(g.a.y,g.a.w,g.b.x),vec3f(g.a.z,g.b.xy));
    let vc=m*cov*transpose(m);
    let focal=view.size.xy*.5*vec2f(view.proj[0].x,view.proj[1].y);
    let inv=1./p.z;
    let j0=vec3f(-focal.x*inv,0.,focal.x*p.x*inv*inv);
    let j1=vec3f(0.,-focal.y*inv,focal.y*p.y*inv*inv);
    let a0=dot(j0,vc*j0);
    let c0=dot(j1,vc*j1);
    let b=dot(j0,vc*j1);
    let a=a0+.3;
    let c=c0+.3;
    let opacity=sqrt(max(0.,(a0*c0-b*b)/max(1e-6,a*c-b*b)));
    let radius=sqrt(max(.25*(a-c)*(a-c)+b*b,1e-7));
    let scale=min(vec2f(1024.),sqrt(max(vec2f(1e-7),.5*(a+c)+vec2f(radius,-radius))));
    let theta=.5*atan2(2.*b,a-c);
    let axis=vec2f(cos(theta),sin(theta));
    let offset=axis*(o.uv.x*scale.x)+vec2f(-axis.y,axis.x)*(o.uv.y*scale.y);
    o.clip=clip+vec4f(offset*2./view.size.xy*clip.w,0.,0.);
    let rgba=unpack4x8unorm(g.color);
    o.rgba=vec4f(saturate(rgba.rgb+harmonics(g)),rgba.a*opacity);
    return o;
}
@fragment fn fs(i:Out)->@location(0) vec4f {
    let r2=dot(i.uv,i.uv);
    if r2>4. {discard;}
    if i.rgba.a<0. { return vec4f(1.,0.,0.,1.); }
    return vec4f(i.rgba.rgb,i.rgba.a*exp(-.5*r2));
}
