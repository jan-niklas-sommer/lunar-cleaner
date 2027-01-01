//! Static vegetation section of the same Atlas Worldpack container.
//! Only the original ForestLayout generator decides which slots are admitted.
//! Reading a page neither creates a world nor applies frost/object receipts.
use super::{
    ATLAS_SEED, Bytes, WorldpackIdentity, bad, bits_eq, checksum, mix_hash, mix_normalized_source, put_dir,
    put_f64, put_u16, put_u32, put_u64, valid_unit,
};
use crate::{
    layout::{ForestLayout, NodeId, VegetationAnchor, VegetationId, VegetationKind},
    planet_size::{CURATED_PLANET_SIZE_PROFILE_VERSION, PlanetSizeProfile},
    preview_world_support::NormalHomebasePlan,
    streaming::ChunkId,
    terrain::ForestTerrain,
};
use bevy::math::DVec3;
use std::{collections::BTreeSet, fmt, hash::{Hash,Hasher}, sync::{Arc,OnceLock}};

pub(super) const VEGETATION_PAGE_VERSION: u16 = 1;
const HEADER_BYTES: usize = 8; // u32 cell, u16 page version, u16 admitted count
const ROW_BYTES: usize = 73; // ID u64, two DVec3, kind u8, yaw/scale f64
const MAX_EXCLUSIONS: usize = 1024; // actual ForestLayout construction limit
const MAX_SELECTION_BYTES: usize = 1024 * 1024;
const MODE_FINALIZED: u8 = 1;
const MODE_FIXTURE: u8 = 2;

fn placement_source_stamp() -> u64 {
    static STAMP: OnceLock<u64> = OnceLock::new();
    *STAMP.get_or_init(|| {
        // Only a conservative cache/source compatibility stamp. In the
        // production domain the existing canonical layout recipe digest and
        // exact selected Homebase bytes are separate, mandatory identity.
        let sources: &[&[u8]] = &[
            include_bytes!("layout.rs"), include_bytes!("road_proximity_index.rs"),
            include_bytes!("worldpack_placement.rs"),
        ];
        sources.iter().fold(0xcbf29ce484222325, |h, bytes| mix_normalized_source(h, bytes))
    })
}

/// Snapshot of the bound placement recipe, not independently minted world
/// identity. It can only be constructed from the actual layout binding below.
#[derive(Clone, Debug)]
pub(super) struct PlacementIdentity {
    pub(super) bytes: Vec<u8>,
    world_bytes: Vec<u8>,
    lookup_hash: u64,
    sub: u16,
    excluded: BTreeSet<VegetationId>,
}
impl PlacementIdentity {
    fn new(
        world: &WorldpackIdentity, layout: &ForestLayout, mode: u8,
        canonical_digest: Option<[u8;32]>, selection: &[u8],
    ) -> Result<Self, String> {
        let sub = u16::from(layout.settings().vegetation_subdivisions);
        let excluded = layout.normal_homebase_exclusions().clone();
        if !(2..=32).contains(&sub) || excluded.len() > MAX_EXCLUSIONS
            || selection.len() > MAX_SELECTION_BYTES
            || excluded.iter().any(|id| {
                id.0 >> 16 >= world.grid.chunk_count() as u64
                    || (id.0 & 0xffff) >= u64::from(sub) * u64::from(sub)
            }) {
            return Err(bad("invalid vegetation layout reservation or bounds"));
        }
        let mut bytes=Vec::new();
        put_u64(&mut bytes, placement_source_stamp());
        put_u16(&mut bytes, VEGETATION_PAGE_VERSION);
        bytes.push(mode);
        put_u16(&mut bytes, sub);
        match mode {
            MODE_FINALIZED => {
                let digest=canonical_digest.filter(|v| *v != [0;32])
                    .ok_or_else(||bad("missing canonical finalized recipe digest"))?;
                if selection.is_empty() { return Err(bad("missing finalized Homebase selection")); }
                bytes.extend_from_slice(&digest);
            },
            MODE_FIXTURE if !cfg!(feature="shipping") => {
                if canonical_digest.is_some() || !selection.is_empty() {
                    return Err(bad("fixture may not impersonate a finalized identity"));
                }
            },
            _ => return Err(bad("unsupported vegetation identity domain")),
        }
        // Keep the original Homebase frozen bytes, and exact actual exclusion
        // IDs, not lossy hash-only substitutes. Zero exclusions are legitimate.
        put_u32(&mut bytes, selection.len() as u32);
        bytes.extend_from_slice(selection);
        put_u16(&mut bytes, excluded.len() as u16);
        for id in &excluded { put_u64(&mut bytes, id.0); }
        let lookup_hash=mix_hash(checksum(&world.bytes),&bytes);
        Ok(Self{bytes,world_bytes:world.bytes.clone(),lookup_hash,sub,excluded})
    }
    pub(super) fn len_allowed(&self, len: usize) -> bool {
        (HEADER_BYTES..=HEADER_BYTES + self.max_rows()*ROW_BYTES).contains(&len)
            && (len - HEADER_BYTES).is_multiple_of(ROW_BYTES)
    }
    fn max_rows(&self) -> usize { usize::from(self.sub).pow(2) }
}


