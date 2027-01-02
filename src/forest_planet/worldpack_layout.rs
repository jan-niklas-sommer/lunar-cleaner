//! W3 graph fixture. A page is endpoint incidence, NOT a geometric road-in-cap query.
use super::*;
use crate::layout::{ForestLayout, NodeId, RoadId, RoadKind, RoadSegment};

const PAGE_VERSION: u16 = 1;
const HEADER: usize = 10;
const OWNED_BYTES: usize = 97;
const DEGREE_LIMIT: usize = 32; // explicit codec budget, not a truncation policy

pub(super) fn len_allowed(n: usize) -> bool {
    (HEADER..=HEADER + DEGREE_LIMIT * OWNED_BYTES).contains(&n)
}

#[derive(Clone, Debug)]
pub struct RoadPage {
    pub chunk: ChunkId,
    /// Full records, sorted by stable ID, owned by their smaller endpoint.
    pub owned: Vec<RoadSegment>,
    /// Stable IDs incident on this larger endpoint. No duplicate geometry.
    pub refs: Vec<RoadId>,
}
/// Missing data must never be treated as known absence in a partial pack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RoadLookup { MissingOwnerPage, KnownAbsent, Present(RoadSegment) }

fn ends(id: RoadId) -> (NodeId, NodeId) {
    (NodeId((id.0 >> 32) as u32), NodeId(id.0 as u32))
}

pub(super) fn owner(grid: ChunkGrid, id: RoadId) -> Result<ChunkId, String> {
    let (a,b) = ends(id);
    if a.0 >= b.0 || grid.cell_coords(ChunkId(b.0)).is_none() {
        return Err(bad("invalid road endpoint ID"));
    }
    Ok(ChunkId(a.0))
}

fn valid_road(grid: ChunkGrid, row: &RoadSegment) -> bool {
    ends(row.id) == (row.from,row.to) && owner(grid,row.id).is_ok()
        && valid_unit(row.start) && valid_unit(row.end)
        && grid.cell_for(row.start)==Some(ChunkId(row.from.0))
        && grid.cell_for(row.end)==Some(ChunkId(row.to.0))
        && row.half_width_m.is_finite() && row.half_width_m>0.0
        && row.length_m.is_finite() && row.length_m>0.0
        && (0.0..=90.0).contains(&row.sampled_max_grade_deg)
        && (0.0..=90.0).contains(&row.sampled_max_surface_slope_deg)
        && row.sampled_min_elevation_m.is_finite()
}

impl RoadPage {
    fn empty(chunk: ChunkId) -> Self { Self {chunk,owned:Vec::new(),refs:Vec::new()} }
    fn check(&self, grid: ChunkGrid) -> Result<(),String> {
        if self.owned.len()+self.refs.len()>DEGREE_LIMIT
            || self.owned.windows(2).any(|p|p[0].id>=p[1].id)
            || self.refs.windows(2).any(|p|p[0]>=p[1])
            || self.owned.iter().any(|r|!valid_road(grid,r)||r.from.0!=self.chunk.0)
            || self.refs.iter().any(|&r|owner(grid,r).is_err()||ends(r).1.0!=self.chunk.0) {
            return Err(bad("invalid road owner/reference, order, support or page degree"));
        }
        Ok(())
    }
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut b=Vec::with_capacity(HEADER+OWNED_BYTES*self.owned.len()+8*self.refs.len());
        put_u32(&mut b,self.chunk.0); put_u16(&mut b,PAGE_VERSION);
        put_u16(&mut b,self.owned.len() as u16); put_u16(&mut b,self.refs.len() as u16);
        for r in &self.owned {
            put_u64(&mut b,r.id.0); put_dir(&mut b,r.start); put_dir(&mut b,r.end);
            b.push(match r.kind {RoadKind::CountryLane=>0, RoadKind::Footpath=>1});
            for v in [r.half_width_m,r.length_m,r.sampled_max_grade_deg,
                r.sampled_max_surface_slope_deg,r.sampled_min_elevation_m] { put_f64(&mut b,v); }
        }
        for r in &self.refs { put_u64(&mut b,r.0); }
        b
    }
    pub(super) fn decode(grid: ChunkGrid, chunk: ChunkId, raw:&[u8]) -> Result<Self,String>{
        let mut b=Bytes::new(raw);
        if ChunkId(b.u32()?)!=chunk || b.u16()?!=PAGE_VERSION {return Err(bad("foreign road page or version"));}
        let (n,m)=(b.u16()? as usize,b.u16()? as usize);
        if n+m>DEGREE_LIMIT || HEADER+OWNED_BYTES*n+8*m!=raw.len(){return Err(bad("invalid road record counts"));}
        let mut page=Self{chunk,owned:Vec::with_capacity(n),refs:Vec::with_capacity(m)};
        for _ in 0..n {
            let id=RoadId(b.u64()?); let (from,to)=ends(id);
            let start=b.dir()?; let end=b.dir()?;
            let kind=match b.take::<1>()?[0] {0=>RoadKind::CountryLane,1=>RoadKind::Footpath,_=>return Err(bad("unknown road kind"))};
            page.owned.push(RoadSegment{id,from,to,start,end,kind,half_width_m:b.f64()?,
                length_m:b.f64()?,sampled_max_grade_deg:b.f64()?,sampled_max_surface_slope_deg:b.f64()?,
                sampled_min_elevation_m:b.f64()?});
        }
        for _ in 0..m {page.refs.push(RoadId(b.u64()?));}
        page.check(grid)?; Ok(page)
    }
}

