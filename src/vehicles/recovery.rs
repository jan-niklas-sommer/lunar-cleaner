//! E135: authority-side recovery of fictional in-game vehicles. Pure runtime
//! adapter and fail-closed native lifecycle; no production coupling until actual art,
//! frozen rules and authenticated protocol are approved.
//! Existing E109 swept contact decides every accepted pulled displacement.
//! A local client submits intent only; no movement, anchor coordinate or
//! payment is accepted from a remote player.
use super::{
    fleet::{Driver, Fleet, Vehicle, VehicleKind},
    terrain_contact::{
        ContactSurface, VolumeContact, traverse_vehicle_ground, vehicle_support_frame,
    },
};
use crate::{
    balancing::Balancing,
    game::home_base::HomeBase,
    planet::surface_query::{DepthSurface, RadialSurface, segment_cast},
    session::{
        Players, Role, TICK_HZ,
        types::{OrderId, PlayerId, VehicleId},
    },
};
use bevy::{gltf::GltfAssetLabel, math::DVec3, prelude::*, world_serialization::WorldAsset};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const TOW_FRONT: &str = "Tow_Front";
pub const TOW_REAR: &str = "Tow_Rear";
const MAX_LINKS: usize = 2; // bounded two-player session, not a balance value
const ROPE_SEGMENTS: usize = 12; // fixed local visual polyline budget
const MAX_ROPE_PATH_PROBES: usize = 4096; // numerical contact budget per line, not gameplay range
const ANCHOR_TOLERANCE_M: f64 = 0.001; // measured import precision, not gameplay range
const EPS: f64 = 1e-8;

