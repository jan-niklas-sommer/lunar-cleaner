// E99: opaque depth-aware physical ice layer material. The mesh contains
// actual radial height and material interfaces; no alpha hole or second shell.
// UV0.x = hex id * 16 + material ID (0..7, 8 bed), UV0.y = total remaining mm + wet edge * 0.45.
// UV1.x = exposed layer thickness (metres), UV1.y = depth below layer top.
// Color.xyz carries absolute body metres, Color.w distance to hex boundary.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, lights},
};
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<storage, read> tint_fields: array<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<storage, read> tint_data: array<vec4<f32>>;
// x: max local silhouette distance (m), y: local quality tier 0..2,
// z: material optics enabled, w: max authored height of uploaded covered markers.
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> ice_optics: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<storage, read> discovery_records: array<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var<storage, read> discovery_masks: array<u32>;


fn h(p: vec3<i32>, seed: u32) -> f32 {
    let a = bitcast<u32>(p.x) * 0x9E3779B1u;
    let b = bitcast<u32>(p.y) * 0x85EBCA77u;
    let c = bitcast<u32>(p.z) * 0xC2B2AE3Du;
    var n = a ^ b ^ c ^ (seed * 0x27D4EB2Du);
    n = (n ^ (n >> 15u)) * 0x2C1B3C6Du;
    n = (n ^ (n >> 12u)) * 0x297A2D39u;
    n = n ^ (n >> 15u);
    return f32(n & 0xFFFFu) / 65535.0;
}
fn noise(p: vec3<f32>, seed: u32) -> f32 {
    let c = vec3<i32>(floor(p));
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = mix(h(c,seed),h(c+vec3<i32>(1,0,0),seed),s.x);
    let b = mix(h(c+vec3<i32>(0,1,0),seed),h(c+vec3<i32>(1,1,0),seed),s.x);
    let d = mix(h(c+vec3<i32>(0,0,1),seed),h(c+vec3<i32>(1,0,1),seed),s.x);
    let e = mix(h(c+vec3<i32>(0,1,1),seed),h(c+vec3<i32>(1,1,1),seed),s.x);
    return mix(mix(a,b,s.y),mix(d,e,s.y),s.z);
}
fn grain(p: vec3<f32>, scale: f32, seed: u32, footprint: f32) -> f32 {
    let fade = 1.0-smoothstep(scale*0.14,scale*0.48,footprint);
    if fade <= 0.0 { return 0.0; }
    return (noise(p/scale,seed)-0.5)*fade;
}
fn fine_normal(n: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, hx: f32, hy: f32) -> vec3<f32> {
    let a = cross(dy,n);
    let b = cross(n,dx);
    let det = dot(dx,a);
    let g = (a*hx+b*hy) * sign(det) / max(abs(det),1e-8);
    return normalize(n-g*min(length(g),0.25)/max(length(g),1e-5));
}
// Authored E69 cold art palette, different materials identifiable by tint,
// reflectance and roughness, not rainbow emission. All constants linear RGB.
fn old_pigment(id: u32) -> vec3<f32> {
    switch id {
        case 0u: { return vec3<f32>(0.66,0.78,0.88); } // matte snow
        case 1u: { return vec3<f32>(0.29,0.53,0.70); } // clear milky ice
        case 2u: { return vec3<f32>(0.16,0.36,0.54); } // glacial
        case 3u: { return vec3<f32>(0.065,0.22,0.52); } // deep blue
        case 4u: { return vec3<f32>(0.038,0.058,0.083); } // black
        case 5u: { return vec3<f32>(0.27,0.70,0.69); } // crystals
        case 6u: { return vec3<f32>(0.24,0.16,0.36); } // ancient violet
        case 7u: { return vec3<f32>(0.095,0.43,0.24); } // alien mineral
        default: { return vec3<f32>(0.145,0.105,0.085); } // basalt bed
    }
}
// E226 original chromatic palette. Preserve all eight exact material IDs,
// distinct reflectance/roughness and physical wetness. These are linear PBR
// pigments, not a screen grade or new emissive layer.
fn pigment(id:u32)->vec3<f32> {
    var c:vec3<f32>;
    switch id {
        case 0u: { c=vec3<f32>(0.67,0.82,0.91); } // powder blue-white
        case 1u: { c=vec3<f32>(0.27,0.58,0.75); } // cool turquoise milk
        case 2u: { c=vec3<f32>(0.12,0.40,0.62); } // glacier blue
        case 3u: { c=vec3<f32>(0.11,0.22,0.59); } // lapis-violet
        case 4u: { c=vec3<f32>(0.042,0.076,0.13); } // navy obsidian
        case 5u: { c=vec3<f32>(0.18,0.72,0.63); } // sea-glass mineral
        case 6u: { c=vec3<f32>(0.35,0.19,0.48); } // ancient heather
        case 7u: { c=vec3<f32>(0.095,0.49,0.27); } // alien fern
        default: { c=vec3<f32>(0.31,0.18,0.115); } // warm exposed loam
    }
    return mix(old_pigment(id),c,clamp(params.w,0.0,1.0));
}
// Production E227 palette: physical IDs stay distinct. Pearly turquoise
// snow, aquamarine milk, saturated glacial blue, deep lapis, slate-black,
// sea-glass and warm revealed loam. Linear pigments, not a screen grade.
fn sculpted_pigment(id:u32)->vec3<f32>{
    switch id {
        case 0u: { return vec3<f32>(0.53,0.70,0.81); } // matte pearl cap
        case 1u: { return vec3<f32>(0.19,0.46,0.61); } // milky cyan
        case 2u: { return vec3<f32>(0.085,0.285,0.49); } // saturated blue core
        case 3u: { return vec3<f32>(0.062,0.14,0.38); } // indigo strata
        case 4u: { return vec3<f32>(0.042,0.068,0.112); } // cold obsidian
        case 5u: { return vec3<f32>(0.135,0.54,0.42); }
        case 6u: { return vec3<f32>(0.28,0.14,0.39); }
        case 7u: { return vec3<f32>(0.075,0.39,0.22); }
        default: { return vec3<f32>(0.275,0.17,0.087); }
    }
}
// Approximate diffuse subsurface bounce, modulated by the ACTUAL scene
// irradiance (Bevy directional color already includes illuminance). No
// second light, screen transfer, or constant glow on the unlit hemisphere.
fn optical_irradiance(radial:vec3<f32>)->f32{
    let ambient=max(lights.ambient_color.r,max(lights.ambient_color.g,lights.ambient_color.b));
    var strength=clamp(ambient/145.0,0.0,0.38)*0.20;
    // The game has one directional sun. Bound to that active light.
    if lights.n_directional_lights>0u {
        let sun=lights.directional_lights[0u];
        let sun_lux=max(sun.color.r,max(sun.color.g,sun.color.b));
        strength+=clamp(sun_lux/7500.0,0.0,1.15)*smoothstep(-0.02,0.35,dot(radial,sun.direction_to_light));
    }
    return clamp(strength,0.0,1.0);
}
// Screenshot-comparable legacy under-bed tone. In the new path this is
// used for released ground cover only; no copy of an exposed model.
fn nature_tint(p:vec3<f32>,hex:u32,total_m:f32,wall:f32,released_only:bool)->vec4<f32> {
    let limit=max(params.z,0.0);
    // Exact packed total remaining thickness, NOT just the exposed layer:
    // transparent-looking snow over a thick glacier cannot show vegetation.
    if total_m>limit || wall>0.38 { return vec4<f32>(0.0); }
    let field_offset=hex*2u;
    if field_offset+1u>=arrayLength(&tint_fields) {return vec4<f32>(0.0);}
    let start=tint_fields[field_offset];
    let available=arrayLength(&tint_data)/4u;
    if start>=available {return vec4<f32>(0.0);}
    let count=min(min(tint_fields[field_offset+1u],32u),available-start);
    var result=vec4<f32>(0.0);
    for (var j=0u;j<count;j=j+1u) {
        let i=(start+j)*4u;
        let marker=tint_data[i];
        let tint=tint_data[i+1u];
        if released_only && tint.a<0.6 {continue;}
        let direction=normalize(marker.xyz);
        let delta=p-marker.xyz;
        let radial=dot(delta,direction);
        let horizontal=length(delta-direction*radial);
        let radius=max(marker.w,0.0001);
        let local=(1.0-smoothstep(radius*0.22,radius,horizontal))
            *(1.0-smoothstep(radius*0.35+limit,radius*0.85+limit,abs(radial)));
        let cover=1.0-smoothstep(0.0,max(limit,0.001),total_m);
        let strength=local*cover*(1.0-wall)*tint.a;
        if strength>result.a {result=vec4<f32>(tint.rgb,strength);}
    }
    return result;
}