/// Offline expected-content manifest from the *same* immutable source that minted the W2 binding.
/// Sparse nonempty cell checksums distinguish a legitimately empty cell from a missing/misplaced reference.
/// These are accidental-corruption checks; there is no authentication/signature claim.
pub(super) struct RoadManifest {
    pub(super) key: Vec<u8>,
    pages: BTreeMap<ChunkId,u64>,
}
impl RoadManifest {
    pub(super) fn expected(&self,id:ChunkId)->u64 {
        self.pages.get(&id).copied().unwrap_or_else(||checksum(&RoadPage::empty(id).bytes()))
    }
}

pub struct RoadFixture<'a> {
    pub(super) binding: PlacementWorld<'a>,
    pub(super) manifest: Arc<RoadManifest>,
    pages: BTreeMap<ChunkId,RoadPage>,
}
impl<'a> RoadFixture<'a> {
    /// Deliberately unavailable for shipping. No finalized station certificate is synthesized.
    #[cfg(not(feature="shipping"))]
    pub fn from_layout(t:&'a ForestTerrain,layout:&'a ForestLayout)->Result<Self,String>{
        let binding=PlacementWorld::fixture(t,layout)?;
        let grid=binding.world.grid;
        let mut pages=BTreeMap::<ChunkId,RoadPage>::new();
        // Source guarantees sorted IDs. Do not silently sort away duplicates or invalid directions.
        if layout.roads().windows(2).any(|p|p[0].id>=p[1].id){return Err(bad("duplicate or unsorted road source"));}
        for &r in layout.roads(){
            if !valid_road(grid,&r){return Err(bad("invalid road source"));}
            let a=ChunkId(r.from.0); let z=ChunkId(r.to.0);
            pages.entry(a).or_insert_with(||RoadPage::empty(a)).owned.push(r);
            pages.entry(z).or_insert_with(||RoadPage::empty(z)).refs.push(r.id);
        }
        let mut page_sums=BTreeMap::new();
        let mut stream=0xcbf29ce484222325;
        for (id,page) in &pages{
            page.check(grid)?;
            let sum=checksum(&page.bytes()); page_sums.insert(*id,sum);
            stream=mix_hash(stream,&id.0.to_le_bytes()); stream=mix_hash(stream,&sum.to_le_bytes());
        }
        static SOURCE:OnceLock<u64>=OnceLock::new();
        let mut key=Vec::from(&b"W3-ROAD-FIXTURE"[..]); put_u16(&mut key,PAGE_VERSION);
        put_u64(&mut key,*SOURCE.get_or_init(||mix_normalized_source(0xcbf29ce484222325,include_bytes!("worldpack_layout.rs"))));
        put_u64(&mut key,layout.roads().len() as u64); put_u64(&mut key,stream);
        Ok(Self{binding,manifest:Arc::new(RoadManifest{key,pages:page_sums}),pages})
    }
    pub(super) fn payload(&self,id:ChunkId)->Vec<u8>{
        self.pages.get(&id).map(RoadPage::bytes).unwrap_or_else(||RoadPage::empty(id).bytes())
    }
    pub fn occupied(&self)->impl Iterator<Item=ChunkId>+'_ {self.pages.keys().copied()}
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::streaming::ChunkEdge;

    #[test]
    fn road_codec_cross_face_duplicate_trailing_and_foreign_guards(){
        // Isolated codec boundary witness; road-pilot separately uses all *actual* roads.
        let g=ChunkGrid::new(12).unwrap();
        let a=ChunkId(0);
        let b=ChunkEdge::ALL
            .into_iter().filter_map(|edge|g.neighbor(a,edge))
            .find(|&b|g.cell_coords(b).unwrap().0!=g.cell_coords(a).unwrap().0).unwrap();
        let id=RoadId((u64::from(a.0)<<32)|u64::from(b.0));
        let r=RoadSegment{id,from:NodeId(a.0),to:NodeId(b.0),start:g.center(a).unwrap(),end:g.center(b).unwrap(),
            kind:RoadKind::Footpath,half_width_m:1.75,length_m:20.0,sampled_max_grade_deg:1.0,
            sampled_max_surface_slope_deg:2.0,sampled_min_elevation_m:-0.0};
        let owned=RoadPage{chunk:a,owned:vec![r],refs:vec![]};
        let raw=owned.bytes();
        assert_eq!(RoadPage::decode(g,a,&raw).unwrap().owned[0].sampled_min_elevation_m.to_bits(),(-0.0f64).to_bits());
        let refs=RoadPage{chunk:b,owned:vec![],refs:vec![id]};
        assert_eq!(RoadPage::decode(g,b,&refs.bytes()).unwrap().refs,[id]);
        for broken in [
            RoadPage{chunk:b,owned:vec![],refs:vec![id,id]},
            RoadPage{chunk:a,owned:vec![r,r],refs:vec![]},
            RoadPage{chunk:a,owned:vec![],refs:vec![id]},
            RoadPage{chunk:b,owned:vec![r],refs:vec![]},
        ] {assert!(RoadPage::decode(g,broken.chunk,&broken.bytes()).is_err());}
        assert!(RoadPage::decode(g,b,&raw).is_err());
        let mut bad=raw.clone(); bad.push(0); assert!(RoadPage::decode(g,a,&bad).is_err());
        let mut bad=raw.clone(); bad[4]^=1; assert!(RoadPage::decode(g,a,&bad).is_err());
        let mut bad=raw.clone(); bad[HEADER+8+48]=255; assert!(RoadPage::decode(g,a,&bad).is_err());
        let mut bad=raw; bad[HEADER+8+48+1..HEADER+8+48+9].copy_from_slice(&f64::NAN.to_bits().to_le_bytes());
        assert!(RoadPage::decode(g,a,&bad).is_err());
        assert!(owner(g,RoadId(u64::MAX)).is_err());
    }
}


