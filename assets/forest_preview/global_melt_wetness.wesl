// Exact common confirmed wet-cell mask; this is presentation-only.
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var wet_atlas: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var wet_lookup: sampler;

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
struct MeltWetOptics { wet:f32, inside_rim:f32, }
// Only the already sampled current inside edge. A dry/unknown neighbour
// cannot itself become wet or provide a new melt/runoff witness.
fn wet_rim(distance_in_cell:f32, wet:f32, neighbour:f32)->f32 {
    let lack=1.0-min(1.0,neighbour/wet);
    return lack*smoothstep(0.0,0.055,distance_in_cell)*(1.0-smoothstep(0.07,0.17,distance_in_cell));
}
fn melt_wet_optics(p:vec3<f32>,span:f32,detail:bool)->MeltWetOptics {
    let wet_header = wet_bytes(0u,0u);
    // The Rust atlas permits 16 * (u16::MAX + 1) cells per face: 2^20.
    // Each tile coordinate still fits the two stored bytes (0..65535).
    if wet_header.y==0u || wet_header.y>64u || wet_header.z==0u || wet_header.z>16u || wet_header.x>20u || wet_header.w!=0u || span>=0.25 { return MeltWetOptics(0.0,0.0); }
    let face = wet_face(p);
    let resolution = 1u << wet_header.x;
    // Match the actual CPU tile edge; otherwise even a valid exponent
    // could address tiles beyond the two-byte coordinate range.
    if wet_header.z != min(16u,resolution) { return MeltWetOptics(0.0,0.0); }
    let grid = wet_grid(wet_uv(face,p),resolution);
    let cell = wet_grid_cell(grid,resolution);
    let wet = wet_cell(face,cell,wet_header.z,wet_header.y);
    // Absolutely no interpolation outside a confirmed wet cell. Soften its
    // inside edge only against dry/unavailable neighbors, including at a cube
    // seam, not every grid line. A neighbor cannot create a wet cell itself.
    if wet<=0.0 { return MeltWetOptics(0.0,0.0); }
    let f = clamp(grid-vec2<f32>(cell),vec2<f32>(0.0),vec2<f32>(1.0));
    var soft = 1.0;
    var rim=0.0;
    if f.x<0.17 {
        let neighbor=wet_neighbor(face,cell,vec2<i32>(-1,0),resolution,wet_header.z,wet_header.y);
        soft=min(soft,mix(smoothstep(0.0,0.17,f.x),1.0,min(1.0,neighbor/wet)));
        if detail {rim=max(rim,wet_rim(f.x,wet,neighbor));}
    } else if f.x>0.83 {
        let neighbor=wet_neighbor(face,cell,vec2<i32>(1,0),resolution,wet_header.z,wet_header.y);
        soft=min(soft,mix(smoothstep(0.0,0.17,1.0-f.x),1.0,min(1.0,neighbor/wet)));
        if detail {rim=max(rim,wet_rim(1.0-f.x,wet,neighbor));}
    }
    if f.y<0.17 {
        let neighbor=wet_neighbor(face,cell,vec2<i32>(0,-1),resolution,wet_header.z,wet_header.y);
        soft=min(soft,mix(smoothstep(0.0,0.17,f.y),1.0,min(1.0,neighbor/wet)));
        if detail {rim=max(rim,wet_rim(f.y,wet,neighbor));}
    } else if f.y>0.83 {
        let neighbor=wet_neighbor(face,cell,vec2<i32>(0,1),resolution,wet_header.z,wet_header.y);
        soft=min(soft,mix(smoothstep(0.0,0.17,1.0-f.y),1.0,min(1.0,neighbor/wet)));
        if detail {rim=max(rim,wet_rim(1.0-f.y,wet,neighbor));}
    }
    // Exactly the previous published mask, including its inside-only
    // smoothing and distance fade, for every existing caller.
    let amount=smoothstep(0.0,1.0,wet)*soft*(1.0-smoothstep(0.07,0.25,span));
    if detail && rim>0.0 {
        // Conservative shortest physical cell scale on a cube-sphere chart
        // (also covers a corner). Never paint unresolved sub-pixel rims.
        let cell_min=2.0*length(p)/(3.0*f32(resolution));
        rim*=amount*(1.0-smoothstep(cell_min*0.055,cell_min*0.16,span));
    }
    return MeltWetOptics(amount,rim);
}
// All existing reflection/other callers receive the exact old scalar, with
// no extra detail computation, texture fetch or altered mask semantics.
fn melt_wetness(p:vec3<f32>,span:f32)->f32 {
    return melt_wet_optics(p,span,false).wet;
}
