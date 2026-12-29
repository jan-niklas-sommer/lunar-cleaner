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
import package::forest_preview::global_reflection::reflected_opaque;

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
            // Paid melt stays exactly age+1; weather occupies a disjoint
            // age+3 band in the same fixed eight-event material uniform.
            let rain=ring.w>=3.0;
            let age=max(0.0,ring.w-select(1.0,3.0,rain));
            let d=p-ring.xyz;
            let tangent=d-radial*dot(d,radial);
            let dist=length(d); // true body-space chord; never project an antipodal ring here
            let radius=select(0.035+0.65*age,0.015+0.39*age,rain);
            let width=select(0.027+0.022*age,0.018+0.014*age,rain);
            let aa=max(0.008,fwidth(dist));
            let x=(dist-radius)/(width+aa);
            let life=select(smoothstep(0.0,0.055,age)*(1.0-smoothstep(0.12,1.25,age)),
                smoothstep(0.0,0.035,age)*(1.0-smoothstep(0.10,0.65,age)),rain);
            let crest=exp(-2.2*x*x)*life*(1.0-smoothstep(0.055,0.20,aa));
            // Normal and small colour modulation only. The existing actual
            // water clip/alpha remains exact, including shore and LOD edges.
            pigment=max(pigment,crest*select(1.0,0.55,rain));
            slope+=tangent/max(dist,1e-4)*(x*crest*select(0.045,0.025,rain));
        }
    }
    return ContactRipple(clamp(slope,vec3<f32>(-0.09),vec3<f32>(0.09)),pigment);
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