// W3b. One independently versioned village cell section, same container.
// The owner cell is the original village/node ID. This is not a spatial
// building visibility or footprint-overlap query.
use crate::layout::{VillageAnchor, VillageId};
use crate::preview_world_placements::{
    Footprint, PlacementId, VillageArchetype, VillageBuildings, VillageDecorAnchor,
    VillageDecorKind, VillageLayoutV2, VillagePlaza, WorldBuilding, VILLAGE_LAYOUT_V2_VERSION,
};
use bevy::math::DVec2;

const VILLAGE_PAGE_VERSION:u16=1;
const VILLAGE_HEADER:usize=7;
const VILLAGE_LIMIT:usize=16*1024;
const MAX_ROUTE_POINTS:usize=64;
/// Original V2 family slots from the generated authored CabinData catalogue.
/// No paths from the pack are accepted. Changing the catalogue/slot recipe
/// changes the source identity and requires an explicit compatible recook.
fn model_for_slot(slot:u8)->Option<&'static str>{
    Some(match slot{
        32=>"villages/haeuser/huette_foerster",
        33=>"villages/haeuser/huette_kraeuter",
        34=>"villages/haeuser/huette_fischer",
        35=>"villages/haeuser/huette_weber",
        36=>"villages/haeuser/huette_ausguck",
        37=>"villages/haeuser/huette_baecker",
        48=>"villages/nebengebaeude/scheune",
        49=>"villages/nebengebaeude/schuppen",
        _=>return None,
    })
}
pub(super) fn village_len_allowed(n:usize)->bool{
    (VILLAGE_HEADER..=VILLAGE_LIMIT).contains(&n)
}
/// None anchor = a *present*, known empty owner cell. A present anchor with
/// no composition is NOT equivalent to a populated or empty final village.
/// In particular the actual homebase site is ANCHOR ONLY (station unproved).
#[derive(Clone, Debug)]
pub struct VillagePage{
    pub chunk:ChunkId,
    pub anchor:Option<VillageAnchor>,
    pub composition:Option<VillageLayoutV2>,
}
fn read_bool(b:&mut Bytes<'_>)->Result<bool,String>{
    match b.take::<1>()?[0]{0=>Ok(false),1=>Ok(true),_=>Err(bad("invalid village boolean"))}
}
fn uint8(b:&mut Bytes<'_>)->Result<u8,String>{Ok(b.take::<1>()?[0])}
fn pose_ok(dir:DVec3, ground:DVec3, heading:DVec3)->bool{
    valid_unit(dir)&&ground.is_finite()&&ground.length()>0.0
        &&ground.normalize().distance(dir)<=1e-8
        &&valid_unit(heading)&&heading.dot(dir).abs()<=1e-8
}
fn route_ok(v:&[DVec3])->bool{
    (2..=MAX_ROUTE_POINTS).contains(&v.len())&&v.iter().copied().all(valid_unit)
}
fn write_route(out:&mut Vec<u8>,v:&[DVec3]){
    put_u16(out,v.len() as u16);
    for &p in v{put_dir(out,p);}
}
fn read_route(b:&mut Bytes<'_>)->Result<Vec<DVec3>,String>{
    let n=usize::from(b.u16()?);
    if !(2..=MAX_ROUTE_POINTS).contains(&n){return Err(bad("village route bound"));}
    let v=(0..n).map(|_|b.dir()).collect::<Result<Vec<_>,_>>()?;
    if !route_ok(&v){return Err(bad("invalid village route direction"));}
    Ok(v)
}
fn decor_kind(slot:u8)->Option<VillageDecorKind>{
    use VillageDecorKind::*;
    Some(match slot{0=>Well,1|2=>Bench,3=>Sign,4=>Planter,5=>Lantern,6=>Woodpile,7=>Mailbox,8=>Fence,_=>return None})
}
fn decor_byte(k:VillageDecorKind)->u8{
    use VillageDecorKind::*;
    match k{Well=>0,Bench=>1,Sign=>2,Planter=>3,Lantern=>4,Woodpile=>5,Mailbox=>6,Fence=>7}
}
impl VillagePage{
    fn empty(chunk:ChunkId)->Self{Self{chunk,anchor:None,composition:None}}
    fn check(&self,g:ChunkGrid)->Result<(),String>{self.check_mode(g,false)}
    fn check_mode(&self,g:ChunkGrid,historical_home:bool)->Result<(),String>{
        if g.cell_coords(self.chunk).is_none(){return Err(bad("foreign village cell"));}
        let Some(a)=self.anchor else{
            if self.composition.is_some(){return Err(bad("composition without village anchor"));}
            return Ok(());
        };
        if a.id.0!=self.chunk.0||a.node.0!=self.chunk.0||g.cell_for(a.direction)!=Some(self.chunk)
            ||!pose_ok(a.direction,a.ground_position,a.access_heading)
            ||!a.clearing_radius_m.is_finite()||a.clearing_radius_m<=0.
            ||!(0.0..=90.0).contains(&a.sampled_max_slope_deg)
            ||!a.sampled_relief_m.is_finite()||a.sampled_relief_m<0. {
            return Err(bad("invalid village owner/anchor"));
        }
        let Some(v)=&self.composition else{return Ok(());};
        let b=&v.buildings;
        let home_count=b.buildings.iter().filter(|x|(32..=37).contains(&x.id.slot)).count();
        let other_count=b.buildings.len()-home_count;
        if (a.is_homebase&&!historical_home)||v.version!=VILLAGE_LAYOUT_V2_VERSION||b.seed!=ATLAS_SEED||b.village!=a.id
            ||home_count!=b.homes||home_count>4||other_count!=usize::from(b.outbuilding)
            ||b.buildings.windows(2).any(|p|p[0].id>=p[1].id){
            return Err(bad("foreign, duplicate or unfinalized station composition"));
        }
        for r in &b.buildings{
            let f=r.footprint;
            if r.id.seed!=b.seed||r.id.village!=b.village||model_for_slot(r.id.slot)!=Some(r.model)
                ||!pose_ok(r.direction,r.ground_position,r.front_heading)
                ||!f.min.is_finite()||!f.max.is_finite()||f.min.x>=f.max.x||f.min.y>=f.max.y
                ||owner(g,r.road).is_err()||!r.foundation_relief_m.is_finite()||r.foundation_relief_m<0.
                ||!route_ok(&r.entry_directions){return Err(bad("invalid village building record"));}
        }
        if v.decor_anchors.len()>9||v.decor_anchors.windows(2).any(|s|s[0].slot>=s[1].slot){
            return Err(bad("invalid or duplicate decor slots"));
        }
        if let Some(p)=&v.plaza{
            if !valid_unit(p.center_direction)||!p.ground_position.is_finite()||p.ground_position.length()<=0.
                ||p.ground_position.normalize().distance(p.center_direction)>1e-8
                ||!p.radius_m.is_finite()||!p.max_well_radius_m.is_finite()||p.max_well_radius_m<=0.
                ||p.max_well_radius_m>=p.radius_m||owner(g,p.road).is_err()||!route_ok(&p.road_approach)
                ||v.decor_anchors.first().is_none_or(|d|d.slot!=0||!bits_eq(d.direction,p.center_direction)
                    ||!bits_eq(d.ground_position,p.ground_position)
                    ||d.max_radius_m.to_bits()!=p.max_well_radius_m.to_bits()){
                return Err(bad("invalid plaza/well support"));
            }
        }else if !v.decor_anchors.is_empty(){return Err(bad("decor without plaza"));}
        for r in &v.decor_anchors{
            if decor_kind(r.slot)!=Some(r.kind)||!pose_ok(r.direction,r.ground_position,r.heading)
                ||!r.max_radius_m.is_finite()||r.max_radius_m<=0.{return Err(bad("invalid village decor role"));}
        }
        Ok(())
    }
    pub(super) fn bytes(&self)->Vec<u8>{
        let mut b=Vec::new();
        put_u32(&mut b,self.chunk.0);put_u16(&mut b,VILLAGE_PAGE_VERSION);
        b.push(u8::from(self.anchor.is_some())+u8::from(self.composition.is_some()));
        if let Some(a)=self.anchor{
            // Stable ID and node are losslessly derived from the validated cell owner.
            put_dir(&mut b,a.direction);put_dir(&mut b,a.ground_position);
            put_dir(&mut b,a.access_heading);b.push(u8::from(a.is_homebase));
            for x in [a.clearing_radius_m,a.sampled_max_slope_deg,a.sampled_relief_m]{put_f64(&mut b,x);}
        }
        if let Some(v)=&self.composition{
            // Canonical route/version/roles, never a path string or inferred orientation.
            put_u32(&mut b,v.version);
            b.push(match v.archetype{VillageArchetype::Courtyard=>0,VillageArchetype::LaneHamlet=>1,VillageArchetype::ForkMarket=>2});
            b.push(v.buildings.homes as u8);b.push(u8::from(v.buildings.outbuilding));b.push(v.buildings.buildings.len() as u8);
            for r in &v.buildings.buildings{
                b.push(r.id.slot);put_dir(&mut b,r.direction);put_dir(&mut b,r.ground_position);put_dir(&mut b,r.front_heading);
                for x in [r.footprint.min.x,r.footprint.min.y,r.footprint.max.x,r.footprint.max.y]{put_f64(&mut b,x);}
                put_u64(&mut b,r.road.0);put_f64(&mut b,r.foundation_relief_m);write_route(&mut b,&r.entry_directions);
            }
            b.push(u8::from(v.plaza.is_some()));
            if let Some(p)=&v.plaza{
                put_dir(&mut b,p.center_direction);put_dir(&mut b,p.ground_position);
                put_f64(&mut b,p.radius_m);put_f64(&mut b,p.max_well_radius_m);
                put_u64(&mut b,p.road.0);write_route(&mut b,&p.road_approach);
            }
            b.push(v.decor_anchors.len() as u8);
            for d in &v.decor_anchors{
                b.push(d.slot);b.push(decor_byte(d.kind));put_dir(&mut b,d.direction);put_dir(&mut b,d.ground_position);
                put_dir(&mut b,d.heading);put_f64(&mut b,d.max_radius_m);
            }
        }
        b
    }
    pub(super) fn decode(g:ChunkGrid,chunk:ChunkId,raw:&[u8])->Result<Self,String>{Self::decode_mode(g,chunk,raw,false)}
    pub(super) fn decode_mode(g:ChunkGrid,chunk:ChunkId,raw:&[u8],historical_home:bool)->Result<Self,String>{
        if !village_len_allowed(raw.len()){return Err(bad("village page bound"));}
        let mut b=Bytes::new(raw);
        if ChunkId(b.u32()?)!=chunk||b.u16()?!=VILLAGE_PAGE_VERSION{return Err(bad("foreign village page or version"));}
        let state=uint8(&mut b)?;
        if state>2{return Err(bad("unknown village page state"));}
        let id=VillageId(chunk.0);
        let anchor=if state!=0{Some(VillageAnchor{id,node:NodeId(chunk.0),direction:b.dir()?,ground_position:b.dir()?,
            access_heading:b.dir()?,is_homebase:read_bool(&mut b)?,clearing_radius_m:b.f64()?,
            sampled_max_slope_deg:b.f64()?,sampled_relief_m:b.f64()?})}else{None};
        let composition=if state==2{
            let version=b.u32()?;
            if version!=VILLAGE_LAYOUT_V2_VERSION{return Err(bad("unknown village layout version"));}
            let archetype=match uint8(&mut b)?{0=>VillageArchetype::Courtyard,1=>VillageArchetype::LaneHamlet,
                2=>VillageArchetype::ForkMarket,_=>return Err(bad("unknown village archetype"))};
            let homes=usize::from(uint8(&mut b)?);let outbuilding=read_bool(&mut b)?;let n=usize::from(uint8(&mut b)?);
            if n>5||homes>4||homes+usize::from(outbuilding)!=n{return Err(bad("village building bound"));}
            let mut buildings=Vec::with_capacity(n);
            for _ in 0..n{
                let slot=uint8(&mut b)?;
                let model=model_for_slot(slot).ok_or_else(||bad("unknown authored model slot"))?;
                buildings.push(WorldBuilding{id:PlacementId{seed:ATLAS_SEED,village:id,slot},model,
                    direction:b.dir()?,ground_position:b.dir()?,front_heading:b.dir()?,
                    footprint:Footprint{min:DVec2::new(b.f64()?,b.f64()?),max:DVec2::new(b.f64()?,b.f64()?)},
                    road:RoadId(b.u64()?),foundation_relief_m:b.f64()?,entry_directions:read_route(&mut b)?});
            }
            let plaza=if read_bool(&mut b)?{Some(VillagePlaza{center_direction:b.dir()?,ground_position:b.dir()?,
                radius_m:b.f64()?,max_well_radius_m:b.f64()?,road:RoadId(b.u64()?),road_approach:read_route(&mut b)?})}else{None};
            let n=usize::from(uint8(&mut b)?);
            if n>9{return Err(bad("village decor bound"));}
            let mut decor_anchors=Vec::with_capacity(n);
            for _ in 0..n{
                let slot=uint8(&mut b)?;
                let kind=decor_kind(slot).ok_or_else(||bad("unknown decor slot"))?;
                if decor_byte(kind)!=uint8(&mut b)?{return Err(bad("decor slot/kind mismatch"));}
                decor_anchors.push(VillageDecorAnchor{slot,kind,direction:b.dir()?,ground_position:b.dir()?,
                    heading:b.dir()?,max_radius_m:b.f64()?});
            }
            Some(VillageLayoutV2{version,archetype,buildings:VillageBuildings{seed:ATLAS_SEED,village:id,homes,outbuilding,buildings},plaza,decor_anchors})
        }else{None};
        if !b.rest.is_empty(){return Err(bad("unindexed trailing village bytes"));}
        let page=Self{chunk,anchor,composition};page.check_mode(g,historical_home)?;Ok(page)
    }
}
pub(super) struct VillageManifest{
    pub(super) key:Vec<u8>,
    pages:BTreeMap<ChunkId,u64>,
}
impl VillageManifest{
    pub(super) fn expected(&self,id:ChunkId)->u64{
        self.pages.get(&id).copied().unwrap_or_else(||checksum(&VillagePage::empty(id).bytes()))
    }
}
pub struct VillageFixture<'a>{
    pub(super) roads:RoadFixture<'a>,
    pub(super) manifest:Arc<VillageManifest>,
    pages:BTreeMap<ChunkId,VillagePage>,
    historical_home:bool,
}
impl<'a> VillageFixture<'a>{
    /// Offline selected original layout once. All village anchors are represented;
    /// cook only explicitly selected ordinary villages. A station is never fabricated.
    #[cfg(not(feature="shipping"))]
    pub fn from_layout(t:&'a ForestTerrain,layout:&'a ForestLayout,selected:&[VillageId])->Result<Self,String>{
        Self::from_layout_mode(t,layout,selected,false)
    }
    #[cfg(not(feature="shipping"))]
    fn from_layout_mode(t:&'a ForestTerrain,layout:&'a ForestLayout,selected:&[VillageId],historical_home:bool)->Result<Self,String>{
        let roads=RoadFixture::from_layout(t,layout)?;
        let g=roads.binding.world.grid;
        let mut pages=BTreeMap::<ChunkId,VillagePage>::new();
        let wanted:std::collections::BTreeSet<_>=selected.iter().copied().collect();
        if wanted.len()!=selected.len()||wanted.len()>layout.villages().len()
            ||(historical_home&&wanted.len()!=layout.villages().len()){
            return Err(bad("duplicate/excess village composition request"));
        }
        for &a in layout.villages(){
            let chunk=ChunkId(a.id.0);
            let page=VillagePage{chunk,anchor:Some(a),composition:None};
            page.check(g)?;
            if pages.insert(chunk,page).is_some(){return Err(bad("duplicate village source ID"));}
        }
        if layout.villages().iter().filter(|a|a.is_homebase).count()!=1
            ||wanted.iter().any(|id|pages.get(&ChunkId(id.0)).and_then(|p|p.anchor).is_none_or(|a|a.is_homebase&&!historical_home)){
            return Err(bad("foreign village or station composition request"));
        }
        for id in wanted{
            let p=pages.get_mut(&ChunkId(id.0)).ok_or_else(||bad("missing selected village"))?;
            let composition=crate::preview_world_placements::place_village_v2(layout,t,id)?;
            // Each canonical path is tied to an actual stable road of this world.
            if composition.buildings.buildings.iter().any(|b|layout.road_by_id(b.road).is_none())
                ||composition.plaza.as_ref().is_some_and(|p|layout.road_by_id(p.road).is_none()){
                return Err(bad("village refers to foreign road"));
            }
            p.composition=Some(composition);p.check_mode(g,historical_home)?;
        }
        let mut sums=BTreeMap::new();let mut hash=0xcbf29ce484222325;
        for (&id,p) in &pages{
            let raw=p.bytes();
            if !village_len_allowed(raw.len()){return Err(bad("village recipe exceeds page budget"));}
            let sum=checksum(&raw);sums.insert(id,sum);
            hash=mix_hash(hash,&id.0.to_le_bytes());hash=mix_hash(hash,&sum.to_le_bytes());
        }
        static SOURCE:OnceLock<u64>=OnceLock::new();
        let mut key=Vec::from(&b"W3-VILLAGE-FIXTURE"[..]);put_u16(&mut key,VILLAGE_PAGE_VERSION);
        put_u32(&mut key,VILLAGE_LAYOUT_V2_VERSION);key.push(u8::from(historical_home));
        put_u64(&mut key,*SOURCE.get_or_init(||[
            &include_bytes!("preview_world_placements.rs")[..],&include_bytes!("preview_building_data.rs")[..],
            &include_bytes!("world_design/village_layout.rs")[..],&include_bytes!("worldpack_layout.rs")[..],
        ].into_iter().fold(0xcbf29ce484222325, mix_normalized_source)));
        put_u64(&mut key,pages.len() as u64);put_u64(&mut key,hash);
        Ok(Self{roads,manifest:Arc::new(VillageManifest{key,pages:sums}),pages,historical_home})
    }
    pub(super) fn payload(&self,id:ChunkId)->Vec<u8>{
        self.pages.get(&id).map(VillagePage::bytes).unwrap_or_else(||VillagePage::empty(id).bytes())
    }
    pub fn village_ids(&self)->impl Iterator<Item=ChunkId>+'_ {self.pages.keys().copied()}
    pub fn road_ids(&self)->impl Iterator<Item=ChunkId>+'_ {self.roads.occupied()}
    /// Exact roundtrip against all original in-memory typed source rows from
    /// this single cook, avoiding a second costly procedural layout/composition.
    pub fn verify(&self,page:&VillagePage)->Result<(),String>{
        page.check_mode(self.roads.binding.world.grid,self.historical_home)?;
        if page.bytes()!=self.payload(page.chunk){return Err(bad("bit-exact village source parity failed"));}
        Ok(())
    }
}


