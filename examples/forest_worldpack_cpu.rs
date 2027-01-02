//! Offline/headless worldpack pilot. No App, render device, save or network.
#![allow(dead_code)]
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
#[path = "../src/forest_planet/planet_size.rs"]
mod planet_size;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/worldpack.rs"]
mod worldpack;

use planet_size::{PlanetSize, PlanetSizeProfiles};
use preview_streaming_mesh::{ChunkMeshSpec, ChunkGeometry, WaterSource};
use streaming::{ChunkEdge, ChunkGrid, ChunkId, ChunkLod};
use terrain::ForestTerrain;
use worldpack::{WorldpackIdentity, WorldpackReader, bake_worldpack, verify_geometry};
use std::{collections::BTreeSet, fs::{File, OpenOptions}, io::Cursor, path::Path};

#[cfg(not(feature="shipping"))]
use worldpack::{
    bake_worldpack_with_vegetation,
    placement::{PlacementWorld,verify_vegetation},
};
const CLI_CHUNK_CAP: usize = 256;
fn err(s: &str) -> String { s.into() }
fn size_key(s: &str) -> Result<PlanetSize, String> {
    PlanetSize::from_key(s).ok_or_else(|| err("size must be small, medium or large"))
}
fn selected(profiles: &PlanetSizeProfiles, size: PlanetSize) -> Result<ForestTerrain, String> {
    profiles.get(size).with_curated_layout().terrain(worldpack::ATLAS_SEED)
}
fn grid(t: &ForestTerrain) -> Result<ChunkGrid, String> {
    Ok(WorldpackIdentity::from_terrain(t)?.grid())
}
fn parse_id(s: &str) -> Result<ChunkId, String> {
    s.parse::<u32>().map(ChunkId).map_err(|_| err("invalid chunk ID"))
}
fn specs(g: ChunkGrid, id: ChunkId) -> Result<Vec<ChunkMeshSpec>, String> {
    [
        (ChunkLod::Near, 32, [32; 4]),
        (ChunkLod::Near, 32, [8, 16, 32, 2]),
        (ChunkLod::Mid, 16, [16; 4]),
        (ChunkLod::Mid, 16, [4, 16, 8, 2]),
        (ChunkLod::Far, 8, [8; 4]),
        (ChunkLod::Far, 8, [2, 4, 8, 2]),
    ].into_iter().map(|(lod, n, edges)| {
        ChunkMeshSpec::new(id, g, lod, n, edges).map_err(str::to_owned)
    }).collect()
}

