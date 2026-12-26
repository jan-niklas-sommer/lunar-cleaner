// Planetenoberfläche: Eis, freier Boden und Feldgrenzen (src/planet/view.rs).
//
// `uv` = Feldprojektion in Metern, `uv_b` = (Feldnummer, Abstand zum Feldrand in Metern).
// Die Auflösung wird je Pixel gewählt: Zelle 2,5 cm, Block 20 cm, Kachel 1,6 m,
// Gruppe 6,4 m, Feldmittel. Aufbau der Puffer: siehe view.rs.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<storage, read> fields: array<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<storage, read> pages: array<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<storage, read> cells: array<u32>;

const OUTSIDE: u32 = 0x80000000u;
const COMPLETE: u32 = 0x80000000u;
const SLOT_MASK: u32 = 0xFFFFFu;
const SLOT_WORDS: u32 = 144u;

const GROUND: vec3<f32> = vec3<f32>(0.145, 0.105, 0.085);
const TEAL: vec3<f32> = vec3<f32>(0.114, 0.768, 0.578);

/// Kacheleintrag. Außerhalb des Feldes gilt `OUTSIDE`.
fn patch_entry(base: u32, p: vec2<i32>) -> u32 {
    let size = i32(fields[0]);
    if p.x < 0 || p.y < 0 || p.x >= size || p.y >= size {
        return OUTSIDE;
    }
    return pages[base + u32(p.y * size + p.x)];
}

fn entry_fraction(entry: u32) -> f32 {
    return f32((entry >> 20u) & 0xFFu) / 255.0;
}

fn cell_value(base: u32, c: vec2<i32>) -> f32 {
    let entry = patch_entry(base, c >> vec2<u32>(6u));
    let slot = entry & SLOT_MASK;
    if slot == 0u {
        return entry_fraction(entry);
    }
    let q = vec2<u32>(c & vec2<i32>(63));
    let word = cells[(slot - 1u) * SLOT_WORDS + q.y * 2u + (q.x >> 5u)];
    return f32((word >> (q.x & 31u)) & 1u);
}

fn block_value(base: u32, c: vec2<i32>) -> f32 {
    let entry = patch_entry(base, c >> vec2<u32>(3u));
    let slot = entry & SLOT_MASK;
    if slot == 0u {
        return entry_fraction(entry);
    }
    let q = vec2<u32>(c & vec2<i32>(7));
    let i = q.y * 8u + q.x;
    let word = cells[(slot - 1u) * SLOT_WORDS + 128u + (i >> 2u)];
    return f32((word >> ((i & 3u) * 8u)) & 0xFFu) / 255.0;
}

/// (Anteil, Gewicht); Gewicht 0 außerhalb des Feldes.
fn patch_value(base: u32, c: vec2<i32>) -> vec2<f32> {
    let entry = patch_entry(base, c);
    if (entry & OUTSIDE) != 0u {
        return vec2<f32>(0.0);
    }
    return vec2<f32>(entry_fraction(entry), 1.0);
}

fn group_value(base: u32, c: vec2<i32>) -> vec2<f32> {
    let size = i32(fields[0]);
    let groups = size / 4;
    if c.x < 0 || c.y < 0 || c.x >= groups || c.y >= groups {
        return vec2<f32>(0.0);
    }
    let value = bitcast<f32>(pages[base + u32(size * size + c.y * groups + c.x)]);
    if value < 0.0 {
        return vec2<f32>(0.0);
    }
    return vec2<f32>(value, 1.0);
}

fn bilinear(v00: f32, v10: f32, v01: f32, v11: f32, t: vec2<f32>) -> f32 {
    return mix(mix(v00, v10, t.x), mix(v01, v11, t.x), t.y);
}

fn bilinear_weighted(
    v00: vec2<f32>,
    v10: vec2<f32>,
    v01: vec2<f32>,
    v11: vec2<f32>,
    t: vec2<f32>,
    fallback: f32,
) -> f32 {
    let sum = mix(mix(v00, v10, t.x), mix(v01, v11, t.x), t.y);
    if sum.y < 0.001 {
        return fallback;
    }
    return sum.x / sum.y;
}

