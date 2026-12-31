//! E249 host-only remote collision/support residency. A single WorldSupport
//! holds the union of actual authored villages needed by active remote peers.
//! No scene entities, asset handles, terrain replacement, client pose or save.
use crate::{
    global_peer_movement::{GlobalPeerMovement, HostSpawn, PeerGroundedCheckpoint, PeerMovementSource, PeerMovementSupportRead, PeerMovementError, PeerTick},
    layout::{ForestLayout, VillageId},
    preview_world_placements::place_village,
    preview_world_support::{NormalHomebasePlan,WorldSupport},
    replica::WorldIdentity,
    terrain::ForestTerrain,
    transport::SessionBinding,
};
use bevy::{math::DVec3, prelude::Resource};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

// World placement keeps actual authored plot corners within the clearing and
// connects them via <=15m entry routes; add a conservative margin for approach
// stairs, authored broad-phase and avatar body radius. This is a query band,
// never a new collider, placement, road or movement rule.
const PORTAL_MARGIN_M: f64 = 20.;
const MAX_PEERS: usize = 64;
// Tiny numerical guard for normalized body/frame comparisons. This is
// coverage uncertainty, not a physical radius, collider or movement buff.
const CENTER_EPS_M:f64=0.00001;
const FRAME_COVER_MARGIN_M:f64=0.001;
/// An ordinary real no-spawn result, not a damaged movement/support owner.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum PeerConnectAdmission{Admitted,Denied}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeerSupportPolicy {
    pub max_active_peers: usize,
    pub max_known_peers: usize,
    pub max_villages_per_observer: usize,
    pub max_resident_villages: usize,
    pub enter_m: f64,
    pub retain_m: f64,
    /// Maximum caller query distance beyond the last accepted host pose.
    /// Includes ordinary per-tick movement and requested local reach. No
    /// remote-world query may silently fall back to bare terrain outside it.
    pub query_radius_m: f64,
}
impl Default for PeerSupportPolicy {
    fn default() -> Self {
        Self {
            max_active_peers: 4,
            max_known_peers: 64,
            max_villages_per_observer: 4,
            max_resident_villages: 24,
            enter_m: 120.,
            retain_m: 150.,
            query_radius_m: 24.,
        }
    }
}
impl PeerSupportPolicy {
    fn valid(self, radius: f64) -> bool {
        (1..=MAX_PEERS).contains(&self.max_known_peers)
            && (1..=self.max_known_peers).contains(&self.max_active_peers)
            && (1..=128).contains(&self.max_resident_villages)
            && (1..=self.max_resident_villages).contains(&self.max_villages_per_observer)
            && self.query_radius_m.is_finite()
            && self.query_radius_m > 0.
            && self.enter_m.is_finite()
            && self.enter_m >= self.query_radius_m + 5.
            && self.retain_m.is_finite()
            && self.retain_m > self.enter_m
            && self.retain_m < radius * std::f64::consts::PI
    }
}
#[derive(Clone, Debug)]
struct Active {
    binding: SessionBinding,
    direction: DVec3,
    read:PeerMovementSupportRead,
    villages: BTreeSet<VillageId>,
}
#[derive(Clone, Debug)]
struct Pending {
    binding: SessionBinding,
    centers: Vec<DVec3>,
    villages: BTreeSet<VillageId>,
}
#[derive(Clone, Copy, Debug)]
struct Known {
    last_session: u64,
    retained:PeerGroundedCheckpoint,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PeerSupportStats {
    pub active_observers: usize,
    pub pending_joins: usize,
    pub resident_villages: usize,
    pub resident_buildings: usize,
    pub total_loaded: u64,
    pub total_unloaded: u64,
}
#[derive(Resource)]
pub struct GlobalPeerSupport {
    world: WorldIdentity,
    terrain: Arc<ForestTerrain>,
    layout: Arc<ForestLayout>,
    policy: PeerSupportPolicy,
    source:Option<PeerMovementSource>,
    explicit_source_bound:bool,
    ended_or_faulted:bool,
    normal_plan:Option<NormalHomebasePlan>,
    active: BTreeMap<u64, Active>,
    pending: BTreeMap<u64, Pending>,
    known: BTreeMap<u64, Known>,
    resident: BTreeSet<VillageId>,
    support: WorldSupport,
    total_loaded: u64,
    total_unloaded: u64,
}
fn unit(q: DVec3) -> Result<DVec3, String> {
    if !q.is_finite() || q.abs().max_element() == 0. {
        return Err("invalid host observer direction".into());
    }
    (q / q.abs().max_element())
        .try_normalize()
        .filter(|v| v.is_finite())
        .ok_or("invalid host observer direction".into())
}
fn arc_distance(a: DVec3, b: DVec3, r: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * r
}
impl GlobalPeerSupport {
    pub fn new(
        world: WorldIdentity,
        terrain: Arc<ForestTerrain>,
        layout: Arc<ForestLayout>,
        policy: PeerSupportPolicy,
    ) -> Result<Self, String> {
        SessionBinding::new(world, 1, 1).map_err(|_| "invalid peer support world")?;
        if !layout.matches_terrain(&terrain) || !policy.valid(terrain.radius_m()) {
            return Err("invalid peer support layout/terrain/policy".into());
        }
        Ok(Self {
            world,
            terrain,
            layout,
            policy,
            source:None,
            explicit_source_bound:false,
            ended_or_faulted:false,
            normal_plan:None,
            active: BTreeMap::new(),
            pending: BTreeMap::new(),
            known: BTreeMap::new(),
            resident: BTreeSet::new(),
            support: WorldSupport::default(),
            total_loaded: 0,
            total_unloaded: 0,
        })
    }
    /// Explicit native attachment to the actual sole movement owner and
    /// canonical shared terrain/layout Arcs. No reconstructed equivalent
    /// layout, alternate terrain or same-profile substitute simulator.
    /// Existing standalone fixtures keep new()/their historical seam;
    /// all explicit authenticated-frame methods require this bound source.
    pub(crate) fn new_bound(
        world:WorldIdentity,terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>,policy:PeerSupportPolicy,
        movement:&GlobalPeerMovement,
    )->Result<Self,String>{
        if movement.active_count()!=0||!movement.matches_support_world(world,&terrain){
            return Err("peer support must bind actual matching movement owner before peers connect".into());
        }
        let mut support=Self::new(world,terrain,layout,policy)?;
        support.source=Some(movement.support_source());
        support.explicit_source_bound=true;
        Ok(support)
    }
    /// Explicit selected HD network profile only. The caller has the actual
    /// verified original HomebasePlan from the current native activation
    /// proof; normal support uses that exact immutable original geometry in
    /// the peer village union, not the historical bare-earth fallback.
    /// No paid station or dynamic door owner is part of this network profile.
    pub(crate) fn new_bound_normal(world:WorldIdentity,terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>,
        policy:PeerSupportPolicy,movement:&GlobalPeerMovement,plan:&NormalHomebasePlan,
        selected_plan:&[u8],fallback:HostSpawn,local_foot:DVec3)->Result<Self,String>{
        Self::new_bound_normal_with_station(world,terrain,layout,policy,movement,plan,selected_plan,fallback,local_foot,None)
    }
    pub(crate) fn new_bound_combined(world:WorldIdentity,terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>,
        policy:PeerSupportPolicy,movement:&GlobalPeerMovement,plan:&NormalHomebasePlan,selected_plan:&[u8],fallback:HostSpawn,
        local_foot:DVec3,actual:&WorldSupport,paid_wings:usize)->Result<Self,String>{
        Self::new_bound_normal_with_station(world,terrain,layout,policy,movement,plan,selected_plan,fallback,local_foot,Some((actual,paid_wings)))
    }
    fn new_bound_normal_with_station(world:WorldIdentity,terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>,
        policy:PeerSupportPolicy,movement:&GlobalPeerMovement,plan:&NormalHomebasePlan,selected_plan:&[u8],fallback:HostSpawn,
        local_foot:DVec3,station:Option<(&WorldSupport,usize)>)->Result<Self,String>{
        if !plan.matches(&terrain,&layout)||plan.frozen_selection_bytes().as_slice()!=selected_plan{
            return Err("foreign actual selected normal peer Base plan".into());
        }
        let mut out=Self::new_bound(world,terrain,layout,policy,movement)?;
        out.support.install_normal_homebase(&out.terrain,&out.layout,plan)?;
        if let Some((actual,wings))=station{out.support.mirror_normal_station_from(actual,plan,wings)?;}
        // Prove the same actual selected local fallback on the real
        // canonical union *before* opening the Host ticket. No fake
        // pending SessionBinding, second terrain, or guessed floor.
        let direction=unit(fallback.direction)?;
        for id in out.select(direction,&BTreeSet::new())?{
            let placed=place_village(&out.layout,&out.terrain,id)?;
            out.support.load_for_layout(&out.terrain,&out.layout,&placed)?;
            out.resident.insert(id);
        }
        let actual=out.support.walkable_ground(&out.terrain,direction)
            .ok_or("actual original peer fallback has no canonical support")?;
        if actual.distance(local_foot)>CENTER_EPS_M
            ||out.support.movement_blocked(actual,actual,movement.support_max_body_height(),0.){
            return Err("actual selected original fallback differs between canonical/local support".into());
        }
        out.total_loaded=out.resident.len() as u64;
        out.normal_plan=Some(plan.clone());
        Ok(out)
    }
    /// Same peer owner, no current peers while a new paid stationary wing
    /// is installed. Subsequent residency changes retain this exact support.
    pub(crate) fn mirror_combined_station(&mut self,movement:&GlobalPeerMovement,plan:&NormalHomebasePlan,actual:&WorldSupport,wings:usize)->Result<(),String>{
        self.check_movement(movement)?;
        if self.normal_plan.as_ref()!=Some(plan)||!self.active.is_empty()||!self.pending.is_empty()||movement.active_count()!=0{
            return Err("combined paid Station support cannot change during authenticated peer movement".into());
        }
        self.support.mirror_normal_station_from(actual,plan,wings)
    }
    pub(crate) fn matches_normal_source(&self,world:WorldIdentity,terrain:&ForestTerrain,layout:&ForestLayout,
        movement:&GlobalPeerMovement,plan:&NormalHomebasePlan)->bool{
        self.matches_actual_source(world,terrain,layout,movement)&&self.normal_plan.as_ref()==Some(plan)
    }
    fn check_movement(&self,movement:&GlobalPeerMovement)->Result<(),String>{
        if self.ended_or_faulted||!movement.matches_support_world(self.world,&self.terrain)
            ||self.source.as_ref().is_some_and(|s|!movement.matches_support_source(s)){
            return Err("foreign actual peer movement owner/terrain/profile".into());
        }
        Ok(())
    }
    fn bind_if_unbound(&mut self,movement:&GlobalPeerMovement){
        if self.source.is_none(){self.source=Some(movement.support_source());}
    }
    pub(crate) fn matches_actual_source(&self,world:WorldIdentity,terrain:&ForestTerrain,layout:&ForestLayout,
        movement:&GlobalPeerMovement)->bool {
        self.explicit_source_bound&&!self.ended_or_faulted&&self.world==world
            &&std::ptr::eq(self.terrain.as_ref(),terrain)&&std::ptr::eq(self.layout.as_ref(),layout)
            &&self.source.as_ref().is_some_and(|s|movement.matches_support_source(s))
            &&movement.matches_support_world(world,terrain)
    }
    pub fn stats(&self) -> PeerSupportStats {
        PeerSupportStats {
            active_observers: self.active.len(),
            pending_joins: self.pending.len(),
            resident_villages: self.resident.len(),
            resident_buildings: self.support.buildings().count(),
            total_loaded: self.total_loaded,
            total_unloaded: self.total_unloaded,
        }
    }
    pub fn village_ids(&self) -> impl Iterator<Item = VillageId> + '_ {
        self.resident.iter().copied()
    }
    fn require_binding(&self, b: SessionBinding) -> Result<(), String> {
        SessionBinding::new(b.world, b.peer, b.session)
            .map_err(|_| "invalid peer support binding")?;
        if self.ended_or_faulted||b.world != self.world {
            return Err("foreign, ended or faulted peer support world".into());
        }
        Ok(())
    }
    fn select(
        &self,
        dir: DVec3,
        prior: &BTreeSet<VillageId>,
    ) -> Result<BTreeSet<VillageId>, String> {
        let mut mandatory = BTreeSet::new();
        let mut retained = Vec::new();
        for anchor in self.layout.villages() {
            // Every possible plot, portal and approach in this clearing is
            // included before even the first physics substep enters it.
            let distance = (arc_distance(dir, anchor.direction, self.terrain.radius_m())
                - anchor.clearing_radius_m
                - PORTAL_MARGIN_M)
                .max(0.);
            if distance <= self.policy.enter_m {
                mandatory.insert(anchor.id);
            } else if distance <= self.policy.retain_m && prior.contains(&anchor.id) {
                retained.push((distance, anchor.id));
            }
        }
        if mandatory.len() > self.policy.max_villages_per_observer {
            return Err("peer support mandatory village coverage exceeds observer budget".into());
        }
        retained.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let free = self.policy.max_villages_per_observer - mandatory.len();
        mandatory.extend(retained.into_iter().take(free).map(|p| p.1));
        Ok(mandatory)
    }
    fn desired(
        &self,
        active: &BTreeMap<u64, Active>,
        pending: &BTreeMap<u64, Pending>,
    ) -> Result<BTreeSet<VillageId>, String> {
        let observer_count = active
            .keys()
            .chain(pending.keys())
            .collect::<BTreeSet<_>>()
            .len();
        if observer_count > self.policy.max_active_peers {
            return Err("peer support observer budget exceeded".into());
        }
        let ids = active
            .values()
            .flat_map(|x| x.villages.iter().copied())
            .chain(pending.values().flat_map(|x| x.villages.iter().copied()))
            .collect::<BTreeSet<_>>();
        if ids.len() > self.policy.max_resident_villages {
            return Err("peer support total village budget exceeded".into());
        }
        Ok(ids)
    }
    /// Transactional staging: actual stable village/portal/road geometry only.
    /// Old residents survive until all new canonical loads succeed; failed
    /// additions are rolled back and no partial observer state is published.
    fn apply(
        &mut self,
        active: BTreeMap<u64, Active>,
        pending: BTreeMap<u64, Pending>,
    ) -> Result<(), String> {
        let desired = self.desired(&active, &pending)?;
        let additions = desired
            .difference(&self.resident)
            .copied()
            .collect::<Vec<_>>();
        let removals = self
            .resident
            .difference(&desired)
            .copied()
            .collect::<Vec<_>>();
        let mut staged = Vec::new();
        for id in additions {
            let result = place_village(&self.layout, &self.terrain, id).and_then(|v| {
                self.support
                    .load_for_layout(&self.terrain, &self.layout, &v)
            });
            if let Err(error) = result {
                for id in staged {
                    self.support.unload(id);
                }
                return Err(error);
            }
            staged.push(id);
        }
        for id in &removals {
            self.support.unload(*id);
        }
        self.total_loaded = self.total_loaded.saturating_add(staged.len() as u64);
        self.total_unloaded = self.total_unloaded.saturating_add(removals.len() as u64);
        self.resident = desired;
        self.active = active;
        self.pending = pending;
        Ok(())
    }
    fn actual_read(&self,movement:&GlobalPeerMovement,binding:SessionBinding)->Result<PeerMovementSupportRead,String>{
        self.require_binding(binding)?;
        self.check_movement(movement)?;
        let read=movement.support_read(binding).map_err(|e|format!("host movement observer unavailable: {e:?}"))?;
        if read.snapshot().binding!=binding||read.retained().binding()!=binding||read.owner_tick()!=movement.last_tick(){
            return Err("foreign or stale actual movement support read".into());
        }
        Ok(read)
    }
    fn read_follows(old:PeerMovementSupportRead,next:PeerMovementSupportRead)->bool{
        let a=old.snapshot();let b=next.snapshot();
        a.binding==b.binding&&b.accepted_through>=a.accepted_through
            &&b.simulated_through>=a.simulated_through&&b.simulated_through<=b.accepted_through
            &&old.owner_tick().is_none_or(|t|next.owner_tick().is_some_and(|n|n>=t))
            &&a.simulated_tick.is_none_or(|t|b.simulated_tick.is_some_and(|n|n>=t))
    }
    /// Authenticated host connection event only. Before GlobalPeerMovement's
    /// connect, load both its trusted host fallback and our last accepted
    /// grounded snapshot (if any). This preserves actual raised indoor support
    /// on rejoin even after disconnected geometry was evicted. No guest pose.
    pub fn prepare_connect(
        &mut self,
        binding: SessionBinding,
        fallback: HostSpawn,
    ) -> Result<&WorldSupport, String> {
        let retained=self.known.get(&binding.peer).map(|k|k.retained);
        self.prepare_with_checkpoint(binding,fallback,retained,false)
    }
    /// Explicit actual native join preparation: use the ONE movement owner's
    /// real retained dry checkpoint, including when its last valid point was
    /// a raised indoor floor and the later body became invalid or swam.
    /// If residency/movement do not share the known session frontier, do not
    /// synthesize support or choose a bare-earth spawn from the old cache.
    pub(crate) fn prepare_authenticated_connect(&mut self,movement:&GlobalPeerMovement,
        world:WorldIdentity,terrain:&ForestTerrain,layout:&ForestLayout,binding:SessionBinding,fallback:HostSpawn)
        ->Result<&WorldSupport,String>{
        self.prepare_authenticated_connect_inner(movement,world,terrain,layout,binding,fallback,false)
    }
    fn prepare_authenticated_connect_inner(&mut self,movement:&GlobalPeerMovement,
        world:WorldIdentity,terrain:&ForestTerrain,layout:&ForestLayout,binding:SessionBinding,fallback:HostSpawn,strict_retained:bool)
        ->Result<&WorldSupport,String>{
        if !self.matches_actual_source(world,terrain,layout,movement)||movement.active_count()!=self.active.len(){
            return Err("actual peer support connection owner mismatch".into());
        }
        self.require_binding(binding)?;
        if !self.pending.is_empty(){return Err("another actual peer support join pending".into());}
        for observer in self.active.values(){
            if !Self::read_follows(observer.read,self.actual_read(movement,observer.binding)?){
                return Err("actual existing peer support frontier differs before join".into());
            }
        }
        let retained=movement.support_checkpoint_for_reconnect(binding)
            .map_err(|e|format!("actual retained peer checkpoint unavailable: {e:?}"))?;
        match (self.known.get(&binding.peer),retained) {
            (None,None)=>{},
            (Some(known),Some(actual)) if known.last_session==actual.binding().session
                &&actual.binding().peer==binding.peer&&actual.binding().world==binding.world=>{},
            _=>return Err("actual retained checkpoint and support session frontier differ".into()),
        }
        self.prepare_with_checkpoint(binding,fallback,retained,strict_retained)
    }
    fn prepare_with_checkpoint(&mut self,binding:SessionBinding,fallback:HostSpawn,
        retained:Option<PeerGroundedCheckpoint>,strict_retained:bool)->Result<&WorldSupport,String>{
        self.require_binding(binding)?;
        if self.pending.contains_key(&binding.peer)
            || self
                .known
                .get(&binding.peer)
                .is_some_and(|k| binding.session <= k.last_session)
        {
            return Err("stale or pending peer support session".into());
        }
        if !self.known.contains_key(&binding.peer)
            && self.known.len()
                + self
                    .pending
                    .keys()
                    .filter(|p| !self.known.contains_key(p))
                    .count()
                >= self.policy.max_known_peers
        {
            return Err("known peer support capacity".into());
        }
        let mut centers=Vec::new();let mut villages=BTreeSet::new();
        if !strict_retained||retained.is_none(){
            let fallback_direction=unit(fallback.direction)?;
            centers.push(fallback_direction);villages.extend(self.select(fallback_direction,&BTreeSet::new())?);
        }
        if let Some(checkpoint)=retained{
            let prior=checkpoint.binding();
            if prior.world!=binding.world||prior.peer!=binding.peer||prior.session>=binding.session
                ||self.known.get(&binding.peer).is_none_or(|k|k.last_session!=prior.session){
                return Err("foreign or future retained peer support checkpoint".into());
            }
            let q=unit(checkpoint.direction())?;
            centers.push(q);
            villages.extend(self.select(q,&BTreeSet::new())?);
        }
        let mut pending = self.pending.clone();
        pending.insert(
            binding.peer,
            Pending {
                binding,
                centers,
                villages,
            },
        );
        self.apply(self.active.clone(), pending)?;
        Ok(&self.support)
    }
    /// One actual ordered authenticated connection, with the selected
    /// normal Base and both retained/fallback village candidates prepared
    /// before the real movement owner tries either. Unknown scene proof is
    /// not a clear spawn or guessed obstruction: it aborts the transaction.
    /// A known outside-near or genuinely obstructed *candidate* may still
    /// fall back to another independently verified candidate.
    pub(crate) fn connect_authenticated(&mut self,movement:&mut GlobalPeerMovement,
        world:WorldIdentity,terrain:&ForestTerrain,layout:&ForestLayout,binding:SessionBinding,fallback:HostSpawn,
        obstacle:impl FnMut(SessionBinding,DVec3,f64)->Result<bool,PeerMovementError>)->Result<PeerConnectAdmission,String>{
        self.connect_authenticated_inner(movement,world,terrain,layout,binding,fallback,false,obstacle)
    }
    pub(crate) fn connect_authenticated_split(&mut self,movement:&mut GlobalPeerMovement,
        world:WorldIdentity,terrain:&ForestTerrain,layout:&ForestLayout,binding:SessionBinding,fallback:HostSpawn,
        local_support:&WorldSupport,obstacle:impl FnMut(SessionBinding,DVec3,f64)->Result<bool,PeerMovementError>)
        ->Result<PeerConnectAdmission,String>{
        if self.normal_plan.is_none()||local_support.native_doors().is_some(){return Err("actual selected local split spawn support unavailable".into());}
        self.support.mirror_arid_rock_support(local_support);
        self.connect_authenticated_inner(movement,world,terrain,layout,binding,fallback,true,obstacle)
    }
    fn connect_authenticated_inner(&mut self,movement:&mut GlobalPeerMovement,
        world:WorldIdentity,terrain:&ForestTerrain,layout:&ForestLayout,binding:SessionBinding,fallback:HostSpawn,
        strict_retained:bool,mut obstacle:impl FnMut(SessionBinding,DVec3,f64)->Result<bool,PeerMovementError>)->Result<PeerConnectAdmission,String>{
        let (connected,unknown)={
            let support=self.prepare_authenticated_connect_inner(movement,world,terrain,layout,binding,fallback,strict_retained)?;
            let mut unknown=None;
            let mut verify=|b,foot,h|{
                if unknown.is_some(){return true;}
                match obstacle(b,foot,h){
                    Ok(blocked)=>blocked,
                    Err(error)=>{unknown=Some(error);true}
                }
            };
            let connected=if strict_retained{movement.connect_retained_only(binding,terrain,support,fallback,&mut verify)}
                else{movement.connect(binding,terrain,support,fallback,&mut verify)};
            (connected,unknown)
        };
        match (connected,unknown){
            (Ok(_),None)=>{
                if let Err(error)=self.finish_connect(binding,movement){
                    // Actual movement already accepted its new slot. Never
                    // leave this potentially unobserved lifetime publishable.
                    let _=movement.disconnect(binding);
                    self.clear();
                    return Err(error);
                }
                Ok(PeerConnectAdmission::Admitted)
            }
            (Err(error),unknown)=>{
                if let Err(cancel)=self.cancel_connect(binding){self.clear();return Err(cancel);}
                // No canonical movement admission occurred. A known genuine
                // absence of spawn remains ordinary only after exact rollback.
                // Unknown source or authority failure stays a fatal error.
                if error==PeerMovementError::InvalidSpawn&&unknown.is_none(){return Ok(PeerConnectAdmission::Denied);}
                Err(format!("actual authenticated peer spawn fault: {:?}",unknown.unwrap_or(error)))
            }
            (Ok(_),Some(error))=>{
                // Defensive: the actual callback denies all candidates
                // after the first unknown; even an unexpected successful
                // movement result must never escape as a trusted body.
                let _=movement.disconnect(binding);
                self.clear();Err(format!("unverified actual peer spawn: {error:?}"))
            }
        }
    }
    /// Call only after successful GlobalPeerMovement::connect. Read the actual
    /// accepted snapshot, not the requested fallback; drop unused candidate
    /// villages. If the movement chose an unprepared checkpoint, fail closed.
    pub fn finish_connect(
        &mut self,
        binding: SessionBinding,
        movement: &GlobalPeerMovement,
    ) -> Result<(), String> {
        self.require_binding(binding)?;
        let proposal = self
            .pending
            .get(&binding.peer)
            .filter(|p| p.binding == binding)
            .ok_or("unprepared peer support join")?;
        let expected_count=self.active.len()+usize::from(!self.active.contains_key(&binding.peer));
        if self.explicit_source_bound&&movement.active_count()!=expected_count{
            return Err("actual peer support connection set differs at join finalization".into());
        }
        for observer in self.active.values().filter(|a|a.binding.peer!=binding.peer){
            if !Self::read_follows(observer.read,self.actual_read(movement,observer.binding)?){
                return Err("actual existing peer support frontier differs while finishing join".into());
            }
        }
        let read=self.actual_read(movement,binding)?;
        let snap=read.snapshot();
        let direction=unit(snap.direction)?;
        let retained=read.retained();
        // Exactly the freshly accepted actual connect result, no simulated
        // or already advanced ingress pose can finalize a prepared join.
        if !read.pose_valid()||!snap.grounded||snap.simulated_tick.is_some()
            ||snap.accepted_through!=0||snap.simulated_through!=0
            ||arc_distance(unit(retained.direction())?,direction,self.terrain.radius_m())>=CENTER_EPS_M
            ||(retained.foot_radius_m()-snap.foot_body.length()).abs()>CENTER_EPS_M{
            return Err("actual freshly accepted grounded peer join no longer matches preparation".into());
        }
        let villages = self.select(direction, &BTreeSet::new())?;
        if !proposal
            .centers
            .iter()
            .any(|q| arc_distance(*q, direction, self.terrain.radius_m()) < CENTER_EPS_M)
            || !villages.is_subset(&proposal.villages)
        {
            return Err("accepted join outside prepared host support".into());
        }
        let mut active = self.active.clone();
        active.insert(
            binding.peer,
            Active {
                binding,
                direction,
                read,
                villages,
            },
        );
        let mut pending = self.pending.clone();
        pending.remove(&binding.peer);
        self.apply(active, pending)?;
        self.known.insert(
            binding.peer,
            Known {
                last_session: binding.session,
                retained,
            },
        );
        self.bind_if_unbound(movement);
        Ok(())
    }
    /// Roll back an unsuccessful movement connect. An old active session, if
    /// still live, retains its original collision residency and checkpoint.
    pub fn cancel_connect(&mut self, binding: SessionBinding) -> Result<(), String> {
        self.require_binding(binding)?;
        if self
            .pending
            .get(&binding.peer)
            .is_none_or(|p| p.binding != binding)
        {
            return Err("stale pending peer support session".into());
        }
        let mut pending = self.pending.clone();
        pending.remove(&binding.peer);
        self.apply(self.active.clone(), pending)
    }
    /// Host must call before each GlobalPeerMovement::tick and immediately
    /// after a successful tick (also before a disconnect). No list of client
    /// positions: enumerate our exact authenticated bindings and read the
    /// host simulator's current snapshots. The single union is safe for the
    /// existing all-peer tick. Failure means DO NOT simulate using old support.
    pub fn refresh(&mut self, movement: &GlobalPeerMovement) -> Result<&WorldSupport, String> {
        self.check_movement(movement)?;
        if !self.pending.is_empty() || movement.active_count() != self.active.len() {
            return Err("incomplete peer support connection set".into());
        }
        let mut active = self.active.clone();
        let mut known = self.known.clone();
        for observer in active.values_mut() {
            let read=self.actual_read(movement,observer.binding)?;
            if !Self::read_follows(observer.read,read){return Err("actual peer support frame regressed".into());}
            let direction=unit(read.snapshot().direction)?;
            observer.villages=self.select(direction,&observer.villages)?;
            observer.direction=direction;
            observer.read=read;
            let checkpoint=known.get_mut(&observer.binding.peer).ok_or("missing peer support checkpoint")?;
            if checkpoint.last_session!=observer.binding.session{return Err("foreign peer support retained session".into());}
            // This is the actual movement checkpoint; never overwrite it
            // merely because the newest snapshot claims grounded.
            checkpoint.retained=read.retained();
        }
        self.apply(active, self.pending.clone())?;
        self.known = known;
        self.bind_if_unbound(movement);
        Ok(&self.support)
    }
    /// Actual fixed pre-frame support query for every reached candidate.
    /// Values outside the certified canonical neighbourhood are UNKNOWN,
    /// never silently simulated against empty WorldSupport.
    fn covered_sweep(&self,binding:SessionBinding,from:DVec3,to:DVec3,height_m:f64,max_body_m:f64)->bool{
        if binding.world!=self.world||!height_m.is_finite()||height_m<=0.||height_m>max_body_m
            ||!from.is_finite()||!to.is_finite(){return false;}
        let Some(observer)=self.active.get(&binding.peer).filter(|a|a.binding==binding&&a.read.pose_valid())else{return false;};
        let radius=self.terrain.radius_m();
        let (Ok(a),Ok(b))=(unit(from),unit(to))else{return false;};
        [a,b].into_iter().all(|q|arc_distance(q,observer.direction,radius)<=self.policy.query_radius_m)
    }
    /// Strict future Host-owner integration: one actual authoritative staged
    /// peer tick, using existing canonical union and actual frozen movement
    /// speeds. Both active/passive slices and stationary validation share
    /// this pre-frame proof. Over-budget even before moving, a stale/invalid
    /// body, or an out-of-coverage substep fails closed. Native still supplies
    /// separately actual tree/paid/body blocker source.
    pub(crate) fn simulate_verified_frame(&mut self,movement:&mut GlobalPeerMovement,
        world:WorldIdentity,terrain:&ForestTerrain,layout:&ForestLayout,host_tick:u64,host_dt_s:f64,
        obstacle:impl FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>)
        ->Result<Vec<PeerTick>,String>{
        self.simulate_verified_frame_inner(movement,world,terrain,layout,host_tick,host_dt_s,None,obstacle)
    }
    /// First selected near-only HD Host integration. Even the real
    /// independent structure union must agree with the currently published
    /// original local support for BOTH ends of each actual candidate.
    /// No local unknown/absent geometry becomes remote bare terrain.
    pub(crate) fn simulate_verified_near_frame(&mut self,movement:&mut GlobalPeerMovement,
        world:WorldIdentity,terrain:&ForestTerrain,layout:&ForestLayout,host_tick:u64,host_dt_s:f64,
        local_support:&WorldSupport,obstacle:impl FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>)
        ->Result<Vec<PeerTick>,String>{
        if self.normal_plan.is_none()||local_support.native_doors().is_some(){
            return Err("actual selected fixed original near support unavailable".into());
        }
        self.simulate_verified_frame_inner(movement,world,terrain,layout,host_tick,host_dt_s,Some(local_support),obstacle)
    }
    /// Actual selected local splitscreen shares one published support source.
    /// Both independent observer regions must still agree with canonical
    /// structure support; immutable original arid-rock support is the very
    /// same published Arc, not a separately guessed model/collision hull.
    pub(crate) fn simulate_verified_split_frame(&mut self,movement:&mut GlobalPeerMovement,
        world:WorldIdentity,terrain:&ForestTerrain,layout:&ForestLayout,host_tick:u64,host_dt_s:f64,
        local_support:&WorldSupport,obstacle:impl FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>)
        ->Result<Vec<PeerTick>,String>{
        if self.normal_plan.is_none()||local_support.native_doors().is_some(){
            return Err("actual selected local split support unavailable".into());
        }
        self.support.mirror_arid_rock_support(local_support);
        self.simulate_verified_frame_inner(movement,world,terrain,layout,host_tick,host_dt_s,Some(local_support),obstacle)
    }
    fn simulate_verified_frame_inner(&mut self,movement:&mut GlobalPeerMovement,
        world:WorldIdentity,terrain:&ForestTerrain,layout:&ForestLayout,host_tick:u64,host_dt_s:f64,
        local_support:Option<&WorldSupport>,
        mut obstacle:impl FnMut(SessionBinding,DVec3,DVec3,f64)->Result<bool,PeerMovementError>)
        ->Result<Vec<PeerTick>,String>{
        if !self.matches_actual_source(world,terrain,layout,movement){
            return Err("actual bound peer frame terrain/layout/movement owner differs".into());
        }
        let bound=movement.support_frame_arc_bound(host_tick,host_dt_s)
            .map_err(|e|format!("actual peer frame bound: {e:?}"))?;
        if bound+FRAME_COVER_MARGIN_M>self.policy.query_radius_m{
            return Err("actual frozen peer travel exceeds certified support query coverage".into());
        }
        self.refresh(movement)?;
        if self.active.values().any(|a|!a.read.pose_valid()||a.read.owner_tick()!=movement.last_tick()){
            return Err("actual peer body is unverified before movement frame".into());
        }
        let body=movement.support_max_body_height();
        let out=movement.tick_with_sweep_checked(terrain,&self.support,host_tick,host_dt_s,
            |binding,from,to,height|{
                if !self.covered_sweep(binding,from,to,height,body){
                    return Err(PeerMovementError::Simulation("actual peer sweep outside prepared village support"));
                }
                if let Some(local)=local_support{
                    let same_floor=[from,to].into_iter().all(|foot|foot.try_normalize().is_some_and(|d|
                        match(self.support.support_radius_for_foot(terrain,d,foot.length(),CENTER_EPS_M),
                            local.support_radius_for_foot(terrain,d,foot.length(),CENTER_EPS_M)){
                            (Some(a),Some(b))=>(a-b).abs()<=CENTER_EPS_M,
                            _=>false,
                        }));
                    if !same_floor||self.support.movement_blocked(from,to,height,0.)!=local.movement_blocked(from,to,height,0.){
                        return Err(PeerMovementError::Simulation("actual near peer and published local structures differ"));
                    }
                }
                obstacle(binding,from,to,height)
            }).map_err(|e|format!("actual verified peer support frame: {e:?}"))?;
        // The tick committed only inside the preceding exact coverage.
        // Refresh from actual snapshots before any further query/pose/heat.
        // Failure means no publication or new simulation with old support.
        if let Err(error)=self.refresh(movement){
            // A real movement frame already committed. No later retry may
            // publish or advance this possibly unobserved body state.
            self.ended_or_faulted=true;
            return Err(error);
        }
        if movement.last_tick()!=Some(host_tick)||self.active.values().any(|a|
            a.read.owner_tick()!=Some(host_tick)||!a.read.pose_valid()){
            self.ended_or_faulted=true;
            return Err("actual authoritative peer support frame did not close with valid bodies".into());
        }
        Ok(out)
    }
    /// For individual local contact/support consumers after refresh: deny
    /// stale binding or a query outside the covered host pose neighborhood.
    pub fn support_for(
        &self,
        movement: &GlobalPeerMovement,
        binding: SessionBinding,
        direction: DVec3,
    ) -> Result<&WorldSupport, String> {
        self.require_binding(binding)?;
        if !self.pending.is_empty()||movement.active_count()!=self.active.len() {
            return Err("pending or incomplete actual peer support connection set".into());
        }
        let observer = self
            .active
            .get(&binding.peer)
            .filter(|a| a.binding == binding)
            .ok_or("stale peer support observer")?;
        let actual=self.actual_read(movement,binding)?;
        if actual!=observer.read||!actual.pose_valid()
            ||arc_distance(unit(actual.snapshot().direction)?,observer.direction,self.terrain.radius_m())>CENTER_EPS_M{
            return Err("actual peer support frame/pose changed or unverified; refresh first".into());
        }
        if arc_distance(
            unit(direction)?,
            observer.direction,
            self.terrain.radius_m(),
        ) > self.policy.query_radius_m
        {
            return Err("remote support query outside trusted observer coverage".into());
        }
        Ok(&self.support)
    }
    /// Actual native disconnect wrapper. Preserve the movement owner's last
    /// real dry checkpoint before removing its active binding; never read a
    /// stale or guessed last grounded pose from a disconnected socket.
    pub(crate) fn disconnect_authenticated(&mut self,movement:&mut GlobalPeerMovement,world:WorldIdentity,
        terrain:&ForestTerrain,layout:&ForestLayout,binding:SessionBinding)->Result<(),String>{
        if !self.matches_actual_source(world,terrain,layout,movement){return Err("foreign actual peer disconnect source".into());}
        self.require_binding(binding)?;
        self.refresh(movement)?;
        self.actual_read(movement,binding)?;
        movement.disconnect(binding).map_err(|e|format!("actual authenticated peer disconnect: {e:?}"))?;
        self.disconnect(binding)
    }
    /// Call after the movement disconnect, which itself checks exact session.
    /// Evict unreferenced villages immediately; cached checkpoint is only a
    /// body direction (not a collision asset). Stale socket close cannot evict
    /// a replacement session or clear another observer's shared village.
    pub fn disconnect(&mut self, binding: SessionBinding) -> Result<(), String> {
        self.require_binding(binding)?;
        if self
            .active
            .get(&binding.peer)
            .is_none_or(|a| a.binding != binding)
        {
            return Err("stale peer support disconnect".into());
        }
        let mut active = self.active.clone();
        active.remove(&binding.peer);
        self.apply(active, self.pending.clone())
    }
    /// End of this world/session owner, not a way to reuse a world epoch.
    pub fn clear(&mut self) {
        self.ended_or_faulted=true;
        for id in std::mem::take(&mut self.resident) {
            self.support.unload(id);
            self.total_unloaded = self.total_unloaded.saturating_add(1);
        }
        self.active.clear();
        self.pending.clear();
        self.known.clear();
    }
}
