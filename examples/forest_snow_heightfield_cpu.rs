//! Independent CPU gate for the optical heightfield pilot. Actual compact
//! FrostSurface + real neighboring spherical Earth chunks, not a mock mask.
#[path="../src/forest_planet/terrain.rs"] mod terrain;
#[path="../src/forest_planet/thaw.rs"] mod thaw;
#[path="../src/forest_planet/streaming.rs"] mod streaming;
#[path="../src/forest_planet/preview_streaming_mesh.rs"] mod preview_streaming_mesh;
#[path="../src/forest_planet/global_snow_heightfield.rs"] mod global_snow_heightfield;
#[path="support/forest_snow_heightfield_proof.rs"] mod proof;

fn main(){ if let Err(e)=run(){eprintln!("SNOW_HEIGHTFIELD_CPU_FAIL {e}");std::process::exit(1);} }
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
