// Geometric falloff follows the actual cross sections in world space.
// Soft tools use premultiplied linear radiance. Lava Gun surfaces write opaque depth.
import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::view};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> tone: vec4<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> liquid: u32;

// A small, continuous 3D field in the travelling liquid's coordinates.
// The seam closes around the stream and doesn't slide when the camera turns.
fn grain(p: vec3<f32>) -> f32 {
    var a = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    a += vec3<f32>(dot(a, a.yzx + vec3<f32>(33.33)));
    return fract((a.x + a.y) * a.z);
}

fn stone(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (vec3<f32>(3.0) - 2.0 * f);
    let x = vec3<f32>(1.0, 0.0, 0.0);
    let y = vec3<f32>(0.0, 1.0, 0.0);
    let z = vec3<f32>(0.0, 0.0, 1.0);
    let a = mix(grain(i), grain(i+x), w.x);
    let b = mix(grain(i+y), grain(i+x+y), w.x);
    let c = mix(grain(i+z), grain(i+x+z), w.x);
    let d = mix(grain(i+y+z), grain(i+x+y+z), w.x);
    return mix(mix(a, b, w.y), mix(c, d, w.y), w.z);
}

fn molten_surface(coords: vec4<f32>, n: vec3<f32>, eye: vec3<f32>) -> vec3<f32> {
    let p = coords.xyz;
    let flow = stone(p);
    let fold = stone(p.yzx * 2.13 + vec3<f32>(flow * 0.86));
    let ridge = 0.68 * flow + 0.32 * fold;
    let heat = clamp(coords.w, 0.0, 1.0);
    // Irregular islands of cooling basalt, outlined by recessed liquid seams.
    let width = clamp(fwidth(ridge), 0.008, 0.10);
    let seam = 1.0 - smoothstep(0.012, 0.045 + width, abs(ridge - 0.50));
    let crust = smoothstep(0.52 - width, 0.63 + width, ridge + 0.14 - 0.19 * heat);
    let light = normalize(vec3<f32>(-0.42, 0.83, 0.36));
    let facing = clamp(dot(n, eye), 0.0, 1.0);
    let key = clamp(0.5 + 0.5 * dot(n, light), 0.0, 1.0);
    let reflected = reflect(-eye, n);
    let gloss = pow(max(0.0, dot(reflected, light)), 22.0);
    let rock = mix(vec3<f32>(0.044, 0.009, 0.014), vec3<f32>(0.26, 0.030, 0.016), fold);
    let melt = mix(vec3<f32>(0.65, 0.039, 0.004), vec3<f32>(1.55, 0.28, 0.012), heat);
    let base = mix(melt, rock, crust) * (0.50 + 0.46 * key + 0.18 * facing);
    let vein = vec3<f32>(1.13, 0.48, 0.045) * seam * (0.28 + 0.72 * heat);
    let specular = vec3<f32>(1.0, 0.68, 0.33) * gloss * (0.68 - 0.57 * crust);
    return base + vein + specular;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let eye = normalize(view.world_position - in.world_position.xyz);
    if liquid != 0u {
        return vec4<f32>(molten_surface(in.color, n, eye), 1.0);
    }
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
