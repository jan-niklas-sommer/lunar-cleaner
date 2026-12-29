// E247: opaque, geometrically shrunk snow shells in fixed preview
// world coordinates. No dither/hash holes; no whole-building material switch.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
    forward_io::{VertexOutput, FragmentOutput},
};
import bevy_pbr::decal::clustered::apply_decals;
@if(VERTEX_OUTPUT_INSTANCE_INDEX && !MESHLET_MESH_MATERIAL_PASS)
import bevy_pbr::render::mesh_functions::get_tag;
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

// x = half size in metres; y = tint-only flag; z = snow coat on vegetation; w = reciprocal full width.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> frost_bounds: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var frost_mask: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var frost_sampler: sampler;

// E281: one header per planting, followed by small spatially bounded
// groups of world-space hit points. Unmarked trees stay entirely frosted.
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<storage, read> tree_marks: array<vec4<f32>>;

fn tree_coverage(world: vec3<f32>, slot: u32) -> f32 {
    let size = arrayLength(&tree_marks);
    if slot == 0u || slot >= size {
        return 1.0;
    }
    let header = tree_marks[slot];
    var cursor = u32(header.x);
    let limit = min(u32(header.y), size);
    var amount = 1.0;
    while cursor + 2u < limit {
        let lo = tree_marks[cursor];
        let hi = tree_marks[cursor + 1u];
        cursor += 2u;
        let stop = min(cursor + u32(lo.w), limit);
        if all(world >= lo.xyz) && all(world <= hi.xyz) {
            for (var i = cursor; i < stop; i++) {
                let mark = tree_marks[i];
                let axes = vec3<f32>(mark.w, min(mark.w, 0.42), mark.w);
                let d = length((world - mark.xyz) / axes);
                amount = min(amount, smoothstep(0.65, 1.0, d));
            }
        }
        cursor = stop;
    }
    return amount;
}

// Broad, continuous regional variation only for living frost coloration.
// Value noise is spatially coherent (metres, not pixels): it cannot cut holes
// or introduce the old stippled snow silhouette. Adjacent leaves share a tint.
fn silver_lattice(cell: vec2<i32>) -> f32 {
    var h = bitcast<u32>(cell.x) * 0x9e3779b9u;
    h ^= bitcast<u32>(cell.y) * 0x85ebca6bu;
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    return f32(h & 65535u) / 65535.0;
}
fn silver_region(p: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(p));
    let t = fract(p);
    let w = t * t * (vec2<f32>(3.0) - 2.0 * t);
    let a = silver_lattice(cell);
    let b = silver_lattice(cell + vec2<i32>(1, 0));
    let c = silver_lattice(cell + vec2<i32>(0, 1));
    let d = silver_lattice(cell + vec2<i32>(1, 1));
    return mix(mix(a, b, w.x), mix(c, d, w.x), w.y);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let world = in.world_position.xyz;
    // Keep fine crystal roughness below the pixel footprint; derivatives are
    // evaluated before visibility or coverage branching.
    let crystal_span = max(length(dpdx(world)),length(dpdy(world)));
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    let uv = (world.xz + vec2<f32>(frost_bounds.x)) * frost_bounds.w;
    let inside = all(uv >= vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0));
    // Tint stays exactly the former nearest-texel material treatment. For
    // snow shells, CPU tessellation uses the projected anchor point to
    // deform the real geometry and provides geometric coverage as vertex A.
    let dimensions = textureDimensions(frost_mask, 0);
    let nearest_xy = vec2<i32>(clamp(floor(uv * vec2<f32>(dimensions)), vec2<f32>(0.0), vec2<f32>(dimensions - vec2<u32>(1u))));
    let nearest_mask = textureLoad(frost_mask, nearest_xy, 0).r;
    let is_overlay = frost_bounds.y < 0.5;
    var amount = select(1.0, nearest_mask, inside);
