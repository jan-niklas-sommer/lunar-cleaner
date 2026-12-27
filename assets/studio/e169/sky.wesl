// E169 original artistic atmosphere, no third-party textures.
// Background only: native reverse-Z projection-space triangular cover.
import bevy_pbr::render::{mesh_view_bindings::view, utils::coords_to_viewport_uv};

@if(TONEMAP_IN_SHADER) import bevy_core_pipeline::tonemapping::tone_mapping;
struct StudioSky {
    up:vec4<f32>,
    east:vec4<f32>,
    north:vec4<f32>,
    sun:vec4<f32>,
    params:vec4<f32>,
    phase:vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sky:StudioSky;

struct SkyVertex {
    @builtin(position) position:vec4<f32>,
}
@vertex
fn vertex(@location(0) position:vec3<f32>)->SkyVertex{
    // Tiny positive reverse-Z writes over clear-depth skybox, behind geometry.
    // 1e-10 is far beyond the game's perspective clip distances.
    return SkyVertex(vec4<f32>(position.xy,1e-10,1.));
}
fn ray_direction(position:vec2<f32>)->vec3<f32>{
    let uv=coords_to_viewport_uv(position,view.main_pass_viewport);
    let hp=view.view_from_clip*vec4<f32>(uv*vec2<f32>(2.,-2.)+vec2<f32>(-1.,1.),1.,1.);
    return normalize((view.world_from_view*vec4<f32>(hp.xyz/hp.w,0.)).xyz);
}
fn hash(p:vec3<f32>)->f32{
    let q=fract(p*0.1031);
    let z=q+vec3<f32>(dot(q,q.yzx+vec3<f32>(33.33)));
    return fract((z.x+z.y)*z.z);
}
fn noise(p:vec3<f32>)->f32{
    let a=floor(p); let f=fract(p); let u=f*f*(vec3<f32>(3.)-2.*f);
    let n00=mix(hash(a),hash(a+vec3<f32>(1.,0.,0.)),u.x);
    let n10=mix(hash(a+vec3<f32>(0.,1.,0.)),hash(a+vec3<f32>(1.,1.,0.)),u.x);
    let n01=mix(hash(a+vec3<f32>(0.,0.,1.)),hash(a+vec3<f32>(1.,0.,1.)),u.x);
    let n11=mix(hash(a+vec3<f32>(0.,1.,1.)),hash(a+vec3<f32>(1.,1.,1.)),u.x);
    return mix(mix(n00,n10,u.y),mix(n01,n11,u.y),u.z);
}
fn stars(ray:vec3<f32>, scale:f32)->f32{
    let q=ray*scale; let cell=floor(q); let v=hash(cell+vec3<f32>(97.7));
    let center=vec3<f32>(0.35)+vec3<f32>(hash(cell),hash(cell+vec3<f32>(27.3)),hash(cell+vec3<f32>(73.1)))*0.3;
    let distance=length(fract(q)-center);
    // centers never approach cell boundaries, support vanishes before them
    let size=mix(0.045,0.108,pow(v,9.));
    let aa=clamp(0.58*length(fwidth(q)),0.008,0.090);
    return (1.-smoothstep(size-aa,size+aa,distance))*smoothstep(0.75,0.96,v);
}
fn curtain(az:f32,y:f32,m:f32,offset:f32)->vec3<f32>{
    let bend=0.115+offset+0.047*sin(3.*az+m+offset*9.)+0.032*sin(7.*az-m*0.5+offset*16.);
    // The azimuth coordinate is periodic. Use integer harmonics and sin/cos
    // in the actual shader so atan2 wrap cannot become a seam.
    // m is a cyclic sine-derived displacement; no phase sawtooth.
    let low=y-bend;
    let thin=exp(-(low/0.018)*(low/0.018));
    let taper=smoothstep(-0.02,0.035,low)*exp(-max(0.,low)*6.8)*(1.-smoothstep(0.21,0.45,low));
    let folds=0.49+0.34*sin(23.*az+2.2*sin(5.*az+m)+m*1.6)+0.16*sin(61.*az-m+3.*sin(4.*az));
    let veil=(0.29+0.71*pow(clamp(folds,0.,1.),1.8))*(0.73+0.27*sin(5.*az-m+offset*12.));
    let base=vec3<f32>(0.018,0.99,0.45)*thin*0.95;
    let top=mix(vec3<f32>(0.035,0.85,0.45),vec3<f32>(0.34,0.06,0.79),smoothstep(0.035,0.22,low));
    return (base+top*taper*0.80)*veil;
}
@fragment
fn fragment(in:SkyVertex)->@location(0) vec4<f32>{
    let w=ray_direction(in.position.xy);
    let d=vec3<f32>(dot(w,sky.east.xyz),dot(w,sky.up.xyz),dot(w,sky.north.xyz));
    let y=d.y;
    let elev=sky.sun.w;
    let intensity=sky.params.y;
    let clear=sky.params.z;
    let day=smoothstep(-13.,12.,elev);
    let dark=1.-smoothstep(-15.,-4.,elev);
    let golden=(1.-smoothstep(6.,31.,elev))*smoothstep(-19.,-2.,elev);
    let horizon=exp(-max(y,0.)*5.2);
    let upper=smoothstep(0.,0.87,y);
    let sun_dot=dot(w,sky.sun.xyz);
    let sun_side=pow(max(0.,sun_dot*0.5+0.5),4.);
    let day_high=vec3<f32>(0.030,0.37,1.30);
    let day_horiz=mix(vec3<f32>(0.25,0.70,1.32),vec3<f32>(1.28,0.71,0.32),sun_side*golden*0.62);
    let day_sky=mix(day_high,day_horiz,horizon);
    let night_sky=mix(vec3<f32>(0.003,0.009,0.040),vec3<f32>(0.017,0.048,0.114),horizon)
        + vec3<f32>(0.004,0.007,0.018)*(1.-upper);
    var rgb=mix(night_sky,day_sky,day);
    // Peach/amber twilight on the real sun-facing horizon; restrained lilac opposite.
    rgb+=golden*exp(-abs(y-0.01)*5.5)*(vec3<f32>(0.30,0.070,0.092)+vec3<f32>(0.85,0.22,0.024)*sun_side);
    rgb=mix(rgb, rgb*0.64+vec3<f32>(0.12,0.15,0.18), (1.-clear)*0.46);
    // Background subtly darkens below true radial horizon; foreground owns terrain.
    rgb*=mix(0.60,1.,smoothstep(-0.13,0.02,y));
    // Soft cloud strokes: direction-space loft (not billboards or repeating cubemap).
    // E176 owns actual weather. This is purely optically thin decorative high haze.
    let p=d*vec3<f32>(3.9,10.5,3.9)+vec3<f32>(sky.phase.x*0.12,0.,sky.phase.y*0.12);
    let n=0.76*noise(p)+0.24*noise(p*2.7+vec3<f32>(17.1));
    let cloud=smoothstep(0.56,0.68,n)*smoothstep(0.02,0.13,y)*(1.-smoothstep(0.58,0.9,y));
    let cloud_color=mix(mix(vec3<f32>(0.68,0.82,1.05),vec3<f32>(1.22,1.18,1.10),smoothstep(0.61,0.78,n)),vec3<f32>(1.12,0.56,0.25),golden*sun_side);
    rgb=mix(rgb,cloud_color,cloud*day*0.68*clear);
    // Discrete stars distributed in direction space, antialiased as camera turns.
    let lat=sky.params.x*0.01745329252;
    let spin=sky.up.xyz*sin(lat)+sky.north.xyz*cos(lat);
    // External local day fraction rotates the stellar field around the true spin axis.
    let ws=w*sky.phase.w+cross(spin,w)*sky.phase.z+spin*dot(spin,w)*(1.-sky.phase.w);
    let st=stars(ws,67.)+0.38*stars(ws+vec3<f32>(0.117,-0.047,0.191),108.);
    rgb+=vec3<f32>(0.67,0.79,1.)*st*dark*0.62*clear*(0.55+0.45*smoothstep(-0.02,0.3,y));
    // Soft bounded sun disk / halo; angular criterion has no UV seam.
    let disc=smoothstep(0.99983,0.99990,sun_dot)*smoothstep(-4.,-0.3,elev);
    let halo=pow(max(sun_dot,0.),44.)*smoothstep(-14.,3.,elev);
    rgb+=vec3<f32>(1.4,0.93,0.48)*halo*(0.30+0.35*golden)*clear;
    rgb+=mix(vec3<f32>(1.6,1.65,1.55),vec3<f32>(1.9,0.89,0.32),golden)*disc*clear;
    // Curved luminous curtains towards magnetic-north/south, gated continuously.
    // Pole/meridian passed as a tangent: no singular at exact 90 degrees.
    let az=atan2(d.x,select(d.z,1.,abs(d.x)+abs(d.z)<1e-5));
    let pole=smoothstep(52.,72.,abs(sky.params.x));
    let facing=select(-d.z,d.z,sky.params.x>=0.);
    let arc=smoothstep(-0.42,0.50,facing)*(1.-smoothstep(0.74,0.89,y))*smoothstep(-0.01,0.07,y);
    let m=sky.phase.x*0.80+sky.phase.y*0.25;
    let aurora=(curtain(az,y,m,0.)+curtain(az+0.38,y,m*0.75,0.105)*0.50+
        curtain(az-0.19,y,-m,0.035)*0.31);
    rgb+=aurora*arc*dark*pole*sky.params.w*clear*1.15;
    var out=vec4<f32>(max(rgb*intensity,vec3<f32>(0.)),1.);
    @if(TONEMAP_IN_SHADER) {out=tone_mapping(out,view.color_grading);}
    return out;
}
