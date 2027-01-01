//! Independent real compact Frost/Earth fixture for the opt-in heightfield pilot.
//! No scene, payout, network, or gameplay authority is manufactured by this fixture.
use crate::{global_snow_heightfield::SnowHeightfieldPage,preview_streaming_mesh::{build_chunk_mesh,ChunkGeometry,ChunkMeshSpec,LocalFrame},streaming::{ChunkEdge,ChunkGrid,ChunkLod},terrain::ForestTerrain,thaw::{CompactFrostLimits,CompactFrostSnapshot,FrostFace,FrostSurface,ThawDelta,FINE_FACE_RESOLUTION}};
use bevy::math::DVec3;

pub const RADIUS_M:f64=2000.;
pub const BUDGET_M2:f64=800.;

pub const GRID_SIDE:u16=56;
pub const MAX_PAIR_BYTES:usize=64*1024*1024;

pub struct Fixture{
    pub terrain:ForestTerrain,pub frost:FrostSurface,pub geometries:[ChunkGeometry;2],
    pub frame:LocalFrame,pub center:DVec3,pub edges:[ChunkEdge;2],
}
/// Use the actual reference sphere, true Earth tessellation and real compact
/// canonical mask. Find a dry seam midpoint by real terrain sampling, never
/// create a synthetic flat patch or set frost bytes directly.
pub fn fixture()->Result<Fixture,String>{
    let terrain=ForestTerrain::new(42,RADIUS_M).map_err(|e|e.to_string())?;
    let frost=FrostSurface::new_compact(RADIUS_M,FINE_FACE_RESOLUTION)?;
    let grid=ChunkGrid::new(GRID_SIDE).map_err(str::to_owned)?;
    // X/negative-Z chart seam at the midpoint of two actual matching chunks.
    let center=(0..GRID_SIDE).map(|i|FrostFace::PosX.direction(1.,2.*(f64::from(i)+0.5)/f64::from(GRID_SIDE)-1.))
        .find(|&d|{
            let side=DVec3::new(1.,0.,1.);
            [d,(d+side*0.003).normalize(),(d-side*0.003).normalize()].into_iter()
                .all(|v|terrain.sample(v).is_some_and(|s|s.water_surface_radius_m.is_none()))
        }).ok_or("no actual dry two-face seam fixture")?;
    let a=grid.cell_for(center).ok_or("no actual first seam chunk")?;
    let b=grid.neighbor(a,ChunkEdge::VMin).ok_or("no adjacent seam chunk")?;
    if grid.cell_coords(a).unwrap().0==grid.cell_coords(b).unwrap().0{return Err("fixture did not cross a real cube-face seam".into());}
    let e=ChunkEdge::ALL.into_iter().find(|&edge|grid.neighbor(b,edge)==Some(a)).ok_or("nonreciprocal face seam")?;
    let spec=|id|ChunkMeshSpec::new(id,grid,ChunkLod::Near,32,[32;4]).map_err(str::to_owned);
    let ga=build_chunk_mesh(&terrain,grid,spec(a)?).map_err(str::to_owned)?;
    let gb=build_chunk_mesh(&terrain,grid,spec(b)?).map_err(str::to_owned)?;
    let origin=terrain.ground_position(center).ok_or("no actual seam ground")?;
    let frame=LocalFrame::from_radial(origin,center).map_err(str::to_owned)?;
    Ok(Fixture{terrain,frost,geometries:[ga,gb],frame,center,edges:[ChunkEdge::VMin,e]})
}
impl Fixture{
    /// A bounded exact compact representation, never the legacy expanding snapshot.
    pub fn canonical_snapshot(&self)->Result<CompactFrostSnapshot,String>{
        self.frost.compact_snapshot(CompactFrostLimits{clear_runs:400_000,mixed_tiles:400_000,mixed_bytes:400_000*256})
    }
    pub fn pages(&self,revision:u64)->Result<[SnowHeightfieldPage;2],String>{
        let before=self.canonical_snapshot()?;
        let a=SnowHeightfieldPage::build_full_chunk(&self.geometries[0],&self.frost,revision)?;
        let b=SnowHeightfieldPage::build_full_chunk(&self.geometries[1],&self.frost,revision)?;
        if self.canonical_snapshot()?!=before{return Err("render projection changed canonical frost".into());}
        if a.texels.len()+b.texels.len()>MAX_PAIR_BYTES{return Err("actual two-page transfer exceeds 64MiB".into());}
        if !a.seam_matches(&b,self.edges[0],self.edges[1]){return Err("actual reciprocal cube-face edge page contract failed".into());}
        Ok([a,b])
    }
    pub fn thaw(&mut self)->Result<ThawDelta,String>{
        // Exact catalog f32 radius, as used in the real configured whole-cap regression.
        let radius=f64::from((BUDGET_M2/std::f64::consts::PI).sqrt() as f32);
        let delta=self.frost.apply_budgeted_disc(self.center,radius,BUDGET_M2)?;
        if !(delta.newly_thawed_m2.is_finite()&&delta.newly_thawed_m2>799.&&delta.newly_thawed_m2<=BUDGET_M2+1e-6&&delta.changed_cells>0){
            return Err(format!("actual canonical brush did not attain 800m² budget: area={} cells={} tiles={}",delta.newly_thawed_m2,delta.changed_cells,delta.changed_tiles.len()));
        }
        Ok(delta)
    }
}
#[derive(Default,Debug)]
pub struct PageEvidence{pub zero:u64,pub thin:u64,pub full:u64,pub tile_boundary:u64,pub zero_positive_neighbors:u64,pub exact_samples:u64}
/// Independent exact samples and exhaustive texture neighbor count, including
/// actual neighboring cells on a canonical storage tile boundary. Samples do
/// not mutate the source. Gutter verification uses the owner's mapping plus
/// independently reads the canonical cell scalar.
pub fn check_page(page:&SnowHeightfieldPage,frost:&FrostSurface)->Result<PageEvidence,String>{
    let [w,h]=page.rect.texture_dimensions();
    if w<3||h<3||page.texels.len()!=w as usize*h as usize||w>8192||h>8192{return Err("invalid actual page dimensions".into());}
    let mut ev=PageEvidence::default();let edge=frost.tile_edge();
    let verify=|x:u32,y:u32|->Result<_,String>{
        let cell=page.cell_at_texel(x,y).ok_or("missing mapped texel")?;
        let v=frost.frost_cell(cell).ok_or("invalid canonical texel cell")?;
        if page.exact_texel(x,y)!=Some(v)||page.texels[(y*w+x) as usize]!=v{return Err(format!("canonical mismatch at gutter/core texel {x},{y} {cell:?}"));}
        Ok(cell)
    };
    for y in 0..h{for x in 0..w{
        let v=page.texels[(y*w+x) as usize];
        if x>0&&x+1<w&&y>0&&y+1<h{match v{0=>ev.zero+=1,255=>ev.full+=1,_=>ev.thin+=1};}
        // deterministic exact samples at all texture gutters and a regular
        // core lattice; no sparse-only inference at the critical edge.
        if x==0||y==0||x+1==w||y+1==h||(x%127==1&&y%127==1){verify(x,y)?;ev.exact_samples+=1;}
        if x==0||y==0||x+1==w||y+1==h{continue;}
        for (nx,ny) in [(x+1,y),(x,y+1)]{
            if nx+1>=w||ny+1>=h{continue;}
            let other=page.texels[(ny*w+nx) as usize];
            if (v==0)==(other==0){continue;}
            let a=verify(x,y)?;let b=verify(nx,ny)?;ev.exact_samples+=2;ev.zero_positive_neighbors+=1;
            if a.face==b.face&&(a.x/edge!=b.x/edge||a.y/edge!=b.y/edge){ev.tile_boundary+=1;}
        }
    }}
    Ok(ev)
}
