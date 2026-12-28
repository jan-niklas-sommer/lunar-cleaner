// E247: fragment-local snow mask in the actual preview's fixed world coordinates.
// Sample the authoritative scalar frost visualization, not the owning building.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
    forward_io::{VertexOutput, FragmentOutput},
};
import bevy_pbr::decal::clustered::apply_decals;
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

// x = half size in metres; y = tint-only flag; z reserved; w = reciprocal full width.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> frost_bounds: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var frost_mask: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var frost_sampler: sampler;

fn dissolution(p: vec3<f32>) -> f32 {
    // Stable world-space flakes. Not tied to view or resolution; fully frozen
    // is unchanged and completely melted is discarded regardless of grain.
    let cell = vec3<i32>(floor(p * 34.0));
    var h = bitcast<u32>(cell.x) * 0x9e3779b9u;
    h ^= bitcast<u32>(cell.y) * 0x85ebca6bu;
    h ^= bitcast<u32>(cell.z) * 0xc2b2ae35u;
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    return f32(h & 65535u) / 65536.0;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    let world = in.world_position.xyz;
    let uv = (world.xz + vec2<f32>(frost_bounds.x)) * frost_bounds.w;
    let mask = textureSample(frost_mask, frost_sampler, uv).r;
    let amount = select(1.0, mask, all(uv >= vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0)));
    var input = pbr_input_from_standard_material(in, is_front);
    input.material.base_color = alpha_discard(input.material.flags, input.material.alpha_cutoff, input.material.base_color);
    if frost_bounds.y < 0.5 && (amount <= 0.0001 || (amount < 0.9999 && dissolution(world) >= amount)) {
        discard;
    }
    // Remaining partially melted crystals darken very slightly but keep the
    // actual authored colour and normal/ORM maps.
    if frost_bounds.y < 0.5 { input.material.base_color = vec4<f32>(input.material.base_color.rgb * mix(0.90, 1.0, amount), input.material.base_color.a); } else { let original= input.material.base_color.rgb; let luminance=dot(original,vec3<f32>(0.2126,0.7152,0.0722)); let crystalline=vec3<f32>(0.68,0.80,0.86)*(0.65+0.35*luminance); let up=clamp(normalize(in.world_normal).y,0.0,1.0); let layer=amount*(0.08+0.24*up); input.material.base_color=vec4<f32>(mix(original,crystalline,layer),input.material.base_color.a); input.material.perceptual_roughness=mix(input.material.perceptual_roughness,0.67,layer); }
    apply_decals(&input);
    var out: FragmentOutput;
    if (input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(input);
    } else {
        out.color = input.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}
