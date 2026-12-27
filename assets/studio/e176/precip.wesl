// E176 original soft snow crystal and ice-rain profile. Real native 3D quads.
import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::view};
@if(TONEMAP_IN_SHADER) import bevy_core_pipeline::tonemapping::tone_mapping;
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> kind:vec4<f32>;

@fragment
fn fragment(in:VertexOutput)->@location(0) vec4<f32>{
    let q=in.uv*2.-vec2<f32>(1.);
    let p=abs(q);
    let hex=max(p.y,p.x*0.866+p.y*0.5);
    // Soft six-sided flakes, slightly iridescent pale cores, no hard paper edges.
    let snow_alpha=(1.-smoothstep(0.42,0.98,hex))*(0.75+0.25*(1.-smoothstep(0.0,0.66,length(q))));
    let rain_alpha=(1.-smoothstep(0.08,0.96,p.x))*
        smoothstep(0.,0.16,in.uv.y)*(1.-smoothstep(0.59,1.,in.uv.y))*
        (0.50+0.50*in.uv.y);
    let a=mix(snow_alpha,rain_alpha,kind.x)*in.color.a;
    if a<0.004 {discard;}
    var out=vec4<f32>(in.color.rgb,a);
    @if(TONEMAP_IN_SHADER) {out=tone_mapping(out,view.color_grading);}
    return out;
}
