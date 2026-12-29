// Shared E254 bounded screen-space opaque reflection. Both the original water and
// the optional depth-equal ground colour pass use this exact receiver check.
@if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER)
import bevy_pbr::{
    render::{
        mesh_view_bindings as view_bindings,
        view_transformations::{ndc_to_uv, uv_to_ndc, position_ndc_to_world, position_world_to_view},
    },
    prepass::utils::prepass_depth,
};

@if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER)
struct ReflectionProbe {
    valid: bool,
    gap: f32,
    uv: vec2<f32>,
    position: vec3<f32>,
    edge: f32,
};

@if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER)
fn reflection_probe(point: vec3<f32>) -> ReflectionProbe {
    let bad = ReflectionProbe(false, 0.0, vec2<f32>(0.0), vec3<f32>(0.0), 0.0);
    let viewport = view_bindings::view.viewport;
    let full_size = vec2<f32>(textureDimensions(view_bindings::view_transmission_texture));
    let depth_size = vec2<f32>(textureDimensions(view_bindings::depth_prepass_texture));
    // The pinned view layout may legally bind a fallback image before the
    // real transmission copy/depth exists. Never interpret it as a hit.
    if any(viewport.zw < vec2<f32>(16.0)) ||
        any(full_size < viewport.xy + viewport.zw) ||
        any(depth_size < viewport.xy + viewport.zw) {
        return bad;
    }
    let clip = view_bindings::view.clip_from_world * vec4<f32>(point, 1.0);
    if !(clip.w > 0.0001) { return bad; }
    let ndc = clip.xyz / clip.w;
    if !(ndc.z > 0.0 && ndc.z < 1.0) { return bad; }
    let uv = ndc_to_uv(ndc.xy);
    if !all(uv > vec2<f32>(0.005)) || !all(uv < vec2<f32>(0.995)) { return bad; }
    let pixel = floor(viewport.xy + uv * viewport.zw);
    let sample_uv = (pixel + vec2<f32>(0.5) - viewport.xy) / viewport.zw;
    let depth = prepass_depth(vec4<f32>(pixel, 0.0, 1.0), 0u);
    // Reverse-Z zero is the untouched sky. Reconstruct actual view metres,
    // not a linear comparison of non-linear depth-buffer values.
    if !(depth > 0.0 && depth <= 1.0) { return bad; }
    let scene = position_ndc_to_world(vec3<f32>(uv_to_ndc(sample_uv), depth));
    let gap = -position_world_to_view(scene).z + position_world_to_view(point).z;
    if !all(abs(scene) < vec3<f32>(1000000.0)) || !(abs(gap) < 1000000.0) { return bad; }
    let edge = min(min(uv.x, uv.y), min(1.0-uv.x, 1.0-uv.y));
    return ReflectionProbe(true, gap, (pixel + vec2<f32>(0.5)) / full_size, scene, edge);
}

@if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER)
fn reflected_opaque(origin: vec3<f32>, direction: vec3<f32>, normal: vec3<f32>,
    source_pixel: vec2<f32>, roughness: f32) -> vec4<f32> {
    let elevation = dot(direction, normal);
    let view_depth = -position_world_to_view(origin).z;
    if !(elevation > 0.005 && view_depth > 0.0 && view_depth < 45.0) {
        return vec4<f32>(0.0);
    }
    let start = origin + normal * 0.045;
    // At most sixteen real depth taps plus three refinements. No temporal
    // history, secondary view or per-lake target; near samples are denser.
    var previous_t = 0.0;
    var have_front = false;
    for (var i = 0u; i < 16u; i += 1u) {
        let q = f32(i + 1u) / 16.0;
        let t = 0.075 + 23.925 * q * q;
        var hit = reflection_probe(start + direction * t);
        if !hit.valid {
            have_front = false;
            continue;
        }
        if hit.gap >= 0.0 {
            previous_t = t;
            have_front = true;
            continue;
        }
        if !have_front { continue; }
        // Only a genuinely observed front-to-behind crossing may reflect.
        var lo = previous_t;
        var hi = t;
        for (var refine = 0u; refine < 3u; refine += 1u) {
            let mid = (lo + hi) * 0.5;
            let sample = reflection_probe(start + direction * mid);
            if !sample.valid { return vec4<f32>(0.0); }
            if sample.gap >= 0.0 { lo = mid; }
            else { hi = mid; hit = sample; }
        }
        let full_size = vec2<f32>(textureDimensions(view_bindings::view_transmission_texture));
        let thickness = 0.12 + min(0.13, 0.008 * hi);
        if hit.gap < -thickness || dot(hit.position-origin,normal) < 0.025 ||
            distance(hit.position,origin) > 25.0 ||
            distance(hit.uv*full_size,source_pixel) < 2.0 {
            return vec4<f32>(0.0);
        }
        // This is the already-exposed HDR colour in the single opaque copy.
        // Do not divide exposure, tone-map it again, or replace alpha.
        let colour = textureSampleLevel(view_bindings::view_transmission_texture,
            view_bindings::view_transmission_sampler, hit.uv, 0.0).rgb;
        if !all(abs(colour) < vec3<f32>(100000.0)) { return vec4<f32>(0.0); }
        let confidence = smoothstep(0.008,0.12,hit.edge)
            * (1.0-smoothstep(12.0,24.0,hi))
            * smoothstep(0.005,0.04,elevation)
            * (1.0-smoothstep(0.20,0.60,roughness))
            * (1.0-smoothstep(38.0,45.0,view_depth));
        return vec4<f32>(max(colour,vec3<f32>(0.0)),confidence);
    }
    return vec4<f32>(0.0);
}