// A deterministic bounded search for a real coastline; no fake water plane.
// Test a 3x3 lattice before committing to a full page.
fn coast_probe(t: &ForestTerrain, g: ChunkGrid) -> Result<ChunkId, String> {
    let count = g.chunk_count();
    let trials = count.min(2048);
    let water = t.radius_m() + t.settings().lake_level_m;
    for i in 0..trials {
        let id = ChunkId((i * count / trials) as u32);
        let mut wet = false;
        let mut dry = false;
        for x in 0..=2 {
            for y in 0..=2 {
                let d = g.vertex_direction(id, x, y, 2).ok_or_else(|| err("invalid probe grid"))?;
                let r = t.ground_radius_m(d).ok_or_else(|| err("invalid probe height"))?;
                wet |= r < water;
                dry |= r >= water;
            }
        }
        if wet && dry { return Ok(id); }
    }
    Err(err("no actual coastline in bounded probe; choose an explicit coastal region"))
}
// Require a real consecutive wet/dry pair on the common 8 subdivision
// edge, well outside exact-endpoint tolerance. Prioritize a cube-face seam,
// then bounded deterministic same-face candidates. No fake water fixture.
fn wet_edge(t: &ForestTerrain, g: ChunkGrid, id: ChunkId, edge: ChunkEdge) -> Result<bool, String> {
    let water = t.radius_m() + t.settings().lake_level_m;
    let mut last = None;
    for k in 0..=8 {
        let q = g.edge_vertex(id, edge, k, 8).ok_or_else(|| err("invalid wet seam grid"))?;
        let height = t.ground_radius_m(q).ok_or_else(|| err("invalid wet seam support"))? - water;
        if let Some(prev) = last {
            if (prev < -1e-7 && height > 1e-7) || (prev > 1e-7 && height < -1e-7) {
                return Ok(true);
            }
        }
        last = Some(height);
    }
    Ok(false)
}
fn wet_seam_probe(t: &ForestTerrain, g: ChunkGrid) -> Result<(ChunkId, ChunkEdge), String> {
    let count = g.chunk_count();
    // At most four border edges per chunk, but only 24*side possible
    // cube face-edge segments in total.
    for i in 0..count {
        let id = ChunkId(i as u32);
        let (face, u, v) = g.cell_coords(id).ok_or_else(|| err("invalid seam chunk"))?;
        if u != 0 && v != 0 && u + 1 != g.side() && v + 1 != g.side() { continue; }
        for edge in ChunkEdge::ALL {
            let neighbor = g.neighbor(id, edge).ok_or_else(|| err("missing seam neighbor"))?;
            if g.cell_coords(neighbor).unwrap().0 != face && wet_edge(t,g,id,edge)? {
                return Ok((id,edge));
            }
        }
    }
    let trials = count.min(2048);
    for i in 0..trials {
        let id = ChunkId((i * count / trials) as u32);
        for edge in ChunkEdge::ALL {
            if wet_edge(t,g,id,edge)? { return Ok((id,edge)); }
        }
    }
    Err(err("no genuine wet/dry shared edge found; select an actual coastal seam before acceptance"))
}
struct PilotPlan { ids: Vec<ChunkId>, coast: ChunkId, wet_id: ChunkId, wet_edge: ChunkEdge }
fn pilot_plan(t: &ForestTerrain) -> Result<PilotPlan, String> {
    let g = grid(t)?;
    let seam = g.neighbor(ChunkId(0), ChunkEdge::UMin).ok_or_else(|| err("missing cube seam"))?;
    let coast = coast_probe(t, g)?;
    let (wet_id, wet_edge) = wet_seam_probe(t,g)?;
    let wet_peer = g.neighbor(wet_id,wet_edge).ok_or_else(|| err("missing wet seam partner"))?;
    let mut ids = BTreeSet::from([ChunkId(0), seam, coast,wet_id,wet_peer]);
    if g.side() == 56 && t.radius_m().to_bits() == 2000f64.to_bits() {
        // Existing measured Medium-two-shot route from road-mitigation.md.
        ids.extend([ChunkId(18185), ChunkId(18186)]);
    }
    Ok(PilotPlan { ids: ids.into_iter().collect(), coast, wet_id, wet_edge })
}
fn bounded_ids(g: ChunkGrid, t: &ForestTerrain, args: &[String]) -> Result<Vec<ChunkId>, String> {
    let ids = if args.len() == 1 && args[0] == "--pilot" { pilot_plan(t)?.ids }
    else if args.first().is_some_and(|s| s == "--region") {
        if args.len() != 6 { return Err(err("--region face u v width height")); }
        let v = args[1..].iter().map(|s| s.parse::<u32>().map_err(|_| err("invalid region integer")))
            .collect::<Result<Vec<_>, _>>()?;
        let [face,u,v0,width,height] = v[..] else { return Err(err("invalid region")); };
        let side = u32::from(g.side());
        let u1 = u.checked_add(width).ok_or_else(|| err("region overflow"))?;
        let v1 = v0.checked_add(height).ok_or_else(|| err("region overflow"))?;
        if face >= 6 || width == 0 || height == 0 || u1 > side || v1 > side
            || u64::from(width)*u64::from(height) > CLI_CHUNK_CAP as u64 {
            return Err(err("invalid or over-budget region"));
        }
        let mut ids = Vec::new();
        for y in v0..v1 {
            for x in u..u1 { ids.push(ChunkId(face * side * side + y * side + x)); }
        }
        ids
    } else {
        args.iter().map(|s| parse_id(s)).collect::<Result<Vec<_>, _>>()?
    };
    if ids.is_empty() || ids.len() > CLI_CHUNK_CAP || ids.iter().any(|id| g.cell_coords(*id).is_none())
        || ids.iter().copied().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err(err("need 1..256 unique valid chunks"));
    }
    Ok(ids)
}
fn verify_ids<R: std::io::Read + std::io::Seek>(
    r: &mut WorldpackReader<R>, t: &ForestTerrain, ids: &[ChunkId],
) -> Result<(), String> {
    let g = grid(t)?;
    for &id in ids {
        let p = r.read_chunk(id)?.ok_or_else(|| err("requested chunk missing from pack"))?;
        for spec in specs(g, id)? { verify_geometry(&p, t, spec)?; }
        println!("bit-exact terrain/water parity chunk={} all six specs crossing_count={}", id.0, p.shoreline_crossings());
    }
    Ok(())
}
fn edge_points(g: &ChunkGeometry, edge: ChunkEdge, water: bool) -> Vec<bevy::math::DVec3> {
    let ids = g.edge(edge);
    if !water {
        return ids.iter().map(|&i| g.earth.vertices[i as usize].body_position).collect();
    }
    g.water_sources.iter().zip(&g.water.vertices).filter_map(|(source,v)| {
        let on = match *source {
            WaterSource::EarthVertex(a) => ids.contains(&a),
            WaterSource::ShoreEdge {first,second} => ids.contains(&first) && ids.contains(&second),
        };
        on.then_some(v.body_position)
    }).collect()
}
fn same_points(a: &[bevy::math::DVec3], b: &[bevy::math::DVec3]) -> bool {
    a.len() == b.len() && a.iter().all(|q| b.iter().any(|p| p.distance(*q) < 1e-8))
        && b.iter().all(|q| a.iter().any(|p| p.distance(*q) < 1e-8))
}
fn verify_seam<R: std::io::Read + std::io::Seek>(
    r: &mut WorldpackReader<R>, t: &ForestTerrain, id: ChunkId,
    edge: ChunkEdge, require_crossing: bool,
) -> Result<(),String> {
    let g = grid(t)?;
    let neighbor = g.neighbor(id, edge).ok_or_else(|| err("missing neighbor"))?;
    let reciprocal = g.reciprocal_edge(id, neighbor).ok_or_else(|| err("missing reciprocal"))?;
    let a = r.read_chunk(id)?.ok_or_else(|| err("missing seam chunk"))?;
    let b = r.read_chunk(neighbor)?.ok_or_else(|| err("missing seam neighbor"))?;
    let mut ea = [32; 4];
    ea[ChunkEdge::ALL.iter().position(|&e| e == edge).unwrap()] = 8;
    let sa = ChunkMeshSpec::new(id, g, ChunkLod::Near, 32, ea).map_err(str::to_owned)?;
    let sb = ChunkMeshSpec::new(neighbor, g, ChunkLod::Far, 8, [8; 4]).map_err(str::to_owned)?;
    verify_geometry(&a,t,sa)?; verify_geometry(&b,t,sb)?;
    let a=a.geometry(sa)?; let b=b.geometry(sb)?;
    for water in [false,true] {
        if !same_points(&edge_points(&a,edge,water),&edge_points(&b,reciprocal,water)) {
            return Err(err("adjacent mixed LOD baked seam mismatch"));
        }
    }
    let shore_on_edge = |g: &ChunkGeometry, edge: ChunkEdge| {
        let ids = g.edge(edge);
        g.water_sources.iter().any(|source| match *source {
            WaterSource::ShoreEdge{first,second} => ids.contains(&first) && ids.contains(&second),
            _=>false,
        })
    };
    if require_crossing && (!shore_on_edge(&a,edge) || !shore_on_edge(&b,reciprocal)) {
        return Err(err("shared wet/dry seam did not publish actual shoreline intersections"));
    }
    let across_face=g.cell_coords(id).unwrap().0!=g.cell_coords(neighbor).unwrap().0;
    println!("mixed-LOD seam verified chunks={},{} across_face={across_face} crossing={require_crossing}", id.0,neighbor.0);
    Ok(())
}
fn memory_pilot(t: &ForestTerrain) -> Result<(), String> {
    let plan = pilot_plan(t)?;
    let mut out = Cursor::new(Vec::new());
    bake_worldpack(&mut out, t, &plan.ids)?;
    let len = out.get_ref().len();
    let mut reader = WorldpackReader::open(out, t)?;
    verify_ids(&mut reader, t, &plan.ids)?;
    if reader.read_chunk(plan.coast)?.ok_or_else(|| err("missing coastal chunk"))?.shoreline_crossings() == 0 {
        return Err(err("coastal fixture had no genuine shoreline crossings"));
    }
    verify_seam(&mut reader,t,ChunkId(0),ChunkEdge::UMin,false)?;
    verify_seam(&mut reader,t,plan.wet_id,plan.wet_edge,true)?;
    println!("offline pilot pages={} bytes={len}; no product activation",plan.ids.len());
    Ok(())
}

