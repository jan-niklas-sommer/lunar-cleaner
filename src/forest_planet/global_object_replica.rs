//! E249 guest-only visual object-coating replica. Canonical GlobalObjectMarks
//! remains the one representation/growth implementation. This adapter cannot
//! authorize a pulse, touch frost/economy, write host checkpoints or mutate a
//! guest mark directly. Future authenticated wire caller owns packet framing.
use crate::{
    global_decor_stream::DecorId,
    global_object_frost::{
        ConfirmedObjectFrostRead, GlobalObjectMarks, MAX_MARKS_PER_OBJECT, MAX_OBJECT_MARKS,
        ObjectFrostError, ObjectFrostSite, ObjectMarkEntry, ObjectMarkSnapshot,
        ObjectWetChange, ObjectWetRowChange, MAX_OBJECT_WET_CHANGES,
        PagedObjectMark,PagedObjectChange,PagedObjectCut,PagedObjectBuilder,PagedObjectWorldValidator,PAGED_OBJECT_MARK_BYTES,encode_paged_object_mark,decode_paged_object_mark,
    },
    layout::{ForestLayout, NodeId, VegetationId, VillageId},
    preview_world_placements::{PlacementId, place_village},
    terrain::ForestTerrain,
    transport::SessionBinding,
};
use bevy::prelude::{Resource, Vec3};
use super::global_paged_replica::{PageSender,PageReceiver,PagedFrame,PagedKind,PagedLane,PagedTransfer,PagedFrostSeal,
    PagedReplicaSender,PagedReplicaCompleted,PAGED_FRAME_MAX};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// Network-efficient bounded set of changed canonical rows (NOT new heat
