//! Independent CPU gate for the optical heightfield pilot. Actual compact
//! FrostSurface + real neighboring spherical Earth chunks, not a mock mask.
#[path="../src/forest_planet/terrain.rs"] mod terrain;
#[path="../src/forest_planet/thaw.rs"] mod thaw;
#[path="../src/forest_planet/streaming.rs"] mod streaming;
#[path="../src/forest_planet/preview_streaming_mesh.rs"] mod preview_streaming_mesh;
#[path="../src/forest_planet/global_snow_heightfield.rs"] mod global_snow_heightfield;
#[path="support/forest_snow_heightfield_proof.rs"] mod proof;

fn main(){
    let mode=std::env::args().nth(1);
    let result=match mode.as_deref(){
        None=>run(),
        Some("--simple-edge-bench")=>simple_edge_benchmark(),
        Some(other)=>Err(format!("unknown CPU proof mode {other}")),
    };
    if let Err(e)=result{eprintln!("SNOW_HEIGHTFIELD_CPU_FAIL {e}");std::process::exit(1);}
}
fn run()->Result<(),String>{
    let mut f=proof::fixture()?;
    let mut cold=f.pages(1)?;
    if cold.iter().any(|p|p.texels.iter().any(|v|*v!=255)){return Err("cold real canonical pages not uniform full frost".into());}
    let initial_meshes=[cold[0].mesh.clone(),cold[1].mesh.clone()];
    let cold_bytes=cold.iter().map(|p|p.texels.len()).sum::<usize>();
    let delta=f.thaw()?;let confirmed=f.canonical_snapshot()?;
    let dirty=delta.changed_tiles.iter().map(|t|t.key).collect::<Vec<_>>();
    let mut upload_bytes=0usize;let mut upload_blocks=0usize;
    for (i,page) in cold.iter_mut().enumerate(){
        let uploads=page.refresh_dirty_tiles(&f.frost,&dirty,2)?;upload_blocks+=uploads.len();
        let [w,h]=page.rect.texture_dimensions();let mut blocks=std::collections::BTreeSet::new();
        for r in uploads{if r.width==0||r.height==0||r.x+r.width>w||r.y+r.height>h||r.width>256||r.height>256||!blocks.insert((r.x,r.y)){return Err("invalid bounded unique incremental texture upload block".into());}upload_bytes+=(r.width as usize)*(r.height as usize);}
        let rebuilt=global_snow_heightfield::SnowHeightfieldPage::build_full_chunk(&f.geometries[i],&f.frost,2)?;
        if page.texels!=rebuilt.texels||page.mesh!=rebuilt.mesh{return Err("incremental dirty projection differs from full real canonical rebuild".into());}
        if page.refresh_dirty_tiles(&f.frost,&[],2).is_ok(){return Err("stale texture revision accepted".into());}
    }
    if upload_blocks==0||upload_bytes==0||upload_bytes>cold_bytes{return Err("incremental proof exceeded actual fixed pair upload bound".into());}
    let hot=cold;
    if !hot[0].seam_matches(&hot[1],f.edges[0],f.edges[1]){return Err("incremental actual cube seam pair mismatch".into());}
    let a=proof::check_page(&hot[0],&f.frost)?;let b=proof::check_page(&hot[1],&f.frost)?;
    if hot[0].mesh!=initial_meshes[0]||hot[1].mesh!=initial_meshes[1]{return Err("fixed heightfield render geometry changed on actual thaw revision".into());}
    if hot.iter().map(|p|p.texels.len()).sum::<usize>()!=cold_bytes{return Err("fixed page upload size changed on revision".into());}
    if hot.iter().any(|p|p.revision!=2)||f.canonical_snapshot()?!=confirmed{return Err("projection revision or canonical authority mismatch".into());}
    if a.zero==0||b.zero==0||a.full==0||b.full==0||a.thin+b.thin==0||a.tile_boundary+b.tile_boundary==0||a.zero_positive_neighbors+b.zero_positive_neighbors==0{
        return Err(format!("fixture failed real mixed seam/tile coverage: {a:?} {b:?}"));
    }
    println!("SNOW_HEIGHTFIELD_CPU_RESULT pass=true actual_area_m2={} changed_cells={} pair_bytes={} incremental_upload_bytes={} upload_blocks={} fixed_triangles={} zero={} thin={} mixed_neighbors={} tile_boundary={} exact_samples={} cube_face_seam=true canonical_unchanged=true visual_proof=false",delta.newly_thawed_m2,delta.changed_cells,cold_bytes,upload_bytes,upload_blocks,hot.iter().map(|p|p.mesh.triangle_count()).sum::<usize>(),a.zero+b.zero,a.thin+b.thin,a.zero_positive_neighbors+b.zero_positive_neighbors,a.tile_boundary+b.tile_boundary,a.exact_samples+b.exact_samples);
    Ok(())
}
#[cfg(test)] mod tests{#[test] fn actual_compact_two_face_800m2(){super::run().unwrap();}}

