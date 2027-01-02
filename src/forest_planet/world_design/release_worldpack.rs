//! One curated physical world; this module is a compiled content-verified cache,
//! not a second generator, collision surface or save/replication authority.
use super::*;
use crate::{layout::{ForestLayout,ForestLayoutSettings,NodeId,VegetationAnchor},preview_world_support::NormalHomebasePlan,
    preview_world_placements::VillageLayoutV2,streaming::ChunkId};
use serde::{Deserialize,Serialize};
use std::collections::{BTreeSet,HashMap,VecDeque};
use std::fs::File;
use std::io::Cursor;
use std::path::{Path,PathBuf};
use std::sync::{Mutex,RwLock,Weak,mpsc::{sync_channel,SyncSender}};
const HEADER:&[u8;8]=b"ALWREL01";
const MAX_PLAN:usize=32*1024*1024;
const MAX_REGION:usize=2*1024*1024;
const CAP:usize=48;
#[derive(Deserialize)] #[serde(deny_unknown_fields)]
struct Pins{version:u32,pins:Vec<Pin>}
#[derive(Serialize,Deserialize)] #[serde(deny_unknown_fields)]
pub struct Pin{pub size:String,pub os:String,pub arch:String,pub digest:String}
fn pin_for(size:&str)->Result<Option<blake3::Hash>,String>{
    let pins:Pins=toml::from_str(include_str!("../../../assets/world_design/worldpack-release.toml")).map_err(|e|e.to_string())?;
    if pins.version!=1{return Err(bad("unknown release pin version"));}
    let mut matched=pins.pins.iter().filter(|p|p.os==std::env::consts::OS&&p.arch==std::env::consts::ARCH&&p.size==size);
    let Some(p)=matched.next() else{return Ok(None);};
    if matched.next().is_some(){return Err(bad("duplicate release pin"));}
    blake3::Hash::from_hex(&p.digest).map(Some).map_err(|e|e.to_string())
}
fn authenticated(root:&Path,digest:blake3::Hash,extension:&str,limit:usize)->Result<Vec<u8>,String>{
    // File name is constructed from a typed independent hash, not file-supplied paths.
    let f=File::open(root.join(format!("{}.{}",digest.to_hex(),extension))).map_err(io_error)?;
    let len=f.metadata().map_err(io_error)?.len();
    if len==0||len>limit as u64{return Err(bad("release asset size bound"));}
    let mut v=Vec::with_capacity(len as usize);
    f.take(limit as u64+1).read_to_end(&mut v).map_err(io_error)?;
    if v.len()!=len as usize||blake3::hash(&v)!=digest{return Err(bad("release content pin mismatch"));}
    Ok(v)
}
fn take_block<'a>(b:&mut Bytes<'a>,limit:usize)->Result<&'a[u8],String>{
    let n=b.u32()? as usize;
    if n==0||n>limit||n>b.rest.len(){return Err(bad("invalid release block bound"));}
    let (x,rest)=b.rest.split_at(n);b.rest=rest;Ok(x)
}
fn block(out:&mut Vec<u8>,raw:&[u8]){put_u32(out,raw.len() as u32);out.extend_from_slice(raw);}
pub struct VerifiedPlan{
    pub layout:Option<ForestLayout>, pub raw_digest:[u8;32], pub reserved_digest:[u8;32], pub station:Vec<u8>,
    region_root:PathBuf,regions:BTreeMap<ChunkId,blake3::Hash>,compositions:BTreeMap<crate::layout::VillageId,VillageLayoutV2>,
}
pub fn load_plan(asset_root:&Path,terrain:&ForestTerrain,profile:PlanetSizeProfile)->Result<Option<VerifiedPlan>,String>{
    let w=WorldpackIdentity::from_terrain(terrain)?;
    let Some(pin)=pin_for(profile.size().key())? else{return Ok(None);};
    let root=asset_root.join("world_design").join("packs");
    let raw=authenticated(&root,pin,"plan",MAX_PLAN)?;
    decode_plan(&raw,root,terrain,profile,w).map(Some)
}
fn decode_plan(raw:&[u8],root:PathBuf,terrain:&ForestTerrain,profile:PlanetSizeProfile,w:WorldpackIdentity)->Result<VerifiedPlan,String>{
    if raw.len()>MAX_PLAN{return Err(bad("release plan size bound"));}
    let mut b=Bytes::new(raw);
    if b.take::<8>()?!=*HEADER||take_block(&mut b,4096)?!=w.bytes.as_slice(){return Err(bad("foreign release/terrain recipe"));}
    let raw_digest=b.take::<32>()?;let reserved_digest=b.take::<32>()?;
    let station=take_block(&mut b,1024*1024)?.to_vec();
    let meta=LayoutSnapshot::decode(w.grid,take_block(&mut b,1024*1024)?)?;
    let n=b.u32()? as usize;
    if n==0||n>w.grid.chunk_count(){return Err(bad("release road page bound"));}
    let mut roads=Vec::with_capacity(meta.road_ids.len());let mut refs=Vec::with_capacity(meta.road_ids.len());let mut last=None;
    for _ in 0..n{
        let id=ChunkId(b.u32()?);if last.is_some_and(|v|id<=v){return Err(bad("unordered road release"));}last=Some(id);
        let pg=RoadPage::decode(w.grid,id,take_block(&mut b,65536)?)?;
        roads.extend(pg.owned);refs.extend(pg.refs);
        if roads.len()>meta.road_ids.len()||refs.len()>meta.road_ids.len(){return Err(bad("excess release road owner/reference"));}
    }
    roads.sort_unstable_by_key(|r|r.id);refs.sort_unstable();
    if refs!=meta.road_ids{return Err(bad("incomplete release road incidence"));}
    let mut villages=Vec::with_capacity(meta.village_order.len());
    for id in &meta.village_order{
        villages.push(VillagePage::decode_mode(w.grid,ChunkId(id.0),take_block(&mut b,1024*1024)?,true)?);
    }
    meta.verify_rows(&villages,&roads)?;
    let n=b.u32()? as usize;if n>w.grid.chunk_count(){return Err(bad("release region directory bound"));}
    let mut regions=BTreeMap::new();
    for _ in 0..n{let id=ChunkId(b.u32()?);
        if w.grid.cell_coords(id).is_none()||regions.insert(id,blake3::Hash::from_bytes(b.take::<32>()?)).is_some(){return Err(bad("foreign/duplicate release region"));}}
    if !b.rest.is_empty(){return Err(bad("trailing release content"));}
    let mut anchors=Vec::with_capacity(villages.len());let mut compositions=BTreeMap::new();
    for v in villages{let a=v.anchor.ok_or_else(||bad("missing release anchor"))?;anchors.push(a);
        compositions.insert(a.id,v.composition.ok_or_else(||bad("missing release composition"))?);}
    let layout=ForestLayout::from_cooked_geometry(terrain,profile.layout_settings(),anchors,roads)?;
    Ok(VerifiedPlan{layout:Some(layout),raw_digest,reserved_digest,station,region_root:root,regions,compositions})
}
struct Region{terrain:TerrainPage,vegetation:VegetationPage,exact:HashMap<[u64;3],u16>}
impl Region{
    fn read(root:&Path,id:ChunkId,hash:blake3::Hash,world:&WorldpackIdentity,placement:&Arc<PlacementIdentity>)->Result<Self,String>{
        let raw=authenticated(root,hash,"region",MAX_REGION)?;
        let mut r=WorldpackReader::open_sections(Cursor::new(raw),world.clone(),Some(placement.clone()),None,None,None)?;
        if r.chunk_ids().len()!=1||r.vegetation_chunk_ids().len()!=1{return Err(bad("invalid release shard shape"));}
        let terrain=r.read_chunk(id)?.ok_or_else(||bad("terrain page absent"))?;
        let vegetation=r.read_vegetation(id)?.ok_or_else(||bad("vegetation page absent"))?;
        // Exact sampler INPUT bit-pattern, no nearest-neighbour replacement or
        // interpolated physical support. All off-lattice positions stay native.
        let mut exact=HashMap::with_capacity(SAMPLES);
        for j in 0..SIDE{for i in 0..SIDE{
            let d=world.grid.vertex_direction(id,i,j,SEGMENTS).ok_or_else(||bad("bad physics lattice"))?;
            exact.insert(d.to_array().map(f64::to_bits),j*SIDE+i);
        }}
        Ok(Self{terrain,vegetation,exact})
    }
}
#[derive(Default)]
struct Resident{pages:BTreeMap<ChunkId,Arc<Region>>,order:VecDeque<ChunkId>,pending:BTreeSet<ChunkId>,bad:BTreeSet<ChunkId>}
impl Resident{
    fn add(&mut self,id:ChunkId,r:Region){self.order.retain(|p|*p!=id);self.order.push_back(id);
        self.pages.insert(id,Arc::new(r));while self.pages.len()>CAP{if let Some(old)=self.order.pop_front(){self.pages.remove(&old);}else{break;}}}
}
struct Live{
    terrain:Weak<ForestTerrain>,layout_address:usize,world:WorldpackIdentity,plan:NormalHomebasePlan,
    excluded:BTreeSet<crate::layout::VegetationId>,compositions:BTreeMap<crate::layout::VillageId,VillageLayoutV2>,
    manifest:Arc<BTreeMap<ChunkId,blake3::Hash>>,cache:Arc<Mutex<Resident>>,request:SyncSender<ChunkId>,
}
static LIVE:RwLock<Option<Arc<Live>>>=RwLock::new(None);
fn live(t:&ForestTerrain)->Option<Arc<Live>>{
    let l=LIVE.try_read().ok()?.as_ref()?.clone();
    std::ptr::eq(l.terrain.upgrade()?.as_ref(),t).then_some(l)
}
impl Live{
    fn page(&self,id:ChunkId)->Option<Arc<Region>>{
        let mut c=self.cache.try_lock().ok()?;
        if let Some(p)=c.pages.get(&id).cloned(){return Some(p);}
        if !self.manifest.contains_key(&id)||c.bad.contains(&id)||c.pending.contains(&id){return None;}
        if self.request.try_send(id).is_ok(){c.pending.insert(id);}None
    }
    fn matches_layout(&self,l:&ForestLayout)->bool{
        self.layout_address==l as *const _ as usize && l.normal_homebase_exclusions()==&self.excluded
    }
}
pub fn cached_geometry(t:&ForestTerrain,spec:ChunkMeshSpec)->Option<ChunkGeometry>{
    let c=live(t)?;if spec.grid_side!=c.world.grid.side(){return None;}c.page(spec.id)?.terrain.geometry(spec).ok()
}
pub fn cached_vegetation(l:&ForestLayout,t:&ForestTerrain,id:NodeId)->Option<Vec<VegetationAnchor>>{
    let c=live(t)?;if !c.matches_layout(l){return None;}Some(c.page(ChunkId(id.0))?.vegetation.anchors().to_vec())
}
pub fn cached_village(l:&ForestLayout,t:&ForestTerrain,id:crate::layout::VillageId)->Option<VillageLayoutV2>{
    let c=live(t)?;if !c.matches_layout(l){return None;}c.compositions.get(&id).cloned()
}
pub fn cached_sample(t:&ForestTerrain,d:DVec3)->Option<TerrainSample>{
    let c=live(t)?;let id=c.world.grid.cell_for(d)?;let region=c.page(id)?;
    let ix=*region.exact.get(&d.to_array().map(f64::to_bits))?;
    let s=*region.terrain.samples.get(ix as usize)?;let direction=lattice_sample_direction(c.world.grid,id,[ix%SIDE,ix/SIDE],SEGMENTS)?;
    Some(TerrainSample{direction,elevation_m:s.elevation_m,ground_radius_m:c.world.radius_m+s.elevation_m,normal:s.normal,
        moisture:s.moisture,water:s.water,water_surface_radius_m:(s.water==WaterKind::Lake).then_some(c.world.radius_m+c.world.settings.lake_level_m)})
}
pub fn apply_installed_station(l:&mut ForestLayout,t:&ForestTerrain,start:DVec3)->Option<NormalHomebasePlan>{
    let c=live(t)?;
    if c.layout_address!=l as *const _ as usize || !l.normal_homebase_exclusions().is_empty(){return None;}
    if !c.excluded.is_empty(){l.set_normal_homebase_exclusions(c.excluded.clone()).ok()?;}
    if !c.plan.matches_spawn(t,l,start){l.discard_unpublished_normal_homebase_exclusions();return None;}Some(c.plan.clone())
}
impl VerifiedPlan{
    /// Bind on the private, still mutable layout before publishing. Any failure causes
    /// the entire candidate to be discarded and authentic generator startup to retry.
    pub fn install(mut self,t:&Arc<ForestTerrain>,layout:&mut ForestLayout,start:DVec3,
        profile:impl Fn(&ForestTerrain,&ForestLayout)->Result<[u8;32],String>)->Result<(),String>{
        if self.layout.is_some()||profile(t,layout)?!=self.raw_digest{return Err(bad("unreserved canonical layout digest differs"));}
        let plan=NormalHomebasePlan::import_selected_station(&self.station,layout,t,start)?;
        if profile(t,layout)?!=self.reserved_digest{return Err(bad("reserved canonical layout digest differs"));}
        let expected=placement::FinalizedPlacementCertificate{canonical_layout_recipe_digest:self.reserved_digest,actual_homebase_selection:plan.frozen_selection_bytes()};
        let binding=PlacementWorld::from_finalized(t,layout,&plan,start,|_,_|Ok(expected))?;
        let w=binding.world.clone();let p=binding.identity.clone();drop(binding);
        let excluded=layout.normal_homebase_exclusions().clone();
        // Preserve the established pre-reservation → validated normal session transition.
        layout.discard_unpublished_normal_homebase_exclusions();
        let root=self.region_root;let manifest=Arc::new(std::mem::take(&mut self.regions));
        let cache=Arc::new(Mutex::new(Resident::default()));
        let mut critical=BTreeSet::new();
        for pos in [start,plan.base().frame.up]{
            if let Some(id)=w.grid.cell_for(pos){critical.insert(id);if let Some(nn)=w.grid.neighbors(id){critical.extend(nn);}}
        }
        // Only a bounded initial window is loaded before play. Missing/invalid
        // shards leave canonical query paths live, never "snow-free"/empty.
        for id in critical{
            if let Some(&h)=manifest.get(&id){
                if let Ok(r)=Region::read(&root,id,h,&w,&p){cache.lock().map_err(|_|bad("page bank unavailable"))?.add(id,r);}
            }
        }
        let (tx,rx)=sync_channel::<ChunkId>(32);
        let wc=w.clone();let c=cache.clone();let m=manifest.clone();
        std::thread::Builder::new().name("atlas-page-io".into()).spawn(move||{
            while let Ok(id)=rx.recv(){
                let result=m.get(&id).ok_or_else(||bad("unknown page")).and_then(|h|Region::read(&root,id,*h,&wc,&p));
                let Ok(mut bank)=c.lock() else{break;};
                bank.pending.remove(&id);match result{Ok(r)=>bank.add(id,r),Err(_)=>{bank.bad.insert(id);}}
            }
        }).map_err(io_error)?;
        let live=Live{terrain:Arc::downgrade(t),layout_address:layout as *const _ as usize,world:w,plan,excluded,manifest,
            compositions:self.compositions,cache,request:tx};
        *LIVE.write().map_err(|_|bad("worldpack bank unavailable"))?=Some(Arc::new(live));Ok(())
    }
}
/// Offline only: generate the original selected recipe once; persist authenticated
/// content-addressed shards and a separately distributable, build-pinned plan.
#[cfg(not(feature="shipping"))]
pub fn cook(t:&ForestTerrain,profile:PlanetSizeProfile,dir:&Path,selection:CookRegion,
    identity:impl Fn(&ForestTerrain,&ForestLayout)->Result<[u8;32],String>)->Result<Pin,String>{
    std::fs::create_dir_all(dir).map_err(io_error)?;
    let w=WorldpackIdentity::from_terrain(t)?;
    let mut l=ForestLayout::new(t,profile.layout_settings())?;
    let raw_digest=identity(t,&l)?;
    let home=*l.villages().iter().find(|v|v.is_homebase).ok_or_else(||bad("cooker home absent"))?;
    let endpoint=l.roads().iter().find_map(|r|if r.from==home.node{Some(r.end)}else if r.to==home.node{Some(r.start)}else{None}).ok_or_else(||bad("cooker home road absent"))?;
    let tangent=|d:DVec3,up:DVec3|(d-up*d.dot(up)).try_normalize().unwrap_or_else(||up.cross(DVec3::X).try_normalize().unwrap_or(DVec3::Z));
    let a=10./t.radius_m();let start=(home.direction*a.cos()+tangent(tangent(endpoint,home.direction),home.direction)*a.sin()).normalize();
    let mut raw=Vec::from(HEADER.as_slice());block(&mut raw,&w.bytes);raw.extend(raw_digest);
    let mut planning=Vec::new();
    {
        let f=SnapshotFixture::from_layout(t,&l)?;
        block(&mut planning,&f.payload());
        put_u32(&mut planning,f.manifest.road_pages.len() as u32);
        for id in &f.manifest.road_pages{put_u32(&mut planning,id.0);block(&mut planning,&f.villages.roads.payload(*id));}
        for id in &f.expected().village_order{block(&mut planning,&f.villages.payload(ChunkId(id.0)));}
    }
    let plan=NormalHomebasePlan::place_and_reserve(&mut l,t,start)?;
    let reserved=identity(t,&l)?;raw.extend(reserved);block(&mut raw,&plan.cook_selected_station()?);raw.extend(planning);
    let cert=placement::FinalizedPlacementCertificate{canonical_layout_recipe_digest:reserved,actual_homebase_selection:plan.frozen_selection_bytes()};
    let binding=PlacementWorld::from_finalized(t,&l,&plan,start,|_,_|Ok(cert))?;
    let mut ids=BTreeSet::new();
    match selection{
        CookRegion::Start=>{
            for d in [start,plan.base().frame.up]{let id=w.grid.cell_for(d).ok_or_else(||bad("start cell"))?;ids.insert(id);ids.extend(w.grid.neighbors(id).ok_or_else(||bad("start neighbors"))?);}
        },
        CookRegion::Ids(xs)=>{if xs.is_empty()||xs.len()>256{return Err(bad("choose 1..256 region ids"));}ids.extend(xs);},
        CookRegion::All=>ids.extend((0..w.grid.chunk_count()).map(|i|ChunkId(i as u32))),
    }
    put_u32(&mut raw,ids.len() as u32);
    for id in ids{
        if w.grid.cell_coords(id).is_none(){return Err(bad("foreign cook id"));}
        let mut f=Cursor::new(Vec::new());
        bake_worldpack_with_vegetation(&mut f,&binding,&[id],&[id])?;
        let v=f.into_inner();let digest=write_content(dir,"region",&v)?;
        put_u32(&mut raw,id.0);raw.extend_from_slice(digest.as_bytes());
    }
    if raw.len()>MAX_PLAN{return Err(bad("plan budget"));}
    // The acceptance-machine cooker checks the entire typed layout/station round
    // trip before issuing a pin. No independent movement/frost authority.
    let mut decoded=decode_plan(&raw,dir.to_owned(),t,profile,w.clone())?;
    let mut replay=decoded.layout.take().ok_or_else(||bad("verification missing layout"))?;
    if l.roads()!=replay.roads() || l.villages()!=replay.villages() || identity(t,&replay)?!=raw_digest{
        return Err(bad("cooked layout differs from generated exact physics rows"));
    }
    let thawed_plan=NormalHomebasePlan::import_selected_station(&decoded.station,&mut replay,t,start)?;
    if thawed_plan!=plan || thawed_plan.frozen_selection_bytes()!=plan.frozen_selection_bytes() ||
        identity(t,&replay)?!=reserved {return Err(bad("cooked station differs from original selected authority"));}
    let hash=write_content(dir,"plan",&raw)?;
    Ok(Pin{size:profile.size().key().to_owned(),os:std::env::consts::OS.into(),arch:std::env::consts::ARCH.into(),digest:hash.to_hex().to_string()})
}
#[cfg(not(feature="shipping"))]
pub enum CookRegion{Start,Ids(Vec<ChunkId>),All}
#[cfg(not(feature="shipping"))]
fn write_content(dir:&Path,ext:&str,data:&[u8])->Result<blake3::Hash,String>{
    let hash=blake3::hash(data);let path=dir.join(format!("{}.{}",hash.to_hex(),ext));
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&path){
        Ok(mut f)=>{f.write_all(data).map_err(io_error)?;f.sync_all().map_err(io_error)?;}
        Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{
            let previous=authenticated(dir,hash,ext,data.len())?;if previous!=data{return Err(bad("existing content differs"));}
        }
        Err(e)=>return Err(io_error(e)),
    }
    Ok(hash)
}