// Explicitly nonshipping fixture of the original layout generator. This
// doesn't construct a final station/Homebase or supply a fake save digest.
// Generate only a bounded set of requested cells, never all-planet anchors.
#[cfg(not(feature="shipping"))]
fn fixture_layout(t:&ForestTerrain)->Result<layout::ForestLayout,String>{
    let profile=planet_size::PlanetSizeProfile::from_terrain(t)?
        .ok_or_else(||err("fixture needs actual selected profile"))?;
    layout::ForestLayout::new(t,profile.layout_settings())
}
#[cfg(not(feature="shipping"))]
fn actual_vegetation_cell(
    t:&ForestTerrain,l:&layout::ForestLayout,min_rows:usize,
)->Result<ChunkId,String>{
    actual_vegetation_cell_excluding(t,l,min_rows,&[])
}
#[cfg(not(feature="shipping"))]
fn actual_vegetation_cell_excluding(
    t:&ForestTerrain,l:&layout::ForestLayout,min_rows:usize,excluded:&[ChunkId],
)->Result<ChunkId,String>{
    let count=l.coarse_cell_count();
    let trials=count.min(256);
    for i in 0..trials{
        let id=ChunkId((i*count/trials) as u32);
        if !excluded.contains(&id)&&l.vegetation_for_cell(t,layout::NodeId(id.0)).len()>=min_rows{
            return Ok(id);
        }
    }
    Err(err("no requested real vegetation cell in bounded fixture probe"))
}
#[cfg(not(feature="shipping"))]
fn fixture_verify<R:std::io::Read+std::io::Seek>(
    r:&mut WorldpackReader<R>,binding:&PlacementWorld<'_>,ids:&[ChunkId],
)->Result<(),String>{
    for &id in ids{
        let page=r.read_vegetation(id)?.ok_or_else(||err("missing requested vegetation page"))?;
        verify_vegetation(&page,binding)?;
        println!("actual admitted vegetation parity cell={} rows={}",id.0,page.anchors().len());
    }
    Ok(())
}
#[cfg(not(feature="shipping"))]
fn vegetation_pilot(t:&ForestTerrain)->Result<(),String>{
    let layout=fixture_layout(t)?;
    let id=actual_vegetation_cell(t,&layout,2)?;
    let binding=PlacementWorld::fixture(t,&layout)?;
    let mut f=Cursor::new(Vec::new());
    // Separate independent terrain/vegetation cell requests exercise the
    // real multi-section directory, not a second file format.
    bake_worldpack_with_vegetation(&mut f,&binding,&[ChunkId(0)],&[id])?;
    let len=f.get_ref().len();
    let mut r=WorldpackReader::open_with_vegetation(f,&binding)?;
    fixture_verify(&mut r,&binding,&[id])?;
    verify_ids(&mut r,t,&[ChunkId(0)])?;
    println!("offline NONSHIPPING vegetation fixture bytes={len}; no finalized Homebase or product activation");
    Ok(())
}

/// Compile once off Jan's PC. Generate exactly one original layout for this size.
#[cfg(not(feature="shipping"))]
fn road_pilot(t:&ForestTerrain)->Result<(),String>{
    use worldpack::{bake_road_fixture,road_graph::{RoadFixture,RoadLookup}};
    let layout=fixture_layout(t)?;
    let f=RoadFixture::from_layout(t,&layout)?;
    let g=grid(t)?;
    let occupied=f.occupied().collect::<BTreeSet<_>>();
    let mut vacant=(0..g.chunk_count() as u32).map(ChunkId).filter(|id|!occupied.contains(id));
    let empty=vacant.next().ok_or_else(||err("fixture needs a genuinely empty cell"))?;
    let missing=vacant.next().ok_or_else(||err("fixture needs a distinct missing cell"))?;
    let mut ids=occupied.iter().copied().collect::<Vec<_>>(); ids.push(empty);
    let mut bytes=Cursor::new(Vec::new());
    bake_road_fixture(&mut bytes,&f,&[empty],&[missing],&ids)?;
    let length=bytes.get_ref().len();
    let w2=PlacementWorld::fixture(t,&layout)?;
    if WorldpackReader::open_with_vegetation(Cursor::new(bytes.get_ref()),&w2).is_ok()
        || WorldpackReader::open(Cursor::new(bytes.get_ref()),t).is_ok() {return Err(err("domain downgrade"));}
    let mut r=WorldpackReader::open_road_fixture(bytes,&f)?;
    if r.road_chunk_ids().len()!=ids.len()
        || r.vegetation_chunk_ids().collect::<Vec<_>>()!=[missing]
        || r.chunk_ids().collect::<Vec<_>>()!=[empty]
        || r.read_roads(missing)?.is_some() || r.read_roads(ChunkId(u32::MAX)).is_ok(){
        return Err(err("wrong section range or missing/foreign cell semantics"));
    }
    let empty_page=r.read_roads(empty)?.ok_or_else(||err("empty page was lost"))?;
    if !empty_page.owned.is_empty() || !empty_page.refs.is_empty() {return Err(err("incorrect empty page"));}
    let mut owners=BTreeSet::new(); let mut refs=BTreeSet::new(); let mut seams=0;
    let bits=|v:bevy::math::DVec3|v.to_array().map(f64::to_bits);
    let support=|s:&layout::RoadSegment|[s.half_width_m,s.length_m,s.sampled_max_grade_deg,
        s.sampled_max_surface_slope_deg,s.sampled_min_elevation_m].map(f64::to_bits);
    for id in ids {
        let p=r.read_roads(id)?.ok_or_else(||err("lost selected road page"))?;
        for actual in p.owned {
            let refrow=layout.road_by_id(actual.id).ok_or_else(||err("invented road"))?;
            if !owners.insert(actual.id)||actual.from.0!=id.0||actual.from!=refrow.from||actual.to!=refrow.to
                ||actual.kind!=refrow.kind||bits(actual.start)!=bits(refrow.start)
                ||bits(actual.end)!=bits(refrow.end)||support(&actual)!=support(refrow)
                ||r.lookup_road(actual.id)?!=RoadLookup::Present(*refrow){return Err(err("road row parity"));}
            let a=g.cell_coords(id).ok_or_else(||err("foreign source node"))?.0;
            let b=g.cell_coords(ChunkId(actual.to.0)).ok_or_else(||err("foreign target node"))?.0;
            seams+=usize::from(a!=b);
        }
        for reference in p.refs {
            let refrow=layout.road_by_id(reference).ok_or_else(||err("invented reference"))?;
            if !refs.insert(reference)||refrow.to.0!=id.0{return Err(err("reference duplicated or in wrong page"));}
        }
    }
    if owners.len()!=layout.roads().len()||owners!=refs{return Err(err("road source coverage mismatch"));}
    let probe=layout.roads().first().ok_or_else(||err("no road to exercise partial owner lookup"))?;
    let mut sparse=Cursor::new(Vec::new());
    bake_road_fixture(&mut sparse,&f,&[empty],&[empty],&[ChunkId(probe.to.0)])?;
    let mut partial=WorldpackReader::open_road_fixture(sparse,&f)?;
    if partial.lookup_road(probe.id)?!=RoadLookup::MissingOwnerPage
        || !partial.read_roads(ChunkId(probe.to.0))?.ok_or_else(||err("no incoming page"))?.refs.contains(&probe.id){
        return Err(err("missing owner is not absent"));
    }
    let low=empty.0.min(missing.0); let high=empty.0.max(missing.0);
    // 'vacant' is yielded in ascending order, so the smaller owner is the explicitly present empty page.
    if r.lookup_road(layout::RoadId((u64::from(low)<<32)|u64::from(high)))?!=RoadLookup::KnownAbsent {
        return Err(err("known empty owner was reported as missing"));
    }
    println!("offline NONSHIPPING roads={} endpoint_refs={} cross_face={} selected_pages={} bytes={length}; no finalized Homebase, cap query, mesh, or runtime",owners.len(),refs.len(),seams,occupied.len()+1);
    Ok(())
}

