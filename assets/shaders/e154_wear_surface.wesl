// E154: local surface treatment, never detached overlay geometry.
// Material class is static. Per-instance MeshTag packs frost/heat/soot/wet bytes.
// Forward material; old StandardMaterial prepass/shadows remain unchanged.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions::{get_tag, get_local_from_world, get_world_from_local},
};
import bevy_pbr::decal::clustered::apply_decals;
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

// x: class flags encoded as a small integer in f32; y: repeat per metre
// z: start of axial hot region; w: reciprocal width in metres.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wear_parameters: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var wear_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var wear_sampler: sampler;

const WEAR: u32 = 1u;
const SOOT: u32 = 2u;
const FROST: u32 = 4u;
const HOT: u32 = 8u;
const WET: u32 = 16u;
const HOT_UP: u32 = 32u;
const SHARED_DUST: u32 = 64u;
fn enabled(mask: u32, bit: u32) -> f32 {
    return select(0.0, 1.0, (mask & bit) != 0u);
}
fn decode(value: u32) -> vec4<f32> {
    return vec4<f32>(
        f32(value & 255u),
        f32((value >> 8u) & 255u),
        f32((value >> 16u) & 255u),
        f32((value >> 24u) & 255u)
    ) / 255.0;
}
fn sample_local(p: vec3<f32>, n: vec3<f32>, repeat_m: f32) -> vec4<f32> {
    // Dominant-axis projection keeps painted meshes without UV0 eligible.
    // On material/weather seams the single filtered sample follows local
    // object coordinates, never the moving render origin. Gradients are
    // computed before the branch to avoid nonuniform implicit derivatives.
    let dp_x = dpdx(p);
    let dp_y = dpdy(p);
    let weight = abs(n);
    var uv = p.xz;
    var dx = dp_x.xz;
    var dy = dp_y.xz;
    if weight.x > weight.y && weight.x > weight.z {
        uv = p.zy;
        dx = dp_x.zy;
        dy = dp_y.zy;
    } else if weight.z > weight.y {
        uv = p.xy;
        dx = dp_x.xy;
        dy = dp_y.xy;
    }
    return textureSampleGrad(wear_texture, wear_sampler, uv * repeat_m, dx * repeat_m, dy * repeat_m);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);

    var input = pbr_input_from_standard_material(in, is_front);
    input.material.base_color = alpha_discard(input.material.flags, input.material.alpha_cutoff, input.material.base_color);
    let cls = u32(wear_parameters.x);
    let state = decode(get_tag(in.instance_index));
    let local_from_world = get_local_from_world(in.instance_index);
    let world_from_local = get_world_from_local(in.instance_index);
    let local_p = (local_from_world * in.world_position).xyz;
    // Inverse normal transform (transpose of forward model matrix's linear part).
    // For spherical planets +Y is the vehicle/station's local up, not global Y.
    // Use the original geometric normal for deposition, not the normal map.
    let world_n = normalize(in.world_normal);
    let n = normalize(vec3<f32>(
        dot(world_from_local[0].xyz, world_n),
        dot(world_from_local[1].xyz, world_n),
        dot(world_from_local[2].xyz, world_n)
    ));
    // The authored upper roof/wing split always projects XZ, stable through LOD.
    let projector_n = select(n, vec3<f32>(0.0, 1.0, 0.0), (cls & FROST) != 0u);
    // The same physical grain size also on nonuniformly scaled pipe segments.
    // Heat lip keeps authored local coordinates; only texture repeat is in metres.
    let scale_m = vec3<f32>(length(world_from_local[0].xyz), length(world_from_local[1].xyz), length(world_from_local[2].xyz));
    let m = sample_local(local_p * scale_m, projector_n, max(wear_parameters.y, 0.0001));

    var color = input.material.base_color.rgb;
    var rough = input.material.perceptual_roughness;
    var metal = input.material.metallic;

    // Abrasion exposes real substrate and changes roughness/metallicity.
    // Sparse mask; never turn whole metal surfaces into black speckles.
    let scratch = m.r * enabled(cls, WEAR) * 0.46;
    let chip = m.g * enabled(cls, WEAR) * 0.73;
    color = mix(color, vec3<f32>(0.25, 0.30, 0.33), chip);
    color = mix(color, vec3<f32>(0.39, 0.46, 0.48), scratch * 0.55);
    rough = mix(mix(rough, 0.39, scratch), 0.57, chip);
    metal = mix(metal, 0.68, chip);
    // Faint stable driving dust is distinct from confirmed use soot.
    let dust = enabled(cls, SHARED_DUST) * smoothstep(0.42, 0.81, m.b) * (1.0 - smoothstep(0.15, 0.72, n.y)) * 0.12;
    let soot = clamp(state.z * enabled(cls, SOOT) * smoothstep(0.30, 0.82, m.b) + dust, 0.0, 0.86);
    color = mix(color, vec3<f32>(0.018, 0.025, 0.029), soot * 0.91);
    rough = mix(rough, 0.84, soot * 0.83);
    metal = mix(metal, 0.08, soot * 0.58);

    // Deposited frost affects only explicitly authorized outside surfaces
    // oriented locally upward. The interior, windows, lights and gauges never
    // receive these material classes. Temperature/drive controls state.x.
    let upper = smoothstep(0.22, 0.78, n.y);
    let frost = state.x * enabled(cls, FROST) * upper * smoothstep(0.30, 0.71, m.a);
    color = mix(color, vec3<f32>(0.68, 0.79, 0.86), frost);
    rough = mix(rough, 0.82, frost);
    metal = mix(metal, 0.0, frost * 0.92);

    // Condensation: real transfer makes the localized pipe material darker
    // and optically smoother; the high mask tail supplies discrete droplets.
    let beads = smoothstep(0.76, 0.97, m.a);
    let wet = state.w * enabled(cls, WET) * (0.32 + 0.68 * beads) * (1.0 - frost);
    color *= 1.0 - 0.28 * wet;
    rough = mix(rough, 0.13, wet);
    metal *= 1.0 - 0.24 * wet;

    // Local axial mask restricts retained heat to the physical terminal lip
    // of the tool; class HOT_UP is for upright lighter caps, otherwise -Z.
    // Never use world Z or a generic all-steel material for this effect.
    let axial = select(-local_p.z, local_p.y, (cls & HOT_UP) != 0u);
    let lip = smoothstep(0.0, 1.0, (axial - wear_parameters.z) * wear_parameters.w);
    let heat = state.y * enabled(cls, HOT) * lip;
    let glow = pow(clamp(heat, 0.0, 1.0), 3.0);
    color = mix(color, vec3<f32>(0.38, 0.12, 0.030), heat * 0.32);
    input.material.emissive += vec4<f32>(vec3<f32>(3.1, 0.49, 0.055) * glow * (1.0 - soot * 0.22), 0.0);
    input.material.base_color = vec4<f32>(max(color, vec3<f32>(0.0)), input.material.base_color.a);
    input.material.perceptual_roughness = clamp(rough, 0.08, 1.0);
    input.material.metallic = clamp(metal, 0.0, 1.0);

    // Preserve the rest of the standard material path: no new geometry, no
    // opacity change, no altered shadow caster/prepass, no render-state hack.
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
