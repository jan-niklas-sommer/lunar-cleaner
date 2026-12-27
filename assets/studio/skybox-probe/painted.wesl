// Original polar almanac: hand-arranged scalloped cloud relief, gently stepped light.
// Native reverse-Z far triangle; geometry, tone map, exposure and sky owner's camera untouched.
import bevy_pbr::render::{mesh_view_bindings::view, utils::coords_to_viewport_uv};
@if(TONEMAP_IN_SHADER) import bevy_core_pipeline::tonemapping::tone_mapping;
struct Controls{east:vec4<f32>,up:vec4<f32>,north:vec4<f32>,sun:vec4<f32>,art:vec4<f32>,time:vec4<f32>}
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> c:Controls;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var relief:texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var linear_repeat:sampler;
struct Vtx{@builtin(position) position:vec4<f32>}
@vertex fn vertex(@location(0) position:vec3<f32>)->Vtx{return Vtx(vec4<f32>(position.xy,1e-10,1.));}
fn band(x:f32,a:f32,b:f32)->f32{return smoothstep(a,b,x);}
fn ridge(az:f32)->f32{
 return 0.008+0.009*sin(3.*az-.3)+0.006*sin(6.*az+1.6)+0.003*sin(14.*az+.4);
}
fn atlas(az:f32,el:f32)->vec4<f32>{
 // U wrap is set on sampler, not by normalizing the projected derivatives.
 return textureSampleLevel(relief,linear_repeat,vec2<f32>(az*0.15915494309+.5,(68.-el)/76.),0.);
}
fn cloud_tone(m:vec4<f32>,sd:f32,facing:f32,gold:f32,snow:f32,night:f32,far:f32)->vec3<f32>{
 let nx=m.g*2.-1.;let ny=m.b*2.-1.;
 let oc=m.a;
 let nz=sqrt(max(0.02,1.-nx*nx-ny*ny));
 let lit=clamp(.21+.21*ny+.12*nx*sd+.05*nz*(1.-facing)+.49*oc,0.,1.);
 let cel=.62*lit+.23*band(lit,.36,.48)+.15*band(lit,.55,.72);
 var shade=mix(vec3<f32>(.51,.91,1.64),vec3<f32>(.69,.99,1.25),far);
 var mid=mix(vec3<f32>(1.28,1.80,2.13),vec3<f32>(1.52,1.85,2.02),far);
 var top=vec3<f32>(3.80,4.0,3.54);
 shade=mix(shade,vec3<f32>(.38,.22,.48),gold);mid=mix(mid,vec3<f32>(1.28,.56,.41),gold);
 top=mix(top,vec3<f32>(4.5,2.20,.85),gold);
 shade=mix(shade,vec3<f32>(.21,.34,.50),snow);
 mid=mix(mid,vec3<f32>(.71,.96,1.20),snow);
 top=mix(top,vec3<f32>(1.74,2.16,2.31),snow);
 shade=mix(shade,vec3<f32>(.006,.013,.043),night);
 mid=mix(mid,vec3<f32>(.046,.086,.14),night);
 top=mix(top,vec3<f32>(.12,.19,.27),night);
 let q=mix(shade,mid,smoothstep(.12,.68,cel));
 return mix(q,top,smoothstep(.54,.91,cel)*(.62+.38*oc));
}
fn hash(q:vec3<f32>)->f32{let p=fract(q*.1031);let k=p+dot(p,p.yzx+33.33);return fract((k.x+k.y)*k.z);}
fn fleck(d:vec3<f32>)->f32{
 let p=d*73.;let cell=floor(p);
 let center=vec3<f32>(.32)+.36*vec3<f32>(hash(cell),hash(cell+42.),hash(cell-12.));
 let rr=length(fract(p)-center);let h=hash(cell+37.);
 return (1.-smoothstep(.030,.115,rr))*smoothstep(.85,.99,h);
}
@fragment fn fragment(v:Vtx)->@location(0) vec4<f32>{
 let uv=coords_to_viewport_uv(v.position.xy,view.main_pass_viewport);
 let hp=view.view_from_clip*vec4<f32>(uv*vec2<f32>(2.,-2.)+vec2<f32>(-1.,1.),1.,1.);
 let w=normalize((view.world_from_view*vec4<f32>(hp.xyz/hp.w,0.)).xyz);
 let d=vec3<f32>(dot(w,c.east.xyz),dot(w,c.up.xyz),dot(w,c.north.xyz));
 let az=atan2(d.x,select(d.z,1.,abs(d.x)+abs(d.z)<1e-5));let elevation=asin(clamp(d.y,-1.,1.))*57.29578;
 let h=max(d.y,0.);let sx=dot(c.sun.xyz,c.east.xyz);let sz=dot(c.sun.xyz,c.north.xyz);
 // A vertical sun has no unique azimuth. Its projected norm also fades away
 // at zenith/nadir; never evaluate atan2(0,0) on GPU.
 let azsun=atan2(sx,select(sz,1.,abs(sx)+abs(sz)<1e-6));
 let align=dot(w,c.sun.xyz);let bearing=smoothstep(0.,.015,length(vec2<f32>(sx,sz)));
 let facing=clamp(.5+.5*cos(az-azsun)*bearing,0.,1.);let side=sin(azsun-az)*bearing;
 let warm=(1.-band(c.sun.w,6.,28.))*(1.-c.art.y);
 let over=band(c.art.x,0.06,1.);let night=c.art.y;
 let clear=1.-over*.80;
 var horizon=mix(vec3<f32>(.35,1.18,2.60),vec3<f32>(2.95,.64,.19),warm*(.62+.38*facing));
 var middle=mix(vec3<f32>(.012,.58,2.55),vec3<f32>(.61,.20,.53),warm);
 var zen=mix(vec3<f32>(.008,.26,1.59),vec3<f32>(.09,.095,.48),warm);
 horizon=mix(horizon,vec3<f32>(.85,1.11,1.23),over);middle=mix(middle,vec3<f32>(.33,.61,.79),over);zen=mix(zen,vec3<f32>(.16,.33,.51),over);
 horizon=mix(horizon,vec3<f32>(.036,.090,.15),night);middle=mix(middle,vec3<f32>(.010,.041,.105),night);zen=mix(zen,vec3<f32>(.003,.009,.037),night);
 var rgb=mix(horizon,middle,1.-exp(-h*4.9));rgb=mix(rgb,zen,smoothstep(.12,.94,h));
 // Diffuse, long-distance ice haze rather than a horizon line or fake mountains.
 rgb=mix(rgb,vec3<f32>(1.32,1.65,1.72),.27*exp(-abs(d.y)*10.)*(1.-warm)*(1.-night)*(1.-over)); let atmos=exp(-abs(d.y-ridge(az)) * 29.)*(1.-night)*.16;
 rgb=mix(rgb,mix(vec3<f32>(1.28,1.64,1.73),vec3<f32>(2.35,.93,.49),warm),atmos);
 let a=clamp(align,0.,1.);let aRadius=mix(.99973,.99948,warm);
 let orb=smoothstep(aRadius-.00004,aRadius+.00004,a);
 rgb+=mix(vec3<f32>(.65,.63,.36),vec3<f32>(1.75,.65,.20),warm)*pow(a,48.)*clear*(1.-night);
 rgb=mix(rgb,mix(vec3<f32>(4.7,4.22,2.6),vec3<f32>(4.8,2.65,.95),warm),orb*clear*(1.-night));
 let spin=.028*c.time.x;let latitude=band(abs(c.art.z),52.,71.);
 if night>.001{
   let spine=.18+.067*sin(2.*az+.2+spin)+.043*sin(5.*az-.5);
   let dy=d.y-spine;
   let veil=band(dy,-.014,.016)*exp(-max(0.,dy)*12.)*(.54+.35*sin(19.*az+2.1*sin(3.*az)+spin)+.10*sin(49.*az));
   let petal=exp(-abs(dy+.027+.017*sin(6.*az))*71.);
   let poleward=select(-d.z,d.z,c.art.z>=0.);
   let waveGate=smoothstep(-.16,.58,poleward)*(1.-smoothstep(.67,.89,d.y))*(1.-c.time.z);
   rgb+=waveGate*latitude*night*(vec3<f32>(.027,.63,.36)*veil+vec3<f32>(.10,.055,.26)*petal);
   rgb+=vec3<f32>(.83,.98,1.19)*fleck(d)*night*smoothstep(-.02,.16,h)*.82;
 }
 // Far bank, primary cloud, optional lowering weather bank. Same art world in 4 moods.
 let far=atlas(az+2.17+spin*.27,elevation*2.85+4.);
 let lz=cloud_tone(far,side,facing,warm,over,night,.9);
 rgb=mix(rgb,mix(rgb,lz,.62),far.r*(.47+.15*over)*(1.-.52*night));
 let mainCloud=atlas(az+spin+.14*over+.93*night,elevation*(1.+night*.3)+over*5.+night*5.);
 let col=cloud_tone(mainCloud,side,facing,warm,over,night,0.);
 rgb=mix(rgb,col,mainCloud.r*(1.-.64*night)*(1.-.57*over));
 if over>.001{
  let canopy=.32+.10*sin(az*2.5+.7)*cos(.5*az+.1)+.045*sin(az*6.);let ceiling=band(d.y,canopy-.045,canopy+.115);rgb=mix(rgb,mix(vec3<f32>(.47,.69,.83),vec3<f32>(.19,.33,.51),band(d.y,canopy+.03,canopy+.38)),ceiling*over*.88);let snowbank=atlas(az-1.42+spin*.65,elevation*.88+2.);
  let slate=cloud_tone(snowbank,side,facing,0.,.99,0.,.53);
  rgb=mix(rgb,slate,snowbank.r*over*.57*(1.-ceiling*.48));
 }
 var out=vec4<f32>(max(rgb*c.art.w,vec3<f32>(0.)),1.);
 @if(TONEMAP_IN_SHADER){out=tone_mapping(out,view.color_grading);}
 // E235 host fade over the EXISTING camera skybox. The approved R3 study
 // passes zero, so its original full-coverage output alpha stays exactly one.
 out.a=1.-smoothstep(0.,1.,c.time.w);
 return out;
}