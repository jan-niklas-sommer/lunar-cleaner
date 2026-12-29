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
fn layer(uv:vec2<f32>,dx:vec2<f32>,dy:vec2<f32>,normal_detail:bool)->SnowLayer {
    // Explicit derivatives calculated before the detail branch; no unstable
    // implicit sample in a non-uniform condition. The original C/N/ORM bank
    // has complete color-correct filtered mip chains and repeat addressing.
    let color=textureSampleGrad(snow_color,snow_color_sampler,uv,dx,dy).rgb;
    let orm=textureSampleGrad(snow_orm,snow_orm_sampler,uv,dx,dy).rgb;
    var slope=vec2<f32>(0.0);
    // Uniform profile choice: Low keeps the original albedo and packed AO/
    // roughness texture on all three continuous charts, but skips the actual
    // third (normal) sample and slope work per chart. Geometry normal remains.
    if normal_detail {
        let normal=textureSampleGrad(snow_normal,snow_normal_sampler,uv,dx,dy).rgb*2.0-1.0;
        slope=normal.xy/max(0.35,normal.z);
        slope=slope/max(1.0,length(slope)/0.85);
    }
    return SnowLayer(color,orm,slope);
}
// Tiny physical-space angular aggregates, not animated bright dots. One
// bounded integer seed per signed chart cell; when the footprint cannot
// resolve the facets this whole additional branch costs nothing.
struct CrystalFacet {slope:vec2<f32>,amount:f32,}
fn crystal_hash(cell:vec2<i32>,salt:u32)->u32 {
    var h=bitcast<u32>(cell.x)*0x9e3779b9u;
    h^=bitcast<u32>(cell.y)*0x85ebca6bu;
    h^=salt;
    h^=h>>16u;h*=0x7feb352du;h^=h>>15u;
    return h;
}
fn crystal_facet(chart:vec2<f32>,aa:f32,salt:u32)->CrystalFacet {
    let xy=chart/0.042; // 4.2 cm aggregate scale on the actual curved surface
    let cell=vec2<i32>(floor(xy));
    let seed=crystal_hash(cell,salt);
    let local=fract(xy)-vec2<f32>(0.5);
    let jitter=(vec2<f32>(f32(seed&255u),f32((seed>>8u)&255u))/255.0-vec2<f32>(0.5))*0.16;
    // Seeded grain orientation, no sine/no time/no view-dependent seed.
    let direction=normalize(vec2<f32>(f32((seed>>16u)&255u),f32((seed>>24u)&255u))/127.5-vec2<f32>(1.0));
    let across=vec2<f32>(-direction.y,direction.x);
    let xy_rotated=vec2<f32>(dot(local-jitter,direction),dot(local-jitter,across));
    let diamond=0.90*abs(xy_rotated.x)+1.16*abs(xy_rotated.y);
    let border=1.0-smoothstep(0.34,0.48,max(abs(local.x),abs(local.y)));
    // Strictly zero on integer cell borders before the hash changes. Smooth
    // coverage and angular creases at the conservative screen footprint.
    let edge=(1.0-smoothstep(0.27-aa,0.27+aa,diamond))*border;
    let crease_x=2.0*smoothstep(-aa,aa,xy_rotated.x)-1.0;
    let crease_y=2.0*smoothstep(-aa,aa,xy_rotated.y)-1.0;
    let slope=(direction*crease_x*0.20+across*crease_y*0.16)*edge;
    let amount=edge*(0.62+0.38*f32((seed>>7u)&255u)/255.0);
    return CrystalFacet(slope,amount);
}
@fragment
fn fragment(in:VertexOutput,@builtin(front_facing) is_front:bool)->FragmentOutput {
    // Actual streamed-world origin and rotation (not camera position or per
    // chunk UV). Both sides of a streaming seam see the same body coordinates.
    let p=origin_and_detail.xyz+body_from_world*in.world_position.xyz;
    // Differentiate small local positions before dither/nonuniform branches,
    // rather than subtracting large absolute coordinates at nearby pixels.
    let dx=body_from_world*dpdx(in.world_position.xyz);
    let dy=body_from_world*dpdy(in.world_position.xyz);
    let span=max(length(dx),length(dy));
    @if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position,in.visibility_range_dither);
    var input=pbr_input_from_standard_material(in,is_front);
    let strength=origin_and_detail.w;
    let fade=(1.0-smoothstep(0.035*strength,0.16*strength,span))*strength;
    var scatter=0.0;
    if fade>0.0 {
        let n=normalize(body_from_world*input.N);
        let sign_n=vec3<f32>(select(-1.0,1.0,n.x>=0.0),select(-1.0,1.0,n.y>=0.0),select(-1.0,1.0,n.z>=0.0));
        // Signed right-handed charts on the existing curved surface. No hard
        // projection switch, nor a tangent frame invented from local grid UV.
        let abs_n=abs(n);
        let w2=abs_n*abs_n;
        let weights=w2*w2/max(1e-6,dot(w2,w2));
        let f=0.72; // original texture repeats every ~1.39 body-space metre
        // Native detail values: Low=.45, Balanced=.62, High=1.0. All retain
        // the same signed triplanar weights, no dominant-axis seam or new UV.
        let normal_detail=strength>0.55;
        let a=layer(vec2<f32>(-sign_n.x*p.z,p.y)*f,vec2<f32>(-sign_n.x*dx.z,dx.y)*f,vec2<f32>(-sign_n.x*dy.z,dy.y)*f,normal_detail);
        let b=layer(vec2<f32>(p.x,-sign_n.y*p.z)*f,vec2<f32>(dx.x,-sign_n.y*dx.z)*f,vec2<f32>(dy.x,-sign_n.y*dy.z)*f,normal_detail);
        let c=layer(vec2<f32>(sign_n.z*p.x,p.y)*f,vec2<f32>(sign_n.z*dx.x,dx.y)*f,vec2<f32>(sign_n.z*dy.x,dy.y)*f,normal_detail);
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
        if normal_detail {
            let slope=vec3<f32>(0.0,a.slope.y,-sign_n.x*a.slope.x)*weights.x
                +vec3<f32>(b.slope.x,0.0,-sign_n.y*b.slope.y)*weights.y
                +vec3<f32>(sign_n.z*c.slope.x,c.slope.y,0.0)*weights.z;
            let tangent=slope-n*dot(n,slope);
            input.N=normalize(input.N+transpose(body_from_world)*tangent*(0.30*fade));
        }
        // Balanced=0.62 and High=1 retain the exact normal/pigment path;
        // only High adds microfacets. Low keeps original mip-filtered
        // color+ORM, without normal relief; distance falls back identically
        // to the actual inherited vertex pigment. The finest relief is gone well before a
        // cell reaches a pixel, preventing glitter and cross-LOD moire.
        if strength>0.95 {
            let microfade=1.0-smoothstep(0.006,0.017,span);
            if microfade>0.0 {
                let aa=clamp(0.70*span/0.042,0.025,0.29);
                let ca=crystal_facet(vec2<f32>(-sign_n.x*p.z,p.y),aa,0x68bc21ebu);
                let cb=crystal_facet(vec2<f32>(p.x,-sign_n.y*p.z),aa,0x02e5be93u);
                let cc=crystal_facet(vec2<f32>(sign_n.z*p.x,p.y),aa,0x967a889bu);
                let amount=(ca.amount*weights.x+cb.amount*weights.y+cc.amount*weights.z)*microfade;
                let micro_slope=vec3<f32>(0.0,ca.slope.y,-sign_n.x*ca.slope.x)*weights.x
                    +vec3<f32>(cb.slope.x,0.0,-sign_n.y*cb.slope.y)*weights.y
                    +vec3<f32>(sign_n.z*cc.slope.x,cc.slope.y,0.0)*weights.z;
                let micro_tangent=micro_slope-n*dot(n,micro_slope);
                input.N=normalize(input.N+transpose(body_from_world)*micro_tangent*(0.58*microfade));
                // Restrict local smoothness to the actual inherited roughness;
                // never make a coarse original smoother than 0.48 or turn an
                // already finer material rougher. No added metallic/emissive.
                let rough=input.material.perceptual_roughness;
                input.material.perceptual_roughness=max(min(0.48,rough),rough-0.13*amount);
            }
            // Low-cost optical edge-scatter surrogate using actual geometric
            // normal/view and original AO/roughness. No second light loop or
            // depth/SSS buffer; later modulate existing *lit* radiance only.
            let grazing=1.0-clamp(abs(dot(input.world_normal,input.V)),0.0,1.0);
            scatter=smoothstep(0.35,0.90,grazing)*fade*clamp(orm.r,0.45,1.0)
                *clamp(input.material.perceptual_roughness,0.0,1.0);
        }
    }
    input.material.base_color=alpha_discard(input.material.flags,input.material.alpha_cutoff,input.material.base_color);
    apply_decals(&input);
    var out:FragmentOutput;
    var lit=apply_pbr_lighting(input);
    if scatter>0.0 {
        // Preserve the actual light colour and black/shadowed response. Soft
        // slightly cooler grazing fill, at most 9.5%, never white emissive
        // snow dots or invented sunlight in an unlit scene.
        lit=vec4<f32>(lit.rgb*(vec3<f32>(1.0)+vec3<f32>(0.045,0.070,0.095)*scatter),lit.a);
    }
    out.color=main_pass_post_lighting_processing(input,lit);
    return out;
}