// Transform back to the same local axes as candidate_transform:
// shortest arc +Y -> archived ground normal, then the authored local yaw.
fn lens_local(v:vec3<f32>,up:vec3<f32>,cs:f32,sn:f32)->vec3<f32>{
    var b=vec3<f32>(-v.x,-v.y,v.z);
    if up.y >= -0.99999976 {
        let k=vec3<f32>(-up.z,0.0,up.x);
        let q=normalize(vec4<f32>(k,1.0+up.y));
        let t=2.0*cross(q.xyz,v);
        b=v+q.w*t+cross(q.xyz,t);
    }
    return vec3<f32>(cs*b.x-sn*b.z,b.y,sn*b.x+cs*b.z);
}
// One additional immutable tail in the existing E200 static storage buffer:
// seven original 256x256 discovery alpha images are unchanged. The tail has
// 23 actual selected nature models, 6 height bands, 48x48 texels per band.
// Each texel = real original masked geometry alpha + conservative actual
// normalized height, both bytes. No fake canopy lobes or second visible mesh.
fn authored_nature_texel(slot:u32,band:u32,uv:vec2<f32>)->vec2<f32>{
    if slot>=23u || band>=6u || any(uv<vec2<f32>(0.0)) || any(uv>=vec2<f32>(1.0)){return vec2<f32>(0.0);}
    let xy=vec2<u32>(floor(uv*48.0));
    let pixel=(slot*6u+band)*2304u+xy.y*48u+xy.x;
    let word=114688u+pixel/2u; // 7*256*256 bytes / 4
    if word>=arrayLength(&discovery_masks){return vec2<f32>(0.0);}
    let pair=(discovery_masks[word]>>((pixel%2u)*16u))&65535u;
    return vec2<f32>(f32(pair&255u),f32(pair>>8u))/255.0;
}
fn finite_nature_plane(ro:vec3<f32>,rd:vec3<f32>,h:f32,max_t:f32,radial_step:f32,total:f32)->f32{
    let t=(h-ro.y)/rd.y;
    let margin=min(0.004,total*0.15);
    let inside=t*radial_step;
    return select(-1.0,t,t>0.0 && t<=max_t && inside>margin && inside<total-margin);
}
fn authored_nature_shape(ro:vec3<f32>,rd:vec3<f32>,max_t:f32,radial_step:f32,total:f32,hgt:f32,radius:f32,slot:u32,tier:f32)->f32{
    if rd.y>=-0.045 || radial_step<=0.045 || max_t<=0.0 || hgt<=0.0 {return 0.0;}
    var result=0.0;
    // Fixed bounded samples on actual model-height bands, not a 3D raymarch.
    // Low 3 bands, mid 4, high 6. At most two packed texels per band.
    for (var index=0u;index<6u;index=index+1u){
        let band=5u-index;
        if tier<1.0 && !(band==5u || band==3u || band==0u){continue;}
        if tier>=1.0 && tier<2.0 && !(band==5u || band==4u || band==2u || band==0u){continue;}
        let mid=hgt*(f32(band)+0.5)/6.0;
        let probe_t=clamp((mid-ro.y)/rd.y,0.0,max_t);
        let probe=ro+rd*probe_t;
        let uv=0.5+probe.xz/(2.0*radius);
        let first=authored_nature_texel(slot,band,uv);
        if first.x<=0.0 || first.y<=0.0{continue;}
        // Height comes from occupied original geometry, not the band centre.
        // Reproject once in true local normal/yaw space. A crown above the
        // actual retained surface is rejected rather than squashed inside it.
        let hit=finite_nature_plane(ro,rd,first.y*hgt,max_t,radial_step,total);
        if hit<=0.0{continue;}
        let refined_uv=0.5+(ro+rd*hit).xz/(2.0*radius);
        let exact=authored_nature_texel(slot,band,refined_uv);
        if exact.x<=0.0 || exact.y<=0.0{continue;}
        let actual_hit=finite_nature_plane(ro,rd,exact.y*hgt,max_t,radial_step,total);
        if actual_hit<=0.0{continue;}
        let actual_uv=0.5+(ro+rd*actual_hit).xz/(2.0*radius);
        // Reject unrelated adjacent texels instead of inventing opaque depth.
        // The small tolerance is one original 48x48 impostor texel.
        if any(abs(actual_uv-refined_uv)>vec2<f32>(1.0/48.0)){continue;}
        result=max(result,smoothstep(0.035,0.92,exact.x));
        if result>=0.985{break;}
    }
    return result;
}
fn buried_hint(p:vec3<f32>,v:vec3<f32>,n:vec3<f32>,hex:u32,total_m:f32,distance_m:f32,footprint:f32,snow:bool)->vec4<f32>{
    let limit=max(params.z,0.0);
    let range=ice_optics.x;
    // Same exact old permitted local cover and distance envelope. Thick or
    // remote ice never even reads an authored object pixel.
    if total_m<0.0005 || total_m>max(limit,ice_optics.w+min(ice_optics.w*0.30,0.8)) || range<=0.0 || distance_m>=range || arrayLength(&discovery_masks)<273664u {
        return vec4<f32>(0.0);
    }
    let field_offset=hex*2u;
    if field_offset+1u>=arrayLength(&tint_fields) {return vec4<f32>(0.0);}
    let start=tint_fields[field_offset];
    let avail=arrayLength(&tint_data)/4u;
    if start>=avail {return vec4<f32>(0.0);}
    let count=min(32u,min(tint_fields[field_offset+1u],avail-start));
    let near=1.0-smoothstep(range*0.62,range,distance_m);
    let ray=normalize(-v*0.55-n*0.72);
    let radial_step=max(-dot(ray,n),0.0);
    var result=vec4<f32>(0.0);
    for (var j=0u;j<count;j=j+1u) {
        let i=(start+j)*4u;
        let tint=tint_data[i+1u];
        if tint.a<=0.0 || tint.a>=0.6 {continue;} // existing Released mesh owns real art
        let sh=tint_data[i+2u];
        let packed=u32(round(max(sh.x,0.0)));
        let kind=packed&7u;
        let source=(packed>>3u);
        if source==0u || source>23u {continue;} // no invented substitute
        let hgt=sh.z;
        let radius=sh.y;
        let cap_margin=min(hgt*0.30,0.8);
        let cover_limit=select(limit,max(hgt+cap_margin,limit),kind>=2u);
        if radius<=0.0 || hgt<=0.0 || total_m>=cover_limit {continue;}
        let marker=tint_data[i];
        let offset=p-marker.xyz;
        let reach=min(2.6*total_m,hgt+2.0*radius);
        let bound=radius+hgt+reach;
        if dot(offset,offset)>bound*bound {continue;}
        let axis=tint_data[i+3u];
        let ro=lens_local(offset,axis.xyz,sh.w,axis.w);
        let rd=lens_local(ray,axis.xyz,sh.w,axis.w);
        let above=max(0.0,total_m-hgt);
        let cover=clamp(select(total_m/max(limit,0.001),above/max(cap_margin,0.001),kind>=2u),0.0,1.0);
        let shape=authored_nature_shape(ro,rd,reach,radial_step,total_m,hgt,radius,source-1u,ice_optics.y);
        // Same absolute cut-off; modestly more contrast already inside the
        // authorized cap (e.g. original R30b rock has only 0.416m above it).
        // Distance and real screen footprint still soften the optical cue.
        let resolved=1.0-smoothstep(radius*0.18,radius*0.65,footprint);
        let strength=near*shape*(1.0-smoothstep(0.33,1.0,cover))*resolved*select(0.90,0.70,snow);
        if strength>result.a {
            let ink=mix(tint.rgb*vec3<f32>(0.40,0.61,0.70),vec3<f32>(0.075,0.15,0.22),cover*0.62);
            result=vec4<f32>(ink,strength);
        }
    }
    return result;
}

