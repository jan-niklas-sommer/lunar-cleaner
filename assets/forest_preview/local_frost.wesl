// E247: a continuous local melt of authored snow shells, in fixed preview
// world coordinates. No dither/hash holes; no whole-building material switch.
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

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    let world = in.world_position.xyz;
    let uv = (world.xz + vec2<f32>(frost_bounds.x)) * frost_bounds.w;
    let inside = all(uv >= vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0));
    // Bilinearly reconstruct just the local overlay edge between atlas texels.
    // The tree tint-only path still uses the former nearest texel sampling;
    // neither its original alpha mode nor its colour treatment is changed.
    let linear_mask = textureSample(frost_mask, frost_sampler, uv).r;
    let dimensions = textureDimensions(frost_mask, 0);
    let nearest_xy = vec2<i32>(clamp(floor(uv * vec2<f32>(dimensions)), vec2<f32>(0.0), vec2<f32>(dimensions - vec2<u32>(1u))));
    let nearest_mask = textureLoad(frost_mask, nearest_xy, 0).r;
    let is_overlay = frost_bounds.y < 0.5;
    let mask = select(nearest_mask, linear_mask, is_overlay);
    let amount = select(1.0, mask, inside);
    var input = pbr_input_from_standard_material(in, is_front);
    input.material.base_color = alpha_discard(input.material.flags, input.material.alpha_cutoff, input.material.base_color);
    if is_overlay {
        // Fully frozen retains 100% authored snow; fully melted leaves no
        // transparent fragments. At intermediate values every texel fades
        // continuously (smoothstep), rather than generating visible holes.
        let opacity = smoothstep(0.0, 1.0, amount);
        if opacity <= 0.0001 {
            discard;
        }
        input.material.base_color = vec4<f32>(
            input.material.base_color.rgb * mix(0.90, 1.0, amount),
            input.material.base_color.a * opacity
        );
    } else {
        let original = input.material.base_color.rgb;
        let luminance = dot(original, vec3<f32>(0.2126, 0.7152, 0.0722));
        let crystalline = vec3<f32>(0.68, 0.80, 0.86) * (0.65 + 0.35 * luminance);
        let up = clamp(normalize(in.world_normal).y, 0.0, 1.0);
        let layer = amount * (0.08 + 0.24 * up);
        input.material.base_color = vec4<f32>(mix(original, crystalline, layer), input.material.base_color.a);
        input.material.perceptual_roughness = mix(input.material.perceptual_roughness, 0.67, layer);
    }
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