/// Real anchors across the whole original graph; selected canonical V2 settlement
/// rows replayed bit-exactly without a second expensive layout or placement cook.
#[cfg(not(feature="shipping"))]
fn village_pilot(t:&ForestTerrain,cap:&str)->Result<(),String>{
    use worldpack::{bake_village_fixture,road_graph::{RoadFixture,VillageFixture,RoadLookup}};
    let layout=fixture_layout(t)?;
    let g=grid(t)?;
    let mut selected=layout.villages().iter().filter(|a|!a.is_homebase).map(|a|a.id).collect::<Vec<_>>();
    selected.sort_unstable();
    if cap!="all"{
        let n=cap.parse::<usize>().map_err(|_|err("village cap must be integer or all"))?;
        if n>selected.len(){return Err(err("village cap exceeds genuine ordinary village count"));}
        selected.truncate(n);
    }
    let f=VillageFixture::from_layout(t,&layout,&selected)?;
    let selected=selected.into_iter().collect::<BTreeSet<_>>();
    let actual_ids=f.village_ids().collect::<BTreeSet<_>>();
    let mut vacancy=(0..g.chunk_count() as u32).map(ChunkId).filter(|id|!actual_ids.contains(id));
    let empty=vacancy.next().ok_or_else(||err("no empty village owner cell"))?;
    let missing=vacancy.next().ok_or_else(||err("no second empty village cell"))?;
    let mut ids=actual_ids.iter().copied().collect::<Vec<_>>();ids.push(empty);
    let roads=f.road_ids().collect::<Vec<_>>();
    let mut raw=Cursor::new(Vec::new());
    bake_village_fixture(&mut raw,&f,&[empty],&[missing],&roads,&ids)?;
    let len=raw.get_ref().len();
    let w3=RoadFixture::from_layout(t,&layout)?;
    if WorldpackReader::open_road_fixture(Cursor::new(raw.get_ref()),&w3).is_ok(){
        return Err(err("V4 to V3 downgrade"));
    }
    let mut r=WorldpackReader::open_village_fixture(raw,&f)?;
    if r.village_chunk_ids().len()!=ids.len()||r.road_chunk_ids().collect::<Vec<_>>()!=roads
        ||r.vegetation_chunk_ids().collect::<Vec<_>>()!=[missing]||r.chunk_ids().collect::<Vec<_>>()!=[empty]
        ||r.read_village(ChunkId(u32::MAX)).is_ok()||r.read_village(missing)?.is_some(){
        return Err(err("village sections or foreign/missing semantics"));
    }
    let empty_page=r.read_village(empty)?.ok_or_else(||err("missing known empty owner"))?;
    if empty_page.anchor.is_some()||empty_page.composition.is_some(){return Err(err("wrong empty village semantics"));}
    f.verify(&empty_page)?;
    let (mut anchors,mut composed,mut station,mut buildings,mut plazas,mut decor,mut paths)=(0,0,0,0,0,0,0);
    let mut building_ids=BTreeSet::new();
    let mut decor_ids=BTreeSet::new();
    for &source in layout.villages(){
        let p=r.read_village(ChunkId(source.id.0))?.ok_or_else(||err("lost village source cell"))?;
        f.verify(&p)?; // byte equality includes every f64 bit (including signed zero) and all actual pose/path fields
        if p.anchor!=Some(source){return Err(err("original village anchor parity"));}
        anchors+=1; station+=usize::from(source.is_homebase);
        if p.composition.is_some()!=selected.contains(&source.id){return Err(err("wrong selected/unprepared status"));}
        if let Some(v)=p.composition{
            composed+=1;
            for x in v.buildings.buildings{
                buildings+=1;paths+=x.entry_directions.len();
                let original=layout.road_by_id(x.road).ok_or_else(||err("foreign building road"))?;
                if !building_ids.insert(x.id)||r.lookup_road(x.road)?!=RoadLookup::Present(*original){return Err(err("building identity/road parity"));}
            }
            if let Some(p)=v.plaza{
                plazas+=1;paths+=p.road_approach.len();
                let original=layout.road_by_id(p.road).ok_or_else(||err("foreign plaza road"))?;
                if r.lookup_road(p.road)?!=RoadLookup::Present(*original){return Err(err("plaza road parity"));}
            }
            for d in v.decor_anchors{
                decor+=1;if !decor_ids.insert((source.id,d.slot)){return Err(err("duplicate stable village decor identity"));}
            }
        }
    }
    if anchors!=actual_ids.len()||composed!=selected.len()||station!=1{return Err(err("village source coverage mismatch"));}
    println!("offline NONSHIPPING village anchors={anchors} composed={composed} ordinary_unprepared={} homebase_anchor_only={station} buildings={buildings} plazas={plazas} decor={decor} path_points={paths} bytes={len}; no finalized station or product activation",anchors-composed-station);
    Ok(())
}

