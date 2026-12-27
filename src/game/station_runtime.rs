//! E129/E130: real campaign station lifecycle. One paid workshop and hangar
//! over existing HomeBase/volume/Fleet/Robots/Buildings/Ledger. Local native
//! model evidence is not persisted or accepted from a guest.
use crate::{
    automation::robots::Robots,
    balancing::Balancing,
    economy::{ledger::Ledger, research::ResearchState},
    game::{
        base_hangar::{
            Assignment, BerthId, ExistingUnit, HangarCommand, HangarContext, HangarMeasurement,
            HangarPlan, HangarReceipt, HangarRequest, HangarSnapshot, HangarState, HangarStatus,
            ReadyHangar,
        },
        home_base::{HomeBase, StationCollision},
    },
    models::base_workshop::{
        InstalledWorkshopMeasurement, ReadyWorkshop, StationStage, WorkshopContext, WorkshopPlan,
        WorkshopReceipt, WorkshopRequest, WorkshopSnapshot, WorkshopState, WorkshopStatus,
    },
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{
        FrozenCampaignProfile, GameState, Players, ReplicateAppExt, Role, RoundSetup, SimSet,
        SnapshotEpoch, TickActions, types::*,
    },
    supply::{gas::GasNetwork, placement::Buildings, solar::PowerNetwork},
    vehicles::fleet::{Fleet, VehicleKind},
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const SNAPSHOT_VERSION: u32 = 1;
pub const WORKSHOP_RIGHT: &str = "models/home_base/workshop_right.glb";
pub const WORKSHOP_LEFT: &str = "models/home_base/workshop_left.glb";
pub const HANGAR_LEFT: &str = "models/home_base/hangar_left.glb";
pub const HANGAR_RIGHT: &str = "models/home_base/hangar_right.glb";
pub const HANGAR_REAR_LEFT: &str = "models/home_base/hangar_rear_left.glb";
pub const HANGAR_REAR_RIGHT: &str = "models/home_base/hangar_rear_right.glb";
pub fn workshop_path(p: &WorkshopPlan) -> &'static str {
    if p.identity().side > 0 {
        WORKSHOP_RIGHT
    } else {
        WORKSHOP_LEFT
    }
}
pub fn hangar_path(p: &HangarPlan) -> &'static str {
    match (p.identity().rear_site, p.identity().workshop.side > 0) {
        (false, true) => HANGAR_LEFT,
        (false, false) => HANGAR_RIGHT,
        (true, true) => HANGAR_REAR_LEFT,
        (true, false) => HANGAR_REAR_RIGHT,
    }
}

