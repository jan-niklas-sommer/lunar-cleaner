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
    },
    layout::{ForestLayout, NodeId, VegetationId, VillageId},
    preview_world_placements::{PlacementId, place_village},
    terrain::ForestTerrain,
    transport::SessionBinding,
};
use bevy::prelude::{Resource, Vec3};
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
#[derive(Resource)]
pub struct GuestObjectReplica {
    binding: SessionBinding,
    terrain: Arc<ForestTerrain>,
    layout: Arc<ForestLayout>,
    marks: Option<GlobalObjectMarks>,
    known_ids: BTreeSet<DecorId>,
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
            known_ids: BTreeSet::new(),
            accepted_sequence: None,
            generation: 0,
        })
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
        self.ready()
            .then(|| self.marks.as_ref().expect("ready marks").snapshot())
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
    fn visit_wet_changes_since(
        &self, revision: u64, visit: &mut dyn FnMut(&ObjectWetChange),
    ) -> Option<u64> {
        if self.ready() {
            self.marks.as_ref()?.visit_wet_changes_since(revision,visit)
        } else {
            None
        }
    }
    fn visit_marks(&self, visit: &mut dyn FnMut(ObjectMarkEntry)) -> bool {
        self.ready() && self.marks.as_ref().is_some_and(|marks| marks.visit_marks(visit))
    }
}
