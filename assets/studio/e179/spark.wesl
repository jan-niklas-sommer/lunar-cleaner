// E179 original tapered metallic ember shader. Depth-tested in real 3D space.
import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::view};
@if(TONEMAP_IN_SHADER) import bevy_core_pipeline::tonemapping::tone_mapping;
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params:vec4<f32>;

@fragment
fn fragment(in:VertexOutput)->@location(0) vec4<f32>{
    let x=abs(2.*in.uv.x-1.);
    let y=in.uv.y;
    let width=mix(0.04,0.74,smoothstep(0.0,0.79,y));
    let taper=(1.-smoothstep(width*0.50,width,x));
    let ends=smoothstep(0.,0.13,y)*(1.-smoothstep(0.87,1.,y));
    let core=(1.-smoothstep(0.045,0.42,x/max(width,0.02)))*smoothstep(0.28,0.78,y);
    let a=taper*ends*in.color.a;
    if a<0.004 {discard;}
    let hot=mix(in.color.rgb*0.28,in.color.rgb+vec3<f32>(0.8,0.36,0.15),core);
    var out=vec4<f32>(hot,a);
    @if(TONEMAP_IN_SHADER) {out=tone_mapping(out,view.color_grading);}
    return out;
}