#[cfg(test)]
mod village_codec_tests{
    use super::*;
    #[test]
    fn exact_village_codec_bounds_roles_and_absence(){
        // Pure structural test; not presented as an actual generated village.
        let g=ChunkGrid::new(12).unwrap();let chunk=ChunkId(0);let q=g.center(chunk).unwrap();
        let other=g.neighbors(chunk).unwrap()[0];let end=g.center(other).unwrap();
        let heading=(end-q*end.dot(q)).normalize();
        let road=RoadId(u64::from(other.0));let id=VillageId(0);
        let anchor=VillageAnchor{id,node:NodeId(0),direction:q,ground_position:q*1000.,access_heading:heading,
            is_homebase:false,clearing_radius_m:50.,sampled_max_slope_deg:1.,sampled_relief_m:-0.0};
        let building=WorldBuilding{id:PlacementId{seed:ATLAS_SEED,village:id,slot:32},model:model_for_slot(32).unwrap(),
            direction:q,ground_position:q*1000.,front_heading:heading,footprint:Footprint{min:DVec2::splat(-1.),max:DVec2::ONE},
            road,entry_directions:vec![q,end],foundation_relief_m:-0.0};
        let composition=VillageLayoutV2{version:VILLAGE_LAYOUT_V2_VERSION,archetype:VillageArchetype::Courtyard,
            buildings:VillageBuildings{seed:ATLAS_SEED,village:id,buildings:vec![building],homes:1,outbuilding:false},
            plaza:Some(VillagePlaza{center_direction:q,ground_position:q*1000.,radius_m:4.,max_well_radius_m:2.,
                road,road_approach:vec![q,end]}),
            decor_anchors:vec![VillageDecorAnchor{slot:0,kind:VillageDecorKind::Well,direction:q,
                ground_position:q*1000.,heading,max_radius_m:2.}]};
        let p=VillagePage{chunk,anchor:Some(anchor),composition:Some(composition)};
        let bytes=p.bytes();let decoded=VillagePage::decode(g,chunk,&bytes).unwrap();
        assert_eq!(decoded.bytes(),bytes);
        assert_eq!(decoded.anchor.unwrap().sampled_relief_m.to_bits(),(-0.0f64).to_bits());
        let empty=VillagePage::empty(chunk);assert!(VillagePage::decode(g,chunk,&empty.bytes()).unwrap().anchor.is_none());
        let pending=VillagePage{chunk,anchor:Some(anchor),composition:None};
        let got=VillagePage::decode(g,chunk,&pending.bytes()).unwrap();assert_eq!(got.anchor,Some(anchor));assert!(got.composition.is_none());
        let mut bad=p.clone();bad.anchor.as_mut().unwrap().is_homebase=true;
        assert!(VillagePage::decode(g,chunk,&bad.bytes()).is_err()); // V4 must remain anchor-only
        assert!(VillagePage::decode_mode(g,chunk,&bad.bytes(),true).unwrap().anchor.unwrap().is_homebase);
        let mut bad=p.clone();let b=&mut bad.composition.as_mut().unwrap().buildings;
        b.buildings.push(b.buildings[0].clone());b.homes+=1;
        assert!(VillagePage::decode(g,chunk,&bad.bytes()).is_err());
        let mut bad=p.clone();bad.composition.as_mut().unwrap().buildings.buildings[0].id.slot=255;
        assert!(VillagePage::decode(g,chunk,&bad.bytes()).is_err());
        let mut bad=p.clone();let d=&mut bad.composition.as_mut().unwrap().decor_anchors;d.push(d[0]);
        assert!(VillagePage::decode(g,chunk,&bad.bytes()).is_err());
        let mut bad=p.clone();bad.composition.as_mut().unwrap().plaza=None;
        assert!(VillagePage::decode(g,chunk,&bad.bytes()).is_err());
        let mut bad=p.clone();bad.composition.as_mut().unwrap().buildings.buildings[0].entry_directions=vec![q;65];
        assert!(VillagePage::decode(g,chunk,&bad.bytes()).is_err());
        assert!(VillagePage::decode(g,ChunkId(u32::MAX),&bytes).is_err());
        let mut bad=bytes.clone();bad[4]^=1;assert!(VillagePage::decode(g,chunk,&bad).is_err());
        let mut bad=bytes.clone();bad.push(0);assert!(VillagePage::decode(g,chunk,&bad).is_err());
        assert!(VillagePage::decode(g,chunk,&bytes[..bytes.len()-1]).is_err());
    }
}


