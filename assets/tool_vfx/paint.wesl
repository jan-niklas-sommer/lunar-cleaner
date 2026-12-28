// Geometric falloff follows the actual cross sections in world space.
// Colours are authored in sRGB and blended as premultiplied linear radiance.
import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::view};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> tone: vec4<f32>;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let eye = normalize(view.world_position - in.world_position.xyz);
    let facing = clamp(abs(dot(n, eye)), 0.0, 1.0);
    let soft = smoothstep(0.0, 0.86, facing);
    let gas = 1.0 - smoothstep(0.12, 0.55, in.color.a);
    let edge = mix(tone.z, 0.045, gas);
    let alpha = clamp(in.color.a * mix(edge, 1.0, soft), 0.0, 1.0);
    if alpha < 0.002 { discard; }
    let glow = mix(tone.x, tone.y, sqrt(facing)) + n.y * tone.w;
    let rgb = pow(max(in.color.rgb, vec3<f32>(0.0)), vec3<f32>(2.2));
    return vec4<f32>(rgb * glow * alpha, alpha);
}
