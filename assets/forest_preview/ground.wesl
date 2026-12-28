import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};
import bevy_pbr::decal::clustered::apply_decals;

import package::forest_preview::ground_brush::{Cover, footprint, pigment, dry_grain, colour, relief};

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var surface = in;
    // Vertex colour is sediment coverage, independent of the dry pigment.
    surface.color = vec4<f32>(1.0);
    var input = pbr_input_from_standard_material(surface, is_front);
    let base = input.material.base_color.rgb;
    let p = in.world_position.xz;
    let f = footprint(p);
    let shade = sin(p.x*0.81 + sin(p.y*0.67)) * cos(p.y*0.53-p.x*0.31);
    let road = smoothstep(-0.02,0.065,base.r-base.g);
    let moss = max(in.uv_b.y,1.0-smoothstep(0.10,0.23,base.g));
    let leaves = max(in.uv_b.x,smoothstep(0.12,0.95,shade)*0.45)*(1.0-moss);
    let gravel = 0.14+0.38*smoothstep(0.29,0.91,-shade);
    let clay = smoothstep(-0.65,0.5,shade);
    let rock = smoothstep(0.05,0.27,1.0-in.world_normal.y);
    let bank = in.color;
    let land = max(0.0,1.0-dot(bank,vec4<f32>(1.0)));
    let plants = land*(1.0-rock)*(1.0-road);
    let path = land*(1.0-rock)*road;
    let w = Cover(vec3<f32>(plants*(1.0-leaves)*(1.0-moss),plants*leaves,plants*(1.0-leaves)*moss),
        vec3<f32>(path*(1.0-gravel)*(1.0-clay),path*(1.0-gravel)*clay,path*gravel),land*rock,bank);
    let span = max(length(dpdx(p)),length(dpdy(p)));
    let paint = pigment(f,w,1.0) + dry_grain(f,span,land*(1.0-rock));
    let floor_tint = mix(base,vec3<f32>(0.082,0.156,0.046),in.uv_b.y*0.68*(1.0-road));
    let humus = mix(floor_tint,vec3<f32>(0.215,0.126,0.047),leaves*(1.0-road)*0.74);
    let ground = mix(humus,vec3<f32>(0.28,0.25,0.19),rock*0.65);
    let base_pigment = ground*land + vec3<f32>(0.245,0.234,0.224)*bank.x
        + vec3<f32>(0.54,0.40,0.22)*bank.y + vec3<f32>(0.074,0.050,0.039)*bank.z
        + vec3<f32>(0.105,0.085,0.032)*bank.w;
    // The local habitat field peaks around the placed stems and moss mats.
    // Use its inner lobe for dry contact shade, independent of the sun and
    // the snow shell. Keep it out of the trail and the submerged bed.
    let roots = smoothstep(0.79,0.986,in.uv_b.x);
    let cushions = smoothstep(0.85,0.982,in.uv_b.y);
    let contact = max(0.43*roots,0.42*cushions)*plants;
    input.material.base_color = colour(base_pigment*(1.0-contact),paint);
    input.material.perceptual_roughness = paint.a;
    input.N = relief(in.world_position.xyz,input.N,paint.b);
    apply_decals(&input);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(input,apply_pbr_lighting(input));
    return out;
}
