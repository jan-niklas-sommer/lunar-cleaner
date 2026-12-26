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

// Alle Materialstrukturen leben in absoluten Planetmetern, nicht in der
// einzelnen Feld-UV oder dem bewegten Renderursprung. Dadurch bleiben Risse
// über Feldgrenzen, Rundungs-LOD und Floating-Origin hinweg am selben Ort.
fn hash(p: vec3<i32>, seed: u32) -> f32 {
    let hx = bitcast<u32>(p.x) * 0x9E3779B1u;
    let hy = bitcast<u32>(p.y) * 0x85EBCA77u;
    let hz = bitcast<u32>(p.z) * 0xC2B2AE3Du;
    var h = hx ^ hy ^ hz ^ (seed * 0x27D4EB2Du);
    h = (h ^ (h >> 15u)) * 0x2C1B3C6Du;
    h = (h ^ (h >> 12u)) * 0x297A2D39u;
    h = h ^ (h >> 15u);
    return f32(h & 0xFFFFu) / 65535.0;
}

fn value_noise(p: vec3<f32>, seed: u32) -> f32 {
    let c = vec3<i32>(floor(p));
    let f = fract(p);
    let t = f * f * (3.0 - 2.0 * f);
    let bottom = bilinear(
        hash(c, seed),
        hash(c + vec3<i32>(1,0,0), seed),
        hash(c + vec3<i32>(0,1,0), seed),
        hash(c + vec3<i32>(1,1,0), seed), t.xy);
    let top = bilinear(
        hash(c + vec3<i32>(0,0,1), seed),
        hash(c + vec3<i32>(1,0,1), seed),
        hash(c + vec3<i32>(0,1,1), seed),
        hash(c + vec3<i32>(1,1,1), seed), t.xy);
    return mix(bottom, top, t.z);
}

/// Konservative Pixelbreite der langen Achse. Feine Körnung verschwindet
/// weich, bevor sie in der Ferne oder beim Blick entlang des Bodens flimmert.
fn grain(p: vec3<f32>, size: f32, seed: u32, footprint: f32) -> f32 {
    let fade = 1.0 - smoothstep(0.20 * size, 0.65 * size, footprint);
    if fade <= 0.0 { return 0.0; }
    return (value_noise(p / size, seed) - 0.5) * fade;
}

/// Wert und analytischer Gradient derselben Gitterinterpolation. Für einen
/// Riss brauchen wir den Abstand in Metern zur Nullkontur, nicht bloß den
/// Noise-Wert; sonst entstehen unnatürlich breite Flecken im flachen Noise.
fn noise_value_gradient(p: vec3<f32>, seed: u32) -> vec4<f32> {
    let c = vec3<i32>(floor(p));
    let f = fract(p);
    let t = f * f * (3.0 - 2.0 * f);
    let a = hash(c, seed);
    let b = hash(c + vec3<i32>(1,0,0), seed);
    let d = hash(c + vec3<i32>(0,1,0), seed);
    let e = hash(c + vec3<i32>(1,1,0), seed);
    let j = hash(c + vec3<i32>(0,0,1), seed);
    let k = hash(c + vec3<i32>(1,0,1), seed);
    let m = hash(c + vec3<i32>(0,1,1), seed);
    let n = hash(c + vec3<i32>(1,1,1), seed);
    let bottom = bilinear(a,b,d,e,t.xy);
    let top = bilinear(j,k,m,n,t.xy);
    let grad = vec3<f32>(
        mix(mix(b-a,e-d,t.y),mix(k-j,n-m,t.y),t.z),
        mix(mix(d-a,e-b,t.x),mix(m-j,n-k,t.x),t.z),
        top-bottom) * 6.0 * f * (1.0-f);
    return vec4<f32>(mix(bottom,top,t.z),grad);
}

