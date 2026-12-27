//! E132/E133 production authority for fictional game transport upgrades and
//! cosmetic paint. No weapon/heat change, no extra wallet, no model mutation.
use super::{
    attachments::{self, AttachmentState, Paint},
    fleet::{Fleet, Vehicle},
    powertrain_parts::{self, GarageReadiness, MachineFactors, PowertrainState},
};
use crate::{
    balancing::{Balancing, campaign::CampaignSettings},
    economy::{
        ledger::{BuyError, Ledger},
        research::{ResearchEffects, ResearchState},
    },
    game::home_base::HomeBase,
    models::base_workshop::{
        InstalledWorkshopMeasurement, LayoutIdentity, ReadyWorkshop, StationStage, WorkshopPlan,
        WorkshopState, WorkshopZone,
    },
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{
        FrozenCampaignProfile, GameState, LocalPlayer, Players, Role, SnapshotEpoch, TickActions,
        types::{ActionKind, OrderId, PlayerId, VehicleId},
    },
};
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MAX_RECENT: usize = 64;
const MAX_PENDING: usize = 32;
const BUNDLE_MAGIC: &[u8; 4] = b"VU01";
const PREFIX: &str = "__vehicle_upgrades_";
const SAVE_KEY: &str = "__vehicle_upgrades_save_v1";
const HOST_KEY: &str = "__vehicle_upgrades_host_v1";
const MAX_BUNDLE: usize =
    8 + powertrain_parts::MAX_SNAPSHOT_BYTES + attachments::MAX_SNAPSHOT_BYTES;