/// commands). The whole validated mark snapshot is rebuilt on application;
/// CPU/memory is bounded by the existing canonical snapshot limits.
pub const MAX_OBJECT_REPLICA_EDITS: usize = 4096;
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectMarkEdit {
    pub id: DecorId,
    /// Existing insertion-order index inside this stable object, or next
    /// index to append. Existing row coordinates never move.
    pub index: u16,
    pub point_m: Vec3,
    pub radius_m: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectReplicaDelta {
    pub base_revision: u64,
    pub revision: u64,
    pub edits: Vec<ObjectMarkEdit>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObjectReplicaError {
    InvalidBinding,
    ForeignSession,
    ForeignProfile,
    NotReady,
    AlreadyReady,
    StaleSequence,
    SequenceGap,
    RevisionMismatch,
    NonMonotone,
    InvalidDelta,
    Oversize,
    InvalidMarks(ObjectFrostError),
    GenerationExhausted,
}
fn same_point(a: Vec3, b: Vec3) -> bool {
    a.to_array().map(f32::to_bits) == b.to_array().map(f32::to_bits)
}
fn shape(snapshot: &ObjectMarkSnapshot) -> Result<(), ObjectReplicaError> {
    if snapshot.entries.len() > MAX_OBJECT_MARKS {
        return Err(ObjectReplicaError::Oversize);
    }
    if snapshot.entries.is_empty() && snapshot.revision != 0 {
        return Err(ObjectReplicaError::NonMonotone);
    }
    GlobalObjectMarks::from_snapshot(snapshot.clone(), |_| true)
        .map(|_| ())
        .map_err(ObjectReplicaError::InvalidMarks)
}
/// Exact sorted group merge. Caller has validated snapshot shape. Compare the
/// canonical insertion prefix per identity: no lost/moved/reordered/shrunk
/// row, no fabricated revision increase without at least one visible change.
fn successor(
    before: &ObjectMarkSnapshot,
    after: &ObjectMarkSnapshot,
    mut emit: impl FnMut(ObjectMarkEdit) -> Result<(), ObjectReplicaError>,
) -> Result<usize, ObjectReplicaError> {
    if after.revision < before.revision {
        return Err(ObjectReplicaError::NonMonotone);
    }
    let (mut a, mut b, mut changed) = (0, 0, 0usize);
    while b < after.entries.len() {
        let id = after.entries[b].id;
        let bs = b;
        while b < after.entries.len() && after.entries[b].id == id {
            b += 1;
        }
        if a < before.entries.len() && before.entries[a].id < id {
            return Err(ObjectReplicaError::NonMonotone);
        }
        let as_ = a;
        while a < before.entries.len() && before.entries[a].id == id {
            a += 1;
        }
        let old = &before.entries[as_..a];
        let new = &after.entries[bs..b];
        if old.len() > new.len() {
            return Err(ObjectReplicaError::NonMonotone);
        }
        for (index, row) in new.iter().enumerate() {
            if let Some(previous) = old.get(index) {
                if !same_point(row.point_m, previous.point_m) || row.radius_m < previous.radius_m {
                    return Err(ObjectReplicaError::NonMonotone);
                }
                if row.radius_m == previous.radius_m {
                    continue;
                }
            }
            changed += 1;
            emit(ObjectMarkEdit {
                id,
                index: u16::try_from(index).map_err(|_| ObjectReplicaError::Oversize)?,
                point_m: row.point_m,
                radius_m: row.radius_m,
            })?;
        }
    }
    if a != before.entries.len() {
        return Err(ObjectReplicaError::NonMonotone);
    }
    let revisions = after.revision - before.revision;
    if revisions < changed as u64 || (changed == 0 && revisions != 0) {
        return Err(ObjectReplicaError::NonMonotone);
    }
    Ok(changed)
}
impl ObjectReplicaDelta {
    /// Pure host-side extraction from existing canonical snapshots (no write
    /// authority). None means unchanged. Oversize means caller needs a fresh
    /// bounded snapshot/session rather than truncating an authoritative delta.
    pub fn between(
        before: &ObjectMarkSnapshot,
        after: &ObjectMarkSnapshot,
    ) -> Result<Option<Self>, ObjectReplicaError> {
        shape(before)?;
        shape(after)?;
        let mut edits = Vec::new();
        successor(before, after, |edit| {
            if edits.len() >= MAX_OBJECT_REPLICA_EDITS {
                return Err(ObjectReplicaError::Oversize);
            }
            edits.push(edit);
            Ok(())
        })?;
        if edits.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            base_revision: before.revision,
            revision: after.revision,
            edits,
        }))
    }
}
/// Validation uses actual frozen procedural cell/placement IDs, not currently
/// loaded ECS entities, numeric range alone, nor a client-supplied ID callback.
/// Cache touched cell/village results only for the current transaction. Prior
/// accepted IDs are safe to reuse because the same immutable world is bound.
fn validate_world_snapshot(
    snapshot: ObjectMarkSnapshot,
    layout: &ForestLayout,
    terrain: &ForestTerrain,
    previous_ids: &BTreeSet<DecorId>,
) -> Result<(GlobalObjectMarks, BTreeSet<DecorId>), ObjectReplicaError> {
    if snapshot.entries.len() > MAX_OBJECT_MARKS {
        return Err(ObjectReplicaError::Oversize);
    }
    if snapshot.entries.is_empty() && snapshot.revision != 0 {
        return Err(ObjectReplicaError::NonMonotone);
    }
    let ids = snapshot.entries.iter().map(|x| x.id).collect();
    let mut vegetation = BTreeMap::<NodeId, BTreeSet<VegetationId>>::new();
    let mut buildings = BTreeMap::<VillageId, BTreeSet<PlacementId>>::new();
    let marks = GlobalObjectMarks::from_snapshot(snapshot, |id| {
        if previous_ids.contains(&id) {
            return true;
        }
        match id {
            DecorId::Vegetation(id) => {
                let Ok(cell) = u32::try_from(id.0 >> 16) else {
                    return false;
                };
                if cell as usize >= layout.coarse_cell_count() {
                    return false;
                }
                vegetation
                    .entry(NodeId(cell))
                    .or_insert_with(|| {
                        layout
                            .vegetation_for_cell(terrain, NodeId(cell))
                            .into_iter()
                            .map(|a| a.id)
                            .collect()
                    })
                    .contains(&id)
            }
            DecorId::Building(id) => {
                if id.seed != layout.seed() || !layout.villages().iter().any(|a| a.id == id.village)
                {
                    return false;
                }
                buildings
                    .entry(id.village)
                    .or_insert_with(|| {
                        place_village(layout, terrain, id.village)
                            .map(|v| v.buildings.into_iter().map(|b| b.id).collect())
                            .unwrap_or_default()
                    })
                    .contains(&id)
            }
            DecorId::Road(_) => false,
        }
    })
    .map_err(ObjectReplicaError::InvalidMarks)?;
    Ok((marks, ids))
}
/// Explicit selected wide object row format. Exact actual marker geometry
/// is preserved (not a synthetic whole-object cleared flag). Historical
/// ObjectReplicaDelta and u16 indices remain byte-identical.
const OBJECT_ROW:usize=PAGED_OBJECT_MARK_BYTES;
const OBJECT_PAGE_BODY:usize=PAGED_FRAME_MAX-112;
fn put_word(b:&mut Vec<u8>,n:u64){b.extend(n.to_le_bytes());}
fn read_word(b:&[u8],i:usize)->u64{u64::from_le_bytes(b[i..i+8].try_into().expect("validated object row"))}
fn read_dword(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().expect("validated object row"))}
fn put_row(b:&mut Vec<u8>,r:PagedObjectMark)->Result<(),ObjectReplicaError>{encode_paged_object_mark(r,b).map_err(ObjectReplicaError::InvalidMarks)}
fn parse_row(b:&[u8])->Result<PagedObjectMark,ObjectReplicaError>{decode_paged_object_mark(b).map_err(ObjectReplicaError::InvalidMarks)}
fn page_err(_:super::global_paged_replica::PagedError)->ObjectReplicaError{ObjectReplicaError::InvalidDelta}
/// Capture the same actual ground-source cut's object marks during the
/// authority tick, not once a long transfer happens to finish.
pub struct PreparedPagedObjects{ground:PagedTransfer,cut:PagedObjectCut,base_revision:u64}
impl PreparedPagedObjects{
    pub fn capture(ground:&PagedReplicaSender,marks:&GlobalObjectMarks,base_revision:u64)->Result<Self,ObjectReplicaError>{
        let cut=marks.pin_paged_cut().map_err(ObjectReplicaError::InvalidMarks)?;if base_revision>cut.revision(){return Err(ObjectReplicaError::RevisionMismatch);}
        Ok(Self{ground:ground.transfer(),cut,base_revision})
    }
    pub fn start(self,ground:&PagedReplicaSender,transfer_id:u64)->Result<PagedObjectSender,ObjectReplicaError>{
        if ground.transfer()!=self.ground{return Err(ObjectReplicaError::ForeignSession);}let seal=ground.seal().ok_or(ObjectReplicaError::NotReady)?;
        let t=PagedTransfer::new(self.ground.binding,transfer_id,self.ground.base_sequence,self.ground.source_sequence,PagedLane::Object).map_err(page_err)?;
        Ok(PagedObjectSender{pages:PageSender::new(t),ground:seal,cut:self.cut,base_revision:self.base_revision,after:None,emitted:0})
    }
}
pub struct PagedObjectSender{pages:PageSender,ground:PagedFrostSeal,cut:PagedObjectCut,base_revision:u64,after:Option<(DecorId,u64)>,emitted:u64}
impl PagedObjectSender{
    pub fn frame(&mut self)->Result<Option<&[u8]>,ObjectReplicaError>{
        if self.pages.frame().is_none()&&!self.pages.sealed(){
            if self.pages.next_index()==0{let mut b=Vec::new();let d=self.ground.digest().words();for n in [self.ground.transfer().transfer_id,d[0],d[1],self.base_revision,self.cut.revision(),self.cut.count()]{put_word(&mut b,n);}self.pages.offer(PagedKind::Manifest,&b).map_err(page_err)?;}
            else if self.emitted==self.cut.count(){let mut b=Vec::new();let d=self.pages.chain().words();for n in [self.cut.revision(),self.emitted,d[0],d[1]]{put_word(&mut b,n);}self.pages.offer(PagedKind::Seal,&b).map_err(page_err)?;}
            else{
                let mut b=Vec::with_capacity(OBJECT_PAGE_BODY);for row in self.cut.rows_after(self.after){if b.len()+OBJECT_ROW>OBJECT_PAGE_BODY{break;}
                    put_row(&mut b,row)?;self.after=Some((row.id,row.index));self.emitted=self.emitted.checked_add(1).ok_or(ObjectReplicaError::Oversize)?;}
                if b.is_empty()||self.emitted>self.cut.count(){return Err(ObjectReplicaError::InvalidDelta);}self.pages.offer(PagedKind::Data,&b).map_err(page_err)?;
            }
        }Ok(self.pages.frame())
    }
    pub fn acknowledge(&mut self,ack:&[u8])->Result<bool,ObjectReplicaError>{self.pages.acknowledge(ack).map_err(page_err)}
    pub fn done(&self)->bool{self.pages.sealed()}
}
pub struct PagedObjectCompleted{binding:SessionBinding,sequence:u64,base_revision:u64,marks:GlobalObjectMarks}
impl PagedObjectCompleted{
    pub fn sequence(&self)->u64{self.sequence}pub fn marks(&self)->&GlobalObjectMarks{&self.marks}
    /// Checkpoint owner consumes the exact validated selected mark state;
    /// no old ObjectMarkSnapshot materialization.
    pub fn into_marks(self)->GlobalObjectMarks{self.marks}
}
pub struct PagedObjectReceiver{pages:PageReceiver,ground:PagedFrostSeal,base_revision:u64,revision:Option<u64>,expected:u64,seen:u64,
    terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>,builder:Option<PagedObjectBuilder>,validator:PagedObjectWorldValidator,complete:Option<PagedObjectCompleted>,failed:bool}