// E200 authored 256x256 top silhouettes. Four actual PNG alpha bytes share
// one u32, uploaded once for seven families; dynamic marker words are
// independent. No extra model, screen-space card, texture pass or fake crown.
fn discovery_alpha_byte(slot:u32,x:u32,y:u32)->f32{
    let index=slot*65536u+y*256u+x;
    let word=index/4u;
    if slot>=7u || x>=256u || y>=256u || word>=arrayLength(&discovery_masks){return 0.0;}
    return f32((discovery_masks[word]>>((index%4u)*8u))&255u)/255.0;
}
fn discovery_alpha_sample(slot:u32,uv:vec2<f32>)->f32{
    // Match the exact authored Blender top projection: the exported glTF
    // local X is horizontal and local +Z is PNG-down (Blender -Y).
    if any(uv<vec2<f32>(0.0)) || any(uv>vec2<f32>(1.0)){return 0.0;}
    let p=uv*255.0;
    let lo=vec2<u32>(floor(p));
    let hi=min(lo+vec2<u32>(1u),vec2<u32>(255u));
    let frac=fract(p);
    let a=mix(discovery_alpha_byte(slot,lo.x,lo.y),discovery_alpha_byte(slot,hi.x,lo.y),frac.x);
    let b=mix(discovery_alpha_byte(slot,lo.x,hi.y),discovery_alpha_byte(slot,hi.x,hi.y),frac.x);
    return mix(a,b,frac.y);
}
fn discovery_f(i:u32)->f32{return bitcast<f32>(discovery_records[i]);}
fn discovery_v3(i:u32)->vec3<f32>{return vec3<f32>(discovery_f(i),discovery_f(i+1u),discovery_f(i+2u));}
fn discovery_local(q:vec4<f32>,v:vec3<f32>)->vec3<f32>{
    // CPU uploads the exact inverse of the actual GLB's frozen ground/yaw
    // orientation, not a second hand-authored orientation for the mask.
    let t=2.0*cross(q.xyz,v);
    return v+q.w*t+cross(q.xyz,t);
}
fn discovery_hint(p:vec3<f32>,view_dir:vec3<f32>,radial:vec3<f32>,hex:u32,total_m:f32,wall:f32,
               distance_m:f32,footprint:f32,snow:bool)->vec4<f32>{
    let range=ice_optics.x;
    // The actual edited ice *top* face alone may show a local footprint.
    // Vertical walls, side faces, dry/unmodified ice, cleared bed, grazing
    // silhouettes, near-zero residual slivers and distant deposits never do.
    if arrayLength(&discovery_records)<4u || range<=0.0 || distance_m>=range ||
        total_m<0.010 || wall>=0.26 || dot(view_dir,radial)<=0.18 {
        return vec4<f32>(0.0);
    }
    let field_count=discovery_records[0u];
    let base=discovery_records[1u];
    let ready=discovery_records[2u];
    let total=discovery_records[3u];
    if hex>=field_count || ready==0u || total==0u || base>=arrayLength(&discovery_records){return vec4<f32>(0.0);}
    let field_at=4u+hex*2u;
    if field_at+1u>=base || field_at+1u>=arrayLength(&discovery_records){return vec4<f32>(0.0);}
    let start=discovery_records[field_at];
    let available=min(total,(arrayLength(&discovery_records)-base)/24u);
    if start>=available{return vec4<f32>(0.0);}
    let count=min(4u,min(discovery_records[field_at+1u],available-start));
    let near=1.0-smoothstep(range*0.60,range,distance_m);
    let near_wall=1.0-smoothstep(0.10,0.26,wall);
    var result=vec4<f32>(0.0);
    for(var j=0u;j<count;j=j+1u){
        let i=base+(start+j)*24u;
        let slot=discovery_records[i+13u];
        if slot>=7u || (ready&(1u<<slot))==0u{continue;}
        let anchor=discovery_v3(i);
        let radius=discovery_f(i+3u);
        let up=discovery_v3(i+4u);
        let height=discovery_f(i+7u);
        let inv=vec4<f32>(discovery_f(i+8u),discovery_f(i+9u),discovery_f(i+10u),discovery_f(i+11u));
        let margin=discovery_f(i+12u);
        if radius<=0.0 || height<=0.0 || margin<=0.0 || total_m>=height+margin{continue;}
        let offset=p-anchor;
        // Project strictly down this fragment's own actual radial column.
        // In particular, do not bend a ray through a taller neighbouring
        // column to the marker or make a silhouette across a closed wall.
        let den=dot(radial,up);
        if den<0.70{continue;}
        let top=dot(offset,up);
        let bed=top-total_m*den;
        let low=max(0.0,bed);
        let high=min(height,top);
        // Same ground-relative plane whose actual E97 bed/top support was
        // validated at the CPU's footprint tile corners and centre. A fixed
        // plane per live marker avoids shearing the authored silhouette.
        let plane=discovery_f(i+14u);
        if top>height+margin || plane<=low+0.003 || plane>=high-0.003{continue;}
        let ray_m=(top-plane)/den;
        // The entire optical cue point must be truly INSIDE this fragment's
        // retained ice and the authored height, never above or below ground.
        if ray_m<=0.003 || ray_m>=total_m-0.003{continue;}
        let local=discovery_local(inv,offset-radial*ray_m);
        let uv=0.5+local.xz/(radius*2.0);
        if any(uv<vec2<f32>(0.0)) || any(uv>vec2<f32>(1.0)){continue;}
        // This bitmap was generated from actual edited E97 columns under
        // the authored footprint at this same plane, including real bed and
        // top bounds at every sampled corner and centre.
        // Wetness is a material-edge tag, not a certificate of real thinning.
        let tile=min(vec2<u32>(floor(uv*16.0)),vec2<u32>(15u));
        let bit=tile.y*16u+tile.x;
        if (discovery_records[i+16u+bit/32u]&(1u<<(bit%32u)))==0u{continue;}
        let cover=clamp(max(total_m-height,max(top-height,0.0))/margin,0.0,1.0);
        let cap_fade=1.0-smoothstep(0.08,1.0,cover);
        if cap_fade<=0.0{continue;}
        let a=discovery_alpha_sample(slot,uv);
        // Modest meter/footprint-aware optical softness. Only real alpha is
        // sampled; no procedural object shape replaces the authored mask.
        let blur_px=clamp(0.45+cover*3.4+footprint/max(radius,0.01)*85.0,0.45,5.0);
        let b=vec2<f32>(blur_px/255.0);
        var blurred=0.5*(discovery_alpha_sample(slot,uv-b)+discovery_alpha_sample(slot,uv+b));
        if ice_optics.y>=1.0{
            blurred=0.5*blurred+0.25*(discovery_alpha_sample(slot,uv+vec2<f32>(b.x,-b.y))
                         +discovery_alpha_sample(slot,uv+vec2<f32>(-b.x,b.y)));
        }
        let silhouette=smoothstep(0.035,0.92,mix(a,blurred,0.46));
        let thin_edge=smoothstep(0.010,0.040,total_m);
        let strength=near*near_wall*cap_fade*thin_edge*silhouette*select(0.82,0.67,snow);
        if strength>result.a{
            // A cold dark impression beneath the frosted top, softened by
            // actual cover. No emission or transmission beyond its column.
            let cold=mix(vec3<f32>(0.022,0.041,0.064),vec3<f32>(0.082,0.165,0.216),cover*0.65);
            let mottled=cold*(0.92+0.16*noise(p/0.145,91u));
            result=vec4<f32>(mottled,strength);
        }
    }
    return result;
}