/// `p` in Metern ab der Seitenecke.
fn sample_cells(base: u32, p: vec2<f32>, w: f32) -> f32 {
    let q = p / 0.025 - 0.5;
    let c = vec2<i32>(floor(q));
    let v = bilinear(
        cell_value(base, c),
        cell_value(base, c + vec2<i32>(1, 0)),
        cell_value(base, c + vec2<i32>(0, 1)),
        cell_value(base, c + vec2<i32>(1, 1)),
        fract(q),
    );
    let k = clamp(w / 0.025, 0.12, 0.5);
    return smoothstep(0.5 - k, 0.5 + k, v);
}

fn sample_blocks(base: u32, p: vec2<f32>) -> f32 {
    let q = p / 0.2 - 0.5;
    let c = vec2<i32>(floor(q));
    return bilinear(
        block_value(base, c),
        block_value(base, c + vec2<i32>(1, 0)),
        block_value(base, c + vec2<i32>(0, 1)),
        block_value(base, c + vec2<i32>(1, 1)),
        fract(q),
    );
}

fn sample_patches(base: u32, p: vec2<f32>, fallback: f32) -> f32 {
    let q = p / 1.6 - 0.5;
    let c = vec2<i32>(floor(q));
    return bilinear_weighted(
        patch_value(base, c),
        patch_value(base, c + vec2<i32>(1, 0)),
        patch_value(base, c + vec2<i32>(0, 1)),
        patch_value(base, c + vec2<i32>(1, 1)),
        fract(q),
        fallback,
    );
}

fn sample_groups(base: u32, p: vec2<f32>, fallback: f32) -> f32 {
    let q = p / 6.4 - 0.5;
    let c = vec2<i32>(floor(q));
    return bilinear_weighted(
        group_value(base, c),
        group_value(base, c + vec2<i32>(1, 0)),
        group_value(base, c + vec2<i32>(0, 1)),
        group_value(base, c + vec2<i32>(1, 1)),
        fract(q),
        fallback,
    );
}

/// Freier Anteil 0 bis 1 bei Pixelgröße `w` in Metern.
fn free_fraction(hex: u32, uv: vec2<f32>, w: f32) -> f32 {
    let state = fields[4u + hex * 2u];
    if (state & COMPLETE) != 0u {
        return 1.0;
    }
    let mean = bitcast<f32>(fields[5u + hex * 2u]);
    if state == 0u {
        return mean;
    }
    let size = fields[0];
    let base = (state - 1u) * (size * size + (size / 4u) * (size / 4u));
    let p = uv + f32(size) * 0.8;
    if w < 0.05 {
        let fine = sample_cells(base, p, w);
        if w < 0.02 {
            return fine;
        }
        return mix(fine, sample_blocks(base, p), smoothstep(0.02, 0.05, w));
    }
    if w < 0.4 {
        let fine = sample_blocks(base, p);
        if w < 0.16 {
            return fine;
        }
        return mix(fine, sample_patches(base, p, mean), smoothstep(0.16, 0.4, w));
    }
    if w < 3.0 {
        let fine = sample_patches(base, p, mean);
        if w < 1.3 {
            return fine;
        }
        return mix(fine, sample_groups(base, p, mean), smoothstep(1.3, 3.0, w));
    }
    return mix(sample_groups(base, p, mean), mean, smoothstep(6.0, 20.0, w));
}

fn hash(p: vec2<i32>, seed: u32) -> f32 {
    let hx = bitcast<u32>(p.x) * 0x9E3779B1u;
    let hy = bitcast<u32>(p.y) * 0x85EBCA77u;
    let hs = seed * 0xC2B2AE3Du;
    var h = (hx ^ hy) ^ hs;
    h = (h ^ (h >> 15u)) * 0x2C1B3C6Du;
    h = (h ^ (h >> 12u)) * 0x297A2D39u;
    h = h ^ (h >> 15u);
    return f32(h & 0xFFFFu) / 65535.0;
}

fn value_noise(p: vec2<f32>, seed: u32) -> f32 {
    let c = vec2<i32>(floor(p));
    let f = fract(p);
    return bilinear(
        hash(c, seed),
        hash(c + vec2<i32>(1, 0), seed),
        hash(c + vec2<i32>(0, 1), seed),
        hash(c + vec2<i32>(1, 1), seed),
        f * f * (3.0 - 2.0 * f),
    );
}

