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
    fn bytes(&self) -> Vec<u8> {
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
