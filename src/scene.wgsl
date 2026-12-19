struct Point { pos:vec4<f32>, tint:vec4<f32>, }
struct Frame {
    vp: mat4x4<f32>,
    light: mat4x4<f32>,
    inv: mat4x4<f32>,
    eye: vec4<f32>,
    sun: vec4<f32>,
    count: vec4<f32>, lights:array<Point,8>,sunlight:vec4<f32>,
}
@group(0) @binding(0) var<uniform> f:Frame;
@group(1) @binding(0) var map:texture_depth_2d;
@group(1) @binding(1) var cmp:sampler_comparison;
@group(1) @binding(2) var albedo:texture_2d_array<f32>;
@group(1) @binding(3) var linear_sampler:sampler;
struct Attr {
    @location(0) p:vec3<f32>, @location(1) n:vec3<f32>,
    @location(2) a:vec4<f32>, @location(3) b:vec4<f32>,
    @location(4) c:vec4<f32>, @location(5) d:vec4<f32>,
    @location(6) tint:vec4<f32>, @location(7) material:vec4<f32>,
}
struct Out {
    @builtin(position) clip:vec4<f32>,
    @location(0) w:vec3<f32>,
    @location(1) n:vec3<f32>,
    @location(2) col:vec4<f32>, @location(3) material:vec4<f32>, @location(4) uv:vec2<f32>,
}
@vertex fn shadow(i:Attr)->@builtin(position) vec4<f32>{
    return f.light*mat4x4<f32>(i.a,i.b,i.c,i.d)*vec4<f32>(i.p,1.0);
}
@vertex fn vs(i:Attr)->Out{
    let pos=mat4x4<f32>(i.a,i.b,i.c,i.d)*vec4<f32>(i.p,1.0);
    let norm=mat3x3<f32>(cross(i.b.xyz,i.c.xyz),cross(i.c.xyz,i.a.xyz),cross(i.a.xyz,i.b.xyz));
    let axis=abs(i.n);
 var uv=i.p.xy;
 if axis.y>=axis.x && axis.y>=axis.z {uv=i.p.xz;}
 else if axis.x>=axis.z {uv=i.p.zy;}
 if i.material.w < 0.0 {uv=i.p.xz;}
 return Out(f.vp*pos,pos.xyz,normalize(norm*i.n),i.tint,i.material,(uv*vec2<f32>(1.,-1.)+0.5)*abs(i.material.w));
}
fn sky(ray:vec3<f32>)->vec3<f32>{
    let top=vec3<f32>(0.21,0.61,0.91);
    let mist=vec3<f32>(0.88,0.94,0.95);
    let horizon=vec3<f32>(0.72,0.89,0.98);
    let base=mix(mist,horizon,smoothstep(-0.085,0.055,ray.y));
    let day=mix(base,top,smoothstep(-0.1,0.32,ray.y))+
        vec3<f32>(1.0,0.89,0.63)*0.25*pow(max(dot(ray,f.sun.xyz),0.0),18.0);
 let dusk=mix(vec3<f32>(1.,0.62,0.34),vec3<f32>(0.34,0.21,0.62),smoothstep(-0.1,0.32,ray.y));
 let evening=mix(dusk,day,smoothstep(12.,41.,f.count.w));
 return mix(vec3<f32>(0.035,0.07,0.18)+vec3<f32>(0.05,0.12,0.19)*max(0.,1.-abs(ray.y*2.0)),evening,smoothstep(0.15,0.63,f.count.y));
}
@vertex fn sky_vs(@builtin(vertex_index) i:u32)->@builtin(position) vec4<f32>{
    return vec4<f32>(f32(i%2u)*4.0-1.0,f32(i/2u)*4.0-1.0,1.0,1.0);
}
@fragment fn sky_fs(@builtin(position) p:vec4<f32>)->@location(0) vec4<f32>{
    let ndc=vec2<f32>(p.x*f.sun.w,p.y*f.inv[3].w);
    let dir=normalize(f.inv[0].xyz*(ndc.x-1.0)+f.inv[1].xyz*(1.0-ndc.y)+f.inv[2].xyz);
    return vec4<f32>(pow(sky(dir),vec3<f32>(2.1)),1.0);
}
fn visibility(w:vec3<f32>)->f32{
    let s=(f.light*vec4<f32>(w,1.0)).xyz;
    let uv=s.xy*vec2<f32>(0.5,-0.5)+0.5;
    if max(abs(s.x),abs(s.y))>0.998||s.z>=1.0||s.z<=0.0{return 1.0;}
    var v=0.0;
    for(var x=-1;x<=1;x++){for(var y=-1;y<=1;y++){
        v+=textureSampleCompareLevel(map,cmp,uv+vec2<f32>(f32(x),f32(y))*0.00055,s.z-0.0003);
    }}
    return v/9.0;
}
fn hash(p:vec2<f32>)->f32{
    var a=fract(vec3<f32>(p.xyx)*0.1031);
    a+=dot(a,a.yzx+33.33);
    return fract((a.x+a.y)*a.z);
}
@fragment fn fs(i:Out)->@location(0) vec4<f32>{
    let n=normalize(i.n);
    let v=normalize(f.eye.xyz-i.w);
    let diff=max(dot(n,f.sun.xyz),0.0);
    let sh=visibility(i.w+n*0.018);
    let diffuse=f.sunlight.rgb*f.sunlight.a*diff*sh;
    let ambient=mix(vec3<f32>(0.28,0.31,0.39),vec3<f32>(0.53,0.64,0.78),0.5+n.y*0.5);
    // GGX microfacets, Schlick Fresnel and a hemispherical sky fill.
    let rough=clamp(i.material.x,0.10,1.0);
    let metal=i.material.y;
    let h=normalize(v+f.sun.xyz);
    let nh=max(dot(n,h),0.0);
    let nv=clamp(dot(n,v),0.001,1.0);
    let vh=clamp(dot(v,h),0.0,1.0);
    let a2=rough*rough*rough*rough;
    let denom=nh*nh*(a2-1.0)+1.0;
    let dist=a2/max(3.141592*denom*denom,0.000001);
    let k=(rough+1.0)*(rough+1.0)*0.125;
    let g=1.0/((nv*(1.0-k)+k)*(diff*(1.0-k)+k));
    let uvx=dpdx(i.uv);
 let uvy=dpdy(i.uv);
 var rgb=i.col.rgb;
 if i.material.z>0.5 {rgb*=textureSampleGrad(albedo,linear_sampler,i.uv,i32(round(i.material.z))-1,uvx,uvy).rgb;}
 let base=rgb*rgb;
    let f0=mix(vec3<f32>(0.04),base,metal);
    let refl=f0+(1.0-f0)*pow(1.0-vh,5.0);
    var lights=vec3<f32>(0.0);
    for(var j=0u;j<u32(f.count.x);j++){
        let light=f.lights[j];
        let delta=light.pos.xyz-i.w;
        let len=max(0.001,length(delta));
        let weight=max(0.0,1.0-len/light.pos.w);
        lights+=light.tint.rgb*(4.0*weight*weight*max(0.0,dot(delta,n)/len));
    }
    let env=sky(reflect(-v,n));
    let spec=refl*(dist*g*0.49)*diffuse;
    var color=sqrt(base*((ambient*f.count.y+diffuse*0.81+lights)*(1.0-metal)+env*env*metal)+spec);
    let fres=pow(1.0-clamp(dot(n,v),0.0,1.0),3.0);
    color+=0.047*fres;
    let mode=i.col.w;
    if mode==1.0{
        let t=f.eye.w;
        let st=i.w.xz*vec2<f32>(0.54,1.75);
        let cell=floor(st);
        let coord=fract(st);
        let noise=hash(cell);
        let ripple=sin(cell.y*34.0+cell.x*11.0+t*1.5)*0.5+0.5;
        let loc=coord-vec2<f32>(0.25+0.5*ripple,0.2+noise*0.6);
        let stripe=1.0-smoothstep(0.88,1.0,length(loc*vec2<f32>(5.0,23.0)));
        let sea=mix(i.col.rgb,vec3<f32>(0.08,0.77,0.79),0.38+0.15*sin(i.w.x*0.58+sin(i.w.z*0.7)+t*0.4));
        color=sea*sqrt(f.count.y)*(0.69+0.31*sh)+0.42*stripe*ripple*step(0.48,noise)*sh;
        color=mix(color,sky(-v),0.48*fres);
    }
    if mode==2.0{color+=vec3<f32>(0.22,0.14,0.03);}
    if mode==3.0{color=mix(color,vec3<f32>(1.0,0.69,0.12),0.19+0.5*fres);}
    let fog=smoothstep(f.count.z*0.282,f.count.z,distance(i.w,f.eye.xyz));
    return vec4<f32>(pow(max(mix(color,sky(-v),fog*0.97),vec3<f32>(0.0)),vec3<f32>(1.91)),1.0);
}
