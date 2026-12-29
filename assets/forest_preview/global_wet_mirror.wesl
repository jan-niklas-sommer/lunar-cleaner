// E254 optional colour-only reflection on the same current opaque Earth
// mesh. The owner shares the actual E251 wet atlas and existing HDR copy.
// No PBR re-lighting, second tone mapping, alpha coverage or surface motion.
import bevy_pbr::render::forward_io::{VertexOutput,FragmentOutput};
@if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER && VERTEX_UVS_A && VERTEX_UVS_B)
import bevy_pbr::render::mesh_view_bindings as view_bindings;
@if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER && VERTEX_UVS_A && VERTEX_UVS_B)
import package::forest_preview::global_reflection::reflected_opaque;
@if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER && VERTEX_UVS_A && VERTEX_UVS_B)
import package::forest_preview::global_melt_wetness::melt_wetness;

@group(constants::MATERIAL_BIND_GROUP) @binding(105) var<uniform> lake_radius:f32;

@fragment
fn fragment(in:VertexOutput,@builtin(front_facing) is_front:bool)->FragmentOutput {
    var out:FragmentOutput;
    out.color=vec4<f32>(0.0);
    @if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER && VERTEX_UVS_A && VERTEX_UVS_B) {
        let p=vec3<f32>(in.uv,in.uv_b.x);
        // Precisely the original Ground footprint metric, derivatives before
        // any varying conditional. This is not a new mask or a larger patch.
        let t=vec3<f32>(dot(p,vec3<f32>(0.61,-0.74,0.28)),
            dot(p,vec3<f32>(0.76,0.40,-0.53)),dot(p,vec3<f32>(0.29,0.54,0.79)));
        let span=max(length(dpdx(t)),length(dpdy(t)));
        let depth=lake_radius-length(p);
        let eye=view_bindings::view.world_position.xyz-in.world_position.xyz;
        let distance_to_eye=length(eye);
        // Skip all dry, submerged, grazing-invalid and distant work.
        // Ground shadow/paint/roughness remain the stable fallback.
        if !is_front || !(distance_to_eye>0.01 && distance_to_eye<18.0)
            || !(span<0.25) || !(depth < -0.025) {return out;}
        let wet=melt_wetness(p,span)*(1.0-smoothstep(-0.15,-0.025,depth));
        if !(wet>0.035) {return out;}
        let normal=normalize(in.world_normal);
        let v=eye/distance_to_eye;
        let ndotv=dot(normal,v);
        if !(ndotv>0.005 && ndotv<=1.0001) {return out;}
        let ray=reflect(-v,normal);
        // The existing pigment caps wet roughness at 0.43. Aged moisture
        // fades towards no screen reflection, rather than a mirror puddle.
        let roughness=mix(0.59,0.43,wet);
        let scene=reflected_opaque(in.world_position.xyz,ray,normal,in.position.xy,roughness);
        if !(scene.a>0.0) {return out;}
        let fresnel=0.04+0.96*pow(1.0-clamp(ndotv,0.0,1.0),5.0);
        let alpha=wet*wet*(0.06+0.32*fresnel)*scene.a
            *(1.0-smoothstep(12.0,18.0,distance_to_eye));
        // Already-exposed HDR colour from the ONE opaque copy. A failed
        // crossing/off-screen/unknown binding yields exact transparent zero.
        out.color=vec4<f32>(scene.rgb,clamp(alpha,0.0,0.24));
    }
    return out;
}
