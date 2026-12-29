//! E251 approved opaque wood/shingle recipient. No new texture, geometry,
//! coverage mask, color/alpha/depth discard or second lighting owner.
import bevy_pbr::{
    render::{pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{alpha_discard,apply_pbr_lighting,main_pass_post_lighting_processing},
        forward_io::{VertexOutput,FragmentOutput},mesh_view_bindings::globals},
    decal::clustered::apply_decals,
};
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

struct WetUniform {
    object_from_world:mat3x3<f32>,
    origin:vec4<f32>,
    starts:vec4<f32>,
    counts:vec4<u32>,
    new_masks:array<vec4<f32>,20>,
    old_radii:array<vec4<f32>,5>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wet:WetUniform;

fn shell_coverage(p:vec3<f32>,center:vec3<f32>,r:f32)->f32 {
    if r<=0.0 {return 1.0;}
    let d=length((p-center)/vec3<f32>(r,min(r,0.42),r));
    let t=clamp((d-0.65)/0.35,0.0,1.0);
    return t*t*(3.0-2.0*t);
}
fn opacity(p:vec3<f32>)->f32 {
    var pigment=0.0;
    for (var i=0u;i<4u;i=i+1u) {
        let count=min(5u,wet.counts[i]);
        if count==0u {continue;}
        let first=i*5u;
        let main=wet.new_masks[first];
        var after=shell_coverage(p,main.xyz,main.w);
        if after>=1.0 {continue;}
        var before=shell_coverage(p,main.xyz,wet.old_radii[first/4u][first%4u]);
        for (var j=1u;j<count;j=j+1u) {
            let at=first+j;
            let other=wet.new_masks[at];
            before=min(before,shell_coverage(p,other.xyz,wet.old_radii[at/4u][at%4u]));
            after=min(after,shell_coverage(p,other.xyz,other.w));
        }
        let wrapped=globals.time-wet.starts[i];
        let age=select(wrapped,wrapped+3600.0,wrapped<0.0);
        let fade=1.0-smoothstep(0.1,6.0,age);
        pigment=max(pigment,max(0.0,before-after)*fade);
    }
    return pigment;
}
@fragment
fn fragment(in:VertexOutput,@builtin(front_facing) is_front:bool)->FragmentOutput{
    @if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position,in.visibility_range_dither);
    var input=pbr_input_from_standard_material(in,is_front);
    // Actual root is expressed in the current floating render frame. The
    // canonical masks already use metres, so rotation only (no scale twice).
    let p=wet.object_from_world*(in.world_position.xyz-wet.origin.xyz);
    let damp=opacity(p);
    if damp>0.0 {
        input.material.base_color=vec4<f32>(input.material.base_color.rgb*mix(1.0,0.78,damp),input.material.base_color.a);
        let dry=input.material.perceptual_roughness;
        input.material.perceptual_roughness=mix(dry,min(dry,0.36),0.72*damp);
    }
    input.material.base_color=alpha_discard(input.material.flags,input.material.alpha_cutoff,input.material.base_color);
    apply_decals(&input);
    var out:FragmentOutput;
    out.color=main_pass_post_lighting_processing(input,apply_pbr_lighting(input));
    return out;
}