/// Complete planning source rows; one actual layout and one composition per
/// original village, including the historical home-site layout. Not a station.
#[cfg(not(feature="shipping"))]
fn snapshot_pilot(t:&ForestTerrain)->Result<(),String>{
    use worldpack::{bake_layout_snapshot,road_graph::SnapshotFixture};
    let layout=fixture_layout(t)?;
    let f=SnapshotFixture::from_layout(t,&layout)?;
    let mut raw=Cursor::new(Vec::new());
    // Complete *layout* despite only one terrain/vegetation page each.
    bake_layout_snapshot(&mut raw,&f,&[ChunkId(0)],&[ChunkId(0)])?;
    let len=raw.get_ref().len();
    let mut r=WorldpackReader::open_layout_snapshot(Cursor::new(raw.get_ref()),&f)?;
    let result=r.read_layout_snapshot()?;
    if &result.metadata!=f.expected()||result.villages.len()!=layout.villages().len()
        ||result.roads.len()!=layout.roads().len(){return Err(err("complete snapshot count parity"));}
    for (p,a) in result.villages.iter().zip(layout.villages()){
        if p.anchor!=Some(*a)||p.composition.is_none(){return Err(err("lost original village sequence or composition"));}
        f.verify(p)?; // exact source-bit witness, including original historical home-site buildings
    }
    let bits=|v:bevy::math::DVec3|v.to_array().map(f64::to_bits);
    let support=|r:&layout::RoadSegment|[r.half_width_m,r.length_m,r.sampled_max_grade_deg,
        r.sampled_max_surface_slope_deg,r.sampled_min_elevation_m].map(f64::to_bits);
    for (a,b) in result.roads.iter().zip(layout.roads()){
        if a.id!=b.id||a.from!=b.from||a.to!=b.to||a.kind!=b.kind||bits(a.start)!=bits(b.start)
            ||bits(a.end)!=bits(b.end)||support(a)!=support(b){return Err(err("complete snapshot road parity"));}
    }
    // Real V5 file boundary mutations (without second layout cook).
    drop(r);
    let bytes=raw.into_inner();
    let dir_start=20+u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let count=u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
    let last=dir_start+(count-1)*28;
    let mut wrong=bytes.clone();wrong[last..last+4].copy_from_slice(&1u32.to_le_bytes());
    if WorldpackReader::open_layout_snapshot(Cursor::new(wrong),&f).is_ok(){return Err(err("foreign metadata key admitted"));}
    let mut wrong=bytes.clone();wrong[last+4..last+6].copy_from_slice(&4u16.to_le_bytes());
    if WorldpackReader::open_layout_snapshot(Cursor::new(wrong),&f).is_ok(){return Err(err("missing metadata admitted"));}
    let mut wrong=bytes.clone();*wrong.last_mut().unwrap()^=1;
    let mut wrong_reader=WorldpackReader::open_layout_snapshot(Cursor::new(wrong),&f)?;
    if wrong_reader.read_layout_snapshot().is_ok(){return Err(err("corrupt snapshot metadata admitted"));}
    let m=result.metadata;
    println!("offline NONSHIPPING COMPLETE PLANNING villages={} roads={} home_site={} buildings={} plazas={} decor={} path_points={} bytes={len}; historical home-site composition only, not a finalized station",m.village_order.len(),m.road_ids.len(),m.home_site.0,m.building_count,m.plaza_count,m.decor_count,m.path_points);
    Ok(())
}

