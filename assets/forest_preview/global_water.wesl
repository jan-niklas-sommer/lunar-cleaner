// E254: optical-only water on the exact clipped spherical streamer mesh.
// UV0.xy / UV1.x = stable body metres, UV1.y = real bed depth in metres.
// No displacement, per-pond mirror or extra camera. The explicit High
// experiment may borrow Bevy's existing opaque HDR copy and depth prepass.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions::get_world_from_local,
};

// Only compiled for the supported one-view transmission/depth layout.
// A visible opaque hit, not the source screen pixel, can replace the sky.
@if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER)
import bevy_pbr::{
    render::{
        mesh_view_bindings as view_bindings,
        view_transformations::{ndc_to_uv, uv_to_ndc, position_ndc_to_world, position_world_to_view},
    },
    prepass::utils::prepass_depth,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wave: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> horizon: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> zenith: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> rings: array<vec4<f32>,8>;
struct ContactRipple{normal_slope:vec3<f32>,pigment:f32,}
fn contact_ripples(p:vec3<f32>,radial:vec3<f32>)->ContactRipple{
    // Active slots are packed from zero. The normal no-event/Low/reduced
    // motion path does no loop, distances or derivative work.
    if rings[0].w<=0.0{return ContactRipple(vec3<f32>(0.0),0.0);}
    var slope=vec3<f32>(0.0);
    var pigment=0.0;
    for(var i=0u;i<8u;i=i+1u){
        let ring=rings[i];
        // Uniform zero sentinel, so no derivatives in a non-uniform branch.
        if ring.w>0.0{
            let age=max(0.0,ring.w-1.0);
            let d=p-ring.xyz;
            let tangent=d-radial*dot(d,radial);
            let dist=length(d); // true body-space chord; never project an antipodal ring here
            let radius=0.035+0.65*age;
            let width=0.027+0.022*age;
            let aa=max(0.008,fwidth(dist));
            let x=(dist-radius)/(width+aa);
            let life=smoothstep(0.0,0.055,age)*(1.0-smoothstep(0.12,1.25,age));
            let crest=exp(-2.2*x*x)*life*(1.0-smoothstep(0.055,0.20,aa));
            // Normal and small colour modulation only. The existing actual
            // water clip/alpha remains exact, including shore and LOD edges.
            pigment=max(pigment,crest);
            slope+=tangent/max(dist,1e-4)*(x*crest*0.045);
        }
    }
    return ContactRipple(clamp(slope,vec3<f32>(-0.09),vec3<f32>(0.09)),pigment);
}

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

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // The existing sediment adapter can still tint this mesh for the legacy
    // materials. This candidate owns its distinct optical depth model.
    var surface = in;
    surface.color = vec4<f32>(1.0);
    var input = pbr_input_from_standard_material(surface, is_front);
    let p = vec3<f32>(in.uv, in.uv_b.x);
    let depth = max(in.uv_b.y, 0.0);
    let radial = normalize(p);

    // Calm broad swells plus a small, finer normal ripple. Both phases are
    // continuous in BODY space and unaffected by camera-local origin changes.
    let a = normalize(vec3<f32>(0.87, 0.28, 0.41));
    let b = normalize(vec3<f32>(-0.21, 0.68, 0.70));
    let phase_a = dot(p, a)*3.1 + wave.x;
    let phase_b = dot(p, b)*6.8 - 2.0*wave.x;
    let fade_a = 1.0-smoothstep(0.50, 1.9, fwidth(phase_a));
    let fade_b = 1.0-smoothstep(0.50, 1.9, fwidth(phase_b));
    let shoreline = smoothstep(0.0, 0.12, depth);
    let slope = (a*cos(phase_a)*0.064*fade_a
        + b*cos(phase_b)*0.028*fade_b*wave.z)*wave.y*shoreline;
    let ring=contact_ripples(p,radial);
    let tangent = slope - radial*dot(slope,radial)+ring.normal_slope*shoreline;
    let transform = get_world_from_local(in.instance_index);
    // Stream meshes retain BODY axes; the entity transform rotates them
    // into the current camera-local world. Transform the ripple too, not
    // just the geometric normal (otherwise rebasing changes reflections).
    let world_slope = mat3x3<f32>(
        transform[0].xyz, transform[1].xyz, transform[2].xyz)*tangent;
    let normal = normalize(in.world_normal);
    let side = select(-1.0, 1.0, is_front);
    input.N = normalize((normal-world_slope)*side);
    input.clearcoat_N = input.N;

    let deep = 1.0-exp(-depth*0.52);
    var tint = mix(vec3<f32>(0.046,0.39,0.42), vec3<f32>(0.016,0.17,0.23), deep);
    let crest = 0.5+0.5*sin(phase_a+0.22*sin(phase_b)*fade_b*wave.z)*fade_a;
    tint *= 0.96+0.08*crest;
    // Small mineral-coloured crests only in the actual submerged fringe;
    // no hard white rim or fake foam along LOD/chunk borders.
    let bank = smoothstep(0.018,0.065,depth)*(1.0-smoothstep(0.13,0.26,depth));
    let foam = bank*smoothstep(0.70,0.97,crest)*fade_a*0.18*wave.w;
    tint = mix(tint, vec3<f32>(0.66,0.81,0.78), foam);
    tint = mix(tint,vec3<f32>(0.57,0.79,0.78),ring.pigment*0.14*shoreline);
    let fresnel = pow(1.0-clamp(abs(dot(input.N,normalize(input.V))),0.0,1.0),5.0);
    // Exact zero coverage at zero bed depth; alpha never turns the clipped
    // boundary into an opaque halo, even at grazing angles.
    let cover = 0.42*smoothstep(0.0,0.32,depth)+0.30*smoothstep(0.0,1.65,depth);
    let alpha = (cover+shoreline*(0.09*fresnel+foam*0.07))*select(0.75,1.0,is_front);
    input.material.base_color = vec4<f32>(max(tint,vec3<f32>(0.0)),clamp(alpha,0.0,0.82));
    input.material.perceptual_roughness = clamp(0.25+0.20*(1.0-shoreline)
        +0.10*(1.0-fade_b*wave.z),0.23,0.58);
    input.material.metallic = 0.0;
    input.material.reflectance = vec3<f32>(0.42);
    input.material.clearcoat = 0.15*shoreline;
    input.material.clearcoat_perceptual_roughness = 0.24;

    // The positive base-material sentinel only selects Bevy's real
    // transmission render phase; no spurious standard refraction.
    @if(STANDARD_MATERIAL_SPECULAR_TRANSMISSION) {
        input.material.specular_transmission = 0.0;
    }
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(input);
    // Deliberately honest sky-colour fallback: stable at screen edges, off
    // screen, or without any environment probe. No false SSR signal. The
    // existing lighting owner can supply day/evening colours, no second clock.
    let reflected = reflect(-normalize(input.V), input.N);
    let sky_up = clamp(dot(reflected,normal),0.0,1.0);
    var sky = mix(horizon.rgb, zenith.rgb, smoothstep(0.05,0.85,sky_up));
    @if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER) {
        if horizon.w > 0.5 && is_front && shoreline > 0.4 {
            let scene = reflected_opaque(in.world_position.xyz, reflected, normal,
                in.position.xy, input.material.perceptual_roughness);
            sky = mix(sky, scene.rgb, scene.a * shoreline);
        }
    }
    let amount = (0.06+0.39*fresnel)*shoreline*select(0.25,1.0,is_front);
    out.color = vec4<f32>(mix(out.color.rgb,sky,amount),out.color.a);
    out.color = main_pass_post_lighting_processing(input,out.color);
    return out;
}