/// The exact source evidence is supplied exclusively by the actual local
/// ModelReady active GLB measurement after named collider geometry passed.
/// No test DTO/guest claim can become a production readiness flag.
#[derive(Resource, Default)]
pub struct StationAssets {
    pub(crate) epoch: u64,
    pub(crate) workshop: Option<(InstalledWorkshopMeasurement, ReadyWorkshop)>,
    pub(crate) hangar: Option<(HangarMeasurement, ReadyHangar)>,
    pub(crate) doors: BTreeSet<BerthId>,
    pub workshop_gate: AssetGate,
    pub hangar_gate: AssetGate,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssetGate {
    #[default]
    Missing,
    Loading,
    Invalid,
    Verified,
}
impl StationAssets {
    pub(crate) fn reset(&mut self, epoch: u64) {
        *self = Self { epoch, ..default() };
    }
    pub(crate) fn set_workshop(
        &mut self,
        plan: &WorkshopPlan,
        measured: InstalledWorkshopMeasurement,
    ) -> Result<(), String> {
        if measured.model_asset != workshop_path(plan) {
            return Err("E129 falscher freigegebener Modellpfad".into());
        }
        let permit = ReadyWorkshop::verify(plan, &measured)?;
        self.workshop = Some((measured, permit));
        self.workshop_gate = AssetGate::Verified;
        Ok(())
    }
    pub(crate) fn set_hangar(
        &mut self,
        plan: &HangarPlan,
        measured: HangarMeasurement,
        open: BTreeSet<BerthId>,
    ) -> Result<(), String> {
        if measured.asset != hangar_path(plan) {
            return Err("E130 falscher freigegebener Modellpfad".into());
        }
        let permit = ReadyHangar::verify(plan, &measured)?;
        // Only actual mesh/joint evidence marks open routes. Even a purchase
        // does not magically swing open an unspecified door.
        self.hangar = Some((measured, permit));
        self.doors = open;
        self.hangar_gate = AssetGate::Verified;
        Ok(())
    }
    pub(crate) fn clear_workshop(&mut self, gate: AssetGate) {
        self.workshop = None;
        self.workshop_gate = gate;
    }
    pub(crate) fn clear_hangar(&mut self, gate: AssetGate) {
        self.hangar = None;
        self.doors.clear();
        self.hangar_gate = gate;
    }
}
/// Central E109 vehicle owner may install this only after invoking the real
/// station support/swept obstruction adapter in ordinary drive+robot routes
/// and proving the actual paid plan against the existing ContactSpec. The
/// E109 adapter exists; the gate is deliberately absent until actual imported
/// original station assets and representative real routes are verified.
#[derive(Resource, Clone, Debug)]
pub struct StationDriveIntegration {
    epoch: u64,
    workshop: crate::models::base_workshop::LayoutIdentity,
    hangar: Option<crate::game::base_hangar::HangarIdentity>,
}
impl StationDriveIntegration {
    /// Registration hook for a centrally verified **real** E109 adapter.
    /// No callers in this module and no UI/guest/save path to manufacture it.
    pub(crate) fn for_verified_drive_adapter(
        epoch: u64,
        workshop: &WorkshopPlan,
        hangar: Option<&HangarPlan>,
    ) -> Self {
        Self {
            epoch,
            workshop: workshop.identity().clone(),
            hangar: hangar.map(|h| h.identity().clone()),
        }
    }
    pub(crate) fn workshop(&self, epoch: u64, p: &WorkshopPlan) -> bool {
        self.epoch == epoch && self.workshop == *p.identity()
    }
    pub(crate) fn hangar(&self, epoch: u64, p: &HangarPlan) -> bool {
        self.epoch == epoch && self.hangar.as_ref() == Some(p.identity())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StationSave {
    pub schema_version: u32,
    pub workshop: WorkshopSnapshot,
    pub hangar: Option<HangarSnapshot>,
}
impl StationSave {
    pub fn capture(world: &World) -> Option<Self> {
        world.get_resource::<FrozenCampaignProfile>()?;
        let w = world.get_resource::<WorkshopState>()?;
        Some(Self {
            schema_version: SNAPSHOT_VERSION,
            workshop: w.snapshot(),
            hangar: world
                .get_resource::<HangarState>()
                .map(HangarState::snapshot),
        })
    }
    /// Real model paths needed before a paid state is playable. Never
    /// substitute an unrelated building or generic collision blockout.
    pub fn required_paid_assets(&self) -> Vec<&'static str> {
        let mut paths = Vec::new();
        let right = self.workshop.layout.side > 0;
        if self.workshop.stage >= StationStage::Workshop {
            paths.push(if right { WORKSHOP_RIGHT } else { WORKSHOP_LEFT });
        }
        if let Some(h) = &self.hangar
            && h.owned
        {
            paths.push(match (h.layout.rear_site, right) {
                (false, true) => HANGAR_LEFT,
                (false, false) => HANGAR_RIGHT,
                (true, true) => HANGAR_REAR_LEFT,
                (true, false) => HANGAR_REAR_RIGHT,
            });
        }
        paths
    }
}
#[derive(Resource, Default)]
struct StationInit {
    epoch: Option<u64>,
    problem: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Outcome {
    Workshop(WorkshopReceipt),
    Hangar(HangarReceipt),
}
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "StationViewWire")]
pub struct StationView {
    pub active: bool,
    pub unavailable: bool,
    pub stage: StationStage,
    pub workshop_price: Option<f64>,
    pub workshop_status: Option<WorkshopStatus>,
    pub workshop_asset: AssetGate,
    pub workshop_route_ready: bool,
    pub hangar_price: Option<f64>,
    pub hangar_status: Option<HangarStatus>,
    pub hangar_asset: AssetGate,
    pub hangar_route_ready: bool,
    pub open_doors: BTreeSet<BerthId>,
    pub assignments: BTreeMap<BerthId, Assignment>,
    pub stored_kwh: BTreeMap<BerthId, f64>,
    pub existing_units: Vec<ExistingUnit>,
    pub omitted_units: usize,
    pub receipts: BTreeMap<PlayerId, Outcome>,
}
#[derive(Deserialize)]
struct StationViewWire {
    active: bool,
    unavailable: bool,
    stage: StationStage,
    workshop_price: Option<f64>,
    workshop_status: Option<WorkshopStatus>,
    workshop_asset: AssetGate,
    workshop_route_ready: bool,
    hangar_price: Option<f64>,
    hangar_status: Option<HangarStatus>,
    hangar_asset: AssetGate,
    hangar_route_ready: bool,
    open_doors: BTreeSet<BerthId>,
    assignments: BTreeMap<BerthId, Assignment>,
    stored_kwh: BTreeMap<BerthId, f64>,
    existing_units: Vec<ExistingUnit>,
    omitted_units: usize,
    receipts: BTreeMap<PlayerId, Outcome>,
}

impl TryFrom<StationViewWire> for StationView {
    type Error = String;
    fn try_from(w: StationViewWire) -> Result<Self, String> {
        let v = Self {
            active: w.active,
            unavailable: w.unavailable,
            stage: w.stage,
            workshop_price: w.workshop_price,
            workshop_status: w.workshop_status,
            workshop_asset: w.workshop_asset,
            workshop_route_ready: w.workshop_route_ready,
            hangar_price: w.hangar_price,
            hangar_status: w.hangar_status,
            hangar_asset: w.hangar_asset,
            hangar_route_ready: w.hangar_route_ready,
            open_doors: w.open_doors,
            assignments: w.assignments,
            stored_kwh: w.stored_kwh,
            existing_units: w.existing_units,
            omitted_units: w.omitted_units,
            receipts: w.receipts,
        };
        let money = |p: Option<f64>| p.is_none_or(|x| x.is_finite() && x >= 0.);
        let valid_actor = |p: PlayerId| matches!(p, PlayerId::HOST | PlayerId::GUEST);
        let mut units = BTreeSet::new();
        if v.stage > StationStage::Hangar
            || !money(v.workshop_price)
            || !money(v.hangar_price)
            || v.existing_units.len() > 128
            || v.assignments.len() > 5
            || v.open_doors.iter().any(|b| !b.mobile())
            || v.receipts.len() > 2
        {
            return Err("E129/E130 ungültige Stationsanzeige".into());
        }
        for (slot, a) in &v.assignments {
            let accepts = matches!(
                (*slot, a.unit),
                (BerthId::Aircraft, ExistingUnit::Aircraft(_))
                    | (
                        BerthId::RobotLeft | BerthId::RobotRight,
                        ExistingUnit::Robot(_)
                    )
                    | (
                        BerthId::StoreLeft | BerthId::StoreRight,
                        ExistingUnit::Store(_)
                    )
            );
            if !accepts || !units.insert(a.unit) || !v.active || v.stage < StationStage::Hangar {
                return Err("E130 ungültige oder doppelte Stellplatzanzeige".into());
            }
        }
        for (slot, kwh) in &v.stored_kwh {
            if !kwh.is_finite()
                || *kwh < 0.
                || !v
                    .assignments
                    .get(slot)
                    .is_some_and(|a| matches!(a.unit, ExistingUnit::Store(_)))
            {
                return Err("E130 ungültige Speicheranzeige".into());
            }
        }
        for (actor, r) in &v.receipts {
            let (order, charge, stage) = match r {
                Outcome::Workshop(r) => (r.request.order, r.charged, r.stage),
                Outcome::Hangar(r) => (r.request.order, r.charged, r.stage),
            };
            if !valid_actor(*actor)
                || order.player != *actor
                || !charge.is_finite()
                || charge < 0.
                || stage > StationStage::Hangar
            {
                return Err("E129/E130 ungültige Buchungsanzeige".into());
            }
        }
        Ok(v)
    }
}
impl StationView {
    pub fn workshop_enabled(&self) -> bool {
        self.active
            && !self.unavailable
            && self.workshop_asset == AssetGate::Verified
            && self.workshop_route_ready
            && self.workshop_status == Some(WorkshopStatus::Ready)
    }
    pub fn hangar_enabled(&self) -> bool {
        self.active
            && !self.unavailable
            && self.hangar_asset == AssetGate::Verified
            && self.hangar_route_ready
            && self.hangar_status == Some(HangarStatus::Ready)
    }
}

fn context<'a>(world: &'a World) -> Option<WorkshopContext<'a>> {
    Some(WorkshopContext {
        home: world.get_resource::<HomeBase>()?,
        grid: world.get_resource::<PlanetGrid>()?,
        volume: world.get_resource::<IceWorld>()?.volume()?,
        values: world.get_resource::<Balancing>()?,
        players: world.get_resource::<Players>()?,
        fleet: world.get_resource::<Fleet>()?,
        robots: world.get_resource::<Robots>()?,
        buildings: world.get_resource::<Buildings>()?,
        gas: world.get_resource::<GasNetwork>()?,
    })
}
fn hangar_context<'a>(
    world: &'a World,
    workshop: &'a WorkshopState,
    doors: &'a BTreeSet<BerthId>,
) -> Option<HangarContext<'a>> {
    let c = context(world)?;
    Some(HangarContext {
        workshop,
        home: c.home,
        grid: c.grid,
        volume: c.volume,
        values: c.values,
        players: c.players,
        fleet: c.fleet,
        robots: c.robots,
        buildings: c.buildings,
        gas: c.gas,
        power: world.get_resource::<PowerNetwork>()?,
        open_doors: doors,
    })
}
/// Called after actual campaign profile + VolumeRound + research + homebase
/// install, on a staging world for a decoded save/snapshot when available.
/// New worlds with an impossible optional site remain base-only, but a
/// nonmatching persisted paid snapshot is an explicit validation error.
pub fn install_stations(world: &mut World, saved: Option<StationSave>) -> Result<(), String> {
    let Some(profile) = world.get_resource::<FrozenCampaignProfile>() else {
        if saved.is_some() {
            return Err("E129/E130 Station ohne Kampagnenprofil".into());
        }
        world.remove_resource::<WorkshopState>();
        world.remove_resource::<HangarState>();
        return Ok(());
    };
    let config = profile.settings();
    let Some(c) = context(world) else {
        return Err("E129/E130 echter Welt-/Bestandskontext fehlt".into());
    };
    let research = world
        .get_resource::<ResearchState>()
        .ok_or("E129 Forschung fehlt")?;
    if saved
        .as_ref()
        .is_some_and(|s| s.schema_version != SNAPSHOT_VERSION)
    {
        return Err("E129/E130 unbekannter Stationssnapshot".into());
    }
    let w = if let Some(s) = saved.as_ref() {
        WorkshopState::restore(
            config,
            c.home,
            c.grid,
            c.volume,
            c.gas,
            c.values,
            research,
            s.workshop.clone(),
        )?
    } else {
        match WorkshopState::from_frozen(config, c.home, c.grid, c.volume, c.gas, c.values) {
            Ok(w) => w,
            Err(_) => {
                world.remove_resource::<WorkshopState>();
                world.remove_resource::<HangarState>();
                return Ok(());
            }
        }
    };
    let empty = BTreeSet::new();
    let hctx = hangar_context(world, &w, &empty).ok_or("E130 vorhandenes Stromnetz fehlt")?;
    let h = if let Some(s) = saved.and_then(|s| s.hangar) {
        Some(HangarState::restore(config, &hctx, s)?)
    } else {
        HangarState::from_frozen(config, &hctx).ok()
    };
    // Validate all stage DTOs before installing anything; only these existing
    // kernel resources own paid stages. Transient receipts/readiness omitted.
    world.insert_resource(w);
    if let Some(h) = h {
        world.insert_resource(h);
    } else {
        world.remove_resource::<HangarState>();
    }
    sync_paid_collision(world);
    Ok(())
}
fn reset(world: &mut World) {
    world.remove_resource::<WorkshopState>();
    world.remove_resource::<HangarState>();
    world.remove_resource::<StationDriveIntegration>();
    world.insert_resource(StationRobotGoals::default());
    world.insert_resource(StationInit::default());
    world.insert_resource(StationAssets::default());
    world.insert_resource(StationView::default());
}
fn initialize(world: &mut World) {
    let Some(epoch) = world.get_resource::<SnapshotEpoch>().map(|e| e.0) else {
        return;
    };
    if world.resource::<StationInit>().epoch == Some(epoch) {
        return;
    }
    if !world.contains_resource::<FrozenCampaignProfile>()
        || world
            .get_resource::<IceWorld>()
            .and_then(IceWorld::volume)
            .is_none()
    {
        return;
    }
    // Guest receives only the central validated real authoritative stage DTO.
    if world.get_resource::<Role>() == Some(&Role::Guest) {
        return;
    }
    let problem = if world.contains_resource::<WorkshopState>() {
        false
    } else {
        install_stations(world, None).is_err() || !world.contains_resource::<WorkshopState>()
    };
    *world.resource_mut::<StationInit>() = StationInit {
        epoch: Some(epoch),
        problem,
    };
}
pub fn sync_paid_collision(world: &mut World) {
    // Collision geometry is deterministic from paid stage/validated layout;
    // it survives an asset rebind or normal HomeBase replica replacement.
    // A paid restore requires the correct content pack (required_paid_assets).
    let mut geometry = StationCollision::default();
    if let Some(w) = world.get_resource::<WorkshopState>()
        && w.stage() >= StationStage::Workshop
    {
        geometry.append(StationCollision::workshop(w.plan()));
        if let Some(h) = world.get_resource::<HangarState>()
            && h.stage(w) >= StationStage::Hangar
        {
            geometry.append(StationCollision::hangar(h.plan()));
        }
    }
    if let Some(mut home) = world.get_resource_mut::<HomeBase>()
        && home.station_collision() != &geometry
    {
        home.set_station_collision(geometry);
    }
}
/// Central confirmed disconnect hook, including same-tick disconnect/rejoin
/// with reset client sequence. Revokes only per-player transient order cache.
pub fn forget_player(world: &mut World, id: PlayerId) {
    if let Some(mut w) = world.get_resource_mut::<WorkshopState>() {
        w.forget_player_orders(id);
    }
    if let Some(mut h) = world.get_resource_mut::<HangarState>() {
        h.forget_player_orders(id);
    }
    if let Some(mut v) = world.get_resource_mut::<StationView>() {
        v.receipts.remove(&id);
    }
}
fn apply_commands(world: &mut World) {
    if world.get_resource::<Role>() == Some(&Role::Guest)
        || !world.contains_resource::<FrozenCampaignProfile>()
    {
        return;
    }
    initialize(world);
    let role = *world.resource::<Role>();
    let epoch = world.resource::<SnapshotEpoch>().0;
    for id in [PlayerId::HOST, PlayerId::GUEST] {
        if !world
            .resource::<Players>()
            .get(id)
            .is_some_and(|p| p.connected)
        {
            forget_player(world, id);
        }
    }
    let actions = world.resource::<TickActions>().0.clone();
    for a in actions {
        let order = a.order();
        let actor = a.player;
        let receipt = match a.kind {
            ActionKind::WorkshopPurchase { target }
                if world.contains_resource::<WorkshopState>() =>
            {
                let request = WorkshopRequest { order, target };
                world.resource_scope(|world, mut w: Mut<WorkshopState>| {
                    world.resource_scope(|world, mut ledger: Mut<Ledger>| {
                        let c = context(world)?;
                        let research = world.get_resource::<ResearchState>()?;
                        let art = world.resource::<StationAssets>();
                        let route = world
                            .get_resource::<StationDriveIntegration>()
                            .is_some_and(|g| g.workshop(epoch, w.plan()));
                        let ready = (art.epoch == epoch && route)
                            .then_some(art.workshop.as_ref())
                            .flatten()
                            .map(|(_, permit)| permit);
                        Some(Outcome::Workshop(w.purchase(
                            &c,
                            research,
                            &mut ledger,
                            role,
                            request,
                            ready,
                        )))
                    })
                })
            }
            ActionKind::Hangar { command }
                if world.contains_resource::<WorkshopState>()
                    && world.contains_resource::<HangarState>() =>
            {
                let request = HangarRequest { order, command };
                world.resource_scope(|world, mut h: Mut<HangarState>| {
                    world.resource_scope(|world, mut ledger: Mut<Ledger>| {
                        let w = world.get_resource::<WorkshopState>()?;
                        let art = world.resource::<StationAssets>();
                        let empty = BTreeSet::new();
                        let verified =
                            art.epoch == epoch
                                && world.get_resource::<StationDriveIntegration>().is_some_and(
                                    |g| g.workshop(epoch, w.plan()) && g.hangar(epoch, h.plan()),
                                );
                        let c =
                            hangar_context(world, w, if verified { &art.doors } else { &empty })?;
                        let ready = verified
                            .then_some(art.hangar.as_ref())
                            .flatten()
                            .map(|(_, permit)| permit);
                        Some(Outcome::Hangar(h.execute(
                            &c,
                            &mut ledger,
                            role,
                            request,
                            ready,
                        )))
                    })
                })
            }
            _ => None,
        };
        if let Some(r) = receipt
            && matches!(actor, PlayerId::HOST | PlayerId::GUEST)
            && world
                .resource::<Players>()
                .get(actor)
                .is_some_and(|p| p.connected)
        {
            world
                .resource_mut::<StationView>()
                .receipts
                .insert(actor, r);
            sync_paid_collision(world);
        }
    }
    if world.contains_resource::<WorkshopState>() && world.contains_resource::<HangarState>() {
        world.resource_scope(|world, mut h: Mut<HangarState>| {
            let w = world.resource::<WorkshopState>();
            let art = world.resource::<StationAssets>();
            let empty = BTreeSet::new();
            if let Some(c) = hangar_context(
                world,
                w,
                if art.epoch == epoch {
                    &art.doors
                } else {
                    &empty
                },
            ) {
                h.observe(&c, role);
            }
        });
    }
}
/// Genuine existing E109/automation motion owner consumes this goal, never a
/// copied transform or free machine. Aircraft remain manually steered; robot
/// controller may use the exact returned route only while no field job exists.
pub fn active_motion_goal(
    world: &World,
    slot: BerthId,
) -> Option<(ExistingUnit, bevy::math::DVec3, bevy::math::DVec3)> {
    if world.get_resource::<Role>() == Some(&Role::Guest) {
        return None;
    }
    let art = world.get_resource::<StationAssets>()?;
    let epoch = world.get_resource::<SnapshotEpoch>()?.0;
    if art.epoch != epoch {
        return None;
    }
    let w = world.get_resource::<WorkshopState>()?;
    let h = world.get_resource::<HangarState>()?;
    let route = world.get_resource::<StationDriveIntegration>()?;
    if !route.workshop(epoch, w.plan()) || !route.hangar(epoch, h.plan()) {
        return None;
    }
    let c = hangar_context(world, w, &art.doors)?;
    h.motion_goal(&c, slot, art.hangar.as_ref().map(|(_, permit)| permit))
}
/// Host-local, per-tick route intent. A goal exists ONLY when the actual
/// paid stage, authored art, verified route, clear lane and open joint agree.
/// Never serialized or accepted from a guest.
#[derive(Resource,Default)]
pub(crate) struct StationRobotGoals{
    epoch:Option<u64>,
    goals:BTreeMap<RobotId,(bevy::math::DVec3,bevy::math::DVec3)>,
}
impl StationRobotGoals{
    pub(crate) fn for_robot(&self,epoch:Option<u64>,id:RobotId)->Option<(bevy::math::DVec3,bevy::math::DVec3)>{
        (self.epoch.is_some() && self.epoch==epoch).then(||self.goals.get(&id).copied()).flatten()
    }
}
fn prepare_robot_goals(world:&mut World){
    let epoch=world.get_resource::<SnapshotEpoch>().map(|e|e.0);
    let mut goals=BTreeMap::new();
    if world.get_resource::<Role>().is_some_and(|r|*r!=Role::Guest){
        for slot in [BerthId::RobotLeft,BerthId::RobotRight]{
            if let Some((ExistingUnit::Robot(id),pos,forward))=active_motion_goal(world,slot){
                if pos.is_finite()&&forward.is_finite()&&pos.length_squared()>0.&&forward.length_squared()>0.{
                    goals.insert(id,(pos,forward));
                }
            }
        }
    }
    world.insert_resource(StationRobotGoals{epoch,goals});
}
fn current_view(world: &World) -> StationView {
    let mut v = StationView {
        active: world.contains_resource::<FrozenCampaignProfile>(),
        ..default()
    };
    if !v.active {
        return v;
    }
    v.unavailable = world
        .get_resource::<StationInit>()
        .is_some_and(|x| x.problem);
    let Some(c) = context(world) else {
        return v;
    };
    let Some(w) = world.get_resource::<WorkshopState>() else {
        v.unavailable = true;
        return v;
    };
    let Some(r) = world.get_resource::<ResearchState>() else {
        return v;
    };
    let ledger = world.resource::<Ledger>();
    let art = world.resource::<StationAssets>();
    let epoch = world.resource::<SnapshotEpoch>().0;
    let ready = art.epoch == epoch;
    let routing = world.get_resource::<StationDriveIntegration>();
    v.workshop_route_ready = routing.is_some_and(|g| g.workshop(epoch, w.plan()));
    let q = w.quote(
        &c,
        r,
        ledger,
        StationStage::Workshop,
        (ready && v.workshop_route_ready)
            .then_some(art.workshop.as_ref())
            .flatten()
            .map(|(_, p)| p),
    );
    v.stage = w.stage();
    v.workshop_price = q.price;
    v.workshop_status = Some(q.status);
    v.workshop_asset = if ready {
        art.workshop_gate
    } else {
        AssetGate::Missing
    };
    if let Some(h) = world.get_resource::<HangarState>() {
        let empty = BTreeSet::new();
        v.hangar_route_ready =
            v.workshop_route_ready && routing.is_some_and(|g| g.hangar(epoch, h.plan()));
        if let Some(c) = hangar_context(world, w, if ready { &art.doors } else { &empty }) {
            v.stage = h.stage(w);
            v.hangar_price = Some(h.price());
            v.hangar_status = Some(
                h.quote(
                    &c,
                    ledger,
                    (ready && v.hangar_route_ready)
                        .then_some(art.hangar.as_ref())
                        .flatten()
                        .map(|(_, p)| p),
                ),
            );
            v.hangar_asset = if ready {
                art.hangar_gate
            } else {
                AssetGate::Missing
            };
            v.assignments = h.roster().clone();
            for slot in v.assignments.keys().copied() {
                if let Some((_, kwh)) = h.stored_kwh(&c, slot) {
                    v.stored_kwh.insert(slot, kwh);
                }
            }
            if ready {
                v.open_doors = art.doors.clone();
            }
            if v.stage >= StationStage::Hangar {
                v.existing_units.extend(
                    c.fleet
                        .all
                        .iter()
                        .filter(|(_, u)| u.kind == VehicleKind::Cessna)
                        .map(|(id, _)| ExistingUnit::Aircraft(*id)),
                );
                v.existing_units.extend(
                    c.robots
                        .all
                        .iter()
                        .filter(|(_, r)| {
                            matches!(r.key.as_str(), "kleiner_roboter" | "grosser_roboter")
                        })
                        .map(|(id, _)| ExistingUnit::Robot(*id)),
                );
                v.existing_units.extend(
                    c.buildings
                        .all
                        .iter()
                        .filter(|(_, b)| b.kind == BuildKind::Speicher)
                        .map(|(id, _)| ExistingUnit::Store(*id)),
                );
            }
        }
    }
    v.omitted_units = v.existing_units.len().saturating_sub(128);
    v.existing_units.truncate(128);
    v.receipts = world
        .resource::<StationView>()
        .receipts
        .iter()
        .filter(|(p, _)| c.players.get(**p).is_some_and(|p| p.connected))
        .map(|(p, o)| (*p, *o))
        .collect();
    v
}
fn refresh(world: &mut World) {
    sync_paid_collision(world);
    if world.get_resource::<Role>() != Some(&Role::Guest)
        && world.contains_resource::<StationView>()
    {
        let next = current_view(world);
        world.resource_mut::<StationView>().set_if_neq(next);
    }
}
pub struct StationRuntimePlugin;
impl Plugin for StationRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StationInit>()
            .init_resource::<StationAssets>()
            .init_resource::<StationRobotGoals>()
            .replicate_transient::<StationView>("station_view")
            .add_systems(RoundSetup, reset)
            .add_systems(FixedUpdate,prepare_robot_goals.in_set(SimSet::Input).after(crate::session::begin_tick))
            .add_systems(FixedUpdate, apply_commands.in_set(SimSet::Systems))
            .add_systems(FixedUpdate, refresh.in_set(SimSet::Output))
            .add_systems(Update, initialize.run_if(in_state(GameState::Playing)))
            .add_systems(OnExit(GameState::Playing), reset);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{campaign::CampaignSettings, strata::WorldSeed},
        economy::{
            ledger::LedgerPlugin,
            research::{PurchaseStatus, ResearchNode, ResearchRequest, ResearchTrack},
        },
        session::{self, RoundSetup, SessionPlugin},
    };
    use bevy::state::app::StatesPlugin;
    fn live() -> App {
        let cfg = CampaignSettings::parse_fragment(include_str!(
            "../../assets/campaign-profiles/standard.toml"
        ))
        .unwrap();
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.wirtschaft.startgeld = 20_000. + values.werkzeuge["atem"].preis;
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let mut a = App::new();
        a.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            SessionPlugin,
            LedgerPlugin,
            StationRuntimePlugin,
        ))
        .init_resource::<Fleet>()
        .init_resource::<Robots>()
        .init_resource::<Buildings>()
        .init_resource::<GasNetwork>()
        .init_resource::<PowerNetwork>()
        .add_systems(
            RoundSetup,
            crate::supply::gas::place_fields.after(crate::game::home_base::setup_base),
        );
        let w = a.world_mut();
        session::begin_campaign_volume_session(
            w,
            Role::Host,
            PlayerId::HOST,
            values,
            profile,
            cfg.clone(),
        )
        .unwrap();
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            let pose = crate::game::home_base::spawn_for(w, id);
            w.resource_mut::<Players>().join(id, pose);
        }
        if !w.contains_resource::<ResearchState>() {
            w.insert_resource(ResearchState::from_frozen(&cfg).unwrap());
        }
        w.resource_scope(|w, mut r: Mut<ResearchState>| {
            w.resource_scope(|w, mut l: Mut<Ledger>| {
                let receipt = r.purchase(
                    &mut l,
                    Role::Host,
                    w.resource::<Players>(),
                    ResearchRequest {
                        order: OrderId {
                            player: PlayerId::HOST,
                            seq: 1,
                        },
                        target: ResearchNode::new(ResearchTrack::Engineering, 1),
                    },
                );
                assert_eq!(receipt.status, PurchaseStatus::Purchased);
            })
        });
        install_stations(w, None).unwrap();
        a
    }
    #[test]
    fn e129_e130_live_missing_original_assets_do_not_charge_actual_host_ledger() {
        let mut a = live();
        let w = a.world_mut();
        let before = w.resource::<Ledger>().money;
        let epoch = w.resource::<SnapshotEpoch>().0;
        w.resource_mut::<StationAssets>().reset(epoch);
        assert_eq!(w.resource::<WorkshopState>().stage(), StationStage::Base);
        w.resource_mut::<TickActions>().0 = vec![
            Action {
                player: PlayerId::HOST,
                seq: 2,
                kind: ActionKind::WorkshopPurchase {
                    target: StationStage::Workshop,
                },
            },
            Action {
                player: PlayerId::GUEST,
                seq: 1,
                kind: ActionKind::WorkshopPurchase {
                    target: StationStage::Workshop,
                },
            },
            Action {
                player: PlayerId::HOST,
                seq: 3,
                kind: ActionKind::Hangar {
                    command: HangarCommand::Buy,
                },
            },
        ];
        apply_commands(w);
        refresh(w);
        assert_eq!(w.resource::<Ledger>().money, before);
        assert_eq!(w.resource::<WorkshopState>().stage(), StationStage::Base);
        let v = w.resource::<StationView>();
        assert!(!v.workshop_enabled() && !v.hangar_enabled());
        assert_eq!(v.workshop_asset, AssetGate::Missing);
        assert_eq!(v.workshop_status, Some(WorkshopStatus::AwaitingAssets));
        assert!(
            w.resource::<HomeBase>()
                .station_collision()
                .shapes
                .is_empty()
        );
        let save = StationSave::capture(w).unwrap();
        assert!(save.required_paid_assets().is_empty());
        let bytes = postcard::to_stdvec(&save).unwrap();
        let decoded = postcard::from_bytes(&bytes).unwrap();
        install_stations(w, Some(decoded)).unwrap();
        assert_eq!(StationSave::capture(w), Some(save));
        assert_eq!(w.resource::<Ledger>().money, before);
        let bytes = postcard::to_stdvec(w.resource::<StationView>()).unwrap();
        assert!(postcard::from_bytes::<StationView>(&bytes).is_ok());
        let mut corrupt = w.resource::<StationView>().clone();
        corrupt.workshop_price = Some(f64::NAN);
        assert!(
            postcard::from_bytes::<StationView>(&postcard::to_stdvec(&corrupt).unwrap()).is_err()
        );
    }
    #[test]
    fn e129_live_canonical_collider_contract_matches_actual_seed_and_old_homebase_save_bytes() {
        let mut a = live();
        let w = a.world_mut();
        let p = w.resource::<WorkshopState>().plan().clone();
        let c = StationCollision::workshop(&p);
        let mut base = w.resource::<HomeBase>().clone();
        let bytes = postcard::to_stdvec(&base).unwrap();
        let deck = base.point(bevy::math::DVec3::new(
            (p.deck.min.x + p.deck.max.x) * 0.5,
            p.deck.max.y,
            (p.deck.min.z + p.deck.max.z) * 0.5,
        ));
        let dir = deck.normalize();
        let radius = base.radius_m;
        // Contract fixture only: no purchase/native proof, no changed save.
        assert!(!base.reserves_surface(deck, 0.));
        base.set_station_collision(c);
        assert!(base.reserves_surface(deck, 0.));
        let expected = deck.length() - radius;
        assert!((base.station_vehicle_floor(dir, expected, 0., 0.15) - expected).abs() < 1e-6);
        assert!(base.station_vehicle_floor(dir, 0., 0., 0.15) < expected - 1.0); // no teleport onto deck from below
        let post = p.post_feet[0];
        let center = base.point(post + bevy::math::DVec3::Y * 0.1);
        let outside = base.point(post + bevy::math::DVec3::X * 2. + bevy::math::DVec3::Y * 0.1);
        assert!(!base.station_vehicle_clearance(outside, center, 0.2, 0.8));
        assert_eq!(postcard::to_stdvec(&base).unwrap(), bytes); // exact legacy wire compatibility
        let loaded: HomeBase = postcard::from_bytes(&bytes).unwrap();
        assert!(loaded.station_collision().shapes.is_empty());
    }
    #[test]
    fn e129_e130_real_e109_canonical_deck_contact_and_solid_sweep_contract(){
        use crate::vehicles::{fleet::vehicle_supply_tests::vehicle,terrain_contact::{
            self,ContactSurface,StationContact,StationHull,VolumeContact,
        }};
        use bevy::math::DVec3;
        let mut a=live();
        let w=a.world_mut();
        let plan=w.resource::<WorkshopState>().plan().clone();
        let mut base=w.resource::<HomeBase>().clone();
        let grid=w.resource::<PlanetGrid>();
        let volume=w.resource::<IceWorld>().volume().unwrap();
        let c=VolumeContact{grid,volume};
        let spec=&volume.profile.strata.fahrwerk.vehicle(VehicleKind::GKlasse);
        let bay=plan.parking[0];
        let pos=base.point(bay);
        let f=base.back().reject_from_normalized(pos.normalize()).normalize();
        let mut old=vehicle(VehicleKind::GKlasse,pos);
        old.forward=f;
        let baseline=c.sample(pos).unwrap().terrain_radius_m;
        // Real geometric contract fixture only; no fabricated model proof or
        // paid state is installed in the world. The gate remains absent.
        base.set_station_collision(StationCollision::workshop(&plan));
        let frame=terrain_contact::station_vehicle_frame(&c,Some(&base),&old).unwrap();
        assert!(frame.radius_m>baseline+0.5);
        assert!(frame.obstruction(spec).is_none());
        old.pos=pos.normalize()*(frame.radius_m+spec.abstand_m);old.last_pos=old.pos;
        let mut wanted=old.clone();
        let target=base.point(bay+DVec3::Z*0.50);
        wanted.pos=target.normalize()*old.pos.length();
        let moved=terrain_contact::constrain_ground_station(&c,Some(&base),&old,&mut wanted,1./30.);
        assert!(moved.supported && moved.blocked.is_none() && moved.fraction>0.95,
            "actual E109 contract deck movement failed: {moved:?}");
        assert!(wanted.pos.distance(old.pos)>0.4);
        let probe=StationContact::new(&c,Some(&base),old.pos,spec,StationHull::vehicle(old.kind));
        assert!(probe.uniform_flat_radius(old.pos,spec.half_extent()).is_none(),"no flat-ice bypass on a deck");
        let under=pos.normalize()*baseline;
        let below=StationContact::new(&c,Some(&base),under,spec,StationHull::vehicle(old.kind));
        assert!((below.sample(pos).unwrap().terrain_radius_m-baseline).abs()<1e-8,"no lower floor teleport");
        let z=(plan.ramp.min.z+plan.ramp.max.z)*0.5;
        let x=plan.parking[0].x;
        let toe=plan.anchors["Ramp_Toe"].y;
        let t=(z-plan.ramp.min.z)/(plan.ramp.max.z-plan.ramp.min.z);
        let ramp=base.point(DVec3::new(x,plan.deck.max.y+(toe-plan.deck.max.y)*t,z));
        let ramp_contact=StationContact::new(&c,Some(&base),ramp,spec,StationHull::vehicle(old.kind));
        assert!((ramp_contact.sample(ramp).unwrap().terrain_radius_m-ramp.length()).abs()<1e-6);
        let p=plan.post_feet[0];
        let post=base.point(DVec3::new(p.x,plan.deck.max.y,p.z));
        assert!(!probe.pose_clear(post,f,post.normalize()),"actual post is not a traversable parking lane");
        let mut through=old.clone();through.pos=post;
        let result=terrain_contact::constrain_ground_station(&c,Some(&base),&old,&mut through,1./30.);
        assert!(result.blocked.is_some() && result.fraction<1.);
        assert!(probe.pose_clear(old.pos,old.forward,frame.normal));
        // A genuine E130-size robot uses this exact same E109 contact kernel.
        // Technical deck fixture only, no pretend hangar model or motion permit.
        let width=w.resource::<Balancing>().automatisierung.kleiner_roboter.breite_m;
        let robot_spec=volume.profile.strata.fahrwerk.robot("kleiner_roboter",width).unwrap();
        let hull=StationHull::robot("kleiner_roboter",width).unwrap();
        let bot=StationContact::new(&c,Some(&base),pos,&robot_spec,hull);
        let frame=terrain_contact::support_frame(&bot,&robot_spec,pos,f).unwrap();
        let bot_pos=pos.normalize()*(frame.radius_m+robot_spec.abstand_m);
        bot.set_contact_reference(bot_pos,frame.normal,&robot_spec);
        let next=base.point(bay+DVec3::Z*0.25).normalize()*bot_pos.length();
        let accepted=terrain_contact::traverse_ground(&bot,&robot_spec,bot_pos,f,next,f,1./30.,volume.profile.strata.fahrwerk.absinken_m_pro_s);
        assert!(accepted.supported&&accepted.blocked.is_none()&&accepted.fraction>0.95);
        bot.set_contact_reference(accepted.pos,accepted.normal,&robot_spec);
        assert!(bot.has_platform_support(accepted.pos,accepted.forward,&robot_spec));
        assert!(!bot.pose_clear(post,f,post.normalize()));
        // In the actual station ECS (not the isolated canonical geometry
        // clone), original models/gate are missing. No autonomous robot goal.
        assert!(w.get_resource::<StationDriveIntegration>().is_none());
        prepare_robot_goals(w);
        assert!(w.resource::<StationRobotGoals>().goals.is_empty());
        println!("E129 actual seed canonical deck E109 moved {:.3}m, post swept stop fraction {:.3}; robot platform support, no authored GLB claim",wanted.pos.distance(old.pos),result.fraction);
    }
}
