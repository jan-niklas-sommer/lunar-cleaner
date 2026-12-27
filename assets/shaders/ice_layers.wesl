// E99: opaque depth-aware physical ice layer material. The mesh contains
// actual radial height and material interfaces; no alpha hole or second shell.
// UV0.x = hex id * 16 + material ID (0..7, 8 bed), UV0.y = total remaining mm + wet edge * 0.45.
// UV1.x = exposed layer thickness (metres), UV1.y = depth below layer top.
// Color.xyz carries absolute body metres, Color.w distance to hex boundary.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
};
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<storage, read> tint_fields: array<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<storage, read> tint_data: array<vec4<f32>>;
// x: max local silhouette distance (m), y: local quality tier 0..2,
// z: material optics enabled, w: max authored height of uploaded covered markers.
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> ice_optics: vec4<f32>;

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

// A finite line segment through a soft ellipsoid, not a raymarch. Its unit
// axes and segment limits are in actual metres. No proxy above the ice.
fn lens_lobe(ro:vec3<f32>,rd:vec3<f32>,reach:f32,center:vec3<f32>,axes:vec3<f32>,blur:f32)->f32 {
    let inv=1.0/max(axes,vec3<f32>(0.001));
    let o=(ro-center)*inv;
    let d=rd*inv;
    let t=clamp(-dot(o,d)/max(dot(d,d),0.00001),0.0,reach);
    let at=o+d*t;
    return 1.0-smoothstep(1.0-blur,1.0+blur,dot(at,at));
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
fn buried_hint(p:vec3<f32>,v:vec3<f32>,n:vec3<f32>,hex:u32,total_m:f32,distance_m:f32,footprint:f32,snow:bool)->vec4<f32>{
    let limit=max(params.z,0.0);
    let range=ice_optics.x;
    // Opaque distant hemisphere: skip even the field lookup. Never show a
    // remotely discovered object or a hint from a different field/column.
    if total_m<0.0005 || total_m>max(limit,ice_optics.w) || range<=0.0 || distance_m>=range {
        return vec4<f32>(0.0);
    }
    let field_offset=hex*2u;
    if field_offset+1u>=arrayLength(&tint_fields) {return vec4<f32>(0.0);}
    let start=tint_fields[field_offset];
    let avail=arrayLength(&tint_data)/4u;
    if start>=avail {return vec4<f32>(0.0);}
    let count=min(32u,min(tint_fields[field_offset+1u],avail-start));
    let near=1.0-smoothstep(range*0.62,range,distance_m);
    // Bend inward, avoiding an unbounded line of sight along a grazing face.
    let ray=normalize(-v*0.66-n*0.54);
    var result=vec4<f32>(0.0);
    for (var j=0u;j<count;j=j+1u) {
        let i=(start+j)*4u;
        let tint=tint_data[i+1u];
        if tint.a<=0.0 || tint.a>=0.6 {continue;} // existing mesh covers Released
        let sh=tint_data[i+2u];
        let kind=u32(round(sh.x));
        let hgt=sh.z;
        let radius=sh.y;
        let cover_limit=select(limit,max(hgt,limit),kind>=2u);
        if radius<=0.0 || hgt<=0.0 || total_m>=cover_limit {continue;}
        let marker=tint_data[i];
        let offset=p-marker.xyz;
        let reach=min(2.6*total_m,hgt+2.0*radius);
        let bound=radius+hgt+reach;
        if dot(offset,offset)>bound*bound {continue;}
        let axis=tint_data[i+3u];
        let ro=lens_local(offset,axis.xyz,sh.w,axis.w);
        let rd=lens_local(ray,axis.xyz,sh.w,axis.w);
        let cover=clamp(total_m/max(cover_limit,0.001),0.0,1.0);
        let blur=clamp(0.19+0.38*cover+footprint/max(radius,0.01),0.19,0.92);
        var center=vec3<f32>(0.0,hgt*0.48,0.0);
        var axes=vec3<f32>(radius*0.88,hgt*0.47,radius*0.70);
        if kind==3u { // crown sits above the root; it is not a radius-sized dot
            center.y=hgt*0.56;
            axes=vec3<f32>(radius*0.83,hgt*0.31,radius*0.75);
        } else if kind==2u { // asymmetrical low rock shifted within its actual bounds
            center.x=radius*0.10;
            axes=vec3<f32>(radius*0.88,hgt*0.45,radius*0.64);
        }
        var shape=lens_lobe(ro,rd,reach,center,axes,blur);
        if kind==3u && ice_optics.y>=1.0 {
            shape=max(shape,lens_lobe(ro,rd,reach,vec3<f32>(0.0,hgt*0.79,0.0),vec3<f32>(radius*0.43,hgt*0.21,radius*0.40),blur));
        }
        if kind==3u && ice_optics.y>=2.0 {
            shape=max(shape,lens_lobe(ro,rd,reach,vec3<f32>(0.0,hgt*0.19,0.0),vec3<f32>(radius*0.15,hgt*0.19,radius*0.13),blur));
        }
        let strength=near*shape*(1.0-smoothstep(0.20,1.0,cover))*select(0.77,0.59,snow);
        if strength>result.a {
            // Light scattered between the observer and the marker. Only its
            // actual biome pigment is used; not a model render or refraction.
            let ink=mix(tint.rgb*0.80,vec3<f32>(0.22,0.44,0.55),cover*0.48);
            result=vec4<f32>(ink,strength);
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
    let wall = 1.0-smoothstep(0.35,0.85,abs(dot(n,radial)));
    let base = pigment(id);
    let optics = ice_optics.z > 0.5;
    let art = clamp(params.w,0.0,1.0);
    // Opaque optical approximation: thin real ice can hint at the dark bed,
    // but no geometry can be seen through opaque thick deposits.
    let thin = select(0.0,1.0-smoothstep(0.015,0.18,select(thickness,total_m,optics)),solid_ice);
    var color = mix(base,pigment(8u)*vec3<f32>(0.65,0.9,1.0),thin*0.30);
    let absorption = 1.0-exp(-max(depth,0.0)*0.45);
    color *= 1.0-0.42*absorption;
    if optics && solid_ice {
        // Optical path into this exposed material only. Thin clear ice above
        // a thick column no longer acquires a false basalt-colored underside.
        let path=min(5.5,(thickness*0.46+depth*0.72)*(1.0+0.30*grazing));
        let optical=path/(1.0+path);
        color*=mix(vec3<f32>(1.0),vec3<f32>(0.53,0.80,0.97),optical);
        color+=vec3<f32>(0.013,0.027,0.064)*optical*(0.6+0.4*wall);
    }
    if optics && snow && art>0.0 {
        // Gray native snow remained after a small albedo offset in ab41a87.
        // Separate large pearl-lit planes from deliberately cool blue fill;
        // the warm key, soil, sky, HUD and all other pigments stay untouched.
        color=mix(color,vec3<f32>(0.34,0.66,0.93),art*0.83);
    }
    var roughness = select(select(0.24,0.88,snow),0.89,bed);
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
        if optics && snow && art>0.0 {
            let drift=smoothstep(-0.25,0.28,distant*0.92+cloud*0.37);
            color=mix(color,color*vec3<f32>(0.74,0.84,0.98)+vec3<f32>(0.005,0.012,0.022),art*(1.0-drift)*0.82);
            color=mix(color,vec3<f32>(0.68,0.85,0.97),art*drift*0.53);
        }
        let broad=0.94+0.16*distant+0.18*cloud;
        let grain_detail=0.14*medium+select(0.13,0.22,snow)*frost;
        color *= broad+grain_detail*mix(1.0,0.67,art);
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
        let stratum = sin(length(p)*2.1+cloud*2.7+medium*0.35);
        color = mix(color,color*vec3<f32>(0.62,0.87,1.06),0.10*wall*(stratum*0.5+0.5));
        if solid_ice {
            // Entrained air is a subtle interior optical feature, not a
            // bright polka-dot coating on every newly exposed wall strip.
            color = mix(color,vec3<f32>(0.71,0.85,0.91),mix(0.18,0.10,wall)*bubble+0.08*density);
            roughness += 0.14*density;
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
            rim = (1.0-smoothstep(0.025,0.09,facet))*wall*(0.1+0.4*grazing);
        }
        relief = select(medium*0.0014+frost*0.0018+fine*0.0004,
                        medium*0.004+frost*0.0025+fine*0.0010,bed || snow);
        relief *= (1.0-0.7*wet)*mix(1.0,0.72,art);
    }
    color = mix(color,color*vec3<f32>(0.62,0.78,0.9),wet*0.30);
    if solid_ice {
        color = mix(color,base*1.22,grazing*0.20);
    }
    color += base*rim*0.18;
    var meniscus=0.0;
    if optics && !bed {
        // Wetness is from real edited faces. On a vertical cut the thin top
        // meniscus fades down the layer instead of varnishing whole cliffs.
        // A damp top still responds away from the cuts, but more softly.
        let edge_depth=1.0-smoothstep(0.012,0.10+min(thickness,1.2)*0.050,depth);
        meniscus=wet*mix(0.48,1.0,wall)*edge_depth;
        color=mix(color,color*vec3<f32>(0.65,0.88,0.96)+vec3<f32>(0.012,0.029,0.040),meniscus*0.83);
        color+=vec3<f32>(0.032,0.061,0.066)*meniscus*(0.25+0.75*grazing);
    }
    var tint=vec4<f32>(0.0);
    if !optics || bed {
        tint=nature_tint(p,hex,total_m,wall,optics);
    } else {
        tint=buried_hint(p,pbr_input.V,n,hex,total_m,camera_distance,footprint,snow);
    }
    color=mix(color,tint.rgb,tint.a);
    roughness=mix(roughness,max(roughness,0.78),tint.a);
    // Wet material remains visibly slick, but an entire deep cut must not
    // become a mirror of every 2.5cm stair face. The actual wet mask remains.
    // Slightly softer broad readable glints; snow, bed and wet-mask
    // ownership stay the same, and solid ice still reads distinctly.
    roughness += select(0.0,0.065,solid_ice)*clamp(params.w,0.0,1.0);
    roughness = mix(clamp(roughness,0.17,0.96),0.19,wet*0.62);
    if optics && !bed {
        roughness=mix(roughness,max(0.21,roughness*0.81),meniscus);
    }
    // Microrelief changes the surface normal only on resolved foreground
    // pixels. Blending with the geometric normal is more stable than letting
    // the screen-space derivative determinant amplify a grazing-view slope.
    let micro_normal = fine_normal(n,dx,dy,dpdx(relief),dpdy(relief));
    let micro_fade = (1.0-smoothstep(0.012,0.12,footprint))
        *(1.0-smoothstep(5.0,25.0,camera_distance))
        *smoothstep(0.035,0.32,abs(dot(n,pbr_input.V)))
        *mix(1.0,0.35,wall);
    pbr_input.N = normalize(mix(n,micro_normal,micro_fade));
    pbr_input.clearcoat_N = pbr_input.N;
    // Same visible field language as the legacy surface, actual material
    // geometry underneath. Selected hex is set by the render adapter.
    let selected = hex == u32(max(params.y,0.0)) && params.y >= 0.0;
    let w = max(fwidth(border_dist),0.0001);
    let width = max(select(0.047,0.105,selected),w*select(0.5,1.0,selected));
    let border = (1.0-smoothstep(width,width+w,border_dist))
        *(1.0-0.85*smoothstep(8.0,30.0,footprint));
    let teal = vec3<f32>(0.114,0.768,0.578);
    color = mix(color,select(vec3<f32>(0.05,0.16,0.28),teal,selected),border*0.68);
    pbr_input.material.base_color = vec4<f32>(max(color,vec3<f32>(0.0)),1.0);
    pbr_input.material.perceptual_roughness = roughness;
    pbr_input.material.reflectance = vec3<f32>(select(select(0.49,0.29,snow),0.24,bed));
    pbr_input.material.clearcoat = clamp(select(0.19,0.0,snow || bed)+0.25*wet,0.0,0.45);
    pbr_input.material.clearcoat_perceptual_roughness = mix(0.25,0.19,wet);
    // Bounded indirect cold bounce for readability at the bed of a deep,
    // icy cavity on the dark hemisphere (not another light or fake surface).
    // Keep exposed soil charcoal/earth-colored rather than jet black; this
    // tiny linear HDR reserve is negligible in direct sunlight.
    let bounced = select(vec3<f32>(0.001,0.002,0.003)+base*0.006,
                         base*0.045+vec3<f32>(0.002,0.003,0.004),bed);
    pbr_input.material.emissive = vec4<f32>(select(bounced,base*0.021,mineral)+teal*border*select(0.0,0.09,selected),0.0);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input,out.color);
    return out;
}