const MAX_WIRE: usize = MAX_BUNDLE + 64 * 1024;
use crate::session::{RoundSetup, types::StateBlob};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehicleCustomizationCommand {
    BuyPart(powertrain_parts::Target),
    Paint { vehicle: VehicleId, paint: Paint },
}
impl VehicleCustomizationCommand {
    pub fn vehicle(self) -> VehicleId {
        match self {
            Self::BuyPart(t) => t.vehicle,
            Self::Paint { vehicle, .. } => vehicle,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpgradeStatus {
    Part(powertrain_parts::Status),
    Paint(attachments::Status),
    ServiceUnavailable,
    Unauthorized,
    OrderConflict,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VehicleUpgradeReceipt {
    pub order: OrderId,
    pub command: VehicleCustomizationCommand,
    pub status: UpgradeStatus,
    pub charged: f64,
}

/// Construct only from the actual integrated native E129 model and actual
/// collision/swept-zone measurement. Neither UI nor client input can produce
/// it. No default Ready state; stale epoch/layout invalidates automatically.
#[derive(Resource, Clone, Debug)]
pub struct GarageProof {
    epoch: u64,
    layout: LayoutIdentity,
    _verified: ReadyWorkshop,
}
impl GarageProof {
    pub fn from_measurement(
        epoch: u64,
        plan: &WorkshopPlan,
        measured: &InstalledWorkshopMeasurement,
    ) -> Result<Self, String> {
        Ok(Self {
            epoch,
            layout: plan.identity().clone(),
            _verified: ReadyWorkshop::verify(plan, measured)?,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GarageBlock {
    Available,
    NotUnlocked,
    ProofMissing,
    UnknownVehicle,
    OutsideBay,
    Unsafe,
    TooFar,
    MissingState,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GarageGate {
    pub readiness: GarageReadiness,
    pub block: GarageBlock,
}
impl GarageGate {
    fn blocked(block: GarageBlock, readiness: GarageReadiness) -> Self {
        Self { block, readiness }
    }
}
fn parked(v: &Vehicle) -> bool {
    v.speed.is_finite()
        && v.speed.abs() <= 0.035
        && v.pos.is_finite()
        && v.last_pos.is_finite()
        && v.pos.distance(v.last_pos) <= 0.035
        && v.driver.is_none()
        && !v.flying
        && !v.working
        && v.intent == Default::default()
}
fn within_bay(plan: &WorkshopPlan, home: &HomeBase, v: &Vehicle) -> bool {
    let p = home.local(v.pos);
    let clearance = home.spec.collision_radius_m;
    let hull = v.kind.hull_radius_m();
    let room = plan.lane_width_m * 0.5 - hull;
    let envelope = plan
        .zones
        .iter()
        .find(|zone| zone.kind == WorkshopZone::Parking)
        .map(|z| z.bounds);
    p.is_finite()
        && room >= clearance * 0.5
        && (p.y - plan.deck.max.y).abs() <= home.spec.step_height_m
        && envelope.is_some_and(|b| {
            p.x - hull >= b.min.x
                && p.x + hull <= b.max.x
                && p.z - hull >= b.min.z
                && p.z + hull <= b.max.z
        })
        && plan
            .parking
            .iter()
            .any(|a| DVec3::new(p.x - a.x, 0., p.z - a.z).length() <= room.max(0.))
}
/// Host uses exactly this function again for every authenticated order. UI uses
/// the same immutable status as a prediction only. No `Ready` inferred from
/// vehicle selection, distance alone, invented art or a saved paid stage.
pub fn garage_gate(world: &World, vehicle: VehicleId, actor: PlayerId) -> GarageGate {
    let locked = GarageReadiness::GarageLocked;
    let (
        Some(station),
        Some(epoch),
        Some(home),
        Some(grid),
        Some(ice),
        Some(fleet),
        Some(players),
        Some(values),
    ) = (
        world.get_resource::<WorkshopState>(),
        world.get_resource::<SnapshotEpoch>(),
        world.get_resource::<HomeBase>(),
        world.get_resource::<PlanetGrid>(),
        world.get_resource::<IceWorld>(),
        world.get_resource::<Fleet>(),
        world.get_resource::<Players>(),
        world.get_resource::<Balancing>(),
    )
    else {
        return GarageGate::blocked(GarageBlock::MissingState, locked);
    };
    if station.stage() < StationStage::Workshop {
        return GarageGate::blocked(GarageBlock::NotUnlocked, locked);
    }
    let plan = station.plan();
    let Some(volume) = ice.volume() else {
        return GarageGate::blocked(GarageBlock::MissingState, locked);
    };
    if !home.enabled
        || home.anchor != plan.identity().anchor
        || home.forward != plan.identity().forward
        || home.spec != plan.identity().spec
        || grid.radius() != plan.identity().radius_m
        || volume.profile.seed != plan.identity().seed
        || !world
            .get_resource::<GarageProof>()
            .is_some_and(|p| p.epoch == epoch.0 && p.layout == *plan.identity())
    {
        return GarageGate::blocked(GarageBlock::ProofMissing, locked);
    }
    let Some(v) = fleet.all.get(&vehicle).filter(|v| v.id == vehicle) else {
        return GarageGate::blocked(GarageBlock::UnknownVehicle, GarageReadiness::NotInBay);
    };
    if !within_bay(plan, home, v) {
        return GarageGate::blocked(GarageBlock::OutsideBay, GarageReadiness::NotInBay);
    }
    if !parked(v)
        || players
            .0
            .iter()
            .any(|p| p.connected && p.vehicle == Some(vehicle))
        || world
            .get_resource::<crate::vehicles::passengers::PassengerSeats>()
            .is_some_and(|p| p.passenger(vehicle).is_some())
    {
        return GarageGate::blocked(GarageBlock::Unsafe, GarageReadiness::OccupiedOrUnsafe);
    }
    let Some(user) = players
        .get(actor)
        .filter(|p| p.connected && p.motion.grounded && p.vehicle.is_none())
    else {
        return GarageGate::blocked(GarageBlock::TooFar, GarageReadiness::OccupiedOrUnsafe);
    };
    if v.reach_m(user.pose.pos, grid.radius()) > values.bewegung.interaktion_m {
        return GarageGate::blocked(GarageBlock::TooFar, GarageReadiness::NotInBay);
    }
    let center = home.local(v.pos);
    let clearance = home.spec.collision_radius_m;
    let hull = v.kind.hull_radius_m();
    let near = |p: DVec3, rad: f64| {
        let p = home.local(p);
        p.is_finite()
            && (p.y - center.y).abs() < 2. * hull + clearance
            && DVec3::new(p.x - center.x, 0., p.z - center.z).length() < hull + clearance + rad
    };
    let occupied = fleet
        .all
        .values()
        .filter(|other| other.id != vehicle)
        .any(|other| {
            near(other.pos, other.kind.hull_radius_m())
                || near(other.last_pos, other.kind.hull_radius_m())
        })
        || players
            .0
            .iter()
            .filter(|p| p.connected)
            .any(|p| near(p.pose.pos, clearance))
        || world
            .get_resource::<crate::automation::robots::Robots>()
            .is_some_and(|robots| {
                robots.all.values().any(|r| {
                    near(
                        r.pos,
                        values
                            .automatisierung
                            .kleiner_roboter
                            .breite_m
                            .max(values.automatisierung.grosser_roboter.breite_m)
                            * 0.5,
                    )
                })
            })
        || world
            .get_resource::<crate::supply::placement::Buildings>()
            .is_some_and(|b| {
                b.all
                    .values()
                    .any(|b| near(b.pos, values.versorgung.bauabstand_m))
            });
    if occupied {
        return GarageGate::blocked(GarageBlock::Unsafe, GarageReadiness::OccupiedOrUnsafe);
    }
    GarageGate {
        readiness: GarageReadiness::Ready { vehicle },
        block: GarageBlock::Available,
    }
}
pub fn machine_factors(state: Option<&ResearchState>) -> MachineFactors {
    let f = ResearchEffects::from_state(state);
    MachineFactors {
        storage: f.machine_storage_capacity,
        work_efficiency: f.machine_drive_efficiency,
    }
}
pub(crate) fn ready(world: &World) -> bool {
    world
        .get_resource::<FrozenCampaignProfile>()
        .is_some_and(|p| {
            world
                .get_resource::<PowertrainState>()
                .is_some_and(|s| s.matches_frozen(p.settings()))
                && world
                    .get_resource::<AttachmentState>()
                    .is_some_and(|s| s.matches_frozen(p.settings()))
        })
        && world.contains_resource::<Fleet>()
        && world.contains_resource::<Ledger>()
        && world.contains_resource::<Balancing>()
        && world.contains_resource::<Players>()
}
#[derive(Resource, Clone, Debug, Default)]
pub struct VehicleUpgradeFeedback {
    recent: BTreeMap<OrderId, VehicleUpgradeReceipt>,
    floor: BTreeMap<PlayerId, u32>,
}
impl VehicleUpgradeFeedback {
    pub fn get(&self, order: OrderId) -> Option<&VehicleUpgradeReceipt> {
        self.recent.get(&order)
    }
    pub fn receipts(&self) -> impl Iterator<Item = &VehicleUpgradeReceipt> {
        self.recent.values()
    }
    pub fn forget_player_orders(&mut self, player: PlayerId) {
        self.recent.retain(|o, _| o.player != player);
        self.floor.remove(&player);
    }
    pub fn insert_confirmed(&mut self, r: VehicleUpgradeReceipt) {
        if r.order.seq == 0
            || self.recent.contains_key(&r.order)
            || self
                .floor
                .get(&r.order.player)
                .is_some_and(|n| r.order.seq <= *n)
        {
            return;
        }
        self.recent.insert(r.order, r);
        let player = r.order.player;
        while self.recent.keys().filter(|o| o.player == player).count() > MAX_RECENT {
            let oldest = *self.recent.keys().find(|o| o.player == player).unwrap();
            self.recent.remove(&oldest);
            self.floor
                .entry(player)
                .and_modify(|f| *f = (*f).max(oldest.seq))
                .or_insert(oldest.seq);
        }
    }
}
fn result(
    order: OrderId,
    command: VehicleCustomizationCommand,
    status: UpgradeStatus,
    charged: f64,
) -> VehicleUpgradeReceipt {
    VehicleUpgradeReceipt {
        order,
        command,
        status,
        charged,
    }
}
/// Actual exclusive host action. Every fallible check precedes the one ledger
/// booking; painting books zero with the same OrderId to prevent old replay
/// changing a later chosen colour. Never mutate Fleet, fuel, or E28 ranks.
pub fn apply_host(
    world: &mut World,
    order: OrderId,
    command: VehicleCustomizationCommand,
) -> VehicleUpgradeReceipt {
    let role = world.get_resource::<Role>().copied().unwrap_or(Role::Guest);
    if role == Role::Guest
        || (role == Role::Solo && order.player != PlayerId::HOST)
        || order.seq == 0
        || !matches!(order.player, PlayerId::HOST | PlayerId::GUEST)
        || !world
            .get_resource::<Players>()
            .is_some_and(|p| p.get(order.player).is_some_and(|p| p.connected))
    {
        return result(order, command, UpgradeStatus::Unauthorized, 0.);
    }
    if let Some(feedback) = world.get_resource::<VehicleUpgradeFeedback>() {
        if let Some(previous) = feedback.get(order) {
            return if previous.command == command {
                *previous
            } else {
                result(order, command, UpgradeStatus::OrderConflict, 0.)
            };
        }
        if feedback
            .floor
            .get(&order.player)
            .is_some_and(|floor| order.seq <= *floor)
        {
            return result(order, command, UpgradeStatus::OrderConflict, 0.);
        }
    }
    let receipt = if !ready(world) || !world.contains_resource::<VehicleUpgradeFeedback>() {
        result(order, command, UpgradeStatus::ServiceUnavailable, 0.)
    } else {
        let gate = garage_gate(world, command.vehicle(), order.player).readiness;
        let research = machine_factors(world.get_resource::<ResearchState>());
        match command {
            VehicleCustomizationCommand::BuyPart(target) => {
                world.resource_scope(|w, mut state: Mut<PowertrainState>| {
                    w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                        let receipt = state.purchase(
                            powertrain_parts::PurchaseRequest { order, target },
                            role,
                            w.resource::<Players>(),
                            gate,
                            w.resource::<Fleet>(),
                            &mut ledger,
                            w.resource::<Balancing>(),
                            research,
                        );
                        result(
                            order,
                            command,
                            UpgradeStatus::Part(receipt.status),
                            receipt.charged,
                        )
                    })
                })
            }
            VehicleCustomizationCommand::Paint { vehicle, paint } => {
                world.resource_scope(|w, mut state: Mut<AttachmentState>| {
                    w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                        let mut next = state.clone();
                        let mut status = next.set_paint(
                            order,
                            role,
                            w.resource::<Players>(),
                            gate,
                            w.resource::<Fleet>(),
                            w.resource::<Balancing>(),
                            vehicle,
                            paint,
                        );
                        if status == attachments::Status::Applied {
                            match ledger.buy(order, 0.) {
                                Ok(()) => *state = next,
                                Err(e) => {
                                    status = match e {
                                        BuyError::Duplicate => attachments::Status::DuplicateOrder,
                                        BuyError::NotEnoughMoney => {
                                            attachments::Status::NotEnoughMoney
                                        }
                                        BuyError::InvalidPrice => attachments::Status::InvalidPrice,
                                    }
                                }
                            }
                        }
                        result(order, command, UpgradeStatus::Paint(status), 0.)
                    })
                })
            }
        }
    };
    if let Some(mut f) = world.get_resource_mut::<VehicleUpgradeFeedback>() {
        f.insert_confirmed(receipt);
    }
    receipt
}
pub(crate) fn apply_actions(world: &mut World) {
    let actions = world
        .get_resource::<TickActions>()
        .map(|a| {
            a.0.iter()
                .filter_map(|a| {
                    if let ActionKind::VehicleCustomization { command } = &a.kind {
                        Some((a.order(), *command))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    for (order, command) in actions {
        apply_host(world, order, command);
    }
}
/// Bounded exact pair, to be stored by the existing campaign container; no
/// second on-disk default path, no silent dropping if a nested entry is bad.
pub fn encode_bundle(power: &PowertrainState, paint: &AttachmentState) -> Result<Vec<u8>, String> {
    let a = power.encode_snapshot()?;
    let b = paint.encode_snapshot()?;
    let mut data = BUNDLE_MAGIC.to_vec();
    data.extend((a.len() as u32).to_le_bytes());
    data.extend(a);
    data.extend(b);
    Ok(data)
}
pub fn decode_bundle(
    settings: &CampaignSettings,
    data: &[u8],
    fleet: &Fleet,
    values: &Balancing,
    research: MachineFactors,
) -> Result<(PowertrainState, AttachmentState), String> {
    if data.len() < 8
        || !data.starts_with(BUNDLE_MAGIC)
        || data.len() > 8 + powertrain_parts::MAX_SNAPSHOT_BYTES + attachments::MAX_SNAPSHOT_BYTES
    {
        return Err("E132/E133 bundle magic/length".into());
    }
    let split = 8 + u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
    if split > data.len() {
        return Err("E132/E133 bundle truncated".into());
    }
    Ok((
        PowertrainState::decode_snapshot(settings, &data[8..split], fleet, values, research)?,
        AttachmentState::decode_snapshot(settings, &data[split..], fleet, values)?,
    ))
}

/// Optional same-world extension: old rank-zero/factory saves remain byte exact.
pub(crate) struct PreparedUpgrades {
    pub(crate) power: PowertrainState,
    pub(crate) paint: AttachmentState,
    feedback: VehicleUpgradeFeedback,
}
impl PreparedUpgrades {
    pub(crate) fn nonempty(&self) -> bool {
        !self.power.is_empty() || !self.paint.is_empty()
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UpgradeWire {
    bundle: Option<Vec<u8>>,
    #[serde(deserialize_with = "read_receipts")]
    receipts: Vec<VehicleUpgradeReceipt>,
}
fn read_receipts<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<VehicleUpgradeReceipt>, D::Error> {
    use serde::de::{Error, SeqAccess, Visitor};
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = Vec<VehicleUpgradeReceipt>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("bounded vehicle upgrade receipts")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut s: A) -> Result<Self::Value, A::Error> {
            if s.size_hint().is_some_and(|n| n > 2 * MAX_RECENT) {
                return Err(A::Error::custom("E132 too many receipts"));
            }
            let mut rows = Vec::new();
            while let Some(row) = s.next_element()? {
                if rows.len() >= 2 * MAX_RECENT {
                    return Err(A::Error::custom("E132 too many receipts"));
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(V)
}
fn captured_bundle(world: &World) -> Result<Option<Vec<u8>>, String> {
    match (
        world.get_resource::<PowertrainState>(),
        world.get_resource::<AttachmentState>(),
    ) {
        (None, None) => Ok(None),
        (Some(power), Some(paint)) => {
            // E114 historical ordinary V4 can detach campaign metadata
            // while both default owners still exist locally. No ranks or
            // paint have been installed: preserve the absent legacy tag.
            let Some(p) = world.get_resource::<FrozenCampaignProfile>() else {
                return if power.is_empty() && paint.is_empty() {
                    Ok(None)
                } else {
                    Err("E132 owners without campaign".into())
                };
            };
            if !power.matches_frozen(p.settings()) || !paint.matches_frozen(p.settings()) {
                return Err("E132 owners differ from frozen profile".into());
            }
            if power.is_empty() && paint.is_empty() {
                return Ok(None);
            }
            if !world
                .get_resource::<WorkshopState>()
                .is_some_and(|w| w.stage() >= StationStage::Workshop)
            {
                return Err("E132 purchased customizations without workshop".into());
            }
            Ok(Some(encode_bundle(power, paint)?))
        }
        _ => Err("E132 incomplete owners".into()),
    }
}
fn blob<'a>(blobs: &'a [StateBlob], key: &str, cap: usize) -> Result<Option<&'a [u8]>, String> {
    let mut it = blobs.iter().filter(|b| b.key.starts_with(PREFIX));
    let Some(b) = it.next() else {
        return Ok(None);
    };
    if b.key != key || b.data.len() > cap || it.next().is_some() {
        return Err("E132 unknown/duplicate/oversized extension".into());
    }
    Ok(Some(&b.data))
}
fn take_blob(blobs: &mut Vec<StateBlob>, key: &str, cap: usize) -> Result<Option<Vec<u8>>, String> {
    blob(blobs, key, cap)?;
    Ok(blobs
        .iter()
        .position(|b| b.key == key)
        .map(|i| blobs.remove(i).data))
}
fn append_blob(
    blobs: &mut Vec<StateBlob>,
    key: &str,
    data: Vec<u8>,
    cap: usize,
) -> Result<(), String> {
    if blobs.iter().any(|b| b.key.starts_with(PREFIX)) || data.len() > cap {
        return Err("E132 duplicate/oversized extension".into());
    }
    blobs.push(StateBlob {
        key: key.into(),
        data,
    });
    Ok(())
}
pub(crate) fn saved_blob(blobs: &[StateBlob]) -> Result<Option<&[u8]>, String> {
    blob(blobs, SAVE_KEY, MAX_BUNDLE)
}
pub(crate) fn take_saved(blobs: &mut Vec<StateBlob>) -> Result<Option<Vec<u8>>, String> {
    take_blob(blobs, SAVE_KEY, MAX_BUNDLE)
}
pub(crate) fn append_saved(world: &World, blobs: &mut Vec<StateBlob>) -> Result<(), String> {
    if let Some(data) = captured_bundle(world)? {
        append_blob(blobs, SAVE_KEY, data, MAX_BUNDLE)?;
    }
    Ok(())
}
fn capture_wire(world: &World) -> Result<Option<UpgradeWire>, String> {
    let bundle = captured_bundle(world)?;
    let receipts = if world.contains_resource::<FrozenCampaignProfile>() {
        world
            .get_resource::<VehicleUpgradeFeedback>()
            .map(|r| r.receipts().copied().collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    if bundle.is_none() && receipts.is_empty() {
        return Ok(None);
    }
    Ok(Some(UpgradeWire { bundle, receipts }))
}
pub(crate) fn host_changed(world: &World, prior: Option<&UpgradeWire>) -> bool {
    capture_wire(world).map_or(true, |x| x.as_ref() != prior)
}
pub(crate) fn append_host(
    world: &World,
    blobs: &mut Vec<StateBlob>,
    prior: Option<&UpgradeWire>,
    full: bool,
) -> Result<Option<UpgradeWire>, String> {
    let next = capture_wire(world)?;
    // A real paint-to-factory / guest cleanup can clear all rows. Explicitly
    // send an empty versioned frame rather than silently retain old guest data.
    if (full && next.is_some()) || (!full && next.as_ref() != prior) {
        let empty = UpgradeWire {
            bundle: None,
            receipts: Vec::new(),
        };
        append_blob(
            blobs,
            HOST_KEY,
            postcard::to_stdvec(next.as_ref().unwrap_or(&empty)).map_err(|e| e.to_string())?,
            MAX_WIRE,
        )?;
    }
    Ok(next)
}
pub(crate) fn take_host(blobs: &mut Vec<StateBlob>) -> Result<Option<UpgradeWire>, String> {
    take_blob(blobs, HOST_KEY, MAX_WIRE)?
        .map(|b| postcard::from_bytes(&b).map_err(|e| e.to_string()))
        .transpose()
}
pub(crate) fn prepare_upgrades(
    bundle: Option<Vec<u8>>,
    profile: Option<&FrozenCampaignProfile>,
    research: Option<&ResearchState>,
    fleet: &Fleet,
    values: &Balancing,
    paid_workshop: bool,
) -> Result<Option<PreparedUpgrades>, String> {
    let Some(profile) = profile else {
        if bundle.is_some() {
            return Err("E132 bundle without campaign".into());
        }
        return Ok(None);
    };
    let config = profile.settings();
    let (power, paint) = match bundle {
        Some(data) => {
            if !paid_workshop {
                return Err("E132 bundle without validated paid workshop".into());
            }
            let research = research.ok_or("E132 bundle without confirmed research")?;
            let pair = decode_bundle(
                config,
                &data,
                fleet,
                values,
                machine_factors(Some(research)),
            )?;
            if pair.0.is_empty() && pair.1.is_empty() {
                return Err("E132 noncanonical empty bundle".into());
            }
            pair
        }
        None => (
            PowertrainState::from_frozen(config)?,
            AttachmentState::from_frozen(config)?,
        ),
    };
    Ok(Some(PreparedUpgrades {
        power,
        paint,
        feedback: VehicleUpgradeFeedback::default(),
    }))
}
pub(crate) fn prepare_host_upgrades(
    wire: UpgradeWire,
    profile: Option<&FrozenCampaignProfile>,
    research: Option<&ResearchState>,
    fleet: &Fleet,
    values: &Balancing,
    paid_workshop: bool,
) -> Result<PreparedUpgrades, String> {
    let mut out = prepare_upgrades(wire.bundle, profile, research, fleet, values, paid_workshop)?
        .ok_or("E132 Host receipt without campaign")?;
    let mut previous = None;
    let mut counts = BTreeMap::new();
    for r in wire.receipts {
        let n = counts.entry(r.order.player).or_insert(0usize);
        *n += 1;
        if *n > MAX_RECENT
            || r.order.seq == 0
            || !matches!(r.order.player, PlayerId::HOST | PlayerId::GUEST)
            || previous.is_some_and(|p| p >= r.order)
            || !r.charged.is_finite()
            || r.charged < 0.
        {
            return Err("E132 invalid receipt identity/amount".into());
        }
        let valid = match (r.command, r.status) {
            (
                VehicleCustomizationCommand::BuyPart(t),
                UpgradeStatus::Part(powertrain_parts::Status::Purchased),
            ) => {
                paid_workshop
                    && r.charged > 0.
                    && t.rank > 0
                    && out.power.ranks(t.vehicle).rank(t.part) >= t.rank
                    && fleet.all.contains_key(&t.vehicle)
            }
            (VehicleCustomizationCommand::BuyPart(_), UpgradeStatus::Part(s)) => {
                s != powertrain_parts::Status::Ready && r.charged == 0.
            }
            (
                VehicleCustomizationCommand::Paint { vehicle, .. },
                UpgradeStatus::Paint(attachments::Status::Applied),
            ) => paid_workshop && r.charged == 0. && fleet.all.contains_key(&vehicle),
            (VehicleCustomizationCommand::Paint { .. }, UpgradeStatus::Paint(s)) => {
                !matches!(
                    s,
                    attachments::Status::Ready | attachments::Status::Purchased
                ) && r.charged == 0.
            }
            (
                _,
                UpgradeStatus::ServiceUnavailable
                | UpgradeStatus::Unauthorized
                | UpgradeStatus::OrderConflict,
            ) => r.charged == 0.,
            _ => false,
        };
        if !valid {
            return Err("E132 invalid receipt/command".into());
        }
        previous = Some(r.order);
        out.feedback.insert_confirmed(r);
    }
    Ok(out)
}
pub(crate) fn validate_successor(
    old_power: Option<&PowertrainState>,
    old_paint: Option<&AttachmentState>,
    next: Option<&PreparedUpgrades>,
    fleet: &Fleet,
) -> Result<(), String> {
    for v in fleet.all.values() {
        let before = old_power.map_or_else(Default::default, |p| p.ranks(v.id));
        let after = next.map_or_else(Default::default, |p| p.power.ranks(v.id));
        if powertrain_parts::Part::ALL
            .into_iter()
            .any(|part| after.rank(part) < before.rank(part))
        {
            return Err("E132 paid vehicle ranks cannot disappear".into());
        }
        let before = old_paint.map_or(0, |p| p.selection(v.id).rank);
        let after = next.map_or(0, |p| p.paint.selection(v.id).rank);
        if after < before {
            return Err("E133 paid attachment ranks cannot disappear".into());
        }
    }
    Ok(())
}
pub(crate) fn validate_live_successor(
    world: &World,
    next: Option<&PreparedUpgrades>,
    fleet: &Fleet,
) -> Result<(), String> {
    validate_successor(
        world.get_resource::<PowertrainState>(),
        world.get_resource::<AttachmentState>(),
        next,
        fleet,
    )
}
pub(crate) fn install_prepared(world: &mut World, prepared: Option<PreparedUpgrades>, full: bool) {
    if full || prepared.is_some() {
        world.remove_resource::<PowertrainState>();
        world.remove_resource::<AttachmentState>();
        if let Some(p) = prepared {
            world.insert_resource(p.power);
            world.insert_resource(p.paint);
            world.insert_resource(p.feedback);
        } else {
            world.insert_resource(VehicleUpgradeFeedback::default());
        }
        if full {
            world.insert_resource(LocalPaintPreview::default());
        }
    }
}
fn reset_round(world: &mut World) {
    let config = world
        .get_resource::<FrozenCampaignProfile>()
        .map(|p| p.settings().clone());
    let initialized = config
        .as_ref()
        .map(|settings| -> Result<PreparedUpgrades, String> {
            Ok(PreparedUpgrades {
                power: PowertrainState::from_frozen(settings)?,
                paint: AttachmentState::from_frozen(settings)?,
                feedback: VehicleUpgradeFeedback::default(),
            })
        })
        .transpose();
    match initialized {
        Ok(next) => install_prepared(world, next, true),
        Err(e) => {
            warn!("E132/E133 invalid frozen customization: {e}");
            install_prepared(world, None, true);
        }
    }
    world.remove_resource::<GarageProof>();
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct VehicleUpgradeIntent {
    pub command: VehicleCustomizationCommand,
    pub epoch: u64,
    pub token: u64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LocalOutcome {
    Rejected,
    Confirmed(VehicleUpgradeReceipt),
}
struct Pending {
    token: crate::session::LocalPurchaseToken,
    command: VehicleCustomizationCommand,
}
#[derive(Resource, Default)]
pub struct VehicleUpgradeOutcomes {
    epoch: Option<u64>,
    pending: BTreeMap<u64, Pending>,
    completed: BTreeMap<u64, LocalOutcome>,
}
impl VehicleUpgradeOutcomes {
    pub fn take(&mut self, token: u64, epoch: u64) -> Option<LocalOutcome> {
        if self.epoch == Some(epoch) {
            self.completed.remove(&token)
        } else {
            None
        }
    }
}
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct LocalPaintPreview {
    pub choice: Option<(u64, VehicleId, Paint)>,
}
fn local_ui(
    mut intents: MessageReader<VehicleUpgradeIntent>,
    mut out: ResMut<crate::session::Outbox>,
    (role, local, epoch, game): (
        Res<Role>,
        Res<LocalPlayer>,
        Res<SnapshotEpoch>,
        Res<State<GameState>>,
    ),
    states: (
        Option<Res<FrozenCampaignProfile>>,
        Option<Res<PowertrainState>>,
        Option<Res<AttachmentState>>,
        Option<Res<Ledger>>,
        Option<Res<Players>>,
    ),
    net: Option<Res<crate::net::sync::NetStatus>>,
    feedback: Res<VehicleUpgradeFeedback>,
    mut outcomes: ResMut<VehicleUpgradeOutcomes>,
) {
    if outcomes.epoch != Some(epoch.0) {
        for p in outcomes.pending.values() {
            out.finish_purchase(p.token);
        }
        outcomes.pending.clear();
        outcomes.completed.clear();
        outcomes.epoch = Some(epoch.0);
    }
    let ready = states.0.is_some()
        && states.1.is_some()
        && states.2.is_some()
        && states.3.is_some()
        && states
            .4
            .as_ref()
            .is_some_and(|p| p.get(local.0).is_some_and(|p| p.connected))
        && *game.get() == GameState::Playing
        && (*role != Role::Guest
            || net.is_some_and(|n| *n == crate::net::sync::NetStatus::Connected));
    for req in intents.read() {
        if req.epoch != epoch.0
            || outcomes.pending.contains_key(&req.token)
            || outcomes.completed.contains_key(&req.token)
        {
            continue;
        }
        if ready
            && outcomes.pending.len() < MAX_PENDING
            && let Some(token) = out.push_purchase(
                ActionKind::VehicleCustomization {
                    command: req.command,
                },
                epoch.0,
                local.0,
                *role,
            )
        {
            outcomes.pending.insert(
                req.token,
                Pending {
                    token,
                    command: req.command,
                },
            );
        } else {
            outcomes.completed.insert(req.token, LocalOutcome::Rejected);
        }
    }
    let matched = outcomes
        .pending
        .iter()
        .filter_map(|(&k, p)| {
            let a = out.purchase_action(p.token)?;
            let r = feedback.get(a.order())?;
            (r.command == p.command).then_some((k, *r))
        })
        .collect::<Vec<_>>();
    for (k, r) in matched {
        if let Some(p) = outcomes.pending.remove(&k) {
            out.finish_purchase(p.token);
        }
        outcomes.completed.insert(k, LocalOutcome::Confirmed(r));
    }
    while outcomes.completed.len() > MAX_RECENT {
        outcomes.completed.pop_first();
    }
}
pub struct VehicleUpgradeRuntimePlugin;
impl Plugin for VehicleUpgradeRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VehicleUpgradeFeedback>()
            .init_resource::<VehicleUpgradeOutcomes>()
            .init_resource::<LocalPaintPreview>()
            .add_message::<VehicleUpgradeIntent>()
            .add_systems(RoundSetup, reset_round)
            .add_systems(Update, local_ui.run_if(in_state(GameState::Playing)));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        automation::robots::Robots,
        balancing::strata::WorldSeed,
        economy::{
            ledger::LedgerPlugin,
            research::{PurchaseStatus, ResearchNode, ResearchRequest, ResearchTrack},
        },
        models::base_workshop::{WorkshopContext, WorkshopRequest, WorkshopStatus},
        session::{self, RoundSetup, SessionPlugin, types::PlayerPose},
        supply::{gas::GasNetwork, placement::Buildings},
        vehicles::fleet::VehicleKind,
    };
    use bevy::state::app::StatesPlugin;
    pub(crate) fn scenario() -> (
        App,
        CampaignSettings,
        VehicleId,
        InstalledWorkshopMeasurement,
    ) {
        let cfg = CampaignSettings::parse_fragment(include_str!(
            "../../assets/campaign-profiles/standard.toml"
        ))
        .unwrap();
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.wirtschaft.startgeld = 20000. + values.werkzeuge["atem"].preis;
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let mut a = App::new();
        a.add_plugins((MinimalPlugins, StatesPlugin, SessionPlugin, LedgerPlugin))
            .init_resource::<GasNetwork>()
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
        w.insert_resource(Fleet::default());
        w.insert_resource(Robots::default());
        w.insert_resource(Buildings::default());
        w.insert_resource(VehicleUpgradeFeedback::default());
        let mut research = ResearchState::from_frozen(&cfg).unwrap();
        let order = OrderId {
            player: PlayerId::HOST,
            seq: 1,
        };
        let receipt = w.resource_scope(|w, mut ledger: Mut<Ledger>| {
            research.purchase(
                &mut ledger,
                Role::Host,
                w.resource::<Players>(),
                ResearchRequest {
                    order,
                    target: ResearchNode::new(ResearchTrack::Engineering, 1),
                },
            )
        });
        assert_eq!(receipt.status, PurchaseStatus::Purchased);
        let mut station = WorkshopState::from_frozen(
            &cfg,
            w.resource::<HomeBase>(),
            w.resource::<PlanetGrid>(),
            w.resource::<IceWorld>().volume().unwrap(),
            w.resource::<GasNetwork>(),
            w.resource::<Balancing>(),
        )
        .unwrap();
        // Explicit *CPU contract fixture only*. No actual native model proof
        // exists in this test, it must never be installed in production.
        let measured = InstalledWorkshopMeasurement {
            model_asset: "models/workshop-cpu-fixture.glb".into(),
            anchors: station.plan().anchors.clone(),
            zones: station.plan().zones.clone(),
        };
        let proof = ReadyWorkshop::verify(station.plan(), &measured).unwrap();
        let receipt = w.resource_scope(|w, mut ledger: Mut<Ledger>| {
            station.purchase(
                &WorkshopContext {
                    home: w.resource::<HomeBase>(),
                    grid: w.resource::<PlanetGrid>(),
                    volume: w.resource::<IceWorld>().volume().unwrap(),
                    values: w.resource::<Balancing>(),
                    players: w.resource::<Players>(),
                    fleet: w.resource::<Fleet>(),
                    robots: w.resource::<Robots>(),
                    buildings: w.resource::<Buildings>(),
                    gas: w.resource::<GasNetwork>(),
                },
                &research,
                &mut ledger,
                Role::Host,
                WorkshopRequest {
                    order: OrderId {
                        player: PlayerId::HOST,
                        seq: 2,
                    },
                    target: StationStage::Workshop,
                },
                Some(&proof),
            )
        });
        assert_eq!(receipt.status, WorkshopStatus::Purchased);
        let home = w.resource::<HomeBase>();
        let center = station.plan().parking[0];
        let pos = home.point(center);
        let forward = home.forward;
        let hull = VehicleKind::GKlasse.hull_radius_m();
        let user = home.point(
            center
                + DVec3::Z
                    * (hull
                        + 2. * home.spec.collision_radius_m
                        + w.resource::<Balancing>().bewegung.interaktion_m * 0.5),
        );
        let id = VehicleId(7);
        let v = Vehicle {
            id,
            kind: VehicleKind::GKlasse,
            pos,
            last_pos: pos,
            forward,
            speed: 0.,
            tempo_stufe: 1,
            breite_stufe: 0,
            driver: None,
            intent: Default::default(),
            energy: 0.,
            working: false,
            flying: false,
        };
        w.resource_mut::<Fleet>().all.insert(id, v);
        w.resource_mut::<Fleet>().next = 8;
        {
            let mut players = w.resource_mut::<Players>();
            let p = players.get_mut(PlayerId::HOST).unwrap();
            p.pose = PlayerPose {
                pos: user,
                look: forward,
            };
            p.reset_motion(user.length());
        }
        w.insert_resource(station);
        w.insert_resource(research);
        w.insert_resource(PowertrainState::from_frozen(&cfg).unwrap());
        w.insert_resource(AttachmentState::from_frozen(&cfg).unwrap());
        (a, cfg, id, measured)
    }
    #[test]
    fn e132_e133_live_host_real_station_gate_receipt_consumers_and_bundle() {
        let (mut a, cfg, id, measurement) = scenario();
        let w = a.world_mut();
        let epoch = w.resource::<SnapshotEpoch>().0;
        let wallet = w.resource::<Ledger>().money;
        let original = w.resource::<Fleet>().all.clone();
        let command = VehicleCustomizationCommand::BuyPart(powertrain_parts::Target {
            vehicle: id,
            part: powertrain_parts::Part::Motor,
            rank: 1,
        });
        assert_eq!(
            garage_gate(w, id, PlayerId::HOST).block,
            GarageBlock::ProofMissing
        );
        let bad = apply_host(
            w,
            OrderId {
                player: PlayerId::HOST,
                seq: 3,
            },
            command,
        );
        assert_eq!(
            bad.status,
            UpgradeStatus::Part(powertrain_parts::Status::GarageLocked)
        );
        assert_eq!(w.resource::<Ledger>().money, wallet);
        let proof = GarageProof::from_measurement(
            epoch,
            w.resource::<WorkshopState>().plan(),
            &measurement,
        )
        .unwrap();
        w.insert_resource(proof);
        assert_eq!(
            garage_gate(w, id, PlayerId::HOST).block,
            GarageBlock::Available
        );
        let target = match command {
            VehicleCustomizationCommand::BuyPart(t) => t,
            _ => unreachable!(),
        };
        let before = w.resource::<PowertrainState>().quote(
            target,
            GarageReadiness::Ready { vehicle: id },
            w.resource::<Fleet>(),
            w.resource::<Ledger>(),
            w.resource::<Balancing>(),
            machine_factors(w.get_resource::<ResearchState>()),
        );
        assert_eq!(before.status, powertrain_parts::Status::Ready);
        let order = OrderId {
            player: PlayerId::HOST,
            seq: 4,
        };
        let paid = apply_host(w, order, command);
        assert_eq!(
            paid.status,
            UpgradeStatus::Part(powertrain_parts::Status::Purchased)
        );
        assert_eq!(paid.charged, before.price.unwrap());
        assert_eq!(apply_host(w, order, command), paid);
        assert_eq!(w.resource::<Ledger>().money, wallet - paid.charged);
        assert_eq!(w.resource::<Fleet>().all, original);
        let vehicle = &w.resource::<Fleet>().all[&id];
        let values = w.resource::<Balancing>();
        let parts = w.resource::<PowertrainState>();
        let expected = before.proposed.unwrap();
        assert_eq!(
            vehicle.max_speed_upgraded(values, Some(parts)).unwrap(),
            expected.max_speed_m_s
        );
        assert_eq!(
            vehicle
                .road_settings_upgraded(values, Some(parts))
                .unwrap()
                .unwrap()
                .drehmoment_nm,
            expected.road.unwrap().torque_curve_game
        );
        let paint = VehicleCustomizationCommand::Paint {
            vehicle: id,
            paint: Paint::Petrol,
        };
        let order = OrderId {
            player: PlayerId::HOST,
            seq: 5,
        };
        let result = apply_host(w, order, paint);
        assert_eq!(
            result.status,
            UpgradeStatus::Paint(attachments::Status::Applied)
        );
        assert_eq!(apply_host(w, order, paint), result);
        assert_eq!(
            apply_host(
                w,
                order,
                VehicleCustomizationCommand::Paint {
                    vehicle: id,
                    paint: Paint::Apricot
                }
            )
            .status,
            UpgradeStatus::OrderConflict
        );
        assert_eq!(w.resource::<Ledger>().money, wallet - paid.charged);
        assert_eq!(w.resource::<Fleet>().all, original);
        let bytes = encode_bundle(
            w.resource::<PowertrainState>(),
            w.resource::<AttachmentState>(),
        )
        .unwrap();
        let (parts, paint) = decode_bundle(
            &cfg,
            &bytes,
            w.resource::<Fleet>(),
            w.resource::<Balancing>(),
            machine_factors(w.get_resource::<ResearchState>()),
        )
        .unwrap();
        assert_eq!(parts.ranks(id).motor, 1);
        assert_eq!(paint.selection(id).paint, Paint::Petrol);
        // CPU contract fixture only: the production paid station remains
        // fail-closed until native art/collider acceptance. The actual host
        // transaction above produced these real VU01 bytes and paid receipt.
        let detached = w.remove_resource::<FrozenCampaignProfile>().unwrap();
        assert!(
            append_saved(w, &mut Vec::new()).is_err(),
            "nonempty paid owners never survive detached campaign"
        );
        assert!(append_host(w, &mut Vec::new(), None, true).is_err());
        w.insert_resource(detached);
        let mut saved = Vec::new();
        append_saved(w, &mut saved).unwrap();
        assert_eq!(saved_blob(&saved).unwrap(), Some(bytes.as_slice()));
        let mut duplicate = saved.clone();
        duplicate.push(saved[0].clone());
        assert!(take_saved(&mut duplicate).is_err());
        let bundle = take_saved(&mut saved).unwrap();
        assert!(saved.is_empty());
        let profile = w.get_resource::<FrozenCampaignProfile>();
        let research = w.get_resource::<ResearchState>();
        let fleet = w.resource::<Fleet>();
        let values = w.resource::<Balancing>();
        assert!(prepare_upgrades(bundle.clone(), profile, research, fleet, values, false).is_err());
        let staged = prepare_upgrades(bundle, profile, research, fleet, values, true)
            .unwrap()
            .unwrap();
        assert_eq!(staged.power.ranks(id).motor, 1);
        assert_eq!(staged.paint.selection(id).paint, Paint::Petrol);
        assert!(validate_live_successor(w, None, fleet).is_err());
        validate_live_successor(w, Some(&staged), fleet).unwrap();
        let mut host = Vec::new();
        let sent = append_host(w, &mut host, None, true).unwrap().unwrap();
        let mut forged = sent.clone();
        forged.receipts[0].charged = f64::NAN;
        assert!(prepare_host_upgrades(forged, profile, research, fleet, values, true).is_err());
        let decoded = take_host(&mut host).unwrap().unwrap();
        assert!(host.is_empty());
        let staged =
            prepare_host_upgrades(decoded, profile, research, fleet, values, true).unwrap();
        assert_eq!(staged.feedback.get(paid.order), Some(&paid));
        assert_eq!(staged.feedback.get(result.order), Some(&result));
        assert_eq!(staged.power.ranks(id).motor, 1);
        assert_eq!(staged.paint.selection(id).paint, Paint::Petrol);
        assert!(!host_changed(w, Some(&sent)));
        let mut delta = Vec::new();
        append_host(w, &mut delta, Some(&sent), false).unwrap();
        assert!(delta.is_empty());
        let mut trailing = bytes;
        trailing.push(0);
        assert!(
            decode_bundle(
                &cfg,
                &trailing,
                w.resource::<Fleet>(),
                w.resource::<Balancing>(),
                machine_factors(w.get_resource::<ResearchState>())
            )
            .is_err()
        );
        w.resource_mut::<SnapshotEpoch>().0 = epoch + 1;
        assert_eq!(
            garage_gate(w, id, PlayerId::HOST).block,
            GarageBlock::ProofMissing
        );
    }
    #[test]
    fn e132_e133_empty_default_is_legacy_exact_and_denials_are_confirmed() {
        let (mut a, _cfg, id, _) = scenario();
        let w = a.world_mut();
        reset_round(w);
        assert!(w.resource::<PowertrainState>().is_empty());
        assert!(w.resource::<AttachmentState>().is_empty());
        let mut saved = Vec::new();
        append_saved(w, &mut saved).unwrap();
        assert!(saved.is_empty());
        let mut state = Vec::new();
        assert!(append_host(w, &mut state, None, true).unwrap().is_none());
        assert!(state.is_empty());
        let detached = w.remove_resource::<FrozenCampaignProfile>().unwrap();
        append_saved(w, &mut saved).unwrap();
        assert!(saved.is_empty());
        assert!(append_host(w, &mut state, None, true).unwrap().is_none());
        assert!(state.is_empty());
        w.insert_resource(detached);
        let command = VehicleCustomizationCommand::Paint {
            vehicle: id,
            paint: Paint::Petrol,
        };
        let wallet = w.resource::<Ledger>().money;
        let denied = apply_host(
            w,
            OrderId {
                player: PlayerId::GUEST,
                seq: 27,
            },
            command,
        );
        assert_eq!(
            denied.status,
            UpgradeStatus::Paint(attachments::Status::GarageLocked)
        );
        assert_eq!(w.resource::<Ledger>().money, wallet);
        let sent = append_host(w, &mut state, None, false).unwrap().unwrap();
        let decoded = take_host(&mut state).unwrap().unwrap();
        let p = prepare_host_upgrades(
            decoded,
            w.get_resource::<FrozenCampaignProfile>(),
            w.get_resource::<ResearchState>(),
            w.resource::<Fleet>(),
            w.resource::<Balancing>(),
            false,
        )
        .unwrap();
        assert_eq!(p.feedback.get(denied.order), Some(&denied));
        assert!(!p.nonempty());
        w.resource_mut::<VehicleUpgradeFeedback>()
            .forget_player_orders(PlayerId::GUEST);
        let next = append_host(w, &mut state, Some(&sent), false).unwrap();
        assert!(next.is_none());
        let explicit = take_host(&mut state).unwrap().unwrap();
        assert!(explicit.bundle.is_none() && explicit.receipts.is_empty());
        assert!(state.is_empty());
    }
}