/// W4 complete immutable **planning** snapshot envelope, NOT finalized station
/// or authoritative runtime. One metadata page at directory key ChunkId(0).
pub(super) const SNAPSHOT_CELL:ChunkId=ChunkId(0);
const SNAPSHOT_VERSION:u16=1;
const SNAPSHOT_HEADER:usize=2+1+4+4+4+4*4;
const MAX_SNAPSHOT_VILLAGES:usize=256;
const MAX_SNAPSHOT_ROADS:usize=65536;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LayoutSnapshot{
    /// Exact sequence of the source slice; NOT sorted by stable ID.
    pub village_order:Vec<VillageId>,
    pub home_site:VillageId,
    /// Full sorted source RoadId set, not just a count.
    pub road_ids:Vec<RoadId>,
    pub building_count:u32,
    pub plaza_count:u32,
    pub decor_count:u32,
    pub path_points:u32,
}
pub(super) fn snapshot_len_allowed(n:usize)->bool{
    (SNAPSHOT_HEADER..=SNAPSHOT_HEADER+4*MAX_SNAPSHOT_VILLAGES+8*MAX_SNAPSHOT_ROADS).contains(&n)
}
impl LayoutSnapshot{
    fn check(&self,g:ChunkGrid)->Result<(),String>{
        let n=self.village_order.len();let m=self.road_ids.len();
        if n==0||n>MAX_SNAPSHOT_VILLAGES||n>g.chunk_count()||m==0||m>MAX_SNAPSHOT_ROADS
            ||self.village_order.iter().any(|id|g.cell_coords(ChunkId(id.0)).is_none())
            ||self.village_order.iter().copied().collect::<std::collections::BTreeSet<_>>().len()!=n
            ||!self.village_order.contains(&self.home_site)
            ||self.road_ids.windows(2).any(|p|p[0]>=p[1])
            ||self.road_ids.iter().any(|&r|owner(g,r).is_err())
            ||self.building_count as usize>n*5||self.plaza_count as usize>n||self.decor_count as usize>n*9
            ||self.path_points as usize>n*6*MAX_ROUTE_POINTS{
            return Err(bad("invalid complete layout metadata counts or identities"));
        }
        Ok(())
    }
    pub(super) fn bytes(&self)->Vec<u8>{
        let mut b=Vec::new();put_u16(&mut b,SNAPSHOT_VERSION);b.push(1); // explicit complete planning graph mode
        put_u32(&mut b,self.home_site.0);put_u32(&mut b,self.village_order.len() as u32);put_u32(&mut b,self.road_ids.len() as u32);
        for n in [self.building_count,self.plaza_count,self.decor_count,self.path_points]{put_u32(&mut b,n);}
        for id in &self.village_order{put_u32(&mut b,id.0);}
        for id in &self.road_ids{put_u64(&mut b,id.0);}
        b
    }
    pub(super) fn decode(g:ChunkGrid,raw:&[u8])->Result<Self,String>{
        if !snapshot_len_allowed(raw.len()){return Err(bad("snapshot metadata bound"));}
        let mut b=Bytes::new(raw);
        if b.u16()?!=SNAPSHOT_VERSION||uint8(&mut b)?!=1{return Err(bad("unknown or partial layout snapshot mode/version"));}
        let home_site=VillageId(b.u32()?);let n=b.u32()? as usize;let m=b.u32()? as usize;
        if n==0||n>MAX_SNAPSHOT_VILLAGES||m==0||m>MAX_SNAPSHOT_ROADS
            ||SNAPSHOT_HEADER+4*n+8*m!=raw.len(){return Err(bad("invalid snapshot metadata counts"));}
        let building_count=b.u32()?;let plaza_count=b.u32()?;let decor_count=b.u32()?;let path_points=b.u32()?;
        let village_order=(0..n).map(|_|b.u32().map(VillageId)).collect::<Result<Vec<_>,_>>()?;
        let road_ids=(0..m).map(|_|b.u64().map(RoadId)).collect::<Result<Vec<_>,_>>()?;
        let result=Self{village_order,home_site,road_ids,building_count,plaza_count,decor_count,path_points};
        result.check(g)?;Ok(result)
    }
    pub(super) fn verify_rows(&self,villages:&[VillagePage],roads:&[RoadSegment])->Result<(),String>{
        if villages.len()!=self.village_order.len()||roads.len()!=self.road_ids.len()
            ||roads.iter().map(|r|r.id).ne(self.road_ids.iter().copied()){
            return Err(bad("snapshot complete row set disagrees with metadata"));
        }
        let mut counts=[0usize;4];
        for (page,id) in villages.iter().zip(&self.village_order){
            let a=page.anchor.ok_or_else(||bad("snapshot missing original anchor"))?;
            let v=page.composition.as_ref().ok_or_else(||bad("snapshot incomplete original composition"))?;
            if a.id!=*id||a.is_homebase!=(a.id==self.home_site){return Err(bad("snapshot original order or home-site mismatch"));}
            counts[0]+=v.buildings.buildings.len();counts[1]+=usize::from(v.plaza.is_some());counts[2]+=v.decor_anchors.len();
            counts[3]+=v.buildings.buildings.iter().map(|b|b.entry_directions.len()).sum::<usize>();
            counts[3]+=v.plaza.as_ref().map_or(0,|p|p.road_approach.len());
            if v.buildings.buildings.iter().any(|b|self.road_ids.binary_search(&b.road).is_err())
                ||v.plaza.as_ref().is_some_and(|p|self.road_ids.binary_search(&p.road).is_err()){
                return Err(bad("snapshot composition foreign road"));
            }
        }
        if counts!=[self.building_count,self.plaza_count,self.decor_count,self.path_points].map(|n|n as usize){
            return Err(bad("snapshot composition counts disagree"));
        }
        Ok(())
    }
}

