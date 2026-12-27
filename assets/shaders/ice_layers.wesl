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
fn nature_tint(p:vec3<f32>,hex:u32,total_m:f32,wall:f32)->vec4<f32> {
    let limit=max(params.z,0.0);
    // Exact packed total remaining thickness, NOT just the exposed layer:
    // transparent-looking snow over a thick glacier cannot show vegetation.
    if total_m>limit || wall>0.38 { return vec4<f32>(0.0); }
    let field_offset=hex*2u;
    if field_offset+1u>=arrayLength(&tint_fields) {return vec4<f32>(0.0);}
    let start=tint_fields[field_offset];
    let count=min(tint_fields[field_offset+1u],32u);
    var result=vec4<f32>(0.0);
    for (var j=0u;j<count;j=j+1u) {
        let i=(start+j)*2u;
        let marker=tint_data[i];
        let tint=tint_data[i+1u];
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
    // Opaque optical approximation: thin real ice can hint at the dark bed,
    // but no geometry can be seen through opaque thick deposits.
    let thin = select(0.0,1.0-smoothstep(0.015,0.18,thickness),solid_ice);
    var color = mix(base,pigment(8u)*vec3<f32>(0.65,0.9,1.0),thin*0.30);
    // E226 candidate: the warm clear-day key bleaches the previous snow
    // pigment to almost neutral grey. Balance only its diffuse albedo back
    // toward powder blue-white; keep base (existing bounce/rim), depth,
    // wetness and actual nature contribution independent of this correction.
    if snow && params.w > 0.0 {
        color += vec3<f32>(-0.07,-0.03,0.07)*clamp(params.w,0.0,1.0);
    }
    let absorption = 1.0-exp(-max(depth,0.0)*0.45);
    color *= 1.0-0.42*absorption;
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
        let art=clamp(params.w,0.0,1.0);
        var broad=0.94+0.16*distant+0.18*cloud;
        // A little more resolved matte powder/loam tonal relief at the
        // existing coarse scales. Retain the quieter fine frost, no extra
        // noise sample, no fake flora/texture, no change to solid ice.
        if art>0.0 && (snow || bed) {
            broad += art*(0.055*distant+0.075*cloud);
        }
        let grain_detail=0.14*medium+select(0.13,0.22,snow)*frost;
        color *= broad+grain_detail*mix(1.0,0.67,art);
        // Air bubbles are relatively pale rounded inclusions in clear layers;
        // faded with footprint to avoid moire during flight.
        var bubble = 0.0;
        let bubble_fade = (1.0-smoothstep(0.015,0.052,footprint))
            *(1.0-smoothstep(3.0,17.0,camera_distance));
        if solid_ice && bubble_fade>0.0 {
            let s = p/0.115;
            let f = fract(s)-vec3<f32>(0.5);
            let bubble_radius = mix(0.08,0.29,h(vec3<i32>(floor(s)),67u));
            bubble = (1.0-smoothstep(bubble_radius,bubble_radius+0.09,length(f)))
                * smoothstep(0.38,0.77,h(vec3<i32>(floor(s)),71u))*bubble_fade;
        }
        let stratum = sin(length(p)*2.1+cloud*2.7+medium*0.35);
        color = mix(color,color*vec3<f32>(0.62,0.87,1.06),0.10*wall*(stratum*0.5+0.5));
        if solid_ice {
            // Entrained air is a subtle interior optical feature, not a
            // bright polka-dot coating on every newly exposed wall strip.
            color = mix(color,vec3<f32>(0.71,0.85,0.91),mix(0.18,0.10,wall)*bubble+0.08*density);
            roughness += 0.14*density;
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
    let tint=nature_tint(p,hex,total_m,wall);
    color=mix(color,tint.rgb,tint.a);
    roughness=mix(roughness,max(roughness,0.78),tint.a);
    // Wet material remains visibly slick, but an entire deep cut must not
    // become a mirror of every 2.5cm stair face. The actual wet mask remains.
    // Slightly softer broad readable glints; snow, bed and wet-mask
    // ownership stay the same, and solid ice still reads distinctly.
    roughness += select(0.0,0.065,solid_ice)*clamp(params.w,0.0,1.0);
    roughness = mix(clamp(roughness,0.17,0.96),0.19,wet*0.62);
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
