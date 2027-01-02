// Opt-in fixed-topology canonical heightfield, Bevy 0.20.1 WESL.
// A single direct R8 byte decides all visibility in color/depth/shadow. The
// positive shell is opaque and displaced; only exact zero is removed. UV0
// addresses core cell edges, UV1 encodes the original support normal, COLOR
// carries canonical projective page (u*w,v*w,w,1), never snow pigment.
import bevy_pbr::render::{mesh_functions, mesh_view_bindings::globals, view_transformations::position_world_to_clip};
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io as pass_io;
@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
import bevy_pbr::render::pbr_prepass_functions::calculate_motion_vector;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::{forward_io as pass_io,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing}};
@if(!PREPASS_PIPELINE)
import bevy_pbr::decal::clustered::apply_decals;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> core_and_visible: vec4<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> edge_owner: vec4<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> corners_low: vec4<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> corners_high: vec4<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> center_and_depth: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var mask: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(118) var history_mask: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var snow_color: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var snow_color_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var snow_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var snow_normal_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(110) var snow_orm: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(111) var snow_orm_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(112) var<uniform> body_from_local: mat3x3<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(113) var<uniform> origin_body: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(114) var<uniform> snow_tint: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(116) var road_tint: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(117) var road_tint_sampler: sampler;
const SHELL_BIAS_M: f32 = 0.003;
@if(SNOW_CONTOUR_WALL)
struct ContourWallRecord {
    support0:vec4<f32>, support1:vec4<f32>, support2:vec4<f32>,
    uv_oct0:vec4<f32>, uv_oct1:vec4<f32>, uv_oct2:vec4<f32>,
    bary_a:vec4<f32>, bary_b:vec4<f32>, edge_texels:vec4<f32>, outward:vec4<f32>,
}
@if(SNOW_CONTOUR_WALL)
@group(constants::MATERIAL_BIND_GROUP) @binding(115) var<storage,read> contour_walls:array<ContourWallRecord>;