/// Aufgelöster Riss im milchigen Eis. Zwei gekoppelte Farbprofile:
/// tiefblauer Kern und breitere weißliche, eingeschlossene Rissflanken.
fn included_fractures(p: vec3<f32>, normal: vec3<f32>, clouds: f32, footprint: f32) -> vec2<f32> {
    let fade = 1.0 - smoothstep(0.025, 0.15, footprint);
    if fade <= 0.0 { return vec2<f32>(0.0); }
    // Anisotrope, aber global stetige Verzerrung, keine Kachelorientierung.
    let q = p + vec3<f32>(0.25, 0.90, -0.55) * clouds;
    let scale = vec3<f32>(0.69, 0.47, 0.91);
    let sample = noise_value_gradient(q * scale, 83u);
    let grad = sample.yzw * scale;
    let tangent = grad - normal * dot(grad,normal);
    let distance = abs(sample.x - 0.5) / max(length(tangent),0.015);
    let widened = footprint * 0.35;
    let core = 1.0 - smoothstep(0.002 + widened, 0.009 + widened, distance);
    let haze = (1.0 - smoothstep(0.01 + widened, 0.035 + widened, distance)) * (1.0 - 0.7 * core);
    // Einzelne Brüche verschwinden unter dichter Reifdecke.
    let exposed = smoothstep(-0.31, 0.18, clouds);
    return vec2<f32>(core, haze) * fade * exposed;
}

/// Nassfilm nur im Umfeld derselben feinen Schmelzmaske. Kein prozedurales
/// Pseudo-Eisloch: Vollfläche (frei oder vereist) liefert exakt Null.
fn wet_margin(hex: u32, uv: vec2<f32>, free: f32, edge: f32, footprint: f32) -> f32 {
    let state = fields[4u + hex * 2u];
    if state == 0u || (state & COMPLETE) != 0u || footprint >= 0.085 {
        return 0.0;
    }
    let size = fields[0];
    let base = (state - 1u) * (size * size + (size / 4u) * (size / 4u));
    let p = uv + f32(size) * 0.8;
    let near = vec4<f32>(
        sample_cells(base, p + vec2<f32>(0.048, 0.0), footprint),
        sample_cells(base, p - vec2<f32>(0.048, 0.0), footprint),
        sample_cells(base, p + vec2<f32>(0.0, 0.048), footprint),
        sample_cells(base, p - vec2<f32>(0.0, 0.048), footprint));
    let spread = max(max(near.x, near.y), max(near.z, near.w)) -
                 min(min(near.x, near.y), min(near.z, near.w));
    // Keine falsche Nasslinie durch das Outside-Bit am Spielfeldrand.
    return max(spread, 4.0 * free * (1.0 - free)) *
        smoothstep(0.02, 0.09, edge) * (1.0 - smoothstep(0.025, 0.085, footprint));
}