/// Strict complete set membership for directory validation, not a second generator.
pub(super) struct SnapshotManifest{
    pub(super) key:Vec<u8>,
    pub(super) page_checksum:u64,
    pub(super) expected:LayoutSnapshot,
    pub(super) road_pages:Vec<ChunkId>,
    pub(super) village_pages:Vec<ChunkId>,
}
pub struct SnapshotFixture<'a>{
    pub(super) villages:VillageFixture<'a>,
    pub(super) manifest:Arc<SnapshotManifest>,
}
impl<'a> SnapshotFixture<'a>{
    /// Generate once per site (including the historical home-site layout).
    /// The historical composition is only for canonical planning truth.
    /// No selected spawn, station plan or final vegetation reservation is minted.
    #[cfg(not(feature="shipping"))]
    pub fn from_layout(t:&'a ForestTerrain,layout:&'a ForestLayout)->Result<Self,String>{
        let order=layout.villages().iter().map(|a|a.id).collect::<Vec<_>>();
        let road_ids=layout.roads().iter().map(|r|r.id).collect::<Vec<_>>();
        if order.len()>MAX_SNAPSHOT_VILLAGES||road_ids.len()>MAX_SNAPSHOT_ROADS{
            return Err(bad("source exceeds complete snapshot envelope"));
        }
        let home_site=layout.villages().iter().find(|a|a.is_homebase).ok_or_else(||bad("source has no historical home-site"))?.id;
        let villages=VillageFixture::from_layout_mode(t,layout,&order,true)?;
        let mut counts=[0usize;4];
        for p in villages.pages.values(){
            let v=p.composition.as_ref().ok_or_else(||bad("missing cooked composition"))?;
            counts[0]+=v.buildings.buildings.len();counts[1]+=usize::from(v.plaza.is_some());counts[2]+=v.decor_anchors.len();
            counts[3]+=v.buildings.buildings.iter().map(|b|b.entry_directions.len()).sum::<usize>();
            counts[3]+=v.plaza.as_ref().map_or(0,|p|p.road_approach.len());
        }
        let snapshot=LayoutSnapshot{village_order:order,home_site,road_ids,building_count:counts[0] as u32,
            plaza_count:counts[1] as u32,decor_count:counts[2] as u32,path_points:counts[3] as u32};
        snapshot.check(villages.roads.binding.world.grid)?;
        let raw=snapshot.bytes();let page_checksum=checksum(&raw);
        let mut key=Vec::from(&b"W4-COMPLETE-PLANNING-FIXTURE"[..]);put_u16(&mut key,SNAPSHOT_VERSION);
        put_u64(&mut key,page_checksum);put_u32(&mut key,raw.len() as u32);
        let road_pages=villages.road_ids().collect();
        let village_pages=villages.village_ids().collect();
        Ok(Self{villages,manifest:Arc::new(SnapshotManifest{key,page_checksum,expected:snapshot,road_pages,village_pages})})
    }
    pub(super) fn payload(&self)->Vec<u8>{self.manifest.expected.bytes()}
    pub fn expected(&self)->&LayoutSnapshot{&self.manifest.expected}
    pub fn verify(&self,page:&VillagePage)->Result<(),String>{self.villages.verify(page)}
}

