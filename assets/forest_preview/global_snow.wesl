import bevy_pbr::{
    render::{pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{alpha_discard,apply_pbr_lighting,main_pass_post_lighting_processing},
        forward_io::{VertexOutput,FragmentOutput}},
    decal::clustered::apply_decals,
};
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var snow_color:texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var snow_color_sampler:sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var snow_normal:texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var snow_normal_sampler:sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var snow_orm:texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var snow_orm_sampler:sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var<uniform> body_from_world:mat3x3<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var<uniform> origin_and_detail:vec4<f32>;

struct SnowLayer { color:vec3<f32>, orm:vec3<f32>, slope:vec2<f32>, }
fn layer(uv:vec2<f32>,dx:vec2<f32>,dy:vec2<f32>)->SnowLayer {
    // Explicit derivatives calculated before the detail branch; no unstable
    // implicit sample in a non-uniform condition. The original C/N/ORM bank
    // has complete color-correct filtered mip chains and repeat addressing.
    let color=textureSampleGrad(snow_color,snow_color_sampler,uv,dx,dy).rgb;
    let orm=textureSampleGrad(snow_orm,snow_orm_sampler,uv,dx,dy).rgb;
    let normal=textureSampleGrad(snow_normal,snow_normal_sampler,uv,dx,dy).rgb*2.0-1.0;
    var slope=normal.xy/max(0.35,normal.z);
    slope=slope/max(1.0,length(slope)/0.85);
    return SnowLayer(color,orm,slope);
}
@fragment
fn fragment(in:VertexOutput,@builtin(front_facing) is_front:bool)->FragmentOutput {
    @if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position,in.visibility_range_dither);
    var input=pbr_input_from_standard_material(in,is_front);
    // Actual streamed-world origin and rotation (not camera position or per
    // chunk UV). Both sides of a streaming seam see the same body coordinates.
    let p=origin_and_detail.xyz+body_from_world*in.world_position.xyz;
    // Differentiate the small local positions rather than subtracting large
    // absolute coordinates at each neighboring pixel.
    let dx=body_from_world*dpdx(in.world_position.xyz);
    let dy=body_from_world*dpdy(in.world_position.xyz);
    let span=max(length(dx),length(dy));
    let strength=origin_and_detail.w;
    let fade=(1.0-smoothstep(0.035*strength,0.16*strength,span))*strength;
    if fade>0.0 {
        let n=normalize(body_from_world*input.N);
        let sign_n=vec3<f32>(select(-1.0,1.0,n.x>=0.0),select(-1.0,1.0,n.y>=0.0),select(-1.0,1.0,n.z>=0.0));
        // Signed right-handed charts on the existing curved surface. No hard
        // projection switch, nor a tangent frame invented from local grid UV.
        let abs_n=abs(n);
        let w2=abs_n*abs_n;
        let weights=w2*w2/max(1e-6,dot(w2,w2));
        let f=0.72; // original texture repeats every ~1.39 body-space metre
        let a=layer(vec2<f32>(-sign_n.x*p.z,p.y)*f,vec2<f32>(-sign_n.x*dx.z,dx.y)*f,vec2<f32>(-sign_n.x*dy.z,dy.y)*f);
        let b=layer(vec2<f32>(p.x,-sign_n.y*p.z)*f,vec2<f32>(dx.x,-sign_n.y*dx.z)*f,vec2<f32>(dy.x,-sign_n.y*dy.z)*f);
        let c=layer(vec2<f32>(sign_n.z*p.x,p.y)*f,vec2<f32>(sign_n.z*dx.x,dx.y)*f,vec2<f32>(sign_n.z*dy.x,dy.y)*f);
        let albedo=a.color*weights.x+b.color*weights.y+c.color*weights.z;
        let orm=a.orm*weights.x+b.orm*weights.y+c.orm*weights.z;
        // Preserve the actual packed-road / cold vertex pigment, modulating
        // rather than replacing it with a new white layer. Snow stays opaque.
        let tint=clamp(vec3<f32>(0.58)+0.52*albedo,vec3<f32>(0.65),vec3<f32>(1.06));
        input.material.base_color=vec4<f32>(input.material.base_color.rgb*mix(vec3<f32>(1.0),tint,0.68*fade),input.material.base_color.a);
        input.material.perceptual_roughness=mix(input.material.perceptual_roughness,clamp(orm.g,0.35,1.0),0.62*fade);
        input.diffuse_occlusion*=vec3<f32>(mix(1.0,clamp(orm.r,0.45,1.0),0.60*fade));
        // ORM's blue channel cannot turn snow into metal. Blend the bounded
        // sampled slopes projected onto the true normal's tangent plane; a
        // flat normal map leaves the baseline normal exactly unchanged.
        let slope=vec3<f32>(0.0,a.slope.y,-sign_n.x*a.slope.x)*weights.x
            +vec3<f32>(b.slope.x,0.0,-sign_n.y*b.slope.y)*weights.y
            +vec3<f32>(sign_n.z*c.slope.x,c.slope.y,0.0)*weights.z;
        let tangent=slope-n*dot(n,slope);
        input.N=normalize(input.N+transpose(body_from_world)*tangent*(0.30*fade));
    }
    input.material.base_color=alpha_discard(input.material.flags,input.material.alpha_cutoff,input.material.base_color);
    apply_decals(&input);
    var out:FragmentOutput;
    out.color=main_pass_post_lighting_processing(input,apply_pbr_lighting(input));
    return out;
}