/// Schattierungsnormal aus einem Millimeter-Relief, ohne das Mesh oder
/// die echte Oberfläche für Spieler/Schmelzmaske zu verschieben.
fn relief_normal(n: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, hx: f32, hy: f32) -> vec3<f32> {
    let r1 = cross(dy, n);
    let r2 = cross(n, dx);
    let det = dot(dx, r1);
    let gradient = (r1 * hx + r2 * hy) * sign(det) / max(abs(det), 1e-8);
    let amount = min(length(gradient), 0.33);
    return normalize(n - gradient * amount / max(length(gradient), 1e-5));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let uv = in.uv;
    let edge = max(in.uv_b.y, 0.0);
    let hex = u32(round(in.uv_b.x));

    let dx = length(dpdx(uv));
    let dy = length(dpdy(uv));
    let footprint = max(max(dx, dy), 0.00001);
    // Längliche Pixel am Horizont größer filtern, die nahen Zellen bleiben fein.
    let w = max(max(sqrt(dx * dy), 0.40 * footprint), 0.00001);
    let edge_w = max(fwidth(in.uv_b.y), 0.0001);
    let world_dx = dpdx(in.world_position.xyz);
    let world_dy = dpdy(in.world_position.xyz);

    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let normal = normalize(pbr_input.world_normal);
    let p = normal * max(bitcast<f32>(fields[2]), 1.0);
    let free = free_fraction(hex, uv, w);

    let cloud = grain(p, 8.0, 11u, footprint) + 0.65 * grain(p, 1.9, 23u, footprint);
    let granular = grain(p, 0.42, 37u, footprint);
    let stone_grain = grain(p, 0.13, 97u, footprint);
    let frost = grain(p, 0.085, 41u, footprint);
    let micro = grain(p, 0.024, 53u, footprint);
    let cracks = included_fractures(p, normal, cloud, footprint);
    let branch = (1.0 - smoothstep(0.012, 0.035, abs(granular + 0.09))) *
        smoothstep(-0.2, 0.1, cloud) * (1.0 - smoothstep(0.015, 0.048, footprint));
    let strata = 0.5 + 0.5 * sin(dot(p, vec3<f32>(0.073, 0.051, 0.046)) + 2.0 * cloud);
    let grazing = pow(1.0 - clamp(dot(normal,pbr_input.V),0.0,1.0),3.0);

    // E69 kühles Grundmaterial; unter der leicht gerieften, weißen Frosthaut
    // liegt ruhigere, tiefblaue milchige Farbe. Risse sitzen scheinbar darunter.
    let frost_cover = smoothstep(-0.15, 0.31, 0.48 * granular + 1.3 * frost + 0.6 * micro + 0.30 * cloud);
    var ice = pbr_input.material.base_color.rgb;
    ice *= 0.80 + 0.21 * cloud + 0.10 * granular + 0.23 * frost + 0.16 * micro;
    ice = mix(ice, ice * vec3<f32>(0.64, 0.86, 1.06), 0.21 * strata);
    ice = mix(ice, vec3<f32>(0.64, 0.79, 0.91), frost_cover * 0.12);
    ice = mix(ice, vec3<f32>(0.065, 0.16, 0.27), cracks.x * 0.45);
    ice = mix(ice, vec3<f32>(0.74, 0.86, 0.97), cracks.y * 0.19 + branch * 0.07);
    ice = mix(ice, vec3<f32>(0.38, 0.58, 0.75), grazing * 0.12);

    // Freigelegter poröser Basalt bleibt warm-dunkel, sein Farb-/Reliefmuster
    // schließt an die absolute Stelle unter dem Eis an.
    var ground = mix(GROUND, vec3<f32>(0.26, 0.16, 0.10), strata * 0.28);
    ground *= 1.0 + 0.48 * cloud + 0.40 * granular + 0.58 * stone_grain + 0.42 * frost + 0.35 * micro;
    let wet = wet_margin(hex, uv, free, edge, footprint);
    ice = mix(ice, ice * vec3<f32>(0.50, 0.75, 0.92), wet * 0.28);
    ground = mix(ground, ground * vec3<f32>(0.52, 0.65, 0.79), wet * 0.44);
    var color = mix(ice, ground, free);

    // Mikrofacetten drehen das gerichtete Sonnen-Streiflicht, nicht eine
    // aufgemalte Kameraglanztapete. Der reale Boden bleibt unverändert.
    let ice_height = granular * 0.0015 + frost * 0.002 + micro * 0.00065;
    let ground_height = granular * 0.008 + stone_grain * 0.007 + frost * 0.004 + micro * 0.0011;
    let relief = mix(ice_height, ground_height, free) * (1.0 - 0.8 * wet);
    pbr_input.N = relief_normal(normal, world_dx, world_dy, dpdx(relief), dpdy(relief));
    pbr_input.clearcoat_N = pbr_input.N;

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
    let ice_roughness = clamp(0.19 + frost_cover * 0.28 + 0.12 * frost, 0.16, 0.52);
    let ground_roughness = clamp(0.87 + 0.09 * frost + 0.07 * granular, 0.72, 1.0);
    pbr_input.material.perceptual_roughness = mix(mix(ice_roughness, ground_roughness, free), 0.11, wet * 0.88);
    pbr_input.material.reflectance = vec3<f32>(mix(mix(0.49, 0.26, free), 0.48, wet));
    pbr_input.material.clearcoat = clamp(0.23 * (1.0 - free) * (1.0 - frost_cover) + 0.44 * wet, 0.0, 0.60);
    pbr_input.material.clearcoat_perceptual_roughness = mix(0.23, 0.12, wet);
    pbr_input.material.emissive += vec4<f32>(mix(vec3<f32>(0.004,0.007,0.012),vec3<f32>(0.004,0.002,0.001),free),0.0);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
