// E254: optical-only water on the exact clipped spherical streamer mesh.
// UV0.xy / UV1.x = stable body metres, UV1.y = real bed depth in metres.
// No displacement, per-pond mirror, screen-colour lookup or extra camera.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions::get_world_from_local,
};
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wave: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> horizon: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> zenith: vec4<f32>;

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
    let tangent = slope - radial*dot(slope,radial);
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

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(input);
    // Deliberately honest sky-colour fallback: stable at screen edges, off
    // screen, or without any environment probe. No false SSR signal. The
    // existing lighting owner can supply day/evening colours, no second clock.
    let reflected = reflect(-normalize(input.V), input.N);
    let sky_up = clamp(dot(reflected,normal),0.0,1.0);
    let sky = mix(horizon.rgb, zenith.rgb, smoothstep(0.05,0.85,sky_up));
    let amount = (0.06+0.39*fresnel)*shoreline*select(0.25,1.0,is_front);
    out.color = vec4<f32>(mix(out.color.rgb,sky,amount),out.color.a);
    out.color = main_pass_post_lighting_processing(input,out.color);
    return out;
}