@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let packed = u32(round(max(in.uv.x,0.0)));
    let id = packed & 15u;
    let hex = packed >> 4u;
    // Every face packs integer total mm plus at most 0.45 wetness. A dry
    // face's interpolated value can round just BELOW the integer, especially
    // at a grazing angle. Using fract here would then mark random dry pixels
    // as fully wet (specular/clearcoat sparkle and false tint eligibility).
    // Decode the reserved [0.45,1.0) gap before taking the bounded residual.
    let depth_wet = max(in.uv.y,0.0);
    let total_mm = floor(depth_wet+0.25);
    let total_m = total_mm/1000.0;
    let wet = clamp((depth_wet-total_mm)/0.45,0.0,1.0);
    let thickness = max(in.uv_b.x,0.0);
    let depth = max(in.uv_b.y,0.0);
    let p = in.color.xyz;
    let border_dist = max(in.color.a,0.0);
    let dx = dpdx(p);
    let dy = dpdy(p);
    // Both screen axes contribute to the conservative sampling footprint.
    // The world-space distances are invariant across floating-origin rebases.
    let footprint = max(length(dx)+length(dy),0.00001);
    let camera_distance = length(in.world_position.xyz-view.world_position.xyz);
    // The color attribute is our physical coordinate channel, not PBR albedo.
    // Reset it before standard-material preparation/SSAO; keep the original p.
    var material_vertex=in;
    material_vertex.color=vec4<f32>(1.0);
    var pbr_input = pbr_input_from_standard_material(material_vertex,is_front);
    let n = normalize(pbr_input.world_normal);
    let radial = normalize(p);
    let snow = id == 0u;
    let bed = id == 8u;
    let mineral = id == 5u || id == 6u || id == 7u;
    let solid_ice = !snow && !bed;
    let grazing = pow(1.0-clamp(dot(n,pbr_input.V),0.0,1.0),3.0);
    let optics = ice_optics.z > 0.5;
    let art = clamp(params.w,0.0,1.0);
    let legacy_wall = 1.0-smoothstep(0.35,0.85,abs(dot(n,radial)));
    let cross_face = cross(dx,dy);
    let geom_radial = abs(dot(cross_face,radial))/max(length(cross_face),0.00000001);
    let geom_wall = 1.0-smoothstep(0.32,0.83,geom_radial);
    let wall=select(legacy_wall,max(geom_wall,legacy_wall),optics);
    let base = select(pigment(id),sculpted_pigment(id),optics);
    // Opaque optical approximation: thin real ice can hint at the dark bed,
    // but no geometry can be seen through opaque thick deposits.
    let thin = select(0.0,1.0-smoothstep(0.015,0.18,select(thickness,total_m,optics)),solid_ice);
    var color = mix(base,pigment(8u)*vec3<f32>(0.65,0.9,1.0),thin*0.30);
    let absorption = 1.0-exp(-max(depth,0.0)*0.45);
    color *= 1.0-0.42*absorption;
    let thin_floor=select(0.0,1.0-smoothstep(0.075,0.92,total_m),solid_ice);
    if optics {
        if solid_ice {
            // Actual residual depth differentiates several metres of blue
            // glacier from the newly thinning surface. Do not equate the
            // thickness of the exposed individual stratum with the complete
            // column. Continuous, opaque pigment extinction, NO scene read.
            let column_density=smoothstep(0.22,7.0,total_m);
            let path=min(6.5,(total_m*0.22+thickness*0.25+depth*0.53)*(1.0+0.12*grazing));
            let optical=1.0-exp(-path*0.42);
            let core=base*vec3<f32>(0.53,0.75,0.94);
            color=mix(base,core,0.52*column_density+0.27*optical);
            // Existing UV1 depth gives the real exposed layer top, rather
            // than a fake equally spaced horizontal stripe on every wall.
            let layer_interior=smoothstep(0.04,0.78,depth);
            color=mix(color,color*vec3<f32>(0.72,0.86,0.985),wall*layer_interior*0.48);
            // A shallow, cloudy surface stays readable and keeps the hue of
            // its actual material. All real object masks are applied later.
            let milky=base*0.91+vec3<f32>(0.055,0.078,0.092);
            color=mix(color,milky,thin_floor*(1.0-wall)*0.43);
            // At truly tiny residuals only, a little earthy diffuse tint;
            // not a fake object or transparency into neighboring columns.
            let near_bed=1.0-smoothstep(0.018,0.22,total_m);
            let cold_bed=sculpted_pigment(8u)*vec3<f32>(0.65,0.92,1.32);
            color=mix(color,cold_bed,near_bed*(1.0-wall)*0.14);
        } else {
            color=base*mix(1.0,0.86,wall*absorption);
        }
    }
    var roughness = select(select(0.24,0.88,snow),0.89,bed);
    if optics {
        // A little more resolved reflection on clean horizontal ice, while
        // actual walls keep matte diffuse highlights to avoid strip mirroring.
        roughness=select(select(mix(0.43,0.57,wall),0.86,snow),0.91,bed);
        if mineral {roughness=mix(0.40,0.55,wall);}
        if id==4u {roughness=mix(0.45,0.56,wall);}
    }
    var relief = 0.0;
    var rim = 0.0;
    // Rich path is bounded triplanar body-space noise (no scene-color
    // transmission or per-pixel raymarch). Cheap quality uses the same
    // exact geometry/material IDs, tint, wet edge and Fresnel, fewer samples.
    if params.x > 0.5 {
        // Preserve broad smooth dunes in flight; retire the sub-decimetre
        // grains well before grazing pixels or tiny glints can alias. Near
        // fields retain the same anchored 3D pattern and visible layer color.
        let distant = grain(p,12.0,19u,footprint);
        let cloud = grain(p,2.4,11u,footprint);
        let medium = grain(p,0.22,31u,footprint)
            *(1.0-smoothstep(14.0,55.0,camera_distance));
        let frost = grain(p,0.055,41u,footprint)
            *(1.0-smoothstep(5.0,22.0,camera_distance));
        let fine = grain(p,0.023,53u,footprint)
            *(1.0-smoothstep(2.5,12.0,camera_distance));
        let density = smoothstep(-0.15,0.25,cloud+frost+0.35*medium);
        // Candidate keeps broad dune shading with less high-frequency
        // dirty speckle. Fine detail disappears naturally with distance.
        let broad=0.94+0.16*distant+0.18*cloud;
        let grain_detail=0.14*medium+select(0.13,0.22,snow)*frost;
        if optics {
            // Large painterly chromatic masses, small grain only resolved
            // in the foreground. Broad color changes stay continuous
            // through hex/LOD boundaries because samples are body-space.
            let drift=smoothstep(-0.28,0.28,distant*0.82+cloud*0.74);
            if snow {
                // Soft white frost with cool blue pockets. Retain the same
                // underlying depth transfer as cheap quality; color masses
                // are seamless and tend to the mean at distance.
                let blue=vec3<f32>(0.82,0.94,1.065);
                let pearl=vec3<f32>(1.16,1.07,0.94);
                color*=mix(blue,pearl,drift)*(0.99+0.045*medium+0.028*frost);
                color=mix(color,color*vec3<f32>(0.90,0.94,1.0),wall*0.25);
            } else if bed {
                // Warm sandstone/loam tonal variation, not fictitious
                // grass. Actual released candidates add their own tint below.
                color=mix(color*vec3<f32>(0.71,0.85,1.03),
                          vec3<f32>(0.34,0.24,0.125),drift*0.62);
                color*=1.0+0.12*medium+0.065*frost;
            } else {
                // Broad pigment changes instead of flat blue with noisy
                // microfacets. Two existing filtered octaves, no extra noise
                // samples and no abrupt color/quality boundary.
                let shaded=vec3<f32>(0.78,0.90,1.04);
                let washed=vec3<f32>(1.18,1.09,0.98);
                color*=mix(shaded,washed,drift)*(0.99+0.11*medium+0.06*frost);
            }
        } else {
            color *= broad+grain_detail*mix(1.0,0.67,art);
        }
        // Air bubbles are relatively pale rounded inclusions in clear layers;
        // faded with footprint to avoid moire during flight.
        var bubble = 0.0;
        let bubble_fade = (1.0-smoothstep(0.015,0.052,footprint))
            *(1.0-smoothstep(3.0,17.0,camera_distance));
        if solid_ice && bubble_fade>0.0 {
            let s = p/0.115;
            let cell = vec3<i32>(floor(s));
            let size_hash = h(cell,67u);
            let cluster = h(cell,71u);
            var f = fract(s)-vec3<f32>(0.5);
            if optics {
                // Off-centre, mildly stretched trapped gas; extent and jitter
                // remain inside the cell so its integer boundary cannot flash.
                let jitter=vec3<f32>(size_hash,cluster,h(cell,73u))-vec3<f32>(0.5);
                f=(f-jitter*0.12)*vec3<f32>(1.04,0.94,1.08);
            }
            let bubble_radius = mix(0.08,0.29,size_hash);
            bubble = (1.0-smoothstep(bubble_radius,bubble_radius+0.09,length(f)))
                * smoothstep(0.38,0.77,cluster)*bubble_fade;
        }
        if !optics {
            let stratum = sin(length(p)*2.1+cloud*2.7+medium*0.35);
            color = mix(color,color*vec3<f32>(0.62,0.87,1.06),0.10*wall*(stratum*0.5+0.5));
        }
        if solid_ice {
            // No procedural horizontal stripes in the sculpted path. The
            // real layer-depth gradient already handles color transitions.
            // Frost remains modest; broad white constant haze washed out the
            // prior R25/R28 glacial interior and its visible actual depth.
            let entrained=select(vec3<f32>(0.71,0.85,0.91),base*0.75+vec3<f32>(0.105,0.16,0.18),optics);
            color=mix(color,entrained,mix(0.18,0.10,wall)*bubble+select(0.08,0.026,optics)*density);
            roughness += select(0.14,0.080,optics)*density;
            if optics && ice_optics.y>=1.0 {
                // A few asymmetric stress planes in cold solid ice. Reuse
                // two body-space noise octaves; never outline every cell.
                let band=abs(medium+cloud*0.31-0.09);
                let aa=clamp(footprint/0.22,0.008,0.16);
                let resolved=(1.0-smoothstep(0.015,0.070,footprint))
                    *(1.0-smoothstep(4.0,16.0,camera_distance));
                let crack=(1.0-smoothstep(0.006,0.016+aa,band))
                    *smoothstep(0.03,0.20,cloud)*resolved;
                color=mix(color,vec3<f32>(0.56,0.74,0.87),crack*(0.11+0.05*grazing));
            }
        }
        // Crystal facets reflect warm and cool highlights differently.
        if mineral {
            let facet = max(abs(medium+0.11),0.015);
            rim = (1.0-smoothstep(0.025,0.09,facet))*wall*(0.1+0.4*grazing)*select(1.0,0.32,optics);
        }
        relief = select(medium*0.0014+frost*0.0018+fine*0.0004,
                        medium*0.004+frost*0.0025+fine*0.0010,bed || snow);
        relief *= (1.0-0.7*wet)*mix(1.0,0.72,art);
    }
    color = mix(color,color*vec3<f32>(0.62,0.78,0.9),wet*select(0.30,0.13,optics));
    if solid_ice {
        if optics {
            // Soft pearly Fresnel tint bounded to the actual surface normal;
            // not an outline, second surface or change to its geometry.
            let pearl=base*0.64+vec3<f32>(0.12,0.20,0.25);
            color=mix(color,pearl,grazing*(0.10+0.045*wet)*(1.0-0.62*wall));
        } else {
            color = mix(color,base*1.22,grazing*0.20);
        }
    }
    color += base*rim*0.18;
    var meniscus=0.0;
    var wet_sheen=wet;
    if optics && !bed {
        // Wetness is from real edited faces. On a vertical cut the thin top
        // meniscus fades down the layer instead of varnishing whole cliffs.
        // A damp top still responds away from the cuts, but more softly.
        let edge_depth=1.0-smoothstep(0.012,0.14+min(thickness,1.2)*0.060,depth);
        meniscus=wet*mix(0.17,0.77,wall)*edge_depth;
        wet_sheen=wet*mix(0.16,0.73,edge_depth)*(1.0-0.66*wall);
        // Damp ice darkens slightly before its soft reflection. No bright
        // emissive edge on a dry face or mirror covering whole edited walls.
        color=mix(color,color*vec3<f32>(0.66,0.85,0.96),meniscus*0.47);
        color+=vec3<f32>(0.008,0.020,0.026)*meniscus*(0.35+0.65*grazing);
    }
    var tint=vec4<f32>(0.0);
    if !optics || bed {
        tint=nature_tint(p,hex,total_m,wall,optics);
    } else if wall<0.44 {
        tint=buried_hint(p,pbr_input.V,radial,hex,total_m,camera_distance,footprint,snow);
        tint.a*=1.0-smoothstep(0.26,0.44,wall);
    }
    color=mix(color,tint.rgb,tint.a*select(1.0,0.82,bed && optics));
    roughness=mix(roughness,max(roughness,0.78),tint.a);
    var covered_alpha=select(tint.a,0.0,bed);
    if optics && !bed {
        let find=discovery_hint(p,pbr_input.V,radial,hex,total_m,wall,camera_distance,footprint,snow);
        color=mix(color,find.rgb,find.a);
        roughness=mix(roughness,max(roughness,0.82),find.a);
        // Same existing real nature and authored discovery masks, exactly
        // same sampling/gates. Only reserve light below must respect both.
        covered_alpha=max(covered_alpha,find.a);
    }
    // Wet material remains visibly slick, but an entire deep cut must not
    // become a mirror of every 2.5cm stair face. The actual wet mask remains.
    // Slightly softer broad readable glints; snow, bed and wet-mask
    // ownership stay the same, and solid ice still reads distinctly.
    if optics {
        let wet_target=select(select(0.31,0.73,snow),0.76,bed);
        roughness=mix(clamp(roughness,0.37,0.96),wet_target,wet_sheen*0.58);
        // The entire edited wall carries wet=1 from the simulation. It
        // must never become a mirror along every radial strip.
        roughness=max(roughness,select(0.53,0.74,snow || bed)*wall);
    } else {
        roughness += select(0.0,0.065,solid_ice)*clamp(params.w,0.0,1.0);
        roughness = mix(clamp(roughness,0.17,0.96),0.19,wet*0.62);
    }
    // Microrelief changes the surface normal only on resolved foreground
    // pixels. Blending with the geometric normal is more stable than letting
    // the screen-space derivative determinant amplify a grazing-view slope.
    let micro_normal = fine_normal(n,dx,dy,dpdx(relief),dpdy(relief));
    let micro_fade = (1.0-smoothstep(0.012,0.12,footprint))
        *(1.0-smoothstep(5.0,25.0,camera_distance))
        *smoothstep(0.035,0.32,abs(dot(n,pbr_input.V)))
        *mix(1.0,0.35,wall);
    if optics {
        // Keep the real R9 mesh normal. A radial lighting normal would
        // cosmetically fill incorrect walls/seams and flatten good slopes.
        // Resolved microrelief only, damped on steep surfaces as before.
        pbr_input.N=normalize(mix(n,micro_normal,micro_fade*(1.0-wall*0.78)));
    } else {
        pbr_input.N=normalize(mix(n,micro_normal,micro_fade));
    }
    pbr_input.clearcoat_N = pbr_input.N;
    // Existing actual AimedHex identity, not a geometry/material border.
    // Legacy rendering remains exactly as before. In the sculpted ice path
    // do not draw every chart edge: these used to look like deep cracks or
    // a ruler-straight seam across the bowl in actual native R28.
    let selected = hex == u32(max(params.y,0.0)) && params.y >= 0.0;
    let border_dx=dpdx(border_dist);
    let border_dy=dpdy(border_dist);
    let w=max(fwidth(border_dist),0.0001);
    let width=max(select(0.047,0.105,selected),w*select(0.5,1.0,selected));
    let border=(1.0-smoothstep(width,width+w,border_dist))
        *(1.0-0.85*smoothstep(8.0,30.0,footprint));
    let teal=vec3<f32>(0.114,0.768,0.578);
    if !optics {
        color=mix(color,select(vec3<f32>(0.05,0.16,0.28),teal,selected),border*0.68);
    } else {
        // Body-anchored short pale ticks on the SELECTED field's actual ice
        // top only. The derivative of the existing physical border distance
        // determines its direction; softly blend Cartesian phase weights
        // instead of snapping an arbitrary dominant axis. The result remains
        // stable when camera/origin moves or its chart rotates. No extra
        // vertex data, texture, pass, emission, or fake surface geometry.
        let gradient=cross(dy,radial)*border_dx+cross(radial,dx)*border_dy;
        let tangent=abs(cross(radial,gradient));
        let largest=max(max(tangent.x,tangent.y),max(tangent.z,1e-10));
        let weights=pow(tangent/largest,vec3<f32>(6.0));
        let phase=fract(p*1.6);
        let pulses=smoothstep(vec3<f32>(0.10),vec3<f32>(0.20),phase)
            *(vec3<f32>(1.0)-smoothstep(vec3<f32>(0.40),vec3<f32>(0.52),phase));
        let dash=dot(weights,pulses)/max(dot(weights,vec3<f32>(1.0)),1e-6);
        let core=0.018+min(w*0.5,0.012);
        let aa=clamp(w,0.008,0.035);
        let stroke=1.0-smoothstep(core,core+aa,border_dist);
        let top=(1.0-smoothstep(0.12,0.45,wall));
        let resolved=(1.0-smoothstep(0.05,0.12,footprint))
            *(1.0-smoothstep(12.0,28.0,camera_distance));
        let marker=select(0.0,dash*stroke*top*resolved,selected && !bed);
        // No artificial dark line or emissive stripe in the natural look.
        // HUD and crosshair still carry the explicit target field at any
        // distance, angle, and on bare ground.
        color=mix(color,vec3<f32>(0.35,0.67,0.61),marker*0.18);
    }
    pbr_input.material.base_color = vec4<f32>(max(color,vec3<f32>(0.0)),1.0);
    pbr_input.material.perceptual_roughness = roughness;
    pbr_input.material.reflectance = vec3<f32>(select(select(0.49,0.29,snow),0.24,bed));
    pbr_input.material.clearcoat = clamp(select(0.19,0.0,snow || bed)+0.25*wet,0.0,0.45);
    pbr_input.material.clearcoat_perceptual_roughness = mix(0.25,0.19,wet);
    let bounced = select(vec3<f32>(0.001,0.002,0.003)+base*0.006,
                         base*0.045+vec3<f32>(0.002,0.003,0.004),bed);
    var extra = select(bounced,base*0.021,mineral)+teal*border*select(0.0,0.09,selected);
    if optics {
        // Frosted material rather than long plastic reflections. Preserve a
        // gentle tight wet lip without polishing the entire cut surface.
        pbr_input.material.reflectance=vec3<f32>(select(select(select(0.36,0.40,mineral),0.22,snow),0.19,bed));
        pbr_input.material.clearcoat=select(0.024,0.0,snow || bed)+0.11*wet_sheen*(1.0-wall*0.76);
        pbr_input.material.clearcoat_perceptual_roughness=mix(0.50,0.35,wet_sheen);
        let light=optical_irradiance(radial);
        // Small diffuse light reserve from the existing real sky/sun. The
        // former comparatively white, broad wall reserve flattened the
        // basin, opposing the actual PBR shadow and obscuring real depth.
        // Modest cold bounce at the real wall, with shallower top scatter;
        // never wash away an existing true nature/discovery silhouette.
        let wall_tint=vec3<f32>(0.008,0.015,0.022);
        let wall_scatter=(wall_tint+base*vec3<f32>(0.055,0.078,0.115))*select(1.0,0.58,id==4u)*wall;
        let shallow_scatter=(vec3<f32>(0.012,0.024,0.035)+base*0.047)
            *thin_floor*(1.0-wall);
        let snow_scatter=select(vec3<f32>(0.0),vec3<f32>(0.004,0.008,0.012),snow);
        let ground_scatter=select(vec3<f32>(0.0),color*0.026,bed);
        let real_silhouette_reserve=1.0-0.88*clamp(covered_alpha,0.0,1.0);
        extra=select((wall_scatter+shallow_scatter+snow_scatter)*real_silhouette_reserve,ground_scatter,bed)*light;
    }
    pbr_input.material.emissive = vec4<f32>(extra,0.0);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input,out.color);
    return out;
}