/// Opaque immutable source key for a residency/cache key such as
/// (PlacementSourceKey, ChunkId). Shared by reader and decoded pages: the
/// potentially large exact Homebase identity is not copied per page.
/// Hash accelerates lookup only; equality still compares complete frozen
/// terrain and placement bytes whenever these are distinct Arc instances.
#[derive(Clone)]
pub struct PlacementSourceKey(Arc<PlacementIdentity>);
impl PartialEq for PlacementSourceKey{
    fn eq(&self,other:&Self)->bool{
        Arc::ptr_eq(&self.0,&other.0)||(self.0.lookup_hash==other.0.lookup_hash
            && self.0.world_bytes==other.0.world_bytes && self.0.bytes==other.0.bytes)
    }
}
impl Eq for PlacementSourceKey{}
impl Hash for PlacementSourceKey{
    fn hash<H:Hasher>(&self,state:&mut H){self.0.lookup_hash.hash(state);}
}
impl fmt::Debug for PlacementSourceKey{
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{
        f.debug_struct("PlacementSourceKey").field("lookup_hash",&self.0.lookup_hash).finish_non_exhaustive()
    }
}
/// Trusted existing core adapter readback, not a decoded pack credential.
/// Exact selection bytes MUST come from the already source-prepared actual
/// typed Homebase owner, rather than a separately recombined plan. The
/// digest comes from the actual rebuilt/validated canonical world profile.
pub struct FinalizedPlacementCertificate{
    pub canonical_layout_recipe_digest:[u8;32],
    pub actual_homebase_selection:Vec<u8>,
}

/// Immutable binding of the exact terrain and layout instances used by the
/// original generator. The file is never allowed to supply this binding.
/// A finalized production caller must provide its own actual verified
/// canonical world digest through the callback, not a hash read from a pack.
pub struct PlacementWorld<'a> {
    pub(super) terrain: &'a ForestTerrain,
    layout: &'a ForestLayout,
    pub(super) world: WorldpackIdentity,
    pub(super) identity: Arc<PlacementIdentity>,
}
impl<'a> PlacementWorld<'a> {
    fn validated(terrain: &ForestTerrain, layout: &ForestLayout)
        -> Result<WorldpackIdentity, String> {
        let world=WorldpackIdentity::from_terrain(terrain)?;
        let profile=PlanetSizeProfile::from_terrain(terrain)?
            .ok_or_else(||bad("missing selected vegetation profile"))?;
        if terrain.seed()!=ATLAS_SEED || profile.version()!=CURATED_PLANET_SIZE_PROFILE_VERSION
            || layout.seed()!=terrain.seed() || !layout.matches_terrain(terrain)
            || layout.settings()!=profile.layout_settings()
            || layout.coarse_cell_count()!=world.grid.chunk_count() {
            return Err(bad("foreign actual terrain/layout for Atlas vegetation"));
        }
        Ok(world)
    }

    /// Construct only after actual Homebase selection/reservation on the
    /// authoritative immutable layout. The selected spawn must be the same
    /// one the validated plan owns. The callback is a trusted integration
    /// precondition: rebuild/validate the existing GlobalSaveProfile for these
    /// exact inputs and return identity().layout.recipe_digest PLUS exact
    /// frozen selection bytes from the same existing source-prepared plan.
    /// The plan matcher alone does not pin the recipe or prove a source-
    /// prepared V2 selection. Never recombine a V1 plan or use arbitrary
    /// nonzero digest/selection tokens. This module does not import or
    /// reimplement gameplay/save identity or authenticate dishonest callbacks.
    pub fn from_finalized(
        terrain: &'a ForestTerrain, layout: &'a ForestLayout,
        plan: &NormalHomebasePlan, start: DVec3,
        canonical_recipe: impl FnOnce(&ForestTerrain, &ForestLayout) -> Result<FinalizedPlacementCertificate, String>,
    ) -> Result<Self, String> {
        let world=Self::validated(terrain,layout)?;
        if !plan.matches_spawn(terrain,layout,start)
            || plan.reserved_vegetation()!=layout.normal_homebase_exclusions() {
            return Err(bad("unfinalized, foreign or mismatched Homebase plan"));
        }
        let certificate=canonical_recipe(terrain,layout)?;
        let selection=plan.frozen_selection_bytes();
        if certificate.actual_homebase_selection!=selection{
            return Err(bad("actual finalized Homebase owner selection differs"));
        }
        let identity=Arc::new(PlacementIdentity::new(
            &world,layout,MODE_FINALIZED,
            Some(certificate.canonical_layout_recipe_digest),&selection)?);
        Ok(Self{terrain,layout,world,identity})
    }