impl PagedObjectReceiver{
    pub fn new(ground:&PagedReplicaCompleted,transfer_id:u64,base_revision:u64,terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>)->Result<Self,ObjectReplicaError>{
        if !layout.matches_terrain(&terrain)||terrain.selected_planet_recipe().is_none_or(|r|r.face_resolution()!=ground.surface().face_resolution())
            ||layout.radius_m().to_bits()!=ground.surface().radius_m().to_bits(){return Err(ObjectReplicaError::ForeignProfile);}
        let seal=*ground.seal();let t=seal.transfer();let transfer=PagedTransfer::new(t.binding,transfer_id,t.base_sequence,t.source_sequence,PagedLane::Object).map_err(page_err)?;
        Ok(Self{pages:PageReceiver::new(transfer),ground:seal,base_revision,revision:None,expected:0,seen:0,terrain,layout,builder:None,validator:PagedObjectWorldValidator::default(),complete:None,failed:false})
    }
    pub fn accept(&mut self,bytes:&[u8])->Result<Vec<u8>,ObjectReplicaError>{
        if self.failed{return Err(ObjectReplicaError::NotReady);}let f=PagedFrame::parse(bytes).map_err(page_err)?;
        if !self.pages.inspect(&f).map_err(page_err)?{return self.pages.commit(&f).map_err(page_err);}
        let result=self.accept_inner(&f);if result.is_err(){self.failed=true;self.builder=None;self.complete=None;}result
    }
    fn accept_inner(&mut self,f:&PagedFrame<'_>)->Result<Vec<u8>,ObjectReplicaError>{
        match f.kind{
            PagedKind::Manifest=>{
                let d=self.ground.digest().words();if f.body.len()!=48||read_word(f.body,0)!=self.ground.transfer().transfer_id||[read_word(f.body,8),read_word(f.body,16)]!=d||read_word(f.body,24)!=self.base_revision{return Err(ObjectReplicaError::ForeignSession);}
                let revision=read_word(f.body,32);self.expected=read_word(f.body,40);if revision<self.base_revision{return Err(ObjectReplicaError::NonMonotone);}
                self.builder=Some(PagedObjectBuilder::new(revision,self.expected).map_err(ObjectReplicaError::InvalidMarks)?);self.revision=Some(revision);
            }
            PagedKind::Data=>{
                if f.body.is_empty()||f.body.len()%OBJECT_ROW!=0{return Err(ObjectReplicaError::InvalidDelta);}
                let builder=self.builder.as_mut().ok_or(ObjectReplicaError::NotReady)?;
                let validator=&mut self.validator;let layout=&self.layout;let terrain=&self.terrain;
                for bytes in f.body.chunks_exact(OBJECT_ROW){let row=parse_row(bytes)?;self.seen=self.seen.checked_add(1).ok_or(ObjectReplicaError::Oversize)?;
                    if self.seen>self.expected{return Err(ObjectReplicaError::InvalidDelta);}
                    builder.append(row,|id|validator.known(layout,terrain,id)).map_err(ObjectReplicaError::InvalidMarks)?;}
            }
            PagedKind::Seal=>{
                if f.body.len()!=32||self.revision!=Some(read_word(f.body,0))||self.expected!=read_word(f.body,8)||self.seen!=self.expected
                    ||[read_word(f.body,16),read_word(f.body,24)]!=f.previous.words(){return Err(ObjectReplicaError::InvalidDelta);}
                let marks=self.builder.take().ok_or(ObjectReplicaError::NotReady)?.finish().map_err(ObjectReplicaError::InvalidMarks)?;
                self.complete=Some(PagedObjectCompleted{binding:f.transfer.binding,sequence:f.transfer.source_sequence,base_revision:self.base_revision,marks});
            }
            PagedKind::Ack=>return Err(ObjectReplicaError::ForeignSession),
        }self.pages.commit(f).map_err(page_err)
    }
    pub fn take_completed(&mut self)->Option<PagedObjectCompleted>{self.complete.take()}
}
// Live selected object deltas are finite contiguous per-change frontier rows,
// not a replay of every mark in the whole world. On actual history gap return
// None, the owner must start a fresh paged cut. No progress is discarded.
const PAGED_OBJECT_DELTA_MAGIC:[u8;8]=*b"FRPODL01";
const DELTA_HEADER:usize=88;
const CHANGE_BYTES:usize=OBJECT_ROW+12;
fn object_delta_checksum(b:&[u8])->u64{b[..80].iter().chain(&b[DELTA_HEADER..]).fold(0xcbf29ce484222325,|h,&v|(h^u64::from(v)).wrapping_mul(0x100000001b3))}
pub fn is_paged_object_delta(bytes:&[u8])->bool{bytes.starts_with(&PAGED_OBJECT_DELTA_MAGIC)}
/// None = recent contiguous history unavailable; do NOT drop a partial delta.
/// Empty revision changes are legal and advance only the actual source frame.
pub fn encode_paged_object_delta(binding:SessionBinding,base_source:u64,source:u64,base_revision:u64,marks:&GlobalObjectMarks)->Result<Option<Vec<u8>>,ObjectReplicaError>{
    valid_binding(binding)?;if source<base_source||(source==base_source&&marks.revision()==base_revision){return Err(ObjectReplicaError::SequenceGap);}
    let Some(rows)=marks.paged_changes_since(base_revision)else{return Ok(None);};let mut bytes=Vec::new();bytes.extend(PAGED_OBJECT_DELTA_MAGIC);
    for n in [binding.world.epoch,binding.world.profile,binding.peer,binding.session,base_source,source,base_revision,marks.revision()]{put_word(&mut bytes,n);}bytes.extend([0;16]);
    let mut count=0u64;for change in rows{if bytes.len()+CHANGE_BYTES>PAGED_FRAME_MAX{return Ok(None);}put_word(&mut bytes,change.revision);bytes.extend(change.previous_radius_m.to_bits().to_le_bytes());put_row(&mut bytes,change.row)?;count+=1;}
    if marks.revision().checked_sub(base_revision)!=Some(count){return Err(ObjectReplicaError::RevisionMismatch);}
    bytes[72..80].copy_from_slice(&count.to_le_bytes());let sum=object_delta_checksum(&bytes);bytes[80..88].copy_from_slice(&sum.to_le_bytes());Ok(Some(bytes))
}
/// Authenticated caller still verifies actual accepted ground frontier; this
/// is a bounded only-parse read for queue ordering, not a proof of authority.
pub fn paged_object_delta_source(binding:SessionBinding,bytes:&[u8])->Result<u64,ObjectReplicaError>{
    if bytes.len()<DELTA_HEADER||bytes.len()>PAGED_FRAME_MAX||!is_paged_object_delta(bytes)||read_word(bytes,8)!=binding.world.epoch||read_word(bytes,16)!=binding.world.profile
        ||read_word(bytes,24)!=binding.peer||read_word(bytes,32)!=binding.session||object_delta_checksum(bytes)!=read_word(bytes,80){return Err(ObjectReplicaError::ForeignSession);}Ok(read_word(bytes,48))
}
fn decode_paged_object_delta(binding:SessionBinding,base:u64,source:u64,revision:u64,bytes:&[u8])->Result<Vec<PagedObjectChange>,ObjectReplicaError>{
    if bytes.len()<DELTA_HEADER||bytes.len()>PAGED_FRAME_MAX||!is_paged_object_delta(bytes)||read_word(bytes,8)!=binding.world.epoch||read_word(bytes,16)!=binding.world.profile
        ||read_word(bytes,24)!=binding.peer||read_word(bytes,32)!=binding.session||read_word(bytes,40)!=base||read_word(bytes,48)!=source||source<base
        ||read_word(bytes,56)!=revision||object_delta_checksum(bytes)!=read_word(bytes,80){return Err(ObjectReplicaError::ForeignSession);}
    let next=read_word(bytes,64);let count=read_word(bytes,72);let rows=&bytes[DELTA_HEADER..];
    if rows.len()%CHANGE_BYTES!=0||rows.len()/CHANGE_BYTES!=usize::try_from(count).map_err(|_|ObjectReplicaError::Oversize)?||next.checked_sub(revision)!=Some(count)||(source==base&&count==0){return Err(ObjectReplicaError::InvalidDelta);}
    let mut changes=Vec::new();for row in rows.chunks_exact(CHANGE_BYTES){changes.push(PagedObjectChange{revision:read_word(row,0),previous_radius_m:f32::from_bits(read_dword(row,8)),row:parse_row(&row[12..])?});}Ok(changes)
}
#[derive(Resource)]
pub struct GuestObjectReplica {
    binding: SessionBinding,
    terrain: Arc<ForestTerrain>,
    layout: Arc<ForestLayout>,
    marks: Option<GlobalObjectMarks>,
    known_ids: BTreeSet<DecorId>,
    paged:bool,
    accepted_sequence: Option<u64>,
    /// Presentation cache invalidation includes session transitions, even if
    /// the canonical marks revision is unchanged at an exact rejoin.
    generation: u64,
}
fn valid_binding(binding: SessionBinding) -> Result<(), ObjectReplicaError> {
    SessionBinding::new(binding.world, binding.peer, binding.session)
        .map(|_| ())
        .map_err(|_| ObjectReplicaError::InvalidBinding)
}
impl GuestObjectReplica {
    /// Only authenticated guest-side connection state supplies this binding.
    /// The caller must pass the same frozen world/profile as the ground replica.
    pub fn new(
        binding: SessionBinding,
        terrain: Arc<ForestTerrain>,
        layout: Arc<ForestLayout>,
    ) -> Result<Self, ObjectReplicaError> {
        valid_binding(binding)?;
        if !layout.matches_terrain(&terrain) {
            return Err(ObjectReplicaError::ForeignProfile);
        }
        Ok(Self {
            binding,
            terrain,
            layout,
            marks: None,
            known_ids: BTreeSet::new(),paged:false,
            accepted_sequence: None,
            generation: 0,
        })
    }
    pub fn new_paged(binding:SessionBinding,terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>)->Result<Self,ObjectReplicaError>{
        if terrain.selected_planet_recipe().is_none(){return Err(ObjectReplicaError::ForeignProfile);}
        let mut result=Self::new(binding,terrain,layout)?;result.paged=true;Ok(result)
    }
    /// Only actual complete selected object seal, paired with the same
    /// accepted Frost source, may establish/recover this view. Existing rows
    /// must remain bit-exact/monotone even on a later authenticated session.
    pub fn install_paged(&mut self,completed:PagedObjectCompleted,actual_sequence:u64)->Result<(),ObjectReplicaError>{
        self.require_binding(completed.binding)?;
        if !self.paged||completed.sequence!=actual_sequence||self.accepted_sequence.is_some_and(|s|s>actual_sequence){return Err(ObjectReplicaError::ForeignProfile);}
        let generation=self.next_generation()?;
        if let Some(previous)=&self.marks{
            // Base zero explicitly requests a full fresh cut (Host need not
            // guess the receiver's prior visual revision). The real retained
            // previous canonical rows still MUST be monotone on replacement.
            if completed.base_revision!=0&&completed.base_revision!=previous.revision(){return Err(ObjectReplicaError::RevisionMismatch);}
            previous.paged_successor(&completed.marks).map_err(ObjectReplicaError::InvalidMarks)?;}
        else if completed.base_revision!=0{return Err(ObjectReplicaError::RevisionMismatch);}
        self.marks=Some(completed.marks);self.accepted_sequence=Some(actual_sequence);self.generation=generation;Ok(())
    }
    /// Caller supplies actual accepted world source frontier. A stale/gapped
    /// or malformed object update never partially modifies the prior rows.
    pub fn apply_paged_delta(&mut self,authenticated:SessionBinding,actual_sequence:u64,bytes:&[u8])->Result<(),ObjectReplicaError>{
        self.require_binding(authenticated)?;if !self.paged{return Err(ObjectReplicaError::ForeignProfile);}
        let base=self.accepted_sequence.ok_or(ObjectReplicaError::NotReady)?;if actual_sequence<base{return Err(ObjectReplicaError::StaleSequence);}
        let result=(||{
            let marks=self.marks.as_mut().ok_or(ObjectReplicaError::NotReady)?;let changes=decode_paged_object_delta(authenticated,base,actual_sequence,marks.revision(),bytes)?;
            let generation=self.generation.checked_add(1).ok_or(ObjectReplicaError::GenerationExhausted)?;
            marks.apply_paged_changes(marks.revision(),&changes,&self.layout,&self.terrain).map_err(ObjectReplicaError::InvalidMarks)?;
            self.accepted_sequence=Some(actual_sequence);self.generation=generation;Ok(())
        })();if result.is_err(){self.accepted_sequence=None;}result
    }
    pub fn binding(&self) -> SessionBinding {
        self.binding
    }
    pub fn accepted_sequence(&self) -> Option<u64> {
        self.accepted_sequence
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn ready(&self) -> bool {
        self.accepted_sequence.is_some() && self.marks.is_some()
    }
    fn require_binding(&self, authenticated: SessionBinding) -> Result<(), ObjectReplicaError> {
        valid_binding(authenticated)?;
        if authenticated != self.binding {
            return Err(ObjectReplicaError::ForeignSession);
        }
        Ok(())
    }
    fn next_generation(&self) -> Result<u64, ObjectReplicaError> {
        self.generation
            .checked_add(1)
            .ok_or(ObjectReplicaError::GenerationExhausted)
    }
    /// A strictly newer authenticated session for the same peer/world hides
    /// prior presentation until an exact monotone snapshot is installed. Old
    /// marks remain private only as the rollback/loss witness. New world/epoch
    /// requires a new adapter, never a downgrade under this same identity.
    pub fn begin_session(
        &mut self,
        authenticated: SessionBinding,
    ) -> Result<(), ObjectReplicaError> {
        valid_binding(authenticated)?;
        if authenticated.world != self.binding.world
            || authenticated.peer != self.binding.peer
            || authenticated.session <= self.binding.session
        {
            return Err(ObjectReplicaError::ForeignSession);
        }
        let generation = self.next_generation()?;
        self.binding = authenticated;
        self.accepted_sequence = None;
        self.generation = generation;
        Ok(())
    }
    /// Exact initial/rejoin object snapshot from the authenticated host.
    /// Sequence is the object replication frontier for THIS session (not the
    /// ground-paid or movement frontier), 0 is a legal initial value. No
    /// same-session blind replacement; explicit fresh-session resync required.
    pub fn install_snapshot(
        &mut self,
        authenticated: SessionBinding,
        sequence: u64,
        snapshot: ObjectMarkSnapshot,
    ) -> Result<(), ObjectReplicaError> {
        self.require_binding(authenticated)?;
        if self.paged{return Err(ObjectReplicaError::ForeignProfile);}
        if self.ready() {
            return Err(ObjectReplicaError::AlreadyReady);
        }
        if sequence == u64::MAX {
            return Err(ObjectReplicaError::InvalidDelta);
        }
        let generation = self.next_generation()?;
        let (replacement, ids) =
            validate_world_snapshot(snapshot, &self.layout, &self.terrain, &self.known_ids)?;
        if let Some(previous) = &self.marks {
            successor(&previous.snapshot(), &replacement.snapshot(), |_| Ok(()))?;
        }
        self.marks = Some(replacement);
        self.known_ids = ids;
        self.accepted_sequence = Some(sequence);
        self.generation = generation;
        Ok(())
    }
    /// Accept only next contiguous authenticated host object update. Build a
    /// transactional replacement through canonical from_snapshot; any malformed
    /// row or unknown typed identity leaves prior state/frontier untouched.
    pub fn apply_delta(
        &mut self,
        authenticated: SessionBinding,
        sequence: u64,
        delta: ObjectReplicaDelta,
    ) -> Result<(), ObjectReplicaError> {
        self.require_binding(authenticated)?;
        if self.paged{return Err(ObjectReplicaError::ForeignProfile);}
        let frontier = self.accepted_sequence.ok_or(ObjectReplicaError::NotReady)?;
        if sequence <= frontier {
            return Err(ObjectReplicaError::StaleSequence);
        }
        if sequence == u64::MAX || frontier.checked_add(1) != Some(sequence) {
            return Err(ObjectReplicaError::SequenceGap);
        }
        if delta.edits.len() > MAX_OBJECT_REPLICA_EDITS {
            return Err(ObjectReplicaError::Oversize);
        }
        if delta.edits.is_empty()
            || delta.revision == u64::MAX
            || delta.revision <= delta.base_revision
            || delta.revision - delta.base_revision < delta.edits.len() as u64
        {
            return Err(ObjectReplicaError::InvalidDelta);
        }
        let previous = self
            .marks
            .as_ref()
            .ok_or(ObjectReplicaError::NotReady)?
            .snapshot();
        if delta.base_revision != previous.revision {
            return Err(ObjectReplicaError::RevisionMismatch);
        }
        let generation = self.next_generation()?;
        let mut groups = BTreeMap::<DecorId, Vec<ObjectMarkEntry>>::new();
        let mut count = previous.entries.len();
        for row in previous.entries {
            groups.entry(row.id).or_default().push(row);
        }
        let mut last = None;
        // Only a bounded, detached cosmetic witness. An oversized delta
        // still updates canonical marks normally but establishes a fresh
        // wetness baseline; never replay some arbitrary transaction prefix.
        let mut wet_rows = (delta.edits.len() <= MAX_OBJECT_WET_CHANGES)
            .then(|| Vec::with_capacity(delta.edits.len()));
        for edit in delta.edits {
            if last.is_some_and(|k| k >= (edit.id, edit.index)) {
                return Err(ObjectReplicaError::InvalidDelta);
            }
            last = Some((edit.id, edit.index));
            let group = groups.entry(edit.id).or_default();
            let index = usize::from(edit.index);
            let old_radius_m = group.get(index).map_or(0., |r| r.radius_m);
            if index < group.len() {
                let prior = &mut group[index];
                if !same_point(prior.point_m, edit.point_m) || !(edit.radius_m > prior.radius_m) {
                    return Err(ObjectReplicaError::NonMonotone);
                }
                // Canonical constructor below checks the finite valid radius.
                prior.radius_m = edit.radius_m;
            } else if index == group.len() {
                if count >= MAX_OBJECT_MARKS || group.len() >= MAX_MARKS_PER_OBJECT {
                    return Err(ObjectReplicaError::Oversize);
                }
                group.push(ObjectMarkEntry {
                    id: edit.id,
                    point_m: edit.point_m,
                    radius_m: edit.radius_m,
                });
                count += 1;
            } else {
                return Err(ObjectReplicaError::InvalidDelta);
            }
            if let Some(rows) = &mut wet_rows {
                rows.push(ObjectWetRowChange {id: edit.id,index,old_radius_m});
            }
        }
        let replacement = ObjectMarkSnapshot {
            revision: delta.revision,
            entries: groups.into_values().flatten().collect(),
        };
        let (mut marks, ids) =
            validate_world_snapshot(replacement, &self.layout, &self.terrain, &self.known_ids)?;
        // All canonical validation and fallible work completed. Move only
        // ephemeral history from the previously confirmed marks immediately
        // before publishing the replacement. Snapshot/rejoin uses its own
        // empty baseline and never enters here.
        let previous = self.marks.as_mut().expect("validated ready marks");
        marks.retain_replica_wetness(previous,wet_rows.as_deref());
        self.marks = Some(marks);
        self.known_ids = ids;
        self.accepted_sequence = Some(sequence);
        self.generation = generation;
        Ok(())
    }
    /// Only a current confirmed immutable presentation read is exposed. No
    /// `&mut GlobalObjectMarks`, contact confirmation, payment or pulse API.
    pub fn read(&self) -> Option<&dyn ConfirmedObjectFrostRead> {
        self.ready()
            .then_some(self as &dyn ConfirmedObjectFrostRead)
    }
    pub fn snapshot(&self) -> Option<ObjectMarkSnapshot> {
        (!self.paged&&self.ready()).then(||self.marks.as_ref().expect("ready marks").snapshot())
    }
}
impl ConfirmedObjectFrostRead for GuestObjectReplica {
    fn revision(&self) -> u64 {
        self.marks
            .as_ref()
            .map_or(0, ConfirmedObjectFrostRead::revision)
    }
    fn scalar_at(&self, site: &ObjectFrostSite) -> Option<u8> {
        if self.ready() {
            self.marks.as_ref()?.scalar_at(site)
        } else {
            None
        }
    }
    fn coverage_at(&self, site: &ObjectFrostSite) -> Option<f32> {
        if self.ready() {
            self.marks.as_ref()?.coverage_at(site)
        } else {
            None
        }
    }
    fn presentation_stamp(&self) -> Option<crate::global_object_frost::ObjectPresentationStamp> {
        if !self.ready() { return None; }
        Some(crate::global_object_frost::ObjectPresentationStamp {
            revision: self.revision(),
            generation: self.generation,
        })
    }
    fn visit_mark_deltas_since(&self, revision:u64,
        visit:&mut dyn FnMut(usize,ObjectMarkEntry)) -> Option<u64> {
        if self.ready() {self.marks.as_ref()?.visit_mark_deltas_since(revision,visit)} else {None}
    }
    fn visit_wet_changes_since(
        &self, revision: u64, visit: &mut dyn FnMut(&ObjectWetChange),
    ) -> Option<u64> {
        if self.ready() {
            self.marks.as_ref()?.visit_wet_changes_since(revision,visit)
        } else {
            None
        }
    }
    fn visit_marks_for_id(&self,id:DecorId,visit:&mut dyn FnMut(ObjectMarkEntry))->bool {
        self.ready() && self.marks.as_ref().is_some_and(|m|m.visit_marks_for_id(id,visit))
    }
    fn visit_marks(&self, visit: &mut dyn FnMut(ObjectMarkEntry)) -> bool {
        self.ready() && self.marks.as_ref().is_some_and(|marks| marks.visit_marks(visit))
    }
}