/// The asset pipeline must provide unique, rigid root-relative anchors in
/// each actual registered LOD. Quantities are metres relative to the real
/// Ground reference; local model -Z points forward. Never a guessed bumper.
#[derive(Clone, Debug)]
pub struct AuthoredTowLod {
    pub path: String,
    pub content_id: String,
    pub ground_m: DVec3,
    pub front_ground_relative_m: Option<DVec3>,
    pub rear_ground_relative_m: Option<DVec3>,
}
#[derive(Clone, Debug)]
pub struct AuthoredTowModel {
    pub kind: VehicleKind,
    pub lod: [AuthoredTowLod; 3],
    pub can_tow: bool,
    pub can_be_towed: bool,
}
#[derive(Clone, Debug)]
struct TowModel {
    front: Option<DVec3>,
    rear: Option<DVec3>,
    can_tow: bool,
    can_be_towed: bool,
}
#[derive(Resource, Debug, Default)]
pub struct TowAnchorRegistry(BTreeMap<&'static str, TowModel>);
fn paths(kind: VehicleKind) -> [&'static str; 3] {
    match kind {
        VehicleKind::GKlasse => [
            "models/e226/gelaendewagen_lod0.glb",
            "models/e226/gelaendewagen_lod1.glb",
            "models/e226/gelaendewagen_lod2.glb",
        ],
        VehicleKind::Cessna => [
            "models/e226/buschflugzeug_lod0.glb",
            "models/e226/buschflugzeug_lod1.glb",
            "models/e226/buschflugzeug_lod2.glb",
        ],
        VehicleKind::Unimog => [
            "models/e226/unimog_lod0.glb",
            "models/e226/unimog_lod1.glb",
            "models/e226/unimog_lod2.glb",
        ],
        VehicleKind::Hovercraft => [
            "models/e226/hovercraft_lod0.glb",
            "models/e226/hovercraft_lod1.glb",
            "models/e226/hovercraft_lod2.glb",
        ],
        VehicleKind::Raumschiff => [
            "models/e226/raumschiff_lod0.glb",
            "models/e226/raumschiff_lod1.glb",
            "models/e226/raumschiff_lod2.glb",
        ],
    }
}
impl TowAnchorRegistry {
    /// A trusted asset-build integration passes independently authenticated
    /// actual GLB node transforms and content IDs. This method checks the
    /// complete LOD/coordinate contract, not the authenticity of arbitrary
    /// external metadata. No runtime/default registrations exist yet.
    fn register_authored(&mut self, model: AuthoredTowModel) -> Result<(), String> {
        let expected = paths(model.kind);
        let first = &model.lod[0];
        let anchor_valid = |v: Option<DVec3>, front: bool| {
            v.is_none_or(|a| a.is_finite() && a.y > 0. && if front { a.z < 0. } else { a.z > 0. })
        };
        if !anchor_valid(first.front_ground_relative_m, true)
            || !anchor_valid(first.rear_ground_relative_m, false)
            || (model.can_be_towed && first.front_ground_relative_m.is_none())
            || (model.can_tow && first.rear_ground_relative_m.is_none())
            || !(model.can_tow || model.can_be_towed)
        {
            return Err("Fehlende oder ungueltige echte Zugpunkte".into());
        }
        let same = |a: Option<DVec3>, b: Option<DVec3>| match (a, b) {
            (Some(a), Some(b)) => a.is_finite() && a.distance(b) <= ANCHOR_TOLERANCE_M,
            (None, None) => true,
            _ => false,
        };
        for (i, lod) in model.lod.iter().enumerate() {
            if lod.path != expected[i]
                || lod.content_id.is_empty()
                || lod.content_id.len() > 128
                || !lod.ground_m.is_finite()
                || lod.ground_m.distance(first.ground_m) > ANCHOR_TOLERANCE_M
                || !same(lod.front_ground_relative_m, first.front_ground_relative_m)
                || !same(lod.rear_ground_relative_m, first.rear_ground_relative_m)
            {
                return Err("Zuganker/LOD oder Ground-Referenz stimmt nicht ueberein".into());
            }
        }
        if self.0.contains_key(model.kind.key()) {
            return Err("Doppelte Zugpunkt-Registrierung".into());
        }
        self.0.insert(
            model.kind.key(),
            TowModel {
                front: first.front_ground_relative_m,
                rear: first.rear_ground_relative_m,
                can_tow: model.can_tow,
                can_be_towed: model.can_be_towed,
            },
        );
        Ok(())
    }
    pub fn compatible(&self, kind: VehicleKind, point: TowPoint, towing: bool) -> bool {
        self.0.get(kind.key()).is_some_and(|m| {
            if towing {
                m.can_tow && point == TowPoint::Rear && m.rear.is_some()
            } else {
                m.can_be_towed && point == TowPoint::Front && m.front.is_some()
            }
        })
    }
    fn local(&self, kind: VehicleKind, point: TowPoint) -> Option<DVec3> {
        let m = self.0.get(kind.key())?;
        match point {
            TowPoint::Front => m.front,
            TowPoint::Rear => m.rear,
        }
    }
}

/// A future author-approved exact release manifest. An empty set is
/// intentional for the current actual GLBs. Neither arbitrary DTOs nor
/// an importer returning a scene with plausible names grants permission.
#[derive(Clone, Copy)]
struct ReviewedTowFile {
    bytes: u64,
    checksum: u64,
}
struct ReviewedTowContent {
    kind: VehicleKind,
    lod: [ReviewedTowFile; 3],
    can_tow: bool,
    can_be_towed: bool,
}
const APPROVED_TOW_CONTENT: &[ReviewedTowContent] = &[];
const MAX_ORIGINAL_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Debug)]
struct ImportedTowLod {
    ground_m: DVec3,
    front: Option<DVec3>,
    rear: Option<DVec3>,
    front_path: Option<Vec<String>>,
    rear_path: Option<Vec<String>>,
}
fn measured_node(scene: &WorldAsset, name: &str) -> Result<Option<Entity>, String> {
    let w = &scene.world;
    let Some(mut q) = w.try_query::<(Entity, &Name)>() else {
        return Ok(None);
    };
    let mut ids = q
        .iter(w)
        .filter(|(_, n)| n.as_str() == name)
        .map(|(e, _)| e);
    let first = ids.next();
    if ids.next().is_some() {
        return Err(format!("E135 duplicate named anchor: {name}"));
    }
    Ok(first)
}
fn rigid_transform(w: &World, e: Entity) -> Result<Mat4, String> {
    let t = w
        .get::<Transform>(e)
        .ok_or("E135 anchor lacks actual transform")?;
    if !t.translation.is_finite()
        || !t.rotation.is_finite()
        || !t.scale.is_finite()
        || (t.scale - Vec3::ONE).abs().max_element() > 1e-4
        || (t.rotation.length_squared() - 1.).abs() > 1e-4
    {
        return Err("E135 tow path has a non-rigid transform".into());
    }
    Ok(t.to_matrix())
}
fn inspect_tow_lod(scene: &WorldAsset) -> Result<ImportedTowLod, String> {
    let w = &scene.world;
    let ground = measured_node(scene, "Ground")?.ok_or("E135 missing real Ground")?;
    let mut ground_matrix = Mat4::IDENTITY;
    let mut seen = BTreeSet::new();
    let mut node = ground;
    loop {
        if seen.len() >= 32 || !seen.insert(node) {
            return Err("E135 cyclic/bounded Ground hierarchy".into());
        }
        ground_matrix = rigid_transform(w, node)? * ground_matrix;
        let Some(p) = w.get::<ChildOf>(node) else {
            break;
        };
        node = p.parent();
    }
    // Existing model convention is rooted at the actual Ground; a root
    // rotation changes the interpretation of -Z and cannot be guessed away.
    let axes = ground_matrix.to_cols_array();
    let canonical =
        Mat4::from_translation(ground_matrix.transform_point3(Vec3::ZERO)).to_cols_array();
    if axes
        .into_iter()
        .zip(canonical)
        .any(|(a, b)| !a.is_finite() || (a - b).abs() > 1e-4)
    {
        return Err("E135 noncanonical Ground frame".into());
    }
    let measure = |name: &str| -> Result<Option<(DVec3, Vec<String>)>, String> {
        let Some(mut e) = measured_node(scene, name)? else {
            return Ok(None);
        };
        let mut path = Vec::new();
        let mut relative = Mat4::IDENTITY;
        let mut seen = BTreeSet::new();
        loop {
            if seen.len() >= 32 || !seen.insert(e) {
                return Err("E135 cyclic or too deep tow hierarchy".into());
            }
            let n = w
                .get::<Name>(e)
                .ok_or("E135 unnamed tow ancestor")?
                .as_str();
            path.push(n.to_owned());
            if e == ground {
                path.reverse();
                let pos = relative.transform_point3(Vec3::ZERO).as_dvec3();
                if !pos.is_finite() {
                    return Err("E135 invalid world-relative tow point".into());
                }
                return Ok(Some((pos, path)));
            }
            let lower = n.to_ascii_lowercase();
            // The approved original content identity is the final permission.
            // These common articulation names provide an additional refusal,
            // never a shortcut to approving a merely static-looking node.
            if [
                "joint",
                "wheel",
                "suspension",
                "steer",
                "propeller",
                "door",
                "arm",
                "hinge",
                "anim",
            ]
            .iter()
            .any(|k| lower.contains(k))
            {
                return Err("E135 tow point attached to a moving/articulated hierarchy".into());
            }
            relative = rigid_transform(w, e)? * relative;
            e = w
                .get::<ChildOf>(e)
                .ok_or("E135 anchor not rooted at Ground")?
                .parent();
        }
    };
    let front = measure(TOW_FRONT)?;
    let rear = measure(TOW_REAR)?;
    Ok(ImportedTowLod {
        ground_m: ground_matrix.transform_point3(Vec3::ZERO).as_dvec3(),
        front: front.as_ref().map(|(p, _)| *p),
        rear: rear.as_ref().map(|(p, _)| *p),
        front_path: front.map(|(_, p)| p),
        rear_path: rear.map(|(_, p)| p),
    })
}
fn approved_file(path: &str, approved: ReviewedTowFile) -> Result<String, String> {
    use std::io::Read;
    let file = std::path::Path::new("assets").join(path);
    let m = std::fs::symlink_metadata(&file).map_err(|e| e.to_string())?;
    if !m.is_file() || m.len() != approved.bytes || approved.bytes > MAX_ORIGINAL_BYTES {
        return Err("E135 wrong original content length".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&file)
        .map_err(|e| e.to_string())?
        .take(approved.bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 != approved.bytes
        || !bytes.starts_with(b"glTF")
        || crate::save::depth::checksum(&bytes) != approved.checksum
    {
        return Err("E135 original content differs from native-reviewed identity".into());
    }
    Ok(format!("{:016x}", approved.checksum))
}
impl TowAnchorRegistry {
    /// Future trusted loader calls with actual AssetServer Scene(0) handles;
    /// current reviewed list is empty. Failed or changed source revokes the
    /// previous type rather than keeping stale attachment points.
    pub(crate) fn verify_reviewed_lods(
        &mut self,
        kind: VehicleKind,
        server: &AssetServer,
        scenes: &Assets<WorldAsset>,
        handles: [Handle<WorldAsset>; 3],
    ) -> Result<(), String> {
        self.0.remove(kind.key());
        let approved = APPROVED_TOW_CONTENT
            .iter()
            .find(|r| r.kind == kind)
            .ok_or("E135 no approved real tow model")?;
        let expected = paths(kind);
        let mut lods = Vec::new();
        let mut paths_seen = None;
        for i in 0..3 {
            if server.get_path(handles[i].id()).as_ref()
                != Some(&GltfAssetLabel::Scene(0).from_asset(expected[i]))
            {
                return Err("E135 handle is not the exact original authored Scene(0)".into());
            }
            let content_id = approved_file(expected[i], approved.lod[i])?;
            let scene = scenes
                .get(&handles[i])
                .ok_or("E135 original Scene(0) is not loaded")?;
            let measurement = inspect_tow_lod(scene)?;
            let ancestry = (measurement.front_path, measurement.rear_path);
            if paths_seen.as_ref().is_some_and(|p| p != &ancestry) {
                return Err("E135 LOD tow hierarchy mismatch".into());
            }
            paths_seen = Some(ancestry);
            lods.push(AuthoredTowLod {
                path: expected[i].into(),
                content_id,
                ground_m: measurement.ground_m,
                front_ground_relative_m: measurement.front,
                rear_ground_relative_m: measurement.rear,
            });
        }
        let lod: [AuthoredTowLod; 3] = lods.try_into().map_err(|_| "E135 incomplete LOD")?;
        self.register_authored(AuthoredTowModel {
            kind,
            lod,
            can_tow: approved.can_tow,
            can_be_towed: approved.can_be_towed,
        })
    }
}
/// No new ActionKind on existing protocol7: the actual owned transport cannot
/// carry these commands today. Even a future content-list change alone is
/// insufficient. UI deliberately has no button or predictive coupling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecoveryAvailability {
    NoApprovedAnchors,
    NoFrozenRulesAndProtocol,
}
pub(crate) fn availability() -> RecoveryAvailability {
    if APPROVED_TOW_CONTENT.is_empty() {
        RecoveryAvailability::NoApprovedAnchors
    } else {
        RecoveryAvailability::NoFrozenRulesAndProtocol
    }
}
pub(crate) struct RecoveryRuntimePlugin;
impl Plugin for RecoveryRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RecoveryRig>()
            .init_resource::<TowAnchorRegistry>()
            .add_systems(crate::session::RoundSetup, clear_review_state)
            .add_systems(
                OnExit(crate::session::GameState::Playing),
                clear_review_state,
            )
            .add_systems(
                FixedUpdate,
                sync_actual_epoch.in_set(crate::session::SimSet::Input),
            );
    }
}
fn clear_review_state(world: &mut World) {
    // Local/transient only; never saved or accepted as a host proof. No
    // current action can create a line because protocol/rules/art are absent.
    world.insert_resource(RecoveryRig::default());
    world.insert_resource(TowAnchorRegistry::default());
}
fn sync_actual_epoch(
    epoch: Option<Res<crate::session::SnapshotEpoch>>,
    mut rig: ResMut<RecoveryRig>,
) {
    if let Some(epoch) = epoch {
        rig.begin_epoch(epoch.0);
    }
}
pub(crate) fn forget_player(world: &mut World, player: PlayerId) {
    if let Some(mut rig) = world.get_resource_mut::<RecoveryRig>() {
        rig.forget_player(player);
    }
}

