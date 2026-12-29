import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};
import bevy_pbr::decal::clustered::apply_decals;

import package::forest_preview::ground_brush::{Cover, footprint, pigment, dry_grain, colour, relief};

@group(constants::MATERIAL_BIND_GROUP) @binding(102) var habitat: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var lookup: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> chart: mat3x3<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var<uniform> lake_radius: f32;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var wet_atlas: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var wet_lookup: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var<uniform> water_bed: vec4<f32>;

// E251 atlas: one metadata row, at most 64 sorted 16x16 canonical frost
// tiles, with individual newly-cleared cell intensities packed as bytes.
// No search at all in a dry world or outside per-face tile bounds.
fn wet_bytes(x: u32, y: u32) -> vec4<u32> {
    return vec4<u32>(round(textureLoad(wet_atlas,vec2<i32>(i32(x),i32(y)),0)*255.0));
}
fn wet_bounds(x: u32) -> vec2<u32> {
    let v = wet_bytes(x,0u);
    return vec2<u32>(v.x+256u*v.y,v.z+256u*v.w);
}
fn wet_key(row: u32) -> vec3<u32> {
    let a = wet_bytes(0u,row);
    let b = wet_bytes(1u,row);
    return vec3<u32>(a.x,a.y+256u*a.z,a.w+256u*b.x);
}
fn wet_key_less(a: vec3<u32>, b: vec3<u32>) -> bool {
    return a.x<b.x || (a.x==b.x && (a.y<b.y || (a.y==b.y && a.z<b.z)));
}
fn wet_cell(face: u32, cell: vec2<u32>, edge: u32, count: u32) -> f32 {
    let tile = cell / vec2<u32>(edge);
    if any(tile<wet_bounds(1u+2u*face)) || any(tile>wet_bounds(2u+2u*face)) {
        return 0.0;
    }
    let key = vec3<u32>(face,tile);
    var lo = 0u;
    var hi = count;
    for (var iteration=0u;iteration<7u;iteration++) {
        if lo>=hi { break; }
        let mid = (lo+hi)/2u;
        if wet_key_less(wet_key(mid+1u),key) { lo=mid+1u; }
        else { hi=mid; }
    }
    if lo>=count { return 0.0; }
    if any(wet_key(lo+1u)!=key) { return 0.0; }
    let local = cell % vec2<u32>(edge);
    let index = local.y*edge+local.x;
    let values = textureLoad(wet_atlas,vec2<i32>(i32(2u+index/4u),i32(lo+1u)),0);
    return values[index%4u];
}
// Same dominant-axis precedence and chart signs as FrostSurface::cell_at.
fn wet_face(p: vec3<f32>) -> u32 {
    let a = abs(p);
    if a.x>=a.y && a.x>=a.z { return select(1u,0u,p.x>=0.0); }
    if a.y>=a.z { return select(3u,2u,p.y>=0.0); }
    return select(5u,4u,p.z>=0.0);
}
fn wet_uv(face: u32, p: vec3<f32>) -> vec2<f32> {
    let a = abs(p);
    if face==0u { return vec2<f32>(-p.z,p.y)/a.x; }
    if face==1u { return vec2<f32>(p.z,p.y)/a.x; }
    if face==2u { return vec2<f32>(p.x,-p.z)/a.y; }
    if face==3u { return vec2<f32>(p.x,p.z)/a.y; }
    if face==4u { return vec2<f32>(p.x,p.y)/a.z; }
    return vec2<f32>(-p.x,p.y)/a.z;
}
// FrostFace::direction without normalization (the inverse ratios and face
// selection are invariant under a common positive scale).
fn wet_direction(face: u32, uv: vec2<f32>) -> vec3<f32> {
    if face==0u { return vec3<f32>(1.0,uv.y,-uv.x); }
    if face==1u { return vec3<f32>(-1.0,uv.y,uv.x); }
    if face==2u { return vec3<f32>(uv.x,1.0,-uv.y); }
    if face==3u { return vec3<f32>(uv.x,-1.0,uv.y); }
    if face==4u { return vec3<f32>(uv.x,uv.y,1.0); }
    return vec3<f32>(-uv.x,uv.y,-1.0);
}
fn wet_grid(uv: vec2<f32>, resolution: u32) -> vec2<f32> {
    return clamp((uv+vec2<f32>(1.0))*0.5,vec2<f32>(0.0),vec2<f32>(1.0))*f32(resolution);
}
fn wet_grid_cell(grid: vec2<f32>, resolution: u32) -> vec2<u32> {
    return min(vec2<u32>(floor(grid)),vec2<u32>(resolution-1u));
}
fn wet_neighbor(face: u32, cell: vec2<u32>, offset: vec2<i32>, resolution: u32, edge: u32, count: u32) -> f32 {
    let next = vec2<i32>(cell)+offset;
    if all(next>=vec2<i32>(0)) && all(next<vec2<i32>(i32(resolution))) {
        return wet_cell(face,vec2<u32>(next),edge,count);
    }
    // Select the adjacent face using the actual out-of-range cell center.
    // Project the exact seam crossing onto that face to retain the matching
    // tangential cell center. For the power-of-two frost grid this avoids
    // f32 division placing the first/last corner cell one row too far along.
    let outside = (vec2<f32>(next)+vec2<f32>(0.5))*(2.0/f32(resolution))-vec2<f32>(1.0);
    let adjacent = wet_face(wet_direction(face,outside));
    let crossing = wet_direction(face,clamp(outside,vec2<f32>(-1.0),vec2<f32>(1.0)));
    let other = wet_grid_cell(wet_grid(wet_uv(adjacent,crossing),resolution),resolution);
    return wet_cell(adjacent,other,edge,count);
}
fn melt_wetness(p: vec3<f32>, span: f32) -> f32 {
    let wet_header = wet_bytes(0u,0u);
    if wet_header.y==0u || wet_header.y>64u || wet_header.z==0u || wet_header.z>16u || wet_header.x>18u || span>=0.25 { return 0.0; }
    let face = wet_face(p);
    let resolution = 1u << wet_header.x;
    let grid = wet_grid(wet_uv(face,p),resolution);
    let cell = wet_grid_cell(grid,resolution);
    let wet = wet_cell(face,cell,wet_header.z,wet_header.y);
    // Absolutely no interpolation outside a confirmed wet cell. Soften its
    // inside edge only against dry/unavailable neighbors, including at a cube
    // seam, not every grid line. A neighbor cannot create a wet cell itself.
    if wet<=0.0 { return 0.0; }
    let f = clamp(grid-vec2<f32>(cell),vec2<f32>(0.0),vec2<f32>(1.0));
    var soft = 1.0;
    if f.x<0.17 {
        let neighbor=wet_neighbor(face,cell,vec2<i32>(-1,0),resolution,wet_header.z,wet_header.y);
        soft=min(soft,mix(smoothstep(0.0,0.17,f.x),1.0,min(1.0,neighbor/wet)));
    } else if f.x>0.83 {
        let neighbor=wet_neighbor(face,cell,vec2<i32>(1,0),resolution,wet_header.z,wet_header.y);
        soft=min(soft,mix(smoothstep(0.0,0.17,1.0-f.x),1.0,min(1.0,neighbor/wet)));
    }
    if f.y<0.17 {
        let neighbor=wet_neighbor(face,cell,vec2<i32>(0,-1),resolution,wet_header.z,wet_header.y);
        soft=min(soft,mix(smoothstep(0.0,0.17,f.y),1.0,min(1.0,neighbor/wet)));
    } else if f.y>0.83 {
        let neighbor=wet_neighbor(face,cell,vec2<i32>(0,1),resolution,wet_header.z,wet_header.y);
        soft=min(soft,mix(smoothstep(0.0,0.17,1.0-f.y),1.0,min(1.0,neighbor/wet)));
    }
    return smoothstep(0.0,1.0,wet)*soft*(1.0-smoothstep(0.07,0.25,span));
}
// These axes rotate the large colour masses away from both the cube
// tessellation and the three projections of the small painted marks.
fn field(p: vec3<f32>) -> f32 {
    let a = sin(p + sin(p.zxy*1.67 + p.yzx*0.52));
    return 0.5 + dot(a,vec3<f32>(0.225,0.158,0.117));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var surface = in;
    surface.color = vec4<f32>(1.0);
    var input = pbr_input_from_standard_material(surface, is_front);
    let p = vec3<f32>(in.uv, in.uv_b.x);
    let q = chart * p;
    let offset = q.xy/max(1.0,q.z);
    let habitat_fade = 1.0-smoothstep(0.35,0.48,max(abs(offset.x),abs(offset.y)));
    let anchor = textureSampleLevel(habitat,lookup,offset+vec2<f32>(0.5),0.0)*habitat_fade;

    let t = vec3<f32>(dot(p,vec3<f32>(0.61,-0.74,0.28)),
        dot(p,vec3<f32>(0.76,0.40,-0.53)),dot(p,vec3<f32>(0.29,0.54,0.79)));
    // Keep procedural colour flecks from aliasing beyond their pixel footprint.
    // The projected span is in metres per pixel, independent of resolution.
    let span = max(length(dpdx(t)),length(dpdy(t)));
    let detail = 1.0-smoothstep(0.13,0.40,span);
    let fine = 1.0-smoothstep(0.05,0.18,span);
    let broad = mix(0.5,field(t*0.217),1.0-smoothstep(1.7,6.0,span));
    let mid = 1.0-smoothstep(0.38,1.9,span);
    let clumps = mix(0.5,field(t*0.96 + 1.74*broad),mid);
    let tussock = mix(0.5,field(t*4.67 + 2.1*clumps),detail);
    let fleck = mix(0.5,field(t*12.23),fine);
    let moisture = mix(0.5,field(t.zyx*0.47+2.7),1.0-smoothstep(0.84,3.8,span));
    let moss = max(smoothstep(0.06,0.66,anchor.g),smoothstep(0.40,0.81,moisture)*0.78);
    let leaves = max(smoothstep(0.01,0.68,anchor.r),smoothstep(0.61,0.86,clumps)*0.46)*(1.0-0.64*moss);
    let rock = smoothstep(0.05,0.27,-1.0-in.uv_b.y);
    let edge = 0.20+(clumps-0.5)*0.22+(tussock-0.5)*0.19+(fleck-0.5)*0.085;
    let road = smoothstep(0.008,max(0.19,edge*1.95),in.uv_b.y);
    let tracks = 1.0-smoothstep(0.041,0.20,abs(in.uv_b.y-0.46+0.08*(clumps-0.5)));
    let ridge = smoothstep(0.72,0.95,in.uv_b.y)*smoothstep(0.39,0.76,clumps);
    let gravel = 0.14+0.48*smoothstep(0.36,0.81,tussock);
    let clay = smoothstep(0.18,0.72,broad*0.65+clumps*0.35);

    // Keep an irregular bank even across large distant triangles. Redistribute
    // sediment at reed roots, without moving the clipped lake surface.
    let depth = lake_radius-length(p);
    let coverage = dot(in.color,vec4<f32>(1.0));
    // On large triangles linear interpolation can import dry grass from
    // a corner several metres inland. Below water keep the interpolated
    // mineral proportions but restore coverage from the radial depth.
    let fringe = max(coverage,smoothstep(-0.02,0.075,depth));
    let sediment = in.color * (fringe/max(0.00001,coverage));
    let bank = mix(sediment,vec4<f32>(0.04,0.04,0.26,0.66)*fringe,anchor.a*0.84)
        * (1.0+(tussock-0.5)*(1.0-fringe)*1.12);
    let land = max(0.0,1.0-dot(bank,vec4<f32>(1.0)));
    let dry = land*(1.0-rock);
    let grass = dry*(1.0-road);
    let plants = vec3<f32>((1.0-leaves)*(1.0-moss),leaves,(1.0-leaves)*moss);
    let dirt = vec3<f32>((1.0-gravel)*(1.0-clay),(1.0-gravel)*clay,gravel);
    let w = Cover(plants*grass,dirt*(dry*road),land*rock,bank);

    // Derivatives stay outside divergent sampling. Smooth directional weights
    // are independent of chunk identity, camera up and the pole convention.
    let a = footprint(p.yz);
    let b = footprint(p.zx);
    let c = footprint(p.xy);
    let bias = smoothstep(vec3<f32>(0.37),vec3<f32>(0.9),abs(normalize(p)));
    let power = bias*bias*bias*bias;
    // Redistribute sub-UNORM contributions continuously before sampling.
    // Even near a cube corner the strongest axis still has >= 1/3 weight.
    let raw = power*power / dot(power,power);
    let cut = max(vec3<f32>(0.0), raw-vec3<f32>(1.0/255.0));
    let axis = cut / dot(cut,vec3<f32>(1.0));
    let view = axis*detail;
    let sample = pigment(a,w,view.x) + pigment(b,w,view.y) + pigment(c,w,view.z)
        + dry_grain(a,span,axis.x*dry) + dry_grain(b,span,axis.y*dry) + dry_grain(c,span,axis.z*dry)
        + vec4<f32>(0.502,0.502,0.502,0.83)*(1.0-detail);
    // Compensate for variance lost by blending several independent projections.
    let contrast = 1.17 * inverseSqrt(dot(axis,axis));
    let paint = vec4<f32>(vec3<f32>(0.502)+(sample.rgb-vec3<f32>(0.502))*contrast,sample.a);
    let meadow = mix(vec3<f32>(0.058,0.125,0.031),vec3<f32>(0.257,0.388,0.083),
        smoothstep(0.17,0.89,broad*0.46+clumps*0.35+tussock*0.19));
    let green = mix(meadow,vec3<f32>(0.053,0.124,0.034),moss);
    let humus = mix(green,vec3<f32>(0.195,0.112,0.042),leaves);
    let ochre = mix(vec3<f32>(0.232,0.114,0.04),vec3<f32>(0.485,0.288,0.113),
        0.63*broad+0.37*clumps);
    let packed = mix(ochre,vec3<f32>(0.155,0.089,0.035),tracks*(0.37+0.25*moisture));
    let stones = smoothstep(0.72,0.94,fleck)*smoothstep(0.48,0.87,tussock)*0.36;
    let trail = mix(mix(packed,vec3<f32>(0.67,0.52,0.31),stones*0.57),green,ridge*0.46);
    let ground = mix(humus,trail,road)*(0.88+0.24*fleck);
    let base = mix(ground,vec3<f32>(0.28,0.25,0.19),rock)*land
        + vec3<f32>(0.258,0.234,0.207)*bank.x + vec3<f32>(0.53,0.38,0.20)*bank.y
        + vec3<f32>(0.074,0.050,0.039)*bank.z + vec3<f32>(0.105,0.085,0.032)*bank.w;
    // Static silt, minerals and organic deposits follow the actual bed.
    // No water surface displacement, extra shoreline or gameplay wetness.
    let margin = min(1.0,fringe*1.6);
    let silt = margin*(1.0-smoothstep(0.012,0.19,abs(depth+0.035*clumps)));
    let shallow = margin*smoothstep(-0.02,0.17,depth);
    let bed = mix(base,base*vec3<f32>(0.50,0.73,0.79),shallow);
    // Use the contact mask on sediment too, including the roots of reeds.
    let contact = smoothstep(0.003,0.60,anchor.b);
    let shore = bed * (1.0-(0.22+0.19*tussock)*silt-0.18*anchor.a*margin)
        * (1.0-0.40*contact);
    // Stylized soft caustic ribbons in actual shallow submerged sediment.
    // Body-space phase is the same as the existing water surface, with
    // integral harmonics for a smooth wrap. No emissive or fake water plane.
    var shallow_pigment = shore;
    let bed_weight = smoothstep(0.025,0.12,depth)*(1.0-smoothstep(0.48,1.45,depth))
        *(1.0-smoothstep(0.11,0.35,span))*margin*(1.0-0.60*contact)*water_bed.y;
    if bed_weight>0.0 {
        let phase = water_bed.x;
        let u = sin(dot(p,vec3<f32>(2.7,1.5,-1.9))+phase);
        let v = sin(dot(p,vec3<f32>(-1.6,2.1,2.9))-phase*2.0);
        let warp = sin(dot(p,vec3<f32>(1.2,-2.8,1.0))+phase);
        let ribbon = 1.0-smoothstep(0.04,0.26,abs(u+v*0.68+warp*0.32));
        shallow_pigment = shore*(1.0+bed_weight*(ribbon-0.22));
    }
    let dry_paint = colour(shallow_pigment,paint);
    // Restrained local moisture darkens the existing pigment, and the same
    // scene lighting produces its wet highlights. No water-plane/material
    // substitution, no change whatever when the visual cache is dry.
    let wet = melt_wetness(p,span)*(1.0-smoothstep(-0.04,0.03,depth));
    input.material.base_color = dry_paint;
    input.material.perceptual_roughness = paint.a;
    if wet>0.0 {
        input.material.base_color = vec4<f32>(mix(dry_paint.rgb,dry_paint.rgb*vec3<f32>(0.66,0.70,0.72),wet),dry_paint.a);
        input.material.perceptual_roughness = mix(paint.a,min(paint.a,0.43),wet);
    }
    input.N = relief(in.world_position.xyz,input.N,paint.b);
    apply_decals(&input);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(input,apply_pbr_lighting(input));
    return out;
}