@if(VERTEX_OUTPUT_INSTANCE_INDEX && !MESHLET_MESH_MATERIAL_PASS)
    if frost_bounds.z > 1.5 {
        amount = tree_coverage(world, get_tag(in.instance_index));
    }
    var input = pbr_input_from_standard_material(in, is_front);
    input.material.base_color = alpha_discard(input.material.flags, input.material.alpha_cutoff, input.material.base_color);
    if is_overlay {
        // Always opaque, including half thickness. Fully collapsed fragments
        // at the support plane alone are removed to prevent z-fighting.
        // Untouched authored meshes have no added coverage attribute and
        // therefore retain their original complete frost shell.
@if(VERTEX_COLORS)
        if in.color.a <= 0.0001 {
            discard;
        }
        input.material.base_color.a = 1.0;
    } else {
        let original = input.material.base_color.rgb;
        let luminance = dot(original, vec3<f32>(0.2126, 0.7152, 0.0722));
        // Broad woodland patches lean blue-silver, sage-silver or pale ivory;
        // a second lower-amplitude field varies deposition across a canopy.
        // All variation is multiplied by frost, so warm leaves retain their
        // exact original colourful base and original roughness.
        let hue = silver_region(world.xz * 0.105 + vec2<f32>(13.2, -8.7));
        let density = silver_region(world.xz * 0.21 + world.y * vec2<f32>(0.061, -0.035) + vec2<f32>(-4.9, 21.3));
        let cool_silver = vec3<f32>(0.60, 0.76, 0.88);
        let sage_silver = vec3<f32>(0.64, 0.79, 0.72);
        let ivory_silver = vec3<f32>(0.84, 0.84, 0.77);
        let cool_sage = mix(cool_silver, sage_silver, smoothstep(0.13, 0.55, hue));
        let varied_silver = mix(cool_sage, ivory_silver, smoothstep(0.54, 0.91, hue));
        let crystalline = varied_silver * (0.65 + 0.35 * luminance);
        let n = normalize(in.world_normal);
        let up = clamp(n.y, 0.0, 1.0);
        let side = 0.5 + 0.5 * n.x;
        let strength = mix(0.73, 1.10, density) * mix(0.94, 1.06, side);
        let layer = amount * min(0.34, (0.075 + 0.24 * up) * strength);
        input.material.base_color = vec4<f32>(mix(original, crystalline, layer), input.material.base_color.a);
        input.material.perceptual_roughness = mix(input.material.perceptual_roughness, mix(0.61, 0.73, density), layer);
    }
    if frost_bounds.z > 0.5 {
        // Powder on whatever faces the sky, on the exact leaf of any detail
        // level. The caps add thickness on top; both share the same mask.
        let up = normalize(in.world_normal).y;
        let drift = silver_region(world.xz * 1.7 + vec2<f32>(world.y * 1.3, 4.7));
        let edge = mix(0.72, 0.34, drift);
        let cover = amount * 0.92 * smoothstep(edge, edge + 0.22, up);
        input.material.base_color = vec4<f32>(mix(input.material.base_color.rgb, vec3<f32>(0.87, 0.91, 0.95), cover), input.material.base_color.a);
        input.material.perceptual_roughness = mix(input.material.perceptual_roughness, 0.95, cover);
    }
    // Tiny, band-limited frost highlights use the existing PBR lighting,
    // never glitter emissive or a transparent snow silhouette. Unfrosted
    // original materials are unchanged. Fade micro-detail at distance.
    let fine = 1.0-smoothstep(0.012,0.055,crystal_span);
    let crystal = smoothstep(0.58,0.91,silver_region(world.xz*36.0+world.y*vec2<f32>(19.7,-23.1)));
    let grazing = pow(1.0-clamp(abs(dot(normalize(input.N),normalize(input.V))),0.0,1.0),2.0);
    let sparkle = fine*crystal*grazing*select(amount*0.24,1.0,is_overlay);
    if sparkle>0.0 {
        input.material.perceptual_roughness = max(0.0,input.material.perceptual_roughness-0.045*sparkle);
        input.material.base_color = vec4<f32>(mix(input.material.base_color.rgb,vec3<f32>(0.93,0.96,0.98),0.025*sparkle),input.material.base_color.a);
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
