import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};
import bevy_pbr::decal::clustered::apply_decals;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var strokes: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var filtering: sampler;

// Two differently oriented fields. Smooth phase drift breaks long rows
// without discontinuities at tile boundaries or changes with the camera.
fn brush(uv: vec2<f32>, layer: i32) -> vec4<f32> {
    let second = vec2<f32>(uv.x*0.69-uv.y*0.87, uv.x*0.87+uv.y*0.69);
    let a = textureSample(strokes, filtering, uv, layer);
    let b = textureSample(strokes, filtering, second, layer);
    return mix(a,b,0.5+0.38*sin(uv.x*1.7+sin(uv.y*2.9)));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var surface = in;
    // Vertex colour is sediment coverage, independent of the dry pigment.
    surface.color = vec4<f32>(1.0);
    var input = pbr_input_from_standard_material(surface, is_front);
    let base = input.material.base_color.rgb;
    let p = in.world_position.xz;
    let uv = p/3.0 + 0.075*sin(p.yx*1.47+sin(p*0.91));
    let shade = sin(p.x*0.81 + sin(p.y*0.67)) * cos(p.y*0.53-p.x*0.31);
    let road = smoothstep(-0.02,0.065,base.r-base.g);
    let moss = 1.0-smoothstep(0.10,0.23,base.g);
    let leaves = smoothstep(0.12,0.95,shade)*(1.0-moss*0.4);
    let herb = mix(mix(brush(uv,0),brush(uv,2),moss),brush(uv,1),leaves);
    let gravel = brush(uv,5);
    let soil = mix(brush(uv,3),brush(uv,4),smoothstep(-0.65,0.5,shade));
    let path = mix(soil,gravel,0.32+0.50*smoothstep(0.25,0.91,-shade));
    let rock = smoothstep(0.05,0.27,1.0-in.world_normal.y);
    let dry = mix(mix(herb,path,road),brush(uv,6),rock);
    let bank = in.color;
    let land = max(0.0,1.0-dot(bank,vec4<f32>(1.0)));
    let paint = dry*land + gravel*bank.x + brush(uv,7)*bank.y
        + brush(uv,8)*bank.z + brush(uv,9)*bank.w;
    let ground = mix(base,vec3<f32>(0.28,0.25,0.19),rock*0.65);
    let pigment = ground*land + vec3<f32>(0.29,0.26,0.23)*bank.x
        + vec3<f32>(0.54,0.40,0.22)*bank.y + vec3<f32>(0.092,0.072,0.056)*bank.z
        + vec3<f32>(0.17,0.14,0.055)*bank.w;
    let tone = (paint.g*1.992-1.0)*vec3<f32>(0.85,0.03,-0.76);
    let ao = 1.0-min(0.13,max(0.0,0.5-paint.b)*0.45);
    input.material.base_color = vec4<f32>(pigment*(clamp(1.0+(paint.r*1.992-1.0)*2.65,0.39,1.8)+tone)*ao,1.0);
    input.material.perceptual_roughness = paint.a;
    // Surface gradient from mip-filtered height, attenuated at grazing angles.
    let dx = dpdx(in.world_position.xyz);
    let dy = dpdy(in.world_position.xyz);
    let u = cross(dy,input.N);
    let v = cross(input.N,dx);
    let det = dot(dx,u);
    let grad = dpdx(paint.b)*u + dpdy(paint.b)*v;
    input.N = normalize(input.N - sign(det)*0.005*grad/max(abs(det),0.00001));
    apply_decals(&input);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(input,apply_pbr_lighting(input));
    return out;
}