/// Rauschen von -0,5 bis 0,5 mit Körnung `size`; blendet aus, bevor es flimmert.
fn grain(uv: vec2<f32>, size: f32, seed: u32, w: f32) -> f32 {
    let fade = 1.0 - smoothstep(0.2 * size, 0.6 * size, w);
    if fade <= 0.0 {
        return 0.0;
    }
    return (value_noise(uv / size, seed) - 0.5) * fade;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let uv = in.uv;
    let edge = max(in.uv_b.y, 0.0);
    let hex = u32(round(in.uv_b.x));

    let dx = length(dpdx(uv));
    let dy = length(dpdy(uv));
    // Bei flachem Blick zwischen langer und kurzer Pixelachse vermitteln.
    let w = max(sqrt(dx * dy), 0.00001);
    let edge_w = max(fwidth(in.uv_b.y), 0.0001);

    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let free = free_fraction(hex, uv, w);
    let coarse = grain(uv, 9.0, hex + 11u, w) + grain(uv, 1.1, hex + 23u, w);
    let fine = grain(uv, 0.16, hex + 37u, w) + grain(uv, 0.03, hex + 41u, w);

    // Feine helle Risse geben beim Gehen ein Gefühl für das Tempo.
    let vein = abs(value_noise(uv / 1.7, hex + 53u) - 0.5);
    let veins = (1.0 - smoothstep(0.004, 0.03, vein)) * (1.0 - smoothstep(0.02, 0.12, w));

    var ice = pbr_input.material.base_color.rgb;
    ice *= 0.84 + 0.24 * coarse + 0.16 * fine + 0.06 * (hash(vec2<i32>(3, 5), hex) - 0.5);
    ice = mix(ice, vec3<f32>(0.74, 0.86, 0.97), veins * 0.32);

    // Der globale Anteil bleibt über Feld- und LOD-Grenzen kontinuierlich.
    let normal = normalize(pbr_input.world_normal);
    let strata = 0.5 + 0.5 * sin(dot(normal,vec3<f32>(127.0,91.0,64.0)) + 1.2*coarse);
    let grazing = pow(1.0-clamp(dot(normal,pbr_input.V),0.0,1.0),3.0);
    ice = mix(ice,ice*vec3<f32>(0.64,0.86,1.06),0.25*strata);
    ice = mix(ice,vec3<f32>(0.38,0.58,0.75),grazing*0.12);
    var ground = mix(GROUND,vec3<f32>(0.26,0.16,0.10),strata*0.28)*(1.0+0.52*coarse+0.63*fine);
    var color = mix(ice, ground, free);

    // Dunkler, nasser Rand der Schmelzstellen, nur aus der Nähe.
    let rim = 4.0 * free * (1.0 - free) * (1.0 - smoothstep(0.01, 0.04, w));
    color *= 1.0 - 0.45 * rim;

    // Feldgrenze: je Feld die halbe Linie, nie dünner als etwa ein Pixel.
    let aimed = fields[1] == hex;
    let half_width = max(select(0.05, 0.12, aimed), edge_w * select(0.6, 1.4, aimed));
    let border = 1.0 - smoothstep(half_width, half_width + edge_w, edge);
    let border_fade = 1.0 - 0.85 * smoothstep(8.0, 30.0, w);
    var border_color = mix(vec3<f32>(0.05, 0.16, 0.28), vec3<f32>(0.42, 0.58, 0.68), free);
    if aimed {
        color = mix(color, TEAL, 0.07);
        border_color = TEAL;
        pbr_input.material.emissive = vec4<f32>(TEAL * 0.20 * border * border_fade, 0.0);
    }
    color = mix(color, border_color, border * border_fade * 0.75);

    pbr_input.material.base_color = vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
    // Eis ist glatt und glänzt im Streiflicht; freier Stein ist porös und matt.
    // Nur die echte Rastermaske bestimmt den Wechsel. Kein zweites Bodenmesh.
    let ice_roughness = clamp(0.26 + 0.15*coarse + 0.12*veins,0.18,0.49);
    let ground_roughness = clamp(0.88+0.13*fine,0.72,1.0);
    pbr_input.material.perceptual_roughness = mix(ice_roughness,ground_roughness,free);
    pbr_input.material.reflectance = vec3<f32>(mix(0.49,0.26,free));
    pbr_input.material.clearcoat = 0.18*(1.0-free);
    pbr_input.material.clearcoat_perceptual_roughness = 0.24;
    pbr_input.material.emissive += vec4<f32>(mix(vec3<f32>(0.004,0.007,0.012),vec3<f32>(0.004,0.002,0.001),free),0.0);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