    /// Nonshipping generator/serialization fixture. Explicitly NOT a final
    /// construction plan, and its identity can never open a finalized pack.
    /// The original layout is deterministic for the validated selected recipe;
    /// exact reservation IDs and compiled placement source are bound here.
    #[cfg(not(feature="shipping"))]
    pub fn fixture(terrain: &'a ForestTerrain, layout: &'a ForestLayout)
        -> Result<Self,String> {
        let world=Self::validated(terrain,layout)?;
        let identity=Arc::new(PlacementIdentity::new(&world,layout,MODE_FIXTURE,None,&[])?);
        Ok(Self{terrain,layout,world,identity})
    }

    pub fn source_key(&self)->PlacementSourceKey{PlacementSourceKey(Arc::clone(&self.identity))}

    pub(super) fn generate(&self,id:ChunkId)->Result<VegetationPage,String>{
        if self.world.grid.cell_coords(id).is_none(){return Err(bad("foreign vegetation cell"));}
        let mut rows=self.layout.vegetation_for_cell(self.terrain,NodeId(id.0));
        // Preserve the actual generator's rows and all precision. Canonical
        // directory/row order makes repeat bakes independent of request order.
        rows.sort_unstable_by_key(|a|a.id);
        validate_rows(&self.world,&self.identity,id,&rows)?;
        Ok(VegetationPage{id,rows,source:self.source_key()})
    }
}

/// A checked static anchor list. Empty is a real admitted page, unlike a
/// missing section/cell. Asset choice, visibility, object frost, physical
/// support proof and dynamic instances remain the existing runtime owners.
pub struct VegetationPage {
    id:ChunkId,
    rows:Vec<VegetationAnchor>,
    source:PlacementSourceKey,
}
impl VegetationPage{
    pub fn chunk(&self)->ChunkId{self.id}
    pub fn anchors(&self)->&[VegetationAnchor]{&self.rows}
    pub fn source_key(&self)->PlacementSourceKey{self.source.clone()}

    pub(super) fn encode(&self)->Result<Vec<u8>,String>{
        let count=u16::try_from(self.rows.len()).map_err(|_|bad("vegetation row count overflow"))?;
        let mut out=Vec::with_capacity(HEADER_BYTES+self.rows.len()*ROW_BYTES);
        put_u32(&mut out,self.id.0);
        put_u16(&mut out,VEGETATION_PAGE_VERSION);
        put_u16(&mut out,count);
        for row in &self.rows{
            put_u64(&mut out,row.id.0);
            put_dir(&mut out,row.direction);
            put_dir(&mut out,row.ground_position);
            out.push(kind_byte(row.kind));
            put_f64(&mut out,row.yaw_radians);
            put_f64(&mut out,row.scale_hint);
        }
        if out.len()!=HEADER_BYTES+self.rows.len()*ROW_BYTES{return Err(bad("vegetation payload length mismatch"));}
        Ok(out)
    }
    pub(super) fn decode(
        world:&WorldpackIdentity,identity:&Arc<PlacementIdentity>,id:ChunkId,raw:&[u8],
    )->Result<Self,String>{
        if !identity.len_allowed(raw.len()){return Err(bad("out-of-budget vegetation payload"));}
        let mut b=Bytes::new(raw);
        if b.u32()?!=id.0||b.u16()?!=VEGETATION_PAGE_VERSION{
            return Err(bad("foreign vegetation cell or version"));
        }
        let count=usize::from(b.u16()?);
        if count>identity.max_rows()||b.rest.len()!=count*ROW_BYTES{
            return Err(bad("invalid admitted vegetation row count"));
        }
        let mut rows=Vec::with_capacity(count);
        for _ in 0..count {
            rows.push(VegetationAnchor{
                id:VegetationId(b.u64()?),direction:b.dir()?,ground_position:b.dir()?,
                kind:decode_kind(b.take::<1>()?[0])?,yaw_radians:b.f64()?,scale_hint:b.f64()?,
            });
        }
        if !b.rest.is_empty(){return Err(bad("trailing vegetation payload"));}
        validate_rows(world,identity,id,&rows)?;
        Ok(Self{id,rows,source:PlacementSourceKey(Arc::clone(identity))})
    }
}