/// Separate CPU speed/coverage gate: deliberately not a gameplay or visual proof.
/// Same actual Earth and canonical compact frost pages; timing excludes all
/// parity scans, fixture construction, canonical mutation, and logging.
fn simple_edge_benchmark() -> Result<(), String> {
    use bevy::math::DVec3;
    use global_snow_heightfield::{MAX_SNOW_CONTOUR_WALL_RECORDS, SnowHeightfieldPage};
    use std::{collections::BTreeSet, time::Instant};
    type Edge = ([u32; 2], [u32; 2]);
    const RUNS: usize = 3;
    fn signs(page: &SnowHeightfieldPage, edge: Edge) -> Result<(), String> {
        let (p, z) = edge;
        let pc = page.cell_at_texel(p[0], p[1]);
        let zc = page.cell_at_texel(z[0], z[1]);
        if pc.is_none()
            || zc.is_none()
            || pc == zc
            || !page.exact_texel(p[0], p[1]).is_some_and(|v| v > 0)
            || page.exact_texel(z[0], z[1]) != Some(0)
            || p[0].abs_diff(z[0]) + p[1].abs_diff(z[1]) != 1
        {
            return Err(format!("noncanonical contour pair {edge:?}"));
        }
        Ok(())
    }
    let mut f = proof::fixture()?;
    let origin = f.center;
    let tangent = (DVec3::Y - origin * origin.y).normalize();
    let radius = f64::from((proof::BUDGET_M2 / std::f64::consts::PI).sqrt() as f32);
    let cases: [(&str, &[f64]); 4] = [
        ("cold", &[]),
        ("single_800m2", &[0.]),
        ("overlapping_circles", &[radius * 0.65]),
        (
            "expanded_plateau",
            &[-radius * 0.65, -radius * 1.3, radius * 1.3],
        ),
    ];
    let mut total_area = 0.;
    let mut total_cells = 0u64;
    let mut mesh_reference = None;
    for (case, (name, offsets)) in cases.into_iter().enumerate() {
        let mut changed_tiles = BTreeSet::new();
        for &offset in offsets {
            let center = (origin + tangent * (offset / proof::RADIUS_M)).normalize();
            let delta = f
                .frost
                .apply_budgeted_disc(center, radius, proof::BUDGET_M2)?;
            if !delta.newly_thawed_m2.is_finite()
                || delta.newly_thawed_m2 <= 0.
                || delta.changed_cells == 0
            {
                return Err(format!("{name} no actual canonical thaw"));
            }
            total_area += delta.newly_thawed_m2;
            total_cells += u64::from(delta.changed_cells);
            changed_tiles.extend(delta.changed_tiles.iter().map(|t| t.key));
        }
        let before = f.canonical_snapshot()?;
        let pages = f.pages((case + 1) as u64)?;
        let meshes = [pages[0].mesh.clone(), pages[1].mesh.clone()];
        if let Some(reference) = &mesh_reference {
            if &meshes != reference {
                return Err("base mesh changed between canonical snapshots".into());
            }
        } else {
            mesh_reference = Some(meshes);
        }
        let dirty = changed_tiles.iter().copied().collect::<Vec<_>>();
        for (scope, selection) in [("full", None), ("dirty", Some(dirty.as_slice()))] {
            let mut exact_ms = Vec::new();
            let mut simple_ms = Vec::new();
            let mut records_reference = None;
            let mut edge_count = 0usize;
            let mut represented_count = 0usize;
            let mut extra_count = 0usize;
            let mut exact_records = 0usize;
            let mut simple_records = 0usize;
            for sample in 0..RUNS {
                let mut sample_counts = (0usize, 0usize, 0usize, 0usize, 0usize);
                let mut exact_elapsed = 0.;
                let mut simple_elapsed = 0.;
                for page in &pages {
                    let old =
                        || page.extract_contour_walls(selection, MAX_SNOW_CONTOUR_WALL_RECORDS);
                    let new =
                        || page.extract_simple_edges(selection, MAX_SNOW_CONTOUR_WALL_RECORDS);
                    // Alternate order to avoid always giving one implementation warmed caches.
                    let (exact, simple) = if sample % 2 == 0 {
                        let t = Instant::now();
                        let a = old()?;
                        exact_elapsed += t.elapsed().as_secs_f64() * 1000.;
                        let t = Instant::now();
                        let b = new()?;
                        simple_elapsed += t.elapsed().as_secs_f64() * 1000.;
                        (a, b)
                    } else {
                        let t = Instant::now();
                        let b = new()?;
                        simple_elapsed += t.elapsed().as_secs_f64() * 1000.;
                        let t = Instant::now();
                        let a = old()?;
                        exact_elapsed += t.elapsed().as_secs_f64() * 1000.;
                        (a, b)
                    };
                    if exact.candidate_edges != simple.candidate_edges
                        || exact.rebuilt_tiles != simple.rebuilt_tiles
                    {
                        return Err(format!(
                            "{name} canonical candidate/owner tile parity failed: exact={} simple={}",
                            exact.candidate_edges, simple.candidate_edges
                        ));
                    }
                    let mut old_edges = BTreeSet::new();
                    for r in &exact.records {
                        let edge = (r.positive_texel, r.zero_texel);
                        signs(page, edge)?;
                        if page.cell_at_texel(edge.0[0], edge.0[1]) != Some(r.positive)
                            || page.cell_at_texel(edge.1[0], edge.1[1]) != Some(r.zero)
                        {
                            return Err("exact canonical record identity changed".into());
                        }
                        old_edges.insert(edge); // original edge may split into multiple source triangles.
                    }
                    let mut new_edges = BTreeSet::new();
                    for r in &simple.records {
                        if r.length == 0
                            || r.tangent_axis > 1
                            || ![-1, 1].contains(&r.tangent_step)
                            || !r.body_a.is_finite()
                            || !r.body_b.is_finite()
                            || r.body_a == r.body_b
                            || !r.normal_a.is_finite()
                            || !r.normal_b.is_finite()
                            || r.normal_a.length_squared() < 0.5
                            || r.normal_b.length_squared() < 0.5
                        {
                            return Err(format!("{name} invalid simple run geometry/metadata"));
                        }
                        for i in 0..r.length {
                            let offset = i64::from(r.tangent_step) * i64::from(i);
                            let axis = usize::from(r.tangent_axis);
                            let shift = |mut p: [u32; 2]| -> Result<[u32; 2], String> {
                                p[axis] = u32::try_from(i64::from(p[axis]) + offset)
                                    .map_err(|_| "run texel overflow")?;
                                Ok(p)
                            };
                            let edge = (shift(r.positive_texel)?, shift(r.zero_texel)?);
                            signs(page, edge)?;
                            if !new_edges.insert(edge) {
                                return Err(format!(
                                    "{name} duplicate simple canonical edge {edge:?}"
                                ));
                            }
                        }
                    }
                    // Fractional source boundaries and seam ownership must retain
                    // exactly the same represented cell pairs, never just counts.
                    if old_edges != new_edges || new_edges.len() > simple.candidate_edges {
                        return Err(format!(
                            "{name} {scope} edge coverage differs: old={} new={} candidate={} missing={} extra={}",
                            old_edges.len(),
                            new_edges.len(),
                            simple.candidate_edges,
                            old_edges.difference(&new_edges).count(),
                            new_edges.difference(&old_edges).count()
                        ));
                    }
                    sample_counts.0 += exact.candidate_edges;
                    sample_counts.1 += old_edges.len();
                    sample_counts.2 += new_edges.len() - old_edges.len();
                    sample_counts.3 += exact.records.len();
                    sample_counts.4 += simple.records.len();
                }
                if records_reference.is_some_and(|old| old != sample_counts) {
                    return Err("nondeterministic contour counts".into());
                }
                records_reference = Some(sample_counts);
                (
                    edge_count,
                    represented_count,
                    extra_count,
                    exact_records,
                    simple_records,
                ) = sample_counts;
                exact_ms.push(exact_elapsed);
                simple_ms.push(simple_elapsed);
            }
            if f.canonical_snapshot()? != before {
                return Err("render extraction mutated canonical frost".into());
            }
            if case == 0 && edge_count != 0
                || case > 0 && scope == "full" && (represented_count == 0 || simple_records == 0)
            {
                return Err(format!("{name} invalid true contour fixture"));
            }
            exact_ms.sort_by(f64::total_cmp);
            simple_ms.sort_by(f64::total_cmp);
            println!(
                "SNOW_SIMPLE_EDGE_CPU_CASE case={name} scope={scope} samples={RUNS} cumulative_actual_area_m2={total_area:.9} cumulative_changed_cells={total_cells} changed_tiles={} pair_bytes={} fixed_triangles={} candidate_edges={edge_count} exact_supported_edges={represented_count} extra_simple_supported_edges={extra_count} exact_records={exact_records} simple_runs={simple_records} exact_ms_min={:.6} exact_ms_median={:.6} exact_ms_max={:.6} simple_ms_min={:.6} simple_ms_median={:.6} simple_ms_max={:.6} exact_sign_parity=true exact_edge_set_equal=true canonical_unchanged=true visual_proof=false",
                changed_tiles.len(),
                pages.iter().map(|p| p.texels.len()).sum::<usize>(),
                pages.iter().map(|p| p.mesh.triangle_count()).sum::<usize>(),
                exact_ms[0],
                exact_ms[1],
                exact_ms[2],
                simple_ms[0],
                simple_ms[1],
                simple_ms[2]
            );
        }
    }
    println!(
        "SNOW_SIMPLE_EDGE_CPU_RESULT pass=true cases=4 scopes=2 samples_per_case_scope={RUNS} actual_compact_cube_seam=true canonical_unchanged=true visual_proof=false gameplay_proof=false"
    );
    Ok(())
}
