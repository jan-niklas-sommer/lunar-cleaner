// E108: clipped local water surfaces only, after the actual column is cleared.
// UV0.x = depth above the authoritative bed in meters.
// Color.xyz is absolute body-space position. No vertex displacement, no
// screen-color/refraction pass, no global sphere, and no depth-write trick.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> params: vec4<f32>;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let p = in.color.xyz;
    let depth = max(in.uv.x, 0.0);
    var input = pbr_input_from_standard_material(in, is_front);
    let radial = normalize(p);
    let n = normalize(input.world_normal);
    let time = params.x * params.y;
    // Two small coherent body-space ripples, normals only. Attenuation by
    // pixel footprint avoids sparkly aliased wave detail at flight distance.
    let a = vec3<f32>(0.91, 0.17, 0.31);
    let b = vec3<f32>(-0.18, 0.63, 0.76);
    let phase_a = dot(p,a)*4.1 + time*1.7;
    let phase_b = dot(p,b)*7.6 - time*1.2;
    let fade_a = 1.0-smoothstep(0.7,2.4,fwidth(phase_a));
    let fade_b = 1.0-smoothstep(0.7,2.4,fwidth(phase_b));
    let slope = a*cos(phase_a)*0.072*fade_a + b*cos(phase_b)*0.035*fade_b;
    let tangent_slope = slope-radial*dot(slope,radial);
    let side = select(-1.0,1.0,is_front);
    input.N = normalize(n-tangent_slope*side);
    input.clearcoat_N = input.N;

    let deep = 1.0-exp(-depth*0.52);
    let grazing = pow(1.0-clamp(abs(dot(n,input.V)),0.0,1.0),3.0);
    let art=clamp(params.z,0.0,1.0);
    // Warm-shore contrast with clearer turquoise water; the actual depth,
    // small normal waves, clipping, alpha and underwater fog are untouched.
    let shallow_tint = mix(vec3<f32>(0.075,0.32,0.37),vec3<f32>(0.040,0.46,0.62),art);
    let deep_tint = mix(vec3<f32>(0.018,0.14,0.22),vec3<f32>(0.014,0.23,0.49),art);
    var color = mix(shallow_tint,deep_tint,deep);
    // Wet shoreline and broken small foam crests; strictly optical,
    // restrained away from the shallows and reduced at grazing distance.
    let edge = (1.0-smoothstep(0.012,0.17,depth));
    let ripple = 0.5+0.5*sin(phase_a+0.4*sin(phase_b))*fade_a;
    let foam = edge*smoothstep(0.58,0.9,ripple)*0.34;
    color = mix(color,mix(vec3<f32>(0.58,0.79,0.78),vec3<f32>(0.73,0.88,0.85),art),foam);
    // Subtle coherent absorption variation complements normal-only glints;
    // a deeper cleared basin retains a more clearly blue-green water color.
    color *= 0.94+0.12*ripple;
    color = mix(color,mix(vec3<f32>(0.12,0.22,0.31),vec3<f32>(0.21,0.45,0.57),art),grazing*0.46);
    let base_alpha = mix(0.35,0.69,deep)+grazing*0.13+foam*0.08;
    // E226 candidate: additional optical absorption of the *actual* wet
    // interior helps its mineral tint read above the warm visible bed. Fade
    // in only past the existing foam/shore range, and toward the same deep
    // limit. Preserve art=0, edge alpha, backface/underwater fog and true PBR.
    let interior = smoothstep(0.17,0.85,depth);
    let absorption = art*select(0.0,1.0,is_front)*interior*(1.0-deep)*0.20;
    let alpha = base_alpha+absorption;
    input.material.base_color = vec4<f32>(max(color,vec3<f32>(0.0)), clamp(alpha*select(0.75,1.0,is_front),0.20,0.83));
    input.material.perceptual_roughness = clamp(0.16+0.24*edge+0.10*(1.0-fade_b),0.13,0.60);
    input.material.metallic = 0.0;
    input.material.reflectance = vec3<f32>(0.48);
    input.material.clearcoat = 0.27*(1.0-edge);
    input.material.clearcoat_perceptual_roughness = 0.22;
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(input);
    // This small, bounded reflected sky approximation is not emissive and
    // does not change exposure or replace the physical sun/shadow response.
    // The scene has a dark blue skybox rather than an environment probe;
    // Fresnel near-grazing reflection keeps water readable there.
    let fresnel = pow(1.0-clamp(abs(dot(input.N,input.V)),0.0,1.0),5.0);
    let reflected_sky = mix(vec3<f32>(0.026,0.058,0.103),vec3<f32>(0.12,0.25,0.39),art);
    let reflection = (0.055+fresnel*0.45)*select(0.35,1.0,is_front);
    out.color = vec4<f32>(mix(out.color.rgb,reflected_sky,reflection),out.color.a);
    out.color = main_pass_post_lighting_processing(input,out.color);
    return out;
}