fn validate_rows(world:&WorldpackIdentity,identity:&PlacementIdentity,id:ChunkId,rows:&[VegetationAnchor])
    ->Result<(),String>{
    if world.grid.cell_coords(id).is_none()||rows.len()>identity.max_rows(){
        return Err(bad("vegetation cell/slot bound"));
    }
    let mut previous=None;
    for row in rows {
        let radial=row.ground_position.length();
        if previous.is_some_and(|p| p>=row.id)
            || row.id.0>>16 != u64::from(id.0)
            || (row.id.0&0xffff)>=identity.max_rows() as u64
            || identity.excluded.contains(&row.id)
            || !valid_unit(row.direction)
            || !inside_slot(world,identity,id,row)
            || !row.ground_position.is_finite()||!radial.is_finite()||radial<=0.0
            || !world.valid_elevation(radial-world.radius_m)
            || row.ground_position.normalize().distance(row.direction)>1e-8
            || !(0.0..=std::f64::consts::TAU).contains(&row.yaw_radians)
            || !(0.61..=1.25).contains(&row.scale_hint) {
            return Err(bad("invalid, duplicate, excluded or foreign vegetation anchor"));
        }
        previous=Some(row.id);
    }
    Ok(())
}

// A structural slot-membership guard only: no jitter/hash, biome choice,
// ground query or acceptance logic is regenerated. The original slot stays
// well inside its own subcell, so floating boundaries cannot reject a valid
// jittered anchor. The layout and streaming cube charts have identical axes.
fn inside_slot(
    world:&WorldpackIdentity,identity:&PlacementIdentity,id:ChunkId,row:&VegetationAnchor,
)->bool{
    if world.grid.cell_for(row.direction)!=Some(id){return false;}
    let Some((face,x,y))=world.grid.cell_coords(id) else{return false;};
    let d=row.direction;
    let (u,v)=match face{
        0|1=>(d.y/d.x.abs(),d.z/d.x.abs()),
        2|3=>(d.x/d.y.abs(),d.z/d.y.abs()),
        _=>(d.x/d.z.abs(),d.y/d.z.abs()),
    };
    let n=f64::from(world.grid.side());let sub=f64::from(identity.sub);
    let point=(((u+1.0)*0.5*n-f64::from(x))*sub,((v+1.0)*0.5*n-f64::from(y))*sub);
    let slot=(row.id.0&0xffff) as u16;
    let px=f64::from(slot%identity.sub);let py=f64::from(slot/identity.sub);
    (px-1e-8..=px+1.0+1e-8).contains(&point.0)
        && (py-1e-8..=py+1.0+1e-8).contains(&point.1)
}

fn kind_byte(kind:VegetationKind)->u8{
    match kind{
        VegetationKind::Conifer=>0,VegetationKind::Broadleaf=>1,VegetationKind::Birch=>2,
        VegetationKind::Understory=>3,VegetationKind::Deadwood=>4,VegetationKind::Meadow=>5,
        VegetationKind::ShorePlant=>6,VegetationKind::FlowerMeadow=>7,VegetationKind::Alpine=>8,
        VegetationKind::Tundra=>9,VegetationKind::Arid=>10,VegetationKind::AridRock=>11,
    }
}
fn decode_kind(byte:u8)->Result<VegetationKind,String>{
    Ok(match byte{
        0=>VegetationKind::Conifer,1=>VegetationKind::Broadleaf,2=>VegetationKind::Birch,
        3=>VegetationKind::Understory,4=>VegetationKind::Deadwood,5=>VegetationKind::Meadow,
        6=>VegetationKind::ShorePlant,7=>VegetationKind::FlowerMeadow,8=>VegetationKind::Alpine,
        9=>VegetationKind::Tundra,10=>VegetationKind::Arid,11=>VegetationKind::AridRock,
        _=>return Err(bad("unknown vegetation kind")),
    })
}

/// Direct offline regeneration parity. No all-world list and no runtime
/// per-anchor noise verification; the producer/consumer build and finalized
/// identity must already be independently accepted.
pub fn verify_vegetation(page:&VegetationPage,binding:&PlacementWorld<'_>)->Result<(),String>{
    if page.source!=binding.source_key(){return Err(bad("foreign vegetation page source"));}
    let actual=binding.generate(page.id)?;
    if actual.rows.len()!=page.rows.len()||!actual.rows.iter().zip(&page.rows).all(|(a,b)|{
        a.id==b.id&&a.kind==b.kind&&bits_eq(a.direction,b.direction)
            &&bits_eq(a.ground_position,b.ground_position)
            &&a.yaw_radians.to_bits()==b.yaw_radians.to_bits()
            &&a.scale_hint.to_bits()==b.scale_hint.to_bits()
    }) {
        return Err(bad("bit-exact vegetation regeneration failed"));
    }
    Ok(())
}
