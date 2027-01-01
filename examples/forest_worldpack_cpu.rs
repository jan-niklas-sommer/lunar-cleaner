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
#[path = "../src/forest_planet/worldpack.rs"]
mod worldpack;

use planet_size::{PlanetSize, PlanetSizeProfiles};
use preview_streaming_mesh::{ChunkMeshSpec, ChunkGeometry, WaterSource};
use streaming::{ChunkEdge, ChunkGrid, ChunkId, ChunkLod};
use terrain::ForestTerrain;
use worldpack::{WorldpackIdentity, WorldpackReader, bake_worldpack, verify_geometry};
use std::{collections::BTreeSet, fs::{File, OpenOptions}, io::Cursor, path::Path};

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
fn run() -> Result<(), String> {
    let a = std::env::args().skip(1).collect::<Vec<_>>();
    if a.len() < 3 {
        return Err(err("usage: pilot <assets> <size> | bake <assets> <size> <new-output> <IDs... | --pilot | --region face u v width height> | verify <assets> <size> <pack> [IDs...]"));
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
}