/// Must be frozen from a validated typed campaign balance adapter. No
/// in-game defaults exist in this isolated module, and fixture values in
/// tests are not production values. The rope path is game presentation and
/// the actual displacement is a bounded solver intent, not a real tow design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryRules {
    pub attach_m: f64,
    pub rope_m: f64,
    pub break_extension_m: f64,
    pub maximum_sag_m: f64,
    pub clearance_m: f64,
    pub pull_speed_m_s: f64,
    pub pull_accel_m_s2: f64,
    pub turn_rate_rad_s: f64,
    pub offer_timeout_ticks: u64,
}
impl RecoveryRules {
    pub fn validate(&self, radius_m: f64) -> Result<(), String> {
        let all = [
            self.attach_m,
            self.rope_m,
            self.break_extension_m,
            self.maximum_sag_m,
            self.clearance_m,
            self.pull_speed_m_s,
            self.pull_accel_m_s2,
            self.turn_rate_rad_s,
        ];
        let extent = self.rope_m + self.break_extension_m;
        if all.iter().any(|v| !v.is_finite() || *v <= 0.)
            || self.offer_timeout_ticks == 0
            || self.attach_m > self.rope_m
            || self.maximum_sag_m > self.rope_m
            || self.clearance_m >= self.rope_m
            || !radius_m.is_finite()
            || radius_m <= 0.
            || !extent.is_finite()
            || extent >= radius_m * 0.25
            || extent / (crate::planet::patch::CELL_M * 0.24) > MAX_ROPE_PATH_PROBES as f64
        {
            return Err("Unbrauchbare Bergungsparameter".into());
        }
        // Bounded game tick/contact work. Reject out-of-range profiles at
        // initialization, not saturating/teleporting later.
        if self.pull_speed_m_s / TICK_HZ > extent
            || self.turn_rate_rad_s / TICK_HZ > std::f64::consts::PI
        {
            return Err("Bergungsparameter ueberschreiten den Tickbereich".into());
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TowPoint {
    Front,
    Rear,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TowEndpoint {
    pub vehicle: VehicleId,
    pub point: TowPoint,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TowId {
    pub epoch: u64,
    pub serial: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecoveryAction {
    Offer {
        source: TowEndpoint,
        target: TowEndpoint,
    },
    Accept {
        offer: TowId,
    },
    Release {
        line: TowId,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecoveryError {
    Unauthorized,
    StaleOrder,
    InvalidAction,
    WrongEpoch,
    UnknownVehicle,
    MissingAnchor,
    UnreadyModel,
    Occupied,
    OutOfRange,
    Flying,
    WorkActive,
    DriverChanged,
    Disconnected,
    Expired,
    Overloaded,
    Obstructed,
    InvalidRules,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecoveryOutcome {
    Offered { offer: TowId, partner: PlayerId },
    Coupled { line: TowId },
    Released { line: TowId },
    Rejected(RecoveryError),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryReceipt {
    pub order: OrderId,
    pub action: RecoveryAction,
    pub outcome: RecoveryOutcome,
    pub replayed: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RopeView {
    pub id: TowId,
    pub source: TowEndpoint,
    pub target: TowEndpoint,
    pub points: Vec<DVec3>,
    pub tension: f64,
    pub slack_m: f64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrokenLine {
    pub id: TowId,
    pub reason: RecoveryError,
}
#[derive(Clone, Copy, Debug)]
struct Coupling {
    source: TowEndpoint,
    target: TowEndpoint,
    source_player: PlayerId,
    target_player: Option<PlayerId>,
}
#[derive(Clone, Debug)]
struct Offer {
    coupling: Coupling,
    expires: u64,
}
#[derive(Clone, Debug)]
struct Line {
    coupling: Coupling,
    pull_velocity_m_s: f64,
    view: RopeView,
}
#[derive(Resource, Default)]
pub struct RecoveryRig {
    epoch: Option<u64>,
    serial: u64,
    last_advance_tick: Option<u64>,
    offers: BTreeMap<TowId, Offer>,
    lines: BTreeMap<TowId, Line>,
    last: BTreeMap<PlayerId, RecoveryReceipt>,
}
fn actor(role: Role, players: &Players, id: PlayerId) -> bool {
    role != Role::Guest
        && matches!(id, PlayerId::HOST | PlayerId::GUEST)
        && (role != Role::Solo || id == PlayerId::HOST)
        && players.get(id).is_some_and(|p| p.connected)
}
fn driver(players: &Players, v: &Vehicle) -> Result<Option<PlayerId>, RecoveryError> {
    match v.driver {
        None => Ok(None),
        Some(Driver::Helper) => Err(RecoveryError::Occupied),
        Some(Driver::Player(id))
            if players
                .get(id)
                .is_some_and(|p| p.connected && p.vehicle == Some(v.id)) =>
        {
            Ok(Some(id))
        }
        Some(Driver::Player(_)) => Err(RecoveryError::Disconnected),
    }
}
fn valid_vehicle(v: &Vehicle) -> bool {
    v.pos.is_finite()
        && v.pos.length_squared() > 0.
        && v.last_pos.is_finite()
        && v.last_pos.length_squared() > 0.
        && v.forward.is_finite()
        && v.forward.length_squared() > 0.
        && v.speed.is_finite()
        && [v.intent.throttle, v.intent.steer, v.intent.climb]
            .into_iter()
            .all(f32::is_finite)
}
fn tangent(v: DVec3, up: DVec3) -> Option<DVec3> {
    v.reject_from_normalized(up).try_normalize()
}
fn arc(a: DVec3, b: DVec3, r: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * r
}
fn anchor(
    contact: &VolumeContact<'_>,
    registry: &TowAnchorRegistry,
    v: &Vehicle,
    point: TowPoint,
) -> Option<DVec3> {
    let local = registry.local(v.kind, point)?;
    let spec = contact.profile().strata.fahrwerk.vehicle(v.kind);
    let frame = vehicle_support_frame(
        contact,
        spec,
        v.kind,
        v.pos,
        v.forward,
        f64::from(v.intent.steer),
    )?;
    let up = frame.normal.try_normalize()?;
    let forward = tangent(v.forward, up)?;
    let right = forward.cross(up).try_normalize()?;
    let p = v.pos + right * local.x + up * local.y - forward * local.z;
    (p.is_finite() && p.length_squared() > 0.).then_some(p)
}
fn checked_pair<'a>(
    coupling: Coupling,
    fleet: &'a Fleet,
    players: &Players,
    registry: &TowAnchorRegistry,
) -> Result<(&'a Vehicle, &'a Vehicle), RecoveryError> {
    let source = fleet
        .all
        .get(&coupling.source.vehicle)
        .ok_or(RecoveryError::UnknownVehicle)?;
    let target = fleet
        .all
        .get(&coupling.target.vehicle)
        .ok_or(RecoveryError::UnknownVehicle)?;
    if source.id == target.id || !valid_vehicle(source) || !valid_vehicle(target) {
        return Err(RecoveryError::InvalidAction);
    }
    if !registry.compatible(source.kind, coupling.source.point, true)
        || !registry.compatible(target.kind, coupling.target.point, false)
    {
        return Err(RecoveryError::MissingAnchor);
    }
    if source.flying || target.flying || source.intent.fly || target.intent.fly {
        return Err(RecoveryError::Flying);
    }
    if source.intent.work || target.intent.work || source.working || target.working {
        return Err(RecoveryError::WorkActive);
    }
    if driver(players, source)? != Some(coupling.source_player)
        || driver(players, target)? != coupling.target_player
    {
        return Err(RecoveryError::DriverChanged);
    }
    // Consenting, neutral target only. Active own drive remains under the
    // existing controller and may release rather than double-integrate.
    if target.intent.throttle != 0. || target.intent.steer != 0. || target.intent.climb != 0. {
        return Err(RecoveryError::DriverChanged);
    }
    Ok((source, target))
}
fn rope_shape(
    contact: &VolumeContact<'_>,
    rules: &RecoveryRules,
    id: TowId,
    c: Coupling,
    a: DVec3,
    b: DVec3,
) -> Result<RopeView, RecoveryError> {
    let surface = DepthSurface::new(contact.grid, contact.volume);
    let u = a.try_normalize().ok_or(RecoveryError::InvalidAction)?;
    let v = b.try_normalize().ok_or(RecoveryError::InvalidAction)?;
    let base_length = arc(u, v, surface.reference_radius_m()).hypot(a.length() - b.length());
    if !base_length.is_finite() || base_length > rules.rope_m + rules.break_extension_m {
        return Err(RecoveryError::Overloaded);
    }
    let sag = ((rules.rope_m - base_length).max(0.) * 0.5).min(rules.maximum_sag_m);
    let mut points = Vec::with_capacity(ROPE_SEGMENTS + 1);
    points.push(a);
    for i in 1..ROPE_SEGMENTS {
        let t = i as f64 / ROPE_SEGMENTS as f64;
        let d = u
            .lerp(v, t)
            .try_normalize()
            .ok_or(RecoveryError::InvalidAction)?;
        let floor = surface.outer_radius_m(d).ok_or(RecoveryError::Obstructed)? + rules.clearance_m;
        let y = (a.length() + (b.length() - a.length()) * t - sag * 4. * t * (1. - t)).max(floor);
        points.push(d * y);
    }
    points.push(b);
    let mut length = 0.;
    // No implicit cable through an ice ridge. Check every finite segment
    // using the same actual game terrain ray contract as ordinary contact.
    for p in points.windows(2) {
        if segment_cast(&surface, p[0], p[1])
            .map_err(|_| RecoveryError::Obstructed)?
            .is_some()
        {
            return Err(RecoveryError::Obstructed);
        }
        length += p[0].distance(p[1]);
    }
    if !length.is_finite() || length > rules.rope_m + rules.break_extension_m {
        return Err(RecoveryError::Overloaded);
    }
    Ok(RopeView {
        id,
        source: c.source,
        target: c.target,
        points,
        tension: ((length - rules.rope_m) / rules.break_extension_m).clamp(0., 1.),
        slack_m: (rules.rope_m - length).max(0.),
    })
}
impl RecoveryRig {
    pub fn begin_epoch(&mut self, epoch: u64) {
        if self.epoch != Some(epoch) {
            self.epoch = Some(epoch);
            self.serial = 0;
            self.last_advance_tick = None;
            self.offers.clear();
            self.lines.clear();
            self.last.clear();
        }
    }
    /// Explicit on disconnect/rejoin, along with the ordinary guest order
    /// highwater reset. Nothing active is persisted in files or replayed.
    pub fn forget_player(&mut self, p: PlayerId) {
        self.last.remove(&p);
        self.offers
            .retain(|_, o| o.coupling.source_player != p && o.coupling.target_player != Some(p));
        self.lines
            .retain(|_, l| l.coupling.source_player != p && l.coupling.target_player != Some(p));
    }
    pub fn views(&self) -> impl Iterator<Item = &RopeView> {
        self.lines.values().map(|l| &l.view)
    }
    fn busy(&self, c: Coupling) -> bool {
        let involved = |x: Coupling| {
            [x.source.vehicle, x.target.vehicle]
                .into_iter()
                .any(|id| id == c.source.vehicle || id == c.target.vehicle)
        };
        self.offers.values().any(|x| involved(x.coupling))
            || self.lines.values().any(|x| involved(x.coupling))
    }
    fn new_id(&mut self, epoch: u64) -> Result<TowId, RecoveryError> {
        self.serial = self
            .serial
            .checked_add(1)
            .ok_or(RecoveryError::InvalidAction)?;
        Ok(TowId {
            epoch,
            serial: self.serial,
        })
    }
    fn expire(&mut self, tick: u64) {
        self.offers.retain(|_, o| tick < o.expires);
    }
    /// Host supplies authenticated Action.order() (host rewrites network
    /// sender exactly like ordinary purchase). An actor cannot specify a
    /// different player, epoch or physical coordinate inside the action.
    pub fn request(
        &mut self,
        role: Role,
        epoch: u64,
        tick: u64,
        order: OrderId,
        action: RecoveryAction,
        fleet: &Fleet,
        players: &Players,
        contact: &VolumeContact<'_>,
        registry: &TowAnchorRegistry,
        rules: &RecoveryRules,
    ) -> RecoveryReceipt {
        let receipt = |outcome, replayed| RecoveryReceipt {
            order,
            action,
            outcome,
            replayed,
        };
        if !actor(role, players, order.player) {
            return receipt(
                RecoveryOutcome::Rejected(RecoveryError::Unauthorized),
                false,
            );
        }
        if self.epoch != Some(epoch) {
            return receipt(RecoveryOutcome::Rejected(RecoveryError::WrongEpoch), false);
        }
        if order.seq == 0 {
            return receipt(RecoveryOutcome::Rejected(RecoveryError::StaleOrder), false);
        }
        if let Some(last) = self.last.get(&order.player) {
            if order == last.order && action == last.action {
                return RecoveryReceipt {
                    replayed: true,
                    ..*last
                };
            }
            if order.seq <= last.order.seq {
                return receipt(RecoveryOutcome::Rejected(RecoveryError::StaleOrder), false);
            }
        }
        self.expire(tick);
        let result = if rules.validate(contact.grid.radius()).is_err() {
            Err(RecoveryError::InvalidRules)
        } else {
            self.apply(
                epoch,
                tick,
                order.player,
                action,
                fleet,
                players,
                contact,
                registry,
                rules,
            )
        };
        let r = receipt(result.unwrap_or_else(RecoveryOutcome::Rejected), false);
        self.last.insert(order.player, r);
        r
    }
    fn apply(
        &mut self,
        epoch: u64,
        tick: u64,
        p: PlayerId,
        action: RecoveryAction,
        fleet: &Fleet,
        players: &Players,
        contact: &VolumeContact<'_>,
        registry: &TowAnchorRegistry,
        rules: &RecoveryRules,
    ) -> Result<RecoveryOutcome, RecoveryError> {
        match action {
            RecoveryAction::Offer { source, target } => {
                let a = fleet
                    .all
                    .get(&source.vehicle)
                    .ok_or(RecoveryError::UnknownVehicle)?;
                let b = fleet
                    .all
                    .get(&target.vehicle)
                    .ok_or(RecoveryError::UnknownVehicle)?;
                if driver(players, a)? != Some(p) {
                    return Err(RecoveryError::Unauthorized);
                }
                let partner = driver(players, b)?;
                if partner == Some(p) {
                    return Err(RecoveryError::InvalidAction);
                }
                let c = Coupling {
                    source,
                    target,
                    source_player: p,
                    target_player: partner,
                };
                checked_pair(c, fleet, players, registry)?;
                if self.busy(c) || self.lines.len() + self.offers.len() >= MAX_LINKS {
                    return Err(RecoveryError::Occupied);
                }
                let a = anchor(contact, registry, a, source.point)
                    .ok_or(RecoveryError::UnreadyModel)?;
                let b = anchor(contact, registry, b, target.point)
                    .ok_or(RecoveryError::UnreadyModel)?;
                if a.distance(b) > rules.attach_m {
                    return Err(RecoveryError::OutOfRange);
                }
                let id = self.new_id(epoch)?;
                let view = rope_shape(contact, rules, id, c, a, b)?;
                if view.tension > 0. {
                    return Err(RecoveryError::OutOfRange);
                }
                if let Some(partner) = partner {
                    let expires = tick
                        .checked_add(rules.offer_timeout_ticks)
                        .ok_or(RecoveryError::InvalidAction)?;
                    self.offers.insert(
                        id,
                        Offer {
                            coupling: c,
                            expires,
                        },
                    );
                    Ok(RecoveryOutcome::Offered { offer: id, partner })
                } else {
                    self.lines.insert(
                        id,
                        Line {
                            coupling: c,
                            pull_velocity_m_s: 0.,
                            view,
                        },
                    );
                    Ok(RecoveryOutcome::Coupled { line: id })
                }
            }
            RecoveryAction::Accept { offer } => {
                if offer.epoch != epoch {
                    return Err(RecoveryError::WrongEpoch);
                }
                let o = self.offers.get(&offer).ok_or(RecoveryError::Expired)?;
                if o.coupling.target_player != Some(p) {
                    return Err(RecoveryError::Unauthorized);
                }
                let c = o.coupling;
                let (source, target) = checked_pair(c, fleet, players, registry)?;
                let a = anchor(contact, registry, source, c.source.point)
                    .ok_or(RecoveryError::UnreadyModel)?;
                let b = anchor(contact, registry, target, c.target.point)
                    .ok_or(RecoveryError::UnreadyModel)?;
                if a.distance(b) > rules.attach_m {
                    return Err(RecoveryError::OutOfRange);
                }
                let view = rope_shape(contact, rules, offer, c, a, b)?;
                if view.tension > 0. {
                    return Err(RecoveryError::OutOfRange);
                }
                self.offers.remove(&offer);
                self.lines.insert(
                    offer,
                    Line {
                        coupling: c,
                        pull_velocity_m_s: 0.,
                        view,
                    },
                );
                Ok(RecoveryOutcome::Coupled { line: offer })
            }
            RecoveryAction::Release { line } => {
                if line.epoch != epoch {
                    return Err(RecoveryError::WrongEpoch);
                }
                let c = self
                    .lines
                    .get(&line)
                    .map(|l| l.coupling)
                    .or_else(|| self.offers.get(&line).map(|o| o.coupling))
                    .ok_or(RecoveryError::Expired)?;
                if c.source_player != p && c.target_player != Some(p) {
                    return Err(RecoveryError::Unauthorized);
                }
                self.lines.remove(&line);
                self.offers.remove(&line);
                Ok(RecoveryOutcome::Released { line })
            }
        }
    }
    /// Single authoritative tick after the ordinary movers, before seat
    /// poses and existing tool work. Fleet.last_pos remains the true start of
    /// tick; accepted corrections must not exceed the whole tick's speed cap.
    /// No source propulsion, physics, inventory or tool production is added.
    pub fn advance(
        &mut self,
        role: Role,
        epoch: u64,
        tick: u64,
        dt: f64,
        contact: &VolumeContact<'_>,
        home: &HomeBase,
        values: &Balancing,
        players: &Players,
        fleet: &mut Fleet,
        registry: &TowAnchorRegistry,
        rules: &RecoveryRules,
    ) -> Vec<BrokenLine> {
        if role == Role::Guest || self.epoch != Some(epoch) {
            let released = self
                .lines
                .keys()
                .copied()
                .map(|id| BrokenLine {
                    id,
                    reason: RecoveryError::WrongEpoch,
                })
                .collect();
            self.begin_epoch(epoch);
            self.offers.clear();
            self.lines.clear();
            self.last.clear();
            return released;
        }
        // The schedule contract is exactly once per real fixed tick. A
        // duplicate/reversed adapter call cannot accelerate the rope twice.
        if self.last_advance_tick.is_some_and(|last| tick <= last) {
            return Vec::new();
        }
        self.last_advance_tick = Some(tick);
        self.expire(tick);
        self.offers
            .retain(|_, o| checked_pair(o.coupling, fleet, players, registry).is_ok());
        let ids = self.lines.keys().copied().collect::<Vec<_>>();
        let mut broken = Vec::new();
        for id in ids {
            let mut line = self.lines.remove(&id).unwrap();
            let valid = if !dt.is_finite()
                || dt <= 0.
                || dt > 1. / TICK_HZ + 1e-8
                || rules.validate(contact.grid.radius()).is_err()
            {
                Err(RecoveryError::InvalidRules)
            } else {
                advance_line(
                    id, &mut line, dt, contact, home, values, players, fleet, registry, rules,
                )
            };
            if let Err(reason) = valid {
                broken.push(BrokenLine { id, reason });
            } else {
                self.lines.insert(id, line);
            }
        }
        broken
    }
}
fn rotate_tangent(up: DVec3, old: DVec3, wanted: DVec3, cap: f64) -> Option<DVec3> {
    let a = tangent(old, up)?;
    let b = tangent(wanted, up)?;
    let angle = up.dot(a.cross(b)).atan2(a.dot(b));
    let theta = angle.clamp(-cap, cap);
    let (s, c) = theta.sin_cos();
    (a * c + up.cross(a) * s).try_normalize()
}
fn clear_sweep(
    fleet: &Fleet,
    players: &Players,
    home: &HomeBase,
    values: &Balancing,
    vehicle: &Vehicle,
    to: DVec3,
    r: f64,
) -> bool {
    let Some(a) = vehicle.pos.try_normalize() else {
        return false;
    };
    let Some(b) = to.try_normalize() else {
        return false;
    };
    let length = arc(a, b, r);
    // Sample at a small deterministic fraction of the existing hull scale;
    // accept only full/clear checked segments, never a hidden collision jump.
    let count = (length / (vehicle.kind.hull_radius_m() * 0.1))
        .ceil()
        .max(4.);
    if !count.is_finite() || count > 256. {
        return false;
    }
    for i in 1..=count as usize {
        let Some(d) = a.lerp(b, i as f64 / count).try_normalize() else {
            return false;
        };
        // Recovery currently uses only validated outside-base routes; no
        // swept construction collision adapter may be silently substituted.
        if home.reserves_surface(d * r, vehicle.kind.hull_radius_m()) {
            return false;
        }
        for p in players
            .0
            .iter()
            .filter(|p| p.connected && p.vehicle.is_none())
        {
            let needed = vehicle.kind.hull_radius_m() + values.homebase.collision_radius_m;
            let old = arc(a, p.pose.pos, r);
            let now = arc(d, p.pose.pos, r);
            if !old.is_finite() || !now.is_finite() || (now + EPS < needed && now + EPS < old) {
                return false;
            }
        }
        for other in fleet.all.values().filter(|v| v.id != vehicle.id) {
            let needed = vehicle.kind.hull_radius_m() + other.kind.hull_radius_m();
            let old = arc(a, other.pos, r);
            let now = arc(d, other.pos, r);
            if !old.is_finite() || !now.is_finite() || (now + EPS < needed && now + EPS < old) {
                return false;
            }
        }
    }
    true
}
fn advance_line(
    id: TowId,
    line: &mut Line,
    dt: f64,
    contact: &VolumeContact<'_>,
    home: &HomeBase,
    values: &Balancing,
    players: &Players,
    fleet: &mut Fleet,
    registry: &TowAnchorRegistry,
    rules: &RecoveryRules,
) -> Result<(), RecoveryError> {
    let c = line.coupling;
    let (source, target) = checked_pair(c, fleet, players, registry)?;
    let a = anchor(contact, registry, source, c.source.point).ok_or(RecoveryError::UnreadyModel)?;
    let b = anchor(contact, registry, target, c.target.point).ok_or(RecoveryError::UnreadyModel)?;
    let view = rope_shape(contact, rules, id, c, a, b)?;
    if view.tension == 0. {
        line.pull_velocity_m_s = 0.;
        line.view = view;
        return Ok(());
    }
    let max_speed = rules.pull_speed_m_s.min(target.max_speed(values));
    let goal = max_speed * view.tension;
    // Bounded acceleration, no artificial push once the rope becomes slack.
    line.pull_velocity_m_s = (line.pull_velocity_m_s + rules.pull_accel_m_s2 * dt)
        .min(goal)
        .min(max_speed);
    let r = contact.grid.radius();
    let up = target
        .pos
        .try_normalize()
        .ok_or(RecoveryError::InvalidAction)?;
    let already = arc(target.last_pos, target.pos, r);
    let allowance = (max_speed * dt - already).max(0.);
    let remaining = (arc(target.pos, source.pos, r)
        - target.kind.hull_radius_m()
        - source.kind.hull_radius_m())
    .max(0.);
    let movement = (line.pull_velocity_m_s * dt).min(allowance).min(remaining);
    if movement <= EPS {
        line.view = view;
        return Ok(());
    }
    let desired = tangent(a, up).ok_or(RecoveryError::InvalidAction)?;
    let forward = rotate_tangent(up, target.forward, desired, rules.turn_rate_rad_s * dt)
        .ok_or(RecoveryError::InvalidAction)?;
    let (sin, cos) = (movement / r).sin_cos();
    let dir = (up * cos + desired * sin)
        .try_normalize()
        .ok_or(RecoveryError::InvalidAction)?;
    let wanted = dir * target.pos.length();
    let wanted_forward = tangent(forward, dir).ok_or(RecoveryError::InvalidAction)?;
    let spec = contact.profile().strata.fahrwerk.vehicle(target.kind);
    let accepted = traverse_vehicle_ground(
        contact,
        spec,
        target.kind,
        0.,
        target.pos,
        target.forward,
        wanted,
        wanted_forward,
        dt,
        contact.profile().strata.fahrwerk.absinken_m_pro_s,
    );
    if !accepted.supported
        || accepted.blocked.is_some()
        || accepted.fraction <= 0.
        || !clear_sweep(fleet, players, home, values, target, accepted.pos, r)
    {
        line.pull_velocity_m_s = 0.;
        line.view = view;
        return Ok(());
    }
    let moved = arc(target.pos, accepted.pos, r);
    if !moved.is_finite() || moved > movement + 1e-5 {
        return Err(RecoveryError::Obstructed);
    }
    let mut next = target.clone();
    next.pos = accepted.pos;
    next.forward = accepted.forward;
    // Position and presentation speed only after the actual solver. The
    // next ordinary mover owns inertia; per-tick allowance prevents double
    // movement even if it carries speed from the previous coupled tick.
    next.speed = (arc(target.last_pos, next.pos, r) / dt).min(max_speed);
    next.working = false;
    let b2 = anchor(contact, registry, &next, c.target.point).ok_or(RecoveryError::UnreadyModel)?;
    let new_view = rope_shape(contact, rules, id, c, a, b2)?;
    fleet.all.insert(next.id, next);
    line.view = new_view;
    Ok(())
}

/// Guest-facing integration must validate against the *same atomic* Fleet
/// and E97 snapshot/delta as this view (not a newer volatile pose stream).
/// It must not infer coupling, consent or physics from a visual rope alone.
pub fn validate_view(
    view: &RopeView,
    contact: &VolumeContact<'_>,
    fleet: &Fleet,
    players: &Players,
    registry: &TowAnchorRegistry,
    rules: &RecoveryRules,
) -> Result<(), RecoveryError> {
    rules
        .validate(contact.grid.radius())
        .map_err(|_| RecoveryError::InvalidRules)?;
    if view.points.len() != ROPE_SEGMENTS + 1
        || view.id.serial == 0
        || !view.tension.is_finite()
        || !(0.0..=1.0).contains(&view.tension)
        || !view.slack_m.is_finite()
        || view.slack_m < 0.
        || view.slack_m > rules.rope_m
        || view.tension > 0. && view.slack_m > 0.
    {
        return Err(RecoveryError::InvalidAction);
    }
    let source = fleet
        .all
        .get(&view.source.vehicle)
        .ok_or(RecoveryError::UnknownVehicle)?;
    let target = fleet
        .all
        .get(&view.target.vehicle)
        .ok_or(RecoveryError::UnknownVehicle)?;
    let c = Coupling {
        source: view.source,
        target: view.target,
        source_player: driver(players, source)?.ok_or(RecoveryError::Unauthorized)?,
        target_player: driver(players, target)?,
    };
    checked_pair(c, fleet, players, registry)?;
    let a = anchor(contact, registry, source, c.source.point).ok_or(RecoveryError::UnreadyModel)?;
    let b = anchor(contact, registry, target, c.target.point).ok_or(RecoveryError::UnreadyModel)?;
    let actual = rope_shape(contact, rules, view.id, c, a, b)?;
    if actual
        .points
        .iter()
        .zip(&view.points)
        .any(|(a, b)| !b.is_finite() || a.distance(*b) > 1e-6)
        || (actual.tension - view.tension).abs() > 1e-9
        || (actual.slack_m - view.slack_m).abs() > 1e-6
    {
        return Err(RecoveryError::InvalidAction);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::{GeneratorVersion, ToolFamily, WorldSeed},
        economy::ledger::Ledger,
        planet::{excavation::VolumeHit, grid::PlanetGrid, volume_round::VolumeRound},
        session::types::{Cause, DriveIntent, HitShape, PlayerPose, SurfaceHit},
        tools::{thermal::ThermalHit, use_tool::travel},
        vehicles::terrain_contact::vehicle_parking_pose,
    };
    // Synthetic point contract ONLY for unit/headless vehicle physics until
    // Claude supplies actual Tow_Front/Tow_Rear nodes in all registered LODs.
    fn synthetic(kind: VehicleKind) -> AuthoredTowModel {
        let lod = paths(kind).map(|p| AuthoredTowLod {
            path: p.into(),
            content_id: format!("TEST_ONLY_NO_ART_{p}"),
            ground_m: DVec3::ZERO,
            front_ground_relative_m: Some(DVec3::new(0., 0.65, -1.8)),
            rear_ground_relative_m: Some(DVec3::new(0., 0.65, 1.8)),
        });
        AuthoredTowModel {
            kind,
            lod,
            can_tow: true,
            can_be_towed: true,
        }
    }
    fn rules() -> RecoveryRules {
        RecoveryRules {
            attach_m: 2.99,
            rope_m: 3.1,
            break_extension_m: 2.,
            maximum_sag_m: 0.20,
            clearance_m: 0.08,
            pull_speed_m_s: 2.5,
            pull_accel_m_s2: 5.,
            turn_rate_rad_s: 2.,
            offer_timeout_ticks: 150,
        }
    }
    const SOURCE: VehicleId = VehicleId(1);
    const TARGET: VehicleId = VehicleId(2);
    fn action() -> RecoveryAction {
        RecoveryAction::Offer {
            source: TowEndpoint {
                vehicle: SOURCE,
                point: TowPoint::Rear,
            },
            target: TowEndpoint {
                vehicle: TARGET,
                point: TowPoint::Front,
            },
        }
    }
    fn fixture() -> (
        Balancing,
        PlanetGrid,
        HomeBase,
        VolumeRound,
        Fleet,
        Players,
        TowAnchorRegistry,
    ) {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut cfg = strata.unwrap();
        cfg.generator_version = GeneratorVersion::DEPOSITION;
        cfg.relief.start_korridor_radius_m = 100.;
        let profile = cfg.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let r = grid.radius();
        let target_dir = travel(home.anchor, home.forward, 40., r);
        let heading = tangent(home.forward, target_dir).unwrap();
        let source_dir = travel(target_dir, heading, 6.4, r);
        let source_forward = tangent(heading, source_dir).unwrap();
        let mut wallet = Ledger::default();
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 8_000_000_000,
        };
        let (_, receipt) = volume
            .process(
                &grid,
                &values,
                &mut wallet,
                &[VolumeHit {
                    thermal,
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::HOST),
                        shape: HitShape::Disc {
                            center: target_dir,
                            radius_m: 2.8,
                        },
                        max_area_m2: None,
                        thermal: Some(thermal),
                    },
                }],
            )
            .unwrap();
        assert!(receipt.is_some() && wallet.earned > 0.);
        assert_eq!(volume.sample(&grid, target_dir).unwrap().remaining_m, 0.);
        let contact = VolumeContact {
            grid: &grid,
            volume: &volume,
        };
        let make = |id, dir, forward, player| {
            let pos = vehicle_parking_pose(&contact, VehicleKind::GKlasse, dir, forward)
                .expect("real supported pose of each actual class");
            Vehicle {
                id,
                kind: VehicleKind::GKlasse,
                pos,
                last_pos: pos,
                forward,
                speed: 0.,
                breite_stufe: 0,
                tempo_stufe: 0,
                driver: Some(Driver::Player(player)),
                intent: DriveIntent::default(),
                energy: 0.,
                working: false,
                flying: false,
            }
        };
        let source = make(SOURCE, source_dir, source_forward, PlayerId::HOST);
        let target = make(TARGET, target_dir, heading, PlayerId::GUEST);
        assert!(source.pos.length() > target.pos.length() + 0.03);
        assert!(!home.reserves_surface(target.pos, target.kind.hull_radius_m()));
        let mut players = Players::default();
        for (p, v) in [(PlayerId::HOST, &source), (PlayerId::GUEST, &target)] {
            players.join(
                p,
                PlayerPose {
                    pos: v.pos,
                    look: v.forward,
                },
            );
            players.get_mut(p).unwrap().vehicle = Some(v.id);
        }
        let mut fleet = Fleet::default();
        fleet.all.insert(SOURCE, source);
        fleet.all.insert(TARGET, target);
        fleet.next = 3;
        let mut registry = TowAnchorRegistry::default();
        registry
            .register_authored(synthetic(VehicleKind::GKlasse))
            .unwrap();
        (values, grid, home, volume, fleet, players, registry)
    }
    #[test]
    fn e135_actual_fifteen_shipped_lods_and_read_only_gate() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for kind in [
            VehicleKind::GKlasse,
            VehicleKind::Unimog,
            VehicleKind::Cessna,
            VehicleKind::Hovercraft,
            VehicleKind::Raumschiff,
        ] {
            for path in paths(kind) {
                let b = std::fs::read(root.join(path)).unwrap();
                assert_eq!(&b[..4], b"glTF");
                let n = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
                assert_eq!(&b[16..20], b"JSON");
                let json = std::str::from_utf8(&b[20..20 + n]).unwrap();
                assert!(json.contains("\"Ground\""));
                assert!(
                    !json.contains("\"Tow_Front\"") && !json.contains("\"Tow_Rear\""),
                    "Real authored content changed; redo native E135 review for {path}"
                );
            }
        }
        assert_eq!(availability(), RecoveryAvailability::NoApprovedAnchors);
        let mut world = World::new();
        world.insert_resource(RecoveryRig::default());
        world.insert_resource(TowAnchorRegistry::default());
        let registry = world.resource::<TowAnchorRegistry>();
        for kind in [
            VehicleKind::GKlasse,
            VehicleKind::Unimog,
            VehicleKind::Cessna,
            VehicleKind::Hovercraft,
            VehicleKind::Raumschiff,
        ] {
            assert!(!registry.compatible(kind, TowPoint::Front, false));
            assert!(!registry.compatible(kind, TowPoint::Rear, true));
        }
        world.resource_mut::<RecoveryRig>().begin_epoch(8);
        forget_player(&mut world, PlayerId::GUEST);
        clear_review_state(&mut world);
        assert!(world.resource::<RecoveryRig>().views().next().is_none());
    }
    #[test]
    fn e135_imported_scene_tow_hierarchy_exact_and_never_approved_by_name() {
        let make = |moving: bool, duplicate: bool, scale: bool, detached: bool| {
            let mut w = World::new();
            let root = w.spawn((Name::new("Ground"), Transform::IDENTITY)).id();
            let body = w
                .spawn((
                    Name::new(if moving { "Joint_Wheel" } else { "Chassis" }),
                    Transform::from_xyz(0., 0.4, 0.),
                    ChildOf(root),
                ))
                .id();
            w.spawn((
                Name::new(TOW_FRONT),
                Transform::from_xyz(0., 0.3, -1.7),
                ChildOf(body),
            ));
            let t = Transform::from_xyz(0., 0.3, 1.8).with_scale(if scale {
                Vec3::splat(1.1)
            } else {
                Vec3::ONE
            });
            if detached {
                w.spawn((Name::new(TOW_REAR), t));
            } else {
                w.spawn((Name::new(TOW_REAR), t, ChildOf(body)));
            }
            if duplicate {
                w.spawn((Name::new(TOW_FRONT), Transform::IDENTITY, ChildOf(root)));
            }
            WorldAsset::new(w)
        };
        let inspected = inspect_tow_lod(&make(false, false, false, false)).unwrap();
        assert!((inspected.front.unwrap() - DVec3::new(0., 0.7, -1.7)).length() < 1e-6);
        assert!((inspected.rear.unwrap() - DVec3::new(0., 0.7, 1.8)).length() < 1e-6);
        assert_eq!(
            inspected.front_path.unwrap(),
            ["Ground", "Chassis", "Tow_Front"]
        );
        for flags in [
            (true, false, false, false),
            (false, true, false, false),
            (false, false, true, false),
            (false, false, false, true),
        ] {
            assert!(inspect_tow_lod(&make(flags.0, flags.1, flags.2, flags.3)).is_err());
        }
        // A structurally plausible test scene never grants an authored model
        // approval. Actual approved file identity list is still empty.
        assert_eq!(availability(), RecoveryAvailability::NoApprovedAnchors);
        assert!(!TowAnchorRegistry::default().compatible(
            VehicleKind::GKlasse,
            TowPoint::Rear,
            true
        ));
    }
    #[test]
    fn e135_missing_real_model_anchor_fails_closed_and_lod_mismatch_rejected() {
        let (_, grid, _, volume, fleet, players, registry) = fixture();
        let c = VolumeContact {
            grid: &grid,
            volume: &volume,
        };
        let rules = rules();
        let mut rig = RecoveryRig::default();
        rig.begin_epoch(7);
        let no_anchors = TowAnchorRegistry::default();
        let r = rig.request(
            Role::Host,
            7,
            0,
            OrderId {
                player: PlayerId::HOST,
                seq: 1,
            },
            action(),
            &fleet,
            &players,
            &c,
            &no_anchors,
            &rules,
        );
        assert_eq!(
            r.outcome,
            RecoveryOutcome::Rejected(RecoveryError::MissingAnchor)
        );
        assert_eq!(rig.views().count(), 0);
        let mut broken = synthetic(VehicleKind::Unimog);
        broken.lod[2].rear_ground_relative_m = Some(DVec3::new(0., 0.65, 2.1));
        let mut check = TowAnchorRegistry::default();
        assert!(check.register_authored(broken).is_err());
        assert!(!check.compatible(VehicleKind::Unimog, TowPoint::Rear, true));
        assert!(registry.compatible(VehicleKind::GKlasse, TowPoint::Rear, true));
        assert!(!registry.compatible(VehicleKind::GKlasse, TowPoint::Front, true));
        assert_eq!(
            rig.request(
                Role::Guest,
                7,
                0,
                OrderId {
                    player: PlayerId::GUEST,
                    seq: 5
                },
                action(),
                &fleet,
                &players,
                &c,
                &registry,
                &rules
            )
            .outcome,
            RecoveryOutcome::Rejected(RecoveryError::Unauthorized)
        );
        assert!(
            RecoveryRules {
                rope_m: f64::NAN,
                ..rules
            }
            .validate(grid.radius())
            .is_err()
        );
    }
    fn attach(
        rig: &mut RecoveryRig,
        epoch: u64,
        fleet: &Fleet,
        players: &Players,
        c: &VolumeContact<'_>,
        registry: &TowAnchorRegistry,
        rules: &RecoveryRules,
    ) -> TowId {
        rig.begin_epoch(epoch);
        let order = OrderId {
            player: PlayerId::HOST,
            seq: 1,
        };
        let first = rig.request(
            Role::Host,
            epoch,
            0,
            order,
            action(),
            fleet,
            players,
            c,
            registry,
            rules,
        );
        let RecoveryOutcome::Offered { offer, partner } = first.outcome else {
            panic!("real offered couple required: {:?}", first.outcome)
        };
        assert_eq!(partner, PlayerId::GUEST);
        assert_eq!(rig.views().count(), 0);
        let repeat = rig.request(
            Role::Host,
            epoch,
            1,
            order,
            action(),
            fleet,
            players,
            c,
            registry,
            rules,
        );
        assert_eq!(repeat.outcome, first.outcome);
        assert!(repeat.replayed);
        assert_eq!(rig.offers.len(), 1);
        let forbidden = rig.request(
            Role::Host,
            epoch,
            1,
            OrderId {
                player: PlayerId::HOST,
                seq: 2,
            },
            RecoveryAction::Accept { offer },
            fleet,
            players,
            c,
            registry,
            rules,
        );
        assert_eq!(
            forbidden.outcome,
            RecoveryOutcome::Rejected(RecoveryError::Unauthorized)
        );
        let guest = OrderId {
            player: PlayerId::GUEST,
            seq: 1,
        };
        let ack = rig.request(
            Role::Host,
            epoch,
            2,
            guest,
            RecoveryAction::Accept { offer },
            fleet,
            players,
            c,
            registry,
            rules,
        );
        assert_eq!(ack.outcome, RecoveryOutcome::Coupled { line: offer });
        assert_eq!(rig.views().count(), 1);
        let dup = rig.request(
            Role::Host,
            epoch,
            3,
            guest,
            RecoveryAction::Accept { offer },
            fleet,
            players,
            c,
            registry,
            rules,
        );
        assert_eq!(dup.outcome, ack.outcome);
        assert!(dup.replayed);
        assert_eq!(rig.views().count(), 1);
        offer
    }
    #[test]
    fn e135_actual_melt_trench_two_vehicle_recovery_consent_bounded_motion_and_rejoin() {
        let (values, grid, home, volume, mut fleet, mut players, registry) = fixture();
        let c = VolumeContact {
            grid: &grid,
            volume: &volume,
        };
        let rules = rules();
        let mut rig = RecoveryRig::default();
        let id = attach(&mut rig, 7, &fleet, &players, &c, &registry, &rules);
        let dt = 1. / TICK_HZ;
        let r = grid.radius();
        let original = fleet.all[&TARGET].pos;
        let initial_energy = fleet.all[&TARGET].energy;
        let initial_ledger = volume.accounting.income_totals();
        let initial_mass = volume.removed_m3().to_bits();
        let mut max_step: f64 = 0.;
        let mut max_tension: f64 = 0.;
        // Both actual registered game vehicles, current frozen E109 contact.
        // The source is advanced with the real swept mover contract to model
        // legitimate driver motion; the target stays neutral under the tow.
        for tick in 3..=250 {
            for v in fleet.all.values_mut() {
                v.last_pos = v.pos;
            }
            let mut source = fleet.all[&SOURCE].clone();
            let spec = c.profile().strata.fahrwerk.vehicle(source.kind);
            let up = source.pos.normalize();
            let dir = travel(up, source.forward, 1.0 * dt, r);
            let forward = tangent(source.forward, dir).unwrap();
            let accepted = traverse_vehicle_ground(
                &c,
                spec,
                source.kind,
                0.,
                source.pos,
                source.forward,
                dir * source.pos.length(),
                forward,
                dt,
                c.profile().strata.fahrwerk.absinken_m_pro_s,
            );
            assert!(accepted.supported && accepted.blocked.is_none());
            source.pos = accepted.pos;
            source.forward = accepted.forward;
            source.speed = arc(source.last_pos, source.pos, r) / dt;
            fleet.all.insert(SOURCE, source);
            let before = fleet.all[&TARGET].pos;
            let broken = rig.advance(
                Role::Host,
                7,
                tick,
                dt,
                &c,
                &home,
                &values,
                &players,
                &mut fleet,
                &registry,
                &rules,
            );
            assert!(broken.is_empty(), "unexpected break at {tick}: {broken:?}");
            if tick == 40 {
                let unchanged = fleet.all[&TARGET].clone();
                assert!(
                    rig.advance(
                        Role::Host,
                        7,
                        tick,
                        dt,
                        &c,
                        &home,
                        &values,
                        &players,
                        &mut fleet,
                        &registry,
                        &rules
                    )
                    .is_empty()
                );
                assert_eq!(fleet.all[&TARGET], unchanged);
            }
            let after = &fleet.all[&TARGET];
            let step = arc(before, after.pos, r);
            max_step = max_step.max(step);
            assert!(step <= rules.pull_speed_m_s * dt + 1e-5);
            assert!(after.speed <= rules.pull_speed_m_s + 1e-8);
            assert_eq!(after.energy, initial_energy);
            assert!(!after.working);
            let view = rig.views().next().unwrap();
            max_tension = max_tension.max(view.tension);
            if tick % 40 == 0 {
                let bytes = postcard::to_stdvec(view).unwrap();
                let decoded = postcard::from_bytes::<RopeView>(&bytes).unwrap();
                assert_eq!(&decoded, view);
                validate_view(&decoded, &c, &fleet, &players, &registry, &rules).unwrap();
            }
        }
        let end = fleet.all[&TARGET].pos;
        let moved = arc(original, end, r);
        assert!(
            moved > 4.0,
            "actual target must leave its real melt trench, moved {moved}"
        );
        assert!(
            end.length() > original.length() + 0.035,
            "must climb onto genuine higher supported floor"
        );
        assert_eq!(volume.accounting.income_totals(), initial_ledger);
        assert_eq!(volume.removed_m3().to_bits(), initial_mass);
        let view = rig.views().next().unwrap().clone();
        let mut bad = view.clone();
        bad.points[1] += DVec3::splat(1.);
        assert!(validate_view(&bad, &c, &fleet, &players, &registry, &rules).is_err());
        // Explicit disconnect/rejoin clears a real coupled line, cannot
        // replay the old accepted token. No extra movement upon cleanup.
        players.get_mut(PlayerId::GUEST).unwrap().connected = false;
        let pose = fleet.all[&TARGET].clone();
        let broken = rig.advance(
            Role::Host,
            7,
            251,
            dt,
            &c,
            &home,
            &values,
            &players,
            &mut fleet,
            &registry,
            &rules,
        );
        assert_eq!(
            broken,
            [BrokenLine {
                id,
                reason: RecoveryError::Disconnected
            }]
        );
        assert_eq!(fleet.all[&TARGET], pose);
        assert_eq!(rig.views().count(), 0);
        rig.forget_player(PlayerId::GUEST);
        players.get_mut(PlayerId::GUEST).unwrap().connected = true;
        let old = rig.request(
            Role::Host,
            8,
            252,
            OrderId {
                player: PlayerId::GUEST,
                seq: 1,
            },
            RecoveryAction::Accept { offer: id },
            &fleet,
            &players,
            &c,
            &registry,
            &rules,
        );
        assert_eq!(
            old.outcome,
            RecoveryOutcome::Rejected(RecoveryError::WrongEpoch)
        );
        rig.begin_epoch(8);
        let old = rig.request(
            Role::Host,
            8,
            253,
            OrderId {
                player: PlayerId::GUEST,
                seq: 1,
            },
            RecoveryAction::Accept { offer: id },
            &fleet,
            &players,
            &c,
            &registry,
            &rules,
        );
        assert_eq!(
            old.outcome,
            RecoveryOutcome::Rejected(RecoveryError::WrongEpoch)
        );
        assert_eq!(rig.views().count(), 0);
        println!(
            "E135 actual E97 trench: {moved:.3}m recovered, no teleport, max per-tick displacement {max_step:.6}m / bound {:.6}m, peak normalized tension {max_tension:.3}; fixture-only authored-anchor contract",
            rules.pull_speed_m_s * dt
        );
    }
    #[test]
    fn e135_pending_expiry_release_idempotency_and_empty_target_no_fake_partner() {
        let (_, grid, _, volume, mut fleet, mut players, registry) = fixture();
        let c = VolumeContact {
            grid: &grid,
            volume: &volume,
        };
        let rules = rules();
        let mut rig = RecoveryRig::default();
        rig.begin_epoch(7);
        let first = rig.request(
            Role::Host,
            7,
            0,
            OrderId {
                player: PlayerId::HOST,
                seq: 1,
            },
            action(),
            &fleet,
            &players,
            &c,
            &registry,
            &rules,
        );
        let RecoveryOutcome::Offered { offer, .. } = first.outcome else {
            panic!("fixture offer {:?}", first.outcome)
        };
        let late = rig.request(
            Role::Host,
            7,
            rules.offer_timeout_ticks,
            OrderId {
                player: PlayerId::GUEST,
                seq: 1,
            },
            RecoveryAction::Accept { offer },
            &fleet,
            &players,
            &c,
            &registry,
            &rules,
        );
        assert_eq!(
            late.outcome,
            RecoveryOutcome::Rejected(RecoveryError::Expired)
        );
        assert_eq!(rig.views().count(), 0);
        // Independent, genuinely unoccupied target; no fake guest approval.
        fleet.all.get_mut(&TARGET).unwrap().driver = None;
        players.get_mut(PlayerId::GUEST).unwrap().vehicle = None;
        players.get_mut(PlayerId::GUEST).unwrap().connected = false;
        let result = rig.request(
            Role::Host,
            7,
            200,
            OrderId {
                player: PlayerId::HOST,
                seq: 2,
            },
            action(),
            &fleet,
            &players,
            &c,
            &registry,
            &rules,
        );
        let RecoveryOutcome::Coupled { line } = result.outcome else {
            panic!("empty target {:?}", result.outcome)
        };
        assert_eq!(rig.views().count(), 1);
        let release = RecoveryAction::Release { line };
        let order = OrderId {
            player: PlayerId::HOST,
            seq: 3,
        };
        let first = rig.request(
            Role::Host,
            7,
            201,
            order,
            release,
            &fleet,
            &players,
            &c,
            &registry,
            &rules,
        );
        let second = rig.request(
            Role::Host,
            7,
            202,
            order,
            release,
            &fleet,
            &players,
            &c,
            &registry,
            &rules,
        );
        assert_eq!(first.outcome, RecoveryOutcome::Released { line });
        assert_eq!(second.outcome, first.outcome);
        assert!(second.replayed);
        assert_eq!(rig.views().count(), 0);
    }

    #[test]
    fn e135_flight_and_overload_release_prevent_unapproved_motion() {
        let (values, grid, home, volume, mut fleet, players, registry) = fixture();
        let c = VolumeContact {
            grid: &grid,
            volume: &volume,
        };
        let rules = rules();
        let dt = 1. / TICK_HZ;
        let mut rig = RecoveryRig::default();
        let id = attach(&mut rig, 7, &fleet, &players, &c, &registry, &rules);
        fleet.all.get_mut(&SOURCE).unwrap().intent.fly = true;
        let target = fleet.all[&TARGET].clone();
        assert_eq!(
            rig.advance(
                Role::Host,
                7,
                5,
                dt,
                &c,
                &home,
                &values,
                &players,
                &mut fleet,
                &registry,
                &rules
            ),
            [BrokenLine {
                id,
                reason: RecoveryError::Flying
            }]
        );
        assert_eq!(fleet.all[&TARGET], target);
        fleet.all.get_mut(&SOURCE).unwrap().intent.fly = false;
        let id = attach(&mut rig, 8, &fleet, &players, &c, &registry, &rules);
        let mut s = fleet.all[&SOURCE].clone();
        let spec = c.profile().strata.fahrwerk.vehicle(s.kind);
        let dir = travel(s.pos.normalize(), s.forward, 12., grid.radius());
        let supported = traverse_vehicle_ground(
            &c,
            spec,
            s.kind,
            0.,
            s.pos,
            s.forward,
            dir * s.pos.length(),
            tangent(s.forward, dir).unwrap(),
            1.,
            c.profile().strata.fahrwerk.absinken_m_pro_s,
        );
        assert!(supported.supported && supported.fraction == 1.);
        s.pos = supported.pos;
        s.forward = supported.forward;
        fleet.all.insert(SOURCE, s);
        let target = fleet.all[&TARGET].clone();
        assert_eq!(
            rig.advance(
                Role::Host,
                8,
                6,
                dt,
                &c,
                &home,
                &values,
                &players,
                &mut fleet,
                &registry,
                &rules
            ),
            [BrokenLine {
                id,
                reason: RecoveryError::Overloaded
            }]
        );
        assert_eq!(fleet.all[&TARGET], target);
        assert_eq!(rig.views().count(), 0);
    }
}
