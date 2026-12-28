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
struct Footprint {
    a: vec2<f32>,
    b: vec2<f32>,
    ax: vec2<f32>,
    ay: vec2<f32>,
    bx: vec2<f32>,
    by: vec2<f32>,
    blend: f32,
}

// Explicit gradients are calculated before divergent control flow. Thus even a
// single pixel of a bank or a path keeps the same mip as the adjacent terrain.
fn brush(f: Footprint, layer: i32, weight: f32) -> vec4<f32> {
    if weight <= 0.0 { return vec4<f32>(0.0); }
    let a = textureSampleGrad(strokes, filtering, f.a, layer, f.ax, f.ay);
    let b = textureSampleGrad(strokes, filtering, f.b, layer, f.bx, f.by);
    return weight * mix(a,b,f.blend);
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
    let second = vec2<f32>(uv.x*0.69-uv.y*0.87, uv.x*0.87+uv.y*0.69);
    let f = Footprint(uv,second,dpdx(uv),dpdy(uv),dpdx(second),dpdy(second),
        0.5+0.38*sin(uv.x*1.7+sin(uv.y*2.9)));
    let shade = sin(p.x*0.81 + sin(p.y*0.67)) * cos(p.y*0.53-p.x*0.31);
    let road = smoothstep(-0.02,0.065,base.r-base.g);
    let moss = max(in.uv_b.y,1.0-smoothstep(0.10,0.23,base.g));
    let leaves = max(in.uv_b.x,smoothstep(0.12,0.95,shade)*0.45)*(1.0-moss);
    let gravel = 0.20+0.51*smoothstep(0.25,0.91,-shade);
    let clay = smoothstep(-0.65,0.5,shade);
    let rock = smoothstep(0.05,0.27,1.0-in.world_normal.y);
    let bank = in.color;
    let land = max(0.0,1.0-dot(bank,vec4<f32>(1.0)));
    let plants = land*(1.0-rock)*(1.0-road);
    let path = land*(1.0-rock)*road;
    let paint = brush(f,0,plants*(1.0-leaves)*(1.0-moss))
        + brush(f,1,plants*leaves) + brush(f,2,plants*(1.0-leaves)*moss)
        + brush(f,3,path*(1.0-gravel)*(1.0-clay)) + brush(f,4,path*(1.0-gravel)*clay)
        + brush(f,5,path*gravel+bank.x) + brush(f,6,land*rock)
        + brush(f,7,bank.y) + brush(f,8,bank.z) + brush(f,9,bank.w);
    let floor_tint = mix(base,vec3<f32>(0.082,0.156,0.046),in.uv_b.y*0.68*(1.0-road));
    let humus = mix(floor_tint,vec3<f32>(0.215,0.126,0.047),leaves*(1.0-road)*0.74);
    let ground = mix(humus,vec3<f32>(0.28,0.25,0.19),rock*0.65);
    let pigment = ground*land + vec3<f32>(0.245,0.234,0.224)*bank.x
        + vec3<f32>(0.54,0.40,0.22)*bank.y + vec3<f32>(0.074,0.050,0.039)*bank.z
        + vec3<f32>(0.105,0.085,0.032)*bank.w;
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