fn mask_byte(source:texture_2d<f32>,texel: vec2<i32>) -> u32 {
    // Unorm R8 round-trip is exact for all 256 distinct byte values. No linear
    // filtering, gamma conversion or mips for the coverage/discard decision.
    if ((core_and_visible.w & 2u) != 0u) {
        let v = vec2<u32>(texel);
        let cols = (core_and_visible.x + 65u) / 64u;
        let base = ((v.y/64u)*cols + v.x/64u)*2u;
        let header = vec2<i32>(i32(base%2048u),i32(base/2048u));
        let lo=u32(round(textureLoad(source,header,0).r*255.0));
        let hi=u32(round(textureLoad(source,header+vec2<i32>(1,0),0).r*255.0));
        let entry=lo+256u*hi;
        if entry==0u {return 255u;}
        let idx=entry-1u;
        let xy=vec2<u32>((idx%32u)*64u+v.x%64u,(1u+idx/32u)*64u+v.y%64u);
        return u32(round(textureLoad(source,vec2<i32>(xy),0).r*255.0));
    }
    return u32(round(textureLoad(source, texel, 0).r * 255.0));
}
fn frost_byte(texel:vec2<i32>)->u32 {return mask_byte(mask,texel);}
fn display_byte(texel:vec2<i32>,phase:f32)->f32 {
    let dst=f32(mask_byte(mask,texel));
    if phase>=1.0 {return dst;}
    return mix(f32(mask_byte(history_mask,texel)),dst,phase);
}
// Main sets a millisecond stamp on both meshes before visibility extraction.
// Each committed tween owns its two witnessed textures until even the previous
// rendered frame is past this interval (including depth, shadows and motion).
fn tween(tag:u32,previous:bool)->f32{
    if tag==0u {return 1.0;}
    let start=f32(tag-1u)*0.001;
    var age=globals.time-start;
    if age < -1.0 {age+=3600.0;}
    age-=select(0.0,globals.delta_time,previous);
    return smoothstep(0.0,0.12,age);
}
fn page_texel(uv: vec2<f32>) -> vec2<i32> {
    let core=vec2<i32>(core_and_visible.xy);
    let at_min=uv<=vec2<f32>(0.0);
    let at_max=uv>=vec2<f32>(1.0);
    if (at_min.x || at_max.x) && (at_min.y || at_max.y) {
        if at_min.y { return vec2<i32>(select(corners_low.xy,corners_low.zw,at_max.x)); }
        return vec2<i32>(select(corners_high.xy,corners_high.zw,at_max.x));
    }
    var texel=vec2<i32>(floor(clamp(uv,vec2<f32>(0.0),vec2<f32>(1.0))*vec2<f32>(core)))+vec2<i32>(1);
    if at_min.x { texel.x=select(0,1,edge_owner.x!=0u); }
    if at_max.x { texel.x=select(core.x+1,core.x,edge_owner.y!=0u); }
    if at_min.y { texel.y=select(0,1,edge_owner.z!=0u); }
    if at_max.y { texel.y=select(core.y+1,core.y,edge_owner.w!=0u); }
    return clamp(texel,vec2<i32>(0),core+vec2<i32>(1));
}
fn vertex_fraction(uv: vec2<f32>,phase:f32) -> f32 {
    // Both sides of any shared page or cube boundary use the exact same
    // canonical owner; otherwise, bilinear gutter samples smooth the *height*
    // only. Interpolation does not change the fragment's R8 coverage bit.
    if any(uv<=vec2<f32>(0.0)) || any(uv>=vec2<f32>(1.0)) {
        return display_byte(page_texel(uv),phase)/255.0;
    }
    let core=vec2<i32>(core_and_visible.xy);
    let grid=uv*vec2<f32>(core)+vec2<f32>(0.5);
    let a=vec2<i32>(floor(grid));
    let t=fract(grid);
    let a00=clamp(a,vec2<i32>(0),core+vec2<i32>(1));
    let a10=clamp(a+vec2<i32>(1,0),vec2<i32>(0),core+vec2<i32>(1));
    let a01=clamp(a+vec2<i32>(0,1),vec2<i32>(0),core+vec2<i32>(1));
    let a11=clamp(a+vec2<i32>(1,1),vec2<i32>(0),core+vec2<i32>(1));
    return mix(mix(display_byte(a00,phase),display_byte(a10,phase),t.x),mix(display_byte(a01,phase),display_byte(a11,phase),t.x),t.y)/255.0;
}
fn decode_normal(o:vec2<f32>)->vec3<f32> {
    var n=vec3<f32>(o,1.0-abs(o.x)-abs(o.y));
    if n.z<0.0 { n=vec3<f32>((vec2<f32>(1.0)-abs(n.yx))*select(vec2<f32>(-1.0),vec2<f32>(1.0),n.xy>=vec2<f32>(0.0)),n.z); }
    return normalize(n);
}
fn displaced(p:vec3<f32>,uv:vec2<f32>,normal:vec3<f32>,phase:f32)->vec3<f32> {
    // Existing authored support normal, not camera up. Full-depth uniform
    // edges retain the exact nominal shell thickness. Minimum depth only
    // avoids coplanar fighting where a positive cell lies in a coarse mixed
    // triangle; zero cells are discarded before any depth/shadow write.
    let depth=max(SHELL_BIAS_M, center_and_depth.w*vertex_fraction(uv,phase));
    return p+normal*depth;
}
@if(SNOW_CONTOUR_WALL)
struct ContourVertex { position:vec3<f32>, normal:vec3<f32>, id:f32, along:f32, page_uv:vec2<f32>, }
@if(SNOW_CONTOUR_WALL)
fn wall_texels_live(record:ContourWallRecord,along:f32)->bool {
    // Record contains exact positive/zero neighboring texels (may be gutters)
    // from the same immutable texture frontier. Old/stale records must never
    // create inactive or phantom shadow walls.
    var pair=vec4<i32>(record.edge_texels);
    // Simple runs preserve all canonical cell adjacency. The local raster
    // along-coordinate picks the positive/zero pair for THIS fragment, not
    // merely the first pair of an entire merged wall. Legacy rows remain exact.
    if record.support0.w>=1.0 {
        let length=i32(record.bary_a.z);
        if length<=0 || length>8192 {return false;}
        let step=vec2<i32>(record.bary_a.xy);
        // Endpoint can be clipped inside a canonical cell at chunk borders.
        // Use interpolated actual page UV and core dimensions, not t*length.
        let x_axis=step.x!=0;
        let dim=select(core_and_visible.y,core_and_visible.x,x_axis);
        let first=select(pair.y,pair.x,x_axis);
        let sign=select(step.y,step.x,x_axis);
        let texel=i32(floor(clamp(along,0.0,1.0)*f32(dim)))+1;
        let index=clamp((texel-first)*sign,0,length-1);
        let offset=step*index;
        pair+=vec4<i32>(offset,offset);
    }
    let upper=vec2<i32>(core_and_visible.xy)+vec2<i32>(1);
    if any(pair.xy<vec2<i32>(0)) || any(pair.zw<vec2<i32>(0)) {return false;}
    if any(pair.xy>upper) || any(pair.zw>upper) {return false;}
    return frost_byte(pair.xy)>0u && frost_byte(pair.zw)==0u;
}
@if(SNOW_CONTOUR_WALL)
fn wall_vertex(slot:vec2<f32>,phase:f32)->ContourVertex {
    let index=u32(slot.x);
    if index>=arrayLength(&contour_walls) {
        return ContourVertex(vec3<f32>(0.0),vec3<f32>(0.0,1.0,0.0),slot.x,0.0,vec2<f32>(0.0));
    }
    let record=contour_walls[index];
    // Fixed-capacity lease padding is a zero record. Its equal texel pair
    // is never a valid positive/zero boundary (the CPU constructor rejects
    // equality). Return a finite degenerate vertex BEFORE normalizing any
    // zero barycentric/support/outward vector. Keep the fragment's exact
    // positive/zero texture guard even for these non-rasterizing slots.
    if all(record.edge_texels.xy==record.edge_texels.zw) {
        return ContourVertex(vec3<f32>(0.0),vec3<f32>(0.0,1.0,0.0),slot.x,0.0,vec2<f32>(0.0));
    }
    if record.support0.w>=1.0 {
        let corner=u32(slot.y);
        let at_b=corner==1u || corner==3u;
        let bottom=select(record.support0.xyz,record.support1.xyz,at_b);
        let endpoint=select(record.uv_oct0,record.uv_oct1,at_b);
        let support_normal=decode_normal(endpoint.zw);
        // Straight vertical chord: no per-cell support triangle splitting.
        // Height/lighting use the same authored Earth normals and frost mask,
        // but internal kinks are deliberately only a visual approximation.
        var top=displaced(bottom,endpoint.xy,support_normal,phase);
        if record.support0.w>=2.0 {
            top=select(record.support2.xyz,record.uv_oct2.xyz,at_b);
            if record.support0.w==3.0 && phase<1.0 {
                let prior=select(record.bary_b.xyz,vec3<f32>(record.bary_b.w,record.bary_a.w,record.outward.w),at_b);
                top=mix(prior,top,phase);
            }
        }
        let point=select(bottom,top,corner>=2u);
        let scatter_normal=normalize(record.outward.xyz*0.35+support_normal*0.65);
        let along=select(endpoint.y,endpoint.x,record.bary_a.x!=0.0);
        return ContourVertex(point,scatter_normal,slot.x,along,endpoint.xy);
    }
    let p0=record.support0.xyz;let p1=record.support1.xyz;let p2=record.support2.xyz;
    // DO NOT evaluate a new height at the boundary point: the actual top is
    // a rasterized triangle of the THREE displaced shared source vertices.
    // Barycentric interpolation of those same vertices is exactly its line.
    let t0=displaced(p0,record.uv_oct0.xy,decode_normal(record.uv_oct0.zw),phase);
    let t1=displaced(p1,record.uv_oct1.xy,decode_normal(record.uv_oct1.zw),phase);
    let t2=displaced(p2,record.uv_oct2.xy,decode_normal(record.uv_oct2.zw),phase);
    let a=record.bary_a.xyz;let b=record.bary_b.xyz;
    let bottom_a=p0*a.x+p1*a.y+p2*a.z;
    let bottom_b=p0*b.x+p1*b.y+p2*b.z;
    let top_a=t0*a.x+t1*a.y+t2*a.z;
    let top_b=t0*b.x+t1*b.y+t2*b.z;
    let along=bottom_b-bottom_a;
    let rise=(top_a-bottom_a)+(top_b-bottom_b);
    let cross_n=cross(along,rise);
    var n=record.outward.xyz;
    if dot(cross_n,cross_n)>1e-14 {
        n=normalize(cross_n);
        if dot(n,record.outward.xyz)<0.0 {n=-n;}
    }
    let corner=u32(slot.y);
    var point=bottom_a;
    if corner==1u {point=bottom_b;}
    if corner==2u {point=top_a;}
    if corner==3u {point=top_b;}
    // Snow banks scatter upward-facing light instead of reading like a dark
    // rock trench. Blend the genuine oriented cut normal with the genuine
    // Earth support normal at the same endpoint. Only lighting changes:
    // displaced positions, closed geometry, depth and shadow coverage do not.
    let weights=select(a,b,corner==1u || corner==3u);
    let support_normal=normalize(decode_normal(record.uv_oct0.zw)*weights.x
        +decode_normal(record.uv_oct1.zw)*weights.y+decode_normal(record.uv_oct2.zw)*weights.z);
    let scatter_normal=normalize(n*0.35+support_normal*0.65);
    let page_uv=record.uv_oct0.xy*weights.x+record.uv_oct1.xy*weights.y+record.uv_oct2.xy*weights.z;
    return ContourVertex(point,scatter_normal,slot.x,0.0,page_uv);
}
@vertex
fn vertex(v:pass_io::Vertex)->pass_io::VertexOutput {
    let raw=pass_io::decompress_vertex(v,v.instance_index);
    let tag=mesh_functions::get_tag(v.instance_index);
    let phase=tween(tag,false);
    @if(SNOW_CONTOUR_WALL)
    let wall=wall_vertex(raw.uv,phase);
    @if(SNOW_CONTOUR_WALL)
    let normal=wall.normal;
    @if(SNOW_CONTOUR_WALL)
    let p=wall.position;
    @if(!SNOW_CONTOUR_WALL)
    let normal=decode_normal(raw.uv_b);
    @if(!SNOW_CONTOUR_WALL)
    let p=displaced(raw.position,raw.uv,normal,phase);
    let model=mesh_functions::get_world_from_local(v.instance_index);
    var out:pass_io::VertexOutput;
    out.world_position=mesh_functions::mesh_position_local_to_world(model,vec4<f32>(p,1.0));
    out.position=position_world_to_clip(out.world_position.xyz);
    @if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth=out.position.z;
        out.position.z=min(out.position.z,1.0);
    }
    @if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal=mesh_functions::mesh_normal_local_to_world(normal,v.instance_index);
    @if(VERTEX_TANGENTS && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS))
    out.world_tangent=mesh_functions::mesh_tangent_local_to_world(model,raw.tangent,v.instance_index);
    out.uv=raw.uv;
    @if(SNOW_CONTOUR_WALL)
    out.uv_b=wall.page_uv;
    @if(!SNOW_CONTOUR_WALL)
    out.uv_b=raw.uv_b;
    @if(SNOW_CONTOUR_WALL)
    out.color=vec4<f32>(wall.id,wall.along,1.0,phase);
    @if(!SNOW_CONTOUR_WALL)
    out.color=vec4<f32>(raw.color.xyz,phase);
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index=v.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither=mesh_functions::get_visibility_range_dither_level(v.instance_index,model[3]);
    @if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS) {
        let prior_phase=tween(tag,true);
        @if(SNOW_CONTOUR_WALL)
        let prior_position=wall_vertex(raw.uv,prior_phase).position;
        @if(!SNOW_CONTOUR_WALL)
        let prior_position=displaced(raw.position,raw.uv,normal,prior_phase);
        let prev=mesh_functions::get_previous_world_from_local(v.instance_index);
        out.previous_world_position=mesh_functions::mesh_position_local_to_world(prev,vec4<f32>(prior_position,1.0));
    }
    return out;
}
fn require_visible_frost(projective:vec4<f32>) {
    if core_and_visible.z == 0u || projective.z<=0.0 {discard;}
    @if(SNOW_CONTOUR_WALL) {
        let id=u32(round(projective.x));
        if id>=arrayLength(&contour_walls) {discard;}
        if !wall_texels_live(contour_walls[id],projective.y) {discard;}
    }
    @if(!SNOW_CONTOUR_WALL) {
        let uv=projective.xy/projective.z;
        // Projective ratio on the original support, not displaced position.
        if any(uv<vec2<f32>(-0.00001)) || any(uv>vec2<f32>(1.00001)) {discard;}
        let px=page_texel(uv);
        let target=frost_byte(px)>0u;
        // Only transitioning zero-sign cells change coverage. This fixed
        // cell-space ordered pattern does not swim with a moving camera or
        // disagree between the color, shadow, depth and motion passes.
        let alpha=projective.w;
        if alpha<0.99999 {
            let from=mask_byte(history_mask,px)>0u;
            if from!=target{
                let t=vec2<u32>(floor(clamp(uv,vec2<f32>(0.0),vec2<f32>(1.0))*vec2<f32>(core_and_visible.xy)*4.0));
                let order=array<u32,16>(0u,8u,2u,10u,12u,4u,14u,6u,3u,11u,1u,9u,15u,7u,13u,5u);
                let d=(f32(order[(t.x&3u)+4u*(t.y&3u)])+0.5)/16.0;
                if !select(from,target,alpha>=d) {discard;}
            }else if !target {discard;}
        }else if !target {discard;}
    }
}
// Prepass/Shadow: same vertex displacement and exact coverage guard, both
// the output-producing prepass and depth-only void fragment permutations.
@if(PREPASS_PIPELINE && PREPASS_FRAGMENT)
@fragment
fn fragment(in:pass_io::VertexOutput)->pass_io::FragmentOutput {
    require_visible_frost(in.color);
    var out:pass_io::FragmentOutput;
    @if(NORMAL_PREPASS)
    out.normal=vec4<f32>(normalize(in.world_normal)*0.5+vec3<f32>(0.5),1.0);
    @if(MOTION_VECTOR_PREPASS)
    out.motion_vector=calculate_motion_vector(in.world_position,in.previous_world_position);
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth=in.unclipped_depth;
    return out;
}
@if(PREPASS_PIPELINE && !PREPASS_FRAGMENT)
@fragment
fn fragment(in:pass_io::VertexOutput) {
    require_visible_frost(in.color);
}