fn run() -> Result<(), String> {
    let a = std::env::args().skip(1).collect::<Vec<_>>();
    if a.len() < 3 {
        return Err(err("usage: pilot <assets> <size> | bake <assets> <size> <new-output> <IDs... | --pilot | --region face u v width height> | verify <assets> <size> <pack> [IDs...] | snapshot-pilot <assets> <size> | village-pilot <assets> <size> [count|all] | road-pilot <assets> <size> | vegetation-pilot <assets> <size> | bake-vegetation-fixture <assets> <size> <new-output> <IDs... | --region face u v width height> | verify-vegetation-fixture <assets> <size> <pack> [IDs...]"));
    }
    let table = PlanetSizeProfiles::load(Path::new(&a[1]))?;
    let t = selected(&table,size_key(&a[2])?)?;
    let g = grid(&t)?;
    match a[0].as_str() {
        "pilot" if a.len() == 3 => memory_pilot(&t),
        "bake" if a.len() >= 5 => {
            let ids = bounded_ids(g,&t,&a[4..])?;
            // No overwrite, no implicitly baked full planet. An incomplete
            // output remains unopenable and must be explicitly replaced.
            let mut f = OpenOptions::new().write(true).create_new(true).open(&a[3])
                .map_err(|e|format!("{}: {e}",a[3]))?;
            bake_worldpack(&mut f,&t,&ids)?;
            f.sync_all().map_err(|e|e.to_string())?;
            println!("baked {} selected chunks {}",ids.len(),a[3]);
            Ok(())
        },
        "verify" if a.len() >= 4 => {
            let f = File::open(&a[3]).map_err(|e|format!("{}: {e}",a[3]))?;
            let mut reader = WorldpackReader::open(f,&t)?;
            let ids = if a.len() == 4 {
                if reader.chunk_ids().len() > CLI_CHUNK_CAP {return Err(err("explicit IDs required for large pack verification"));}
                reader.chunk_ids().collect()
            } else { bounded_ids(g,&t,&a[4..])? };
            verify_ids(&mut reader,&t,&ids)
        },
        #[cfg(not(feature="shipping"))]
        "snapshot-pilot" if a.len()==3=>snapshot_pilot(&t),
        #[cfg(not(feature="shipping"))]
        "village-pilot" if (3..=4).contains(&a.len())=>village_pilot(&t,a.get(3).map_or("1",String::as_str)),
        #[cfg(not(feature="shipping"))]
        "road-pilot" if a.len()==3=>road_pilot(&t),
        #[cfg(not(feature="shipping"))]
        "vegetation-pilot" if a.len()==3=>vegetation_pilot(&t),
        #[cfg(not(feature="shipping"))]
        "bake-vegetation-fixture" if a.len()>=5=>{
            let ids=bounded_ids(g,&t,&a[4..])?;
            let layout=fixture_layout(&t)?;
            let binding=PlacementWorld::fixture(&t,&layout)?;
            let mut f=OpenOptions::new().write(true).create_new(true).open(&a[3])
                .map_err(|e|format!("{}: {e}",a[3]))?;
            bake_worldpack_with_vegetation(&mut f,&binding,&ids,&ids)?;
            f.sync_all().map_err(|e|e.to_string())?;
            println!("baked NONSHIPPING fixture {} terrain and {} vegetation cells {}",ids.len(),ids.len(),a[3]);
            Ok(())
        },
        #[cfg(not(feature="shipping"))]
        "verify-vegetation-fixture" if a.len()>=4=>{
            let layout=fixture_layout(&t)?;
            let binding=PlacementWorld::fixture(&t,&layout)?;
            let f=File::open(&a[3]).map_err(|e|format!("{}: {e}",a[3]))?;
            let mut r=WorldpackReader::open_with_vegetation(f,&binding)?;
            let ids=if a.len()==4{
                if r.vegetation_chunk_ids().len()>CLI_CHUNK_CAP{return Err(err("explicit IDs required for large fixture verification"));}
                r.vegetation_chunk_ids().collect()
            }else{bounded_ids(g,&t,&a[4..])?};
            fixture_verify(&mut r,&binding,&ids)
        },
        _ => Err(err("invalid command or arguments")),
    }
}
fn main() {
    if let Err(e) = run() { eprintln!("{e}"); std::process::exit(1); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn table() -> PlanetSizeProfiles {
        PlanetSizeProfiles::from_toml(include_str!("../assets/balancing.toml")).unwrap()
    }
    #[test]
    fn worldpack_union_contains_all_supported_mixed_zipper_edges() {
        preview_streaming_mesh::worldpack_assert_union_contains_all_supported_mixed_zipper_edges();
    }
    #[test]
    fn normalized_source_stamp_is_checkout_line_ending_stable_without_trimming() {
        let hash = |s: &[u8]| worldpack::mix_normalized_source(0xcbf29ce484222325,s);
        assert_eq!(hash(b"one\ntwo\n"), hash(b"one\r\ntwo\r\n"));
        assert_eq!(hash(b"a\r\nb\nc\r\n"), hash(b"a\nb\nc\n"));
        assert_ne!(hash(b"one\ntwo\n"), hash(b"one\nchanged\n"));
        assert_ne!(hash(b"one\ntwo\n"), hash(b"one\ntwo"));
        assert_ne!(hash(b"one\ntwo\n"), hash(b"one\rtwo\n"));
        assert_ne!(hash(b"one\ntwo\n"), hash(b"one \ntwo\n"));
    }
    #[test]
    fn actual_three_curated_pilots() {
        let table=table();
        for size in PlanetSize::ALL { memory_pilot(&selected(&table,size).unwrap()).unwrap(); }
    }
    #[test]
    fn structural_validation_rejects_bad_height_origin_and_shore_even_with_checksum() {
        let t=selected(&table(),PlanetSize::Medium).unwrap();
        let id=coast_probe(&t,grid(&t).unwrap()).unwrap();
        let mut f=Cursor::new(Vec::new());
        bake_worldpack(&mut f,&t,&[id]).unwrap();
        let original=f.into_inner();
        let dir=20+u32::from_le_bytes(original[12..16].try_into().unwrap()) as usize;
        let page=u64::from_le_bytes(original[dir+8..dir+16].try_into().unwrap()) as usize;
        let repair_checksum = |raw: &mut [u8]| {
            let value=raw[page..].iter().fold(0xcbf29ce484222325u64,|h,&v|
                (h ^ u64::from(v)).wrapping_mul(0x100000001b3));
            raw[dir+20..dir+28].copy_from_slice(&value.to_le_bytes());
        };
        let reject=|mut raw: Vec<u8>| {
            repair_checksum(&mut raw);
            let mut r=WorldpackReader::open(Cursor::new(raw),&t).unwrap();
            assert!(r.read_chunk(id).is_err());
        };
        let mut raw=original.clone();
        let height=page+4+24;
        raw[height..height+8].copy_from_slice(&(t.radius_m()*10.).to_le_bytes());
        reject(raw);
        let mut raw=original.clone();
        for i in 0..3 {
            let at=page+4+i*8;
            let xyz=f64::from_le_bytes(raw[at..at+8].try_into().unwrap());
            raw[at..at+8].copy_from_slice(&(xyz*2.).to_le_bytes());
        }
        reject(raw);
        let shore_count=page+4+24+33*33*41;
        assert!(u32::from_le_bytes(original[shore_count..shore_count+4].try_into().unwrap())>0);
        let mut raw=original.clone();
        let uv=shore_count+4+4+24;
        let before=f32::from_le_bytes(raw[uv..uv+4].try_into().unwrap());
        let opposite: f32=if before<0.5{1.}else{0.};
        raw[uv..uv+4].copy_from_slice(&opposite.to_le_bytes());
        reject(raw);
        let mut raw=original;
        let direction=shore_count+4+4;
        for i in 0..3 {
            let at=direction+i*8;
            let old=f64::from_le_bytes(raw[at..at+8].try_into().unwrap());
            raw[at..at+8].copy_from_slice(&(-old).to_le_bytes());
        }
        reject(raw); // valid unit vector but far outside its actual edge arc.
    }
    #[test]
    fn deterministic_and_bounded_reader_rejects_bad_inputs() {
        let table=table();
        let t=selected(&table,PlanetSize::Medium).unwrap();
        let small=selected(&table,PlanetSize::Small).unwrap();
        let mut a=Cursor::new(Vec::new());
        let mut b=Cursor::new(Vec::new());
        let ids=[ChunkId(0),ChunkId(1)];
        bake_worldpack(&mut a,&t,&ids).unwrap();
        bake_worldpack(&mut b,&t,&[ids[1],ids[0]]).unwrap();
        assert_eq!(a.get_ref(),b.get_ref());
        let raw=a.into_inner();
        let mut r=WorldpackReader::open(Cursor::new(raw.clone()),&t).unwrap();
        assert!(r.read_chunk(ChunkId(2)).unwrap().is_none());
        assert!(r.read_chunk(ChunkId(u32::MAX)).is_err());
        assert_eq!(r.read_chunk(ids[1]).unwrap().unwrap().chunk(),ids[1]);
        assert!(WorldpackReader::open(Cursor::new(raw.clone()),&small).is_err());
        let mut corrupt=raw.clone(); *corrupt.last_mut().unwrap() ^= 1;
        let mut r=WorldpackReader::open(Cursor::new(corrupt),&t).unwrap();
        assert!(r.read_chunk(ids[1]).is_err());
        assert!(WorldpackReader::open(Cursor::new(&raw[..raw.len()-1]),&t).is_err());
        let mut trailing=raw.clone();trailing.push(0);
        assert!(WorldpackReader::open(Cursor::new(trailing),&t).is_err());
        let mut duplicate=raw.clone();
        let identity_len=u32::from_le_bytes(raw[12..16].try_into().unwrap()) as usize;
        let second=20+identity_len+28;
        duplicate[second..second+4].copy_from_slice(&ids[0].0.to_le_bytes());
        assert!(WorldpackReader::open(Cursor::new(duplicate),&t).is_err());
        assert!(bake_worldpack(&mut Cursor::new(Vec::new()),&t,&[ids[0],ids[0]]).is_err());
        assert!(bake_worldpack(&mut Cursor::new(Vec::new()),&t,&[ChunkId(u32::MAX)]).is_err());
        assert!(bake_worldpack(&mut Cursor::new(raw),&t,&ids).is_err());
        let v1=table.get(PlanetSize::Medium).terrain(42).unwrap();
        let another=table.get(PlanetSize::Medium).with_curated_layout().terrain(43).unwrap();
        assert!(WorldpackIdentity::from_terrain(&v1).is_err());
        assert!(WorldpackIdentity::from_terrain(&another).is_err());
    }
    #[cfg(not(feature="shipping"))]
    #[test]
    fn actual_bounded_vegetation_fixture_reservation_binding_and_section_roundtrip() {
        let table=table();
        let t=selected(&table,PlanetSize::Small).unwrap();
        let foreign=selected(&table,PlanetSize::Medium).unwrap();
        let mut layout=fixture_layout(&t).unwrap();
        let id=actual_vegetation_cell(&t,&layout,2).unwrap();
        let actual=layout.vegetation_for_cell(&t,layout::NodeId(id.0));
        let reserve=actual[0].id;
        let other=if id==ChunkId(0){ChunkId(1)}else{ChunkId(0)};
        let empty_id=actual_vegetation_cell_excluding(&t,&layout,1,&[id,other]).unwrap();
        let fully_reserved=layout.vegetation_for_cell(&t,layout::NodeId(empty_id.0));
        assert!(!fully_reserved.is_empty());
        let (bytes,old_source,old_page)={
            let binding=PlacementWorld::fixture(&t,&layout).unwrap();
            assert!(PlacementWorld::fixture(&foreign,&layout).is_err());
            let mut f=Cursor::new(Vec::new());
            bake_worldpack_with_vegetation(&mut f,&binding,&[other],&[id]).unwrap();
            let raw=f.into_inner();
            assert!(WorldpackReader::open(Cursor::new(raw.clone()),&t).is_err());
            let mut r=WorldpackReader::open_with_vegetation(Cursor::new(raw.clone()),&binding).unwrap();
            assert_eq!(r.chunk_ids().collect::<Vec<_>>(),vec![other]);
            assert_eq!(r.vegetation_chunk_ids().collect::<Vec<_>>(),vec![id]);
            assert!(r.read_chunk(id).unwrap().is_none());
            assert!(r.read_vegetation(other).unwrap().is_none());
            assert!(r.read_vegetation(ChunkId(u32::MAX)).is_err());
            let page=r.read_vegetation(id).unwrap().unwrap();
            verify_vegetation(&page,&binding).unwrap();
            assert_eq!(page.anchors(),actual.as_slice());
            assert_eq!(page.source_key(),binding.source_key());
            let independent=PlacementWorld::fixture(&t,&layout).unwrap();
            assert_eq!(page.source_key(),independent.source_key());
            let cache=std::collections::HashMap::from([((page.source_key(),id),1)]);
            assert_eq!(cache.get(&(independent.source_key(),id)),Some(&1));
            assert!(bake_worldpack_with_vegetation(&mut Cursor::new(Vec::new()),&binding,&[other],&[id,id]).is_err());
            assert!(bake_worldpack_with_vegetation(&mut Cursor::new(Vec::new()),&binding,&[other],&[ChunkId(u32::MAX)]).is_err());
            assert!(bake_worldpack_with_vegetation(&mut Cursor::new(Vec::new()),&binding,&[other],&[]).is_err());
            let mut a=Cursor::new(Vec::new());
            let mut b=Cursor::new(Vec::new());
            bake_worldpack_with_vegetation(&mut a,&binding,&[id,other],&[id,other]).unwrap();
            bake_worldpack_with_vegetation(&mut b,&binding,&[other,id],&[other,id]).unwrap();
            assert_eq!(a.get_ref(),b.get_ref());
            let mut duplicate=a.into_inner();
            let first=20+u32::from_le_bytes(duplicate[12..16].try_into().unwrap()) as usize+2*28;
            let first_id=duplicate[first..first+4].to_vec();
            duplicate[first+28..first+32].copy_from_slice(&first_id);
            assert!(WorldpackReader::open_with_vegetation(Cursor::new(duplicate),&binding).is_err());
            let mut v1=Cursor::new(Vec::new());
            bake_worldpack(&mut v1,&t,&[other]).unwrap();
            assert!(WorldpackReader::open_with_vegetation(Cursor::new(v1.get_ref()),&binding).is_err());
            let mut v1=WorldpackReader::open(v1,&t).unwrap();
            assert!(v1.read_vegetation(id).is_err());
            (raw,page.source_key(),page)
        };
        // Explicit fixture reservation of one real slot in the first cell
        // and ALL actual admitted slots in another. This proves positive
        // empty-present semantics without claiming an accepted Homebase plan.
        let mut exclusions=BTreeSet::from([reserve]);
        exclusions.extend(fully_reserved.iter().map(|row|row.id));
        layout.set_normal_homebase_exclusions(exclusions).unwrap();
        let binding=PlacementWorld::fixture(&t,&layout).unwrap();
        assert_ne!(old_source,binding.source_key());
        assert!(verify_vegetation(&old_page,&binding).is_err());
        assert!(WorldpackReader::open_with_vegetation(Cursor::new(bytes),&binding).is_err());
        let mut f=Cursor::new(Vec::new());
        bake_worldpack_with_vegetation(&mut f,&binding,&[other],&[id,empty_id]).unwrap();
        let mut r=WorldpackReader::open_with_vegetation(f,&binding).unwrap();
        let page=r.read_vegetation(id).unwrap().unwrap();
        verify_vegetation(&page,&binding).unwrap();
        let expected=actual.into_iter().filter(|row| row.id!=reserve).collect::<Vec<_>>();
        assert_eq!(page.anchors(),expected.as_slice());
        assert!(!page.anchors().iter().any(|row|row.id==reserve));
        let empty=r.read_vegetation(empty_id).unwrap().expect("explicit admitted empty page");
        assert_eq!(empty.source_key(),binding.source_key());
        assert_eq!(empty.chunk(),empty_id);
        assert!(empty.anchors().is_empty());
        verify_vegetation(&empty,&binding).unwrap();
        assert!(r.read_vegetation(other).unwrap().is_none());
    }

    #[cfg(not(feature="shipping"))]
    #[test]
    fn vegetation_reader_rejects_bad_record_shapes_even_with_recomputed_checksum() {
        let t=selected(&table(),PlanetSize::Small).unwrap();
        let layout=fixture_layout(&t).unwrap();
        let id=actual_vegetation_cell(&t,&layout,2).unwrap();
        let binding=PlacementWorld::fixture(&t,&layout).unwrap();
        let mut f=Cursor::new(Vec::new());
        bake_worldpack_with_vegetation(&mut f,&binding,&[id],&[id]).unwrap();
        let bytes=f.into_inner();
        let dir=20+u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize+28;
        let page=u64::from_le_bytes(bytes[dir+8..dir+16].try_into().unwrap()) as usize;
        assert!(u16::from_le_bytes(bytes[page+6..page+8].try_into().unwrap())>=2);
        let reject=|mut raw:Vec<u8>|{
            let value=raw[page..].iter().fold(0xcbf29ce484222325u64,|h,&v|
                (h ^ u64::from(v)).wrapping_mul(0x100000001b3));
            raw[dir+20..dir+28].copy_from_slice(&value.to_le_bytes());
            let mut reader=WorldpackReader::open_with_vegetation(Cursor::new(raw),&binding).unwrap();
            assert!(reader.read_vegetation(id).is_err());
        };
        let row=page+8;
        let mut raw=bytes.clone();
        let first=raw[row..row+8].to_vec();
        raw[row+73..row+73+8].copy_from_slice(&first);
        reject(raw); // duplicate stable ID
        let mut raw=bytes.clone();
        raw[row..row+8].copy_from_slice(&((u64::from(id.0)<<16)|u64::from(u16::MAX)).to_le_bytes());
        reject(raw); // invalid slot number
        let mut raw=bytes.clone(); raw[page+6..page+8].copy_from_slice(&u16::MAX.to_le_bytes());
        reject(raw);
        let mut raw=bytes.clone(); raw[row+56]=255; reject(raw); // kind
        let mut raw=bytes.clone(); raw[row+57..row+65].copy_from_slice(&f64::NAN.to_bits().to_le_bytes());
        reject(raw); // yaw
        let mut raw=bytes.clone(); raw[row+65..row+73].copy_from_slice(&5f64.to_bits().to_le_bytes());
        reject(raw); // scale
        let mut raw=bytes.clone();
        let sibling_position=raw[row+73+8..row+73+56].to_vec();
        raw[row+8..row+56].copy_from_slice(&sibling_position);
        reject(raw); // correct cell, wrong stable sub-slot
        let mut raw=bytes.clone();
        let foreign=ChunkId((id.0+1)%(layout.coarse_cell_count() as u32));
        raw[page..page+4].copy_from_slice(&foreign.0.to_le_bytes());
        reject(raw);
        let mut raw=bytes.clone();
        for i in 0..3{
            let at=row+8+24+8*i;
            let position=f64::from_le_bytes(raw[at..at+8].try_into().unwrap());
            raw[at..at+8].copy_from_slice(&(position*2.).to_le_bytes());
        }
        reject(raw); // radial support outside frozen terrain envelope
        let mut raw=bytes.clone(); *raw.last_mut().unwrap()^=1;
        let mut r=WorldpackReader::open_with_vegetation(Cursor::new(raw),&binding).unwrap();
        assert!(r.read_vegetation(id).is_err());
        assert!(WorldpackReader::open_with_vegetation(Cursor::new(&bytes[..bytes.len()-1]),&binding).is_err());
        let mut raw=bytes; raw[dir+4..dir+6].copy_from_slice(&3u16.to_le_bytes());
        assert!(WorldpackReader::open_with_vegetation(Cursor::new(raw),&binding).is_err());
    }

    #[cfg(not(feature="shipping"))]
    #[test]
    #[ignore="explicit real Homebase planning CPU witness; run on the acceptance machine"]
    fn planning_only_homebase_cannot_mint_finalized_vegetation_binding() {
        let t=selected(&table(),PlanetSize::Medium).unwrap();
        let layout=fixture_layout(&t).unwrap();
        let home=*layout.villages().iter().find(|v|v.is_homebase).unwrap();
        let endpoint=layout.roads().iter().find_map(|r|if r.from==home.node{Some(r.end)}
            else if r.to==home.node{Some(r.start)}else{None}).unwrap();
        let tangent=|d:bevy::math::DVec3,up:bevy::math::DVec3|
            (d-up*d.dot(up)).try_normalize().unwrap_or_else(||up.cross(bevy::math::DVec3::X)
                .try_normalize().unwrap_or(bevy::math::DVec3::Z));
        let heading=tangent(endpoint,home.direction);
        let angle=10./t.radius_m();
        let start=(home.direction*angle.cos()+tangent(heading,home.direction)*angle.sin()).normalize();
        let plan=preview_world_support::NormalHomebasePlan::probe_unvegetated_plot(&layout,&t,start).unwrap();
        assert!(!plan.matches_spawn(&t,&layout,start));
        assert!(PlacementWorld::from_finalized(&t,&layout,&plan,start,|_,_|{
            panic!("a planning-only Homebase must be rejected before requesting any canonical digest")
        }).is_err());
    }

}