/// Reconstructed exact immutable planning input rows, preserving source order.
/// No complete ForestLayout construction or active placement/collision mutation.
pub struct CompleteLayoutRows{
    pub metadata:LayoutSnapshot,
    pub villages:Vec<VillagePage>,
    pub roads:Vec<RoadSegment>,
}

#[cfg(test)]
mod snapshot_tests{
    use super::*;
    #[test]
    fn complete_snapshot_order_set_mode_and_bounds(){
        let g=ChunkGrid::new(12).unwrap();
        let s=LayoutSnapshot{village_order:vec![VillageId(11),VillageId(1),VillageId(4)],home_site:VillageId(11),
            road_ids:vec![RoadId(1),RoadId((1u64<<32)|4)],building_count:2,plaza_count:1,decor_count:1,path_points:8};
        let raw=s.bytes();assert_eq!(LayoutSnapshot::decode(g,&raw).unwrap(),s);
        assert!(LayoutSnapshot::decode(g,&raw[..raw.len()-1]).is_err());
        let mut bad=raw.clone();bad[2]=0;assert!(LayoutSnapshot::decode(g,&bad).is_err());
        let mut bad=s.clone();bad.village_order[2]=bad.village_order[1];assert!(LayoutSnapshot::decode(g,&bad.bytes()).is_err());
        let mut bad=s.clone();bad.home_site=VillageId(2);assert!(LayoutSnapshot::decode(g,&bad.bytes()).is_err());
        let mut bad=s.clone();bad.road_ids.reverse();assert!(LayoutSnapshot::decode(g,&bad.bytes()).is_err());
        let mut bad=s.clone();bad.road_ids[1]=RoadId(u64::MAX);assert!(LayoutSnapshot::decode(g,&bad.bytes()).is_err());
        let mut bad=s.clone();bad.building_count=16;assert!(LayoutSnapshot::decode(g,&bad.bytes()).is_err());
        let mut bad=s.clone();bad.village_order.rotate_left(1);assert_ne!(bad.bytes(),raw);
        assert!(s.verify_rows(&[],&[]).is_err()); // complete flag cannot be checked with omitted rows
    }
}