@if(!PREPASS_PIPELINE)
struct SnowDetail {albedo:vec3<f32>,orm:vec3<f32>,slope:vec2<f32>,}
@if(!PREPASS_PIPELINE)
fn snow_layer(uv:vec2<f32>,dx:vec2<f32>,dy:vec2<f32>)->SnowDetail {
    let albedo=textureSampleGrad(snow_color,snow_color_sampler,uv,dx,dy).rgb;
    let orm=textureSampleGrad(snow_orm,snow_orm_sampler,uv,dx,dy).rgb;
    let n=textureSampleGrad(snow_normal,snow_normal_sampler,uv,dx,dy).rgb*2.0-1.0;
    let slope=n.xy/max(0.35,n.z);
    return SnowDetail(albedo,orm,slope/max(1.0,length(slope)/0.85));
}
@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in:pass_io::VertexOutput,@builtin(front_facing) is_front:bool)->pass_io::FragmentOutput {
    // Derivatives before any nonuniform coverage/texture branch; body-space
    // triplanar detail reuses the actual original snow C/N/ORM bank.
    let inverse_model=mesh_functions::get_local_from_world(in.instance_index);
    let body_from_world=body_from_local*mat3x3<f32>(inverse_model[0].xyz,inverse_model[1].xyz,inverse_model[2].xyz);
    let p=origin_body.xyz+body_from_local*(inverse_model*in.world_position).xyz;
    let dx=body_from_world*dpdx(in.world_position.xyz);
    let dy=body_from_world*dpdy(in.world_position.xyz);
    let span=max(length(dx),length(dy));
    // The wall normal is already outward-oriented; keep its support-facing
    // component for snow scatter even when the no-cull curtain is viewed from
    // the other side. Normal prepass uses the identical oriented normal.
    @if(SNOW_CONTOUR_WALL)
    var input=pbr_input_from_standard_material(in,true);
    @if(!SNOW_CONTOUR_WALL)
    var input=pbr_input_from_standard_material(in,is_front);
    require_visible_frost(in.color);
    // COLOR contains chart coordinates and must not tint the PBR material.
    var base_tint=snow_tint;
    if (core_and_visible.w & 1u)==1u {
        @if(SNOW_CONTOUR_WALL)
        let road_uv=in.uv_b;
        @if(!SNOW_CONTOUR_WALL)
        let road_uv=in.color.xy/in.color.z;
        // Static road packing authored by the same layout classifier as CPU
        // snow. The scalar is pigment ONLY; exact frost coverage above is
        // unchanged in every pass. Explicit LOD zero uses bounded no-mip page.
        let packed=textureSampleLevel(road_tint,road_tint_sampler,clamp(road_uv,vec2<f32>(0.0),vec2<f32>(1.0)),0.0).r;
        let shade=0.5+0.5*sin(p.x*0.43+sin(p.z*0.73)+p.y*0.31);
        let procedural=vec3<f32>(0.83+0.12*shade,0.90+0.08*shade,0.96+0.03*shade);
        base_tint=vec4<f32>(snow_tint.rgb*procedural*(vec3<f32>(1.0)-packed*vec3<f32>(0.17,0.23,0.29)),1.0);
    }
    input.material.base_color=base_tint;
    let strength=1.0-smoothstep(0.035,0.16,span);
    if strength>0.0 {
        let n=normalize(body_from_world*input.N);
        let sign_n=select(vec3<f32>(-1.0),vec3<f32>(1.0),n>=vec3<f32>(0.0));
        let abs_n=abs(n);let w2=abs_n*abs_n;
        let w=w2*w2/max(1e-6,dot(w2,w2));
        let f=0.72;
        let a=snow_layer(vec2<f32>(-sign_n.x*p.z,p.y)*f,vec2<f32>(-sign_n.x*dx.z,dx.y)*f,vec2<f32>(-sign_n.x*dy.z,dy.y)*f);
        let b=snow_layer(vec2<f32>(p.x,-sign_n.y*p.z)*f,vec2<f32>(dx.x,-sign_n.y*dx.z)*f,vec2<f32>(dy.x,-sign_n.y*dy.z)*f);
        let c=snow_layer(vec2<f32>(sign_n.z*p.x,p.y)*f,vec2<f32>(sign_n.z*dx.x,dx.y)*f,vec2<f32>(sign_n.z*dy.x,dy.y)*f);
        let albedo=a.albedo*w.x+b.albedo*w.y+c.albedo*w.z;
        let orm=a.orm*w.x+b.orm*w.y+c.orm*w.z;
        let tint=clamp(vec3<f32>(0.58)+0.52*albedo,vec3<f32>(0.65),vec3<f32>(1.06));
        input.material.base_color=vec4<f32>(base_tint.rgb*mix(vec3<f32>(1.0),tint,0.68*strength),1.0);
        input.material.perceptual_roughness=mix(input.material.perceptual_roughness,clamp(orm.g,0.35,1.0),0.62*strength);
        input.diffuse_occlusion*=vec3<f32>(mix(1.0,clamp(orm.r,0.45,1.0),0.60*strength));
        let slope=vec3<f32>(0.0,a.slope.y,-sign_n.x*a.slope.x)*w.x+vec3<f32>(b.slope.x,0.0,-sign_n.y*b.slope.y)*w.y+vec3<f32>(sign_n.z*c.slope.x,c.slope.y,0.0)*w.z;
        let tangent=slope-n*dot(n,slope);
        input.N=normalize(input.N+transpose(body_from_world)*tangent*(0.30*strength));
    }
    apply_decals(&input);
    var out:pass_io::FragmentOutput;
    out.color=main_pass_post_lighting_processing(input,apply_pbr_lighting(input));
    // Material remains in the opaque/masked phase; alpha is never a fade.
    out.color=vec4<f32>(out.color.rgb,1.0);
    return out;
}