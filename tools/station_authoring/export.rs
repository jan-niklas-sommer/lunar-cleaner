//! Test-only authoring contract export. Uses the real immutable E129/E130
//! planners and E81 frame, never spawns art, installs a paid stage, debits
//! anything, touches a save, or changes the live game.
use crate::{
    automation::robots::Robots,
    balancing::{Balancing, campaign::CampaignSettings, strata::WorldSeed},
    economy::ledger::{Ledger, LedgerPlugin},
    game::{
        base_hangar::{self as hangar_model, BerthId, HangarContext, HangarPlan, HangarState},
        home_base::{self, HomeBase, HomeBaseSettings, StationCollision, StationShape},
        station_runtime::{self as runtime},
    },
    models::base_workshop::{
        LayoutIdentity, LocalBounds, StationStage, WorkshopPlan, WorkshopState, WorkshopZone,
    },
    planet::{grid::PlanetGrid, ice::IceWorld, volume_round::VolumeRound},
    session::{
        self, FrozenCampaignProfile, Players, Role, RoundSetup, SessionPlugin,
        types::{GasFieldId, PlayerId},
    },
    supply::{
        gas::{GasField, GasNetwork},
        placement::Buildings,
        solar::PowerNetwork,
    },
    vehicles::{fleet::Fleet, terrain_contact::ContactSpec},
};
use bevy::{math::DVec3, prelude::*, state::app::StatesPlugin};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const BALANCING: &str = include_str!("../../assets/balancing.toml");
const CAMPAIGN: &str = include_str!("../../assets/campaign-profiles/standard.toml");
const PATHS: [&str; 6] = [
    runtime::WORKSHOP_RIGHT,
    runtime::WORKSHOP_LEFT,
    runtime::HANGAR_LEFT,
    runtime::HANGAR_RIGHT,
    runtime::HANGAR_REAR_LEFT,
    runtime::HANGAR_REAR_RIGHT,
];
const BEGIN: &str = "E129_E130_AUTHORING_TOML_BEGIN";
const END: &str = "E129_E130_AUTHORING_TOML_END";
type Point = [f64; 3];
fn point(v: DVec3) -> Point {
    assert!(v.is_finite());
    v.to_array()
}
fn fingerprint(bytes: &[u8]) -> String {
    format!(
        "{:016x}",
        bytes
            .iter()
            .fold(0xcbf29ce484222325u64, |h, &b| (h ^ u64::from(b))
                .wrapping_mul(0x100000001b3))
    )
}
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Envelope {
    min_xyz_m: Point,
    max_xyz_m: Point,
}
impl From<LocalBounds> for Envelope {
    fn from(b: LocalBounds) -> Self {
        assert!((b.max - b.min).min_element() > 0.);
        Self {
            min_xyz_m: point(b.min),
            max_xyz_m: point(b.max),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Collider {
    name: String,
    wall: bool,
    bounds: Envelope,
    /// Same 8 actual corners as measured_collision, not the ramp AABB corners.
    corners_xyz_m: [Point; 8],
    enclosed_volume_m3: f64,
    allowed_volume_error_m3: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// y(z)=intercept+slope*z; bottom=top-thickness.
    ramp_slope_intercept_thickness: Option<[f64; 3]>,
}
fn collider(s: &StationShape) -> Collider {
    let b = s.bounds;
    let mut corners = [[0.; 3]; 8];
    let mut k = 0;
    for x in [b.min.x, b.max.x] {
        for z in [b.min.z, b.max.z] {
            for y in [s.bottom(z), s.top(z)] {
                corners[k] = point(DVec3::new(x, y, z));
                k += 1;
            }
        }
    }
    let z = (b.min.z + b.max.z) * 0.5;
    let v = (b.max.x - b.min.x) * (b.max.z - b.min.z) * (s.top(z) - s.bottom(z));
    assert!(v.is_finite() && v > 0.);
    Collider {
        name: s.collider.clone(),
        wall: s.wall,
        bounds: b.into(),
        corners_xyz_m: corners,
        enclosed_volume_m3: v,
        allowed_volume_error_m3: v * 0.03 + 0.001,
        ramp_slope_intercept_thickness: s.ramp.map(|(a, b, c)| [a, b, c]),
    }
}
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Joint {
    name: String,
    low_anchor: String,
    upper_anchor: String,
    low_xyz_m: Point,
    upper_xyz_m: Point,
    axis_delta_xyz_m: Point,
    axis_distance_m: f64,
    /// Recommended pivot placement derived from the exact authored marker,
    /// NOT a measured pivot, regulator, prescribed trajectory or animation.
    recommended_pivot_marker: String,
    recommended_pivot_xyz_m: Point,
    movement_envelope: Envelope,
    neutral_mesh_requirement: &'static str,
    runtime_motion_contract: &'static str,
}
fn joint(
    name: &str,
    low: &str,
    high: &str,
    pivot: &str,
    env: LocalBounds,
    where_at_rest: &'static str,
    anchors: &BTreeMap<String, DVec3>,
) -> Joint {
    let a = anchors[low];
    let b = anchors[high];
    let delta = b - a;
    Joint {
        name: name.into(),
        low_anchor: low.into(),
        upper_anchor: high.into(),
        low_xyz_m: point(a),
        upper_xyz_m: point(b),
        axis_delta_xyz_m: point(delta),
        axis_distance_m: delta.length(),
        recommended_pivot_marker: pivot.into(),
        recommended_pivot_xyz_m: point(anchors[pivot]),
        movement_envelope: env.into(),
        neutral_mesh_requirement: where_at_rest,
        runtime_motion_contract: "The current importer measures actual visible neutral mesh bounds, not a prescribed animation path or exact joint pivot. Authoring must preserve the open/flush neutral and freedom of the whole real travel envelope.",
    }
}
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Lane {
    id: String,
    site_xyz_m: Point,
    exit_xyz_m: Point,
    half_width_m: f64,
    corridor: Envelope,
    berth: Envelope,
    #[serde(skip_serializing_if = "Option::is_none")]
    door_sweep: Option<Envelope>,
    runtime_ground_rule: &'static str,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Module {
    asset_path: String,
    layout_version: u32,
    workshop_side: i8,
    rear_site: bool,
    source_case: String,
    /// Every required named empty. Coordinates in E81/GLTF Y-up, +Z back.
    marker_translations_xyz_m: BTreeMap<String, Point>,
    measured_zones: BTreeMap<String, Envelope>,
    colliders: Vec<Collider>,
    moving_joints: Vec<Joint>,
    hangar_lanes: Vec<Lane>,
    contact_specs_z_forward: BTreeMap<String, ContactSpec>,
    details: BTreeMap<String, f64>,
}
fn add_zone(
    zones: &mut BTreeMap<String, Envelope>,
    markers: &mut BTreeMap<String, Point>,
    name: String,
    b: LocalBounds,
) {
    assert!(
        markers
            .insert(format!("{name}_Min"), point(b.min))
            .is_none()
    );
    assert!(
        markers
            .insert(format!("{name}_Max"), point(b.max))
            .is_none()
    );
    assert!(zones.insert(name, b.into()).is_none());
}
fn workshop_contract(p: &WorkshopPlan, case: &str) -> Module {
    let mut markers = p
        .anchors
        .iter()
        .map(|(k, &v)| (k.clone(), point(v)))
        .collect();
    let mut zones = BTreeMap::new();
    for z in &p.zones {
        add_zone(
            &mut zones,
            &mut markers,
            format!("Zone_{:?}", z.kind),
            z.bounds,
        );
    }
    let zone = |kind| p.zones.iter().find(|z| z.kind == kind).unwrap().bounds;
    let joints = vec![
        joint(
            "Joint_Lift",
            "Lift_Base",
            "Lift_Max",
            "Lift_Base",
            zone(WorkshopZone::LiftTravel),
            "Real visible lift descendants overlap LiftTravel at rest; max Y <= deck.max.Y + 0.02m (flush). Preserve clear walk/drive route.",
            &p.anchors,
        ),
        joint(
            "Joint_GarageDoor",
            "Door_Lower",
            "Door_Upper",
            "Door_Upper",
            zone(WorkshopZone::DoorTravel),
            "Real visible door descendants in OPEN neutral; bounds must not overlap DoorTravel interior (per actual 0.02m importer tolerance).",
            &p.anchors,
        ),
    ];
    let colliders = StationCollision::workshop(p)
        .shapes
        .iter()
        .map(collider)
        .collect::<Vec<_>>();
    assert_eq!(
        (
            p.anchors.len(),
            zones.len(),
            markers.len(),
            colliders.len(),
            joints.len()
        ),
        (24, 7, 38, 8, 2)
    );
    Module {
        asset_path: runtime::workshop_path(p).into(),
        layout_version: p.identity().version,
        workshop_side: p.identity().side,
        rear_site: false,
        source_case: case.into(),
        marker_translations_xyz_m: markers,
        measured_zones: zones,
        colliders,
        moving_joints: joints,
        hangar_lanes: vec![],
        contact_specs_z_forward: BTreeMap::new(),
        details: BTreeMap::from([
            ("deck_top_y_m".into(), p.deck.max.y),
            ("roof_bottom_y_m".into(), p.roof_y),
            ("lane_width_m".into(), p.lane_width_m),
            ("ramp_rise_over_run".into(), p.ramp_max_slope),
            ("lift_travel_m".into(), p.lift_travel_m),
        ]),
    }
}
fn hangar_contract(p: &HangarPlan, case: &str) -> Module {
    use BerthId::*;
    let mut markers = p
        .anchors
        .iter()
        .map(|(k, &v)| (k.clone(), point(v)))
        .collect();
    let mut zones = BTreeMap::new();
    add_zone(&mut zones, &mut markers, "Zone_Roof".into(), p.roof);
    let mut joints = vec![];
    let mut lanes = vec![];
    for (id, b) in &p.bays {
        let k = format!("{id:?}");
        let prefix = format!("Bay_{k}");
        add_zone(
            &mut zones,
            &mut markers,
            format!("{prefix}_Corridor"),
            b.corridor,
        );
        add_zone(&mut zones, &mut markers, format!("{prefix}_Berth"), b.berth);
        if let Some(sweep) = b.door_sweep {
            add_zone(
                &mut zones,
                &mut markers,
                format!("{prefix}_DoorSweep"),
                sweep,
            );
            let low = format!("Door_Lower_{k}");
            let high = format!("Door_Upper_{k}");
            joints.push(joint(&format!("Joint_Door_{k}"),&low,&high,&high,sweep,
                "Real visible leaf descendants in OPEN neutral; bounds must not overlap actual DoorSweep interior (0.02m importer tolerance).",&p.anchors));
        }
        assert_eq!(id.mobile(), b.door_sweep.is_some());
        lanes.push(Lane{id:k,site_xyz_m:point(b.site),exit_xyz_m:point(b.exit),half_width_m:b.half_width_m,
            corridor:b.corridor.into(),berth:b.berth.into(),door_sweep:b.door_sweep.map(Envelope::from),
            runtime_ground_rule:"The authored site/exit Y marker is a reference. Actual parking/route ground height is sampled by E109; do not model a fictitious full flat floor or fill corridor volume."});
    }
    let id = p.identity();
    let colliders = StationCollision::hangar(p)
        .shapes
        .iter()
        .map(collider)
        .collect::<Vec<_>>();
    assert_eq!(
        (
            p.anchors.len(),
            zones.len(),
            markers.len(),
            colliders.len(),
            joints.len(),
            lanes.len()
        ),
        (33, 14, 61, 9, 3, 5)
    );
    assert_eq!(
        p.bays.keys().copied().collect::<Vec<_>>(),
        vec![Aircraft, RobotLeft, RobotRight, StoreLeft, StoreRight]
    );
    Module {
        asset_path: runtime::hangar_path(p).into(),
        layout_version: id.version,
        workshop_side: id.workshop.side,
        rear_site: id.rear_site,
        source_case: case.into(),
        marker_translations_xyz_m: markers,
        measured_zones: zones,
        colliders,
        moving_joints: joints,
        hangar_lanes: lanes,
        contact_specs_z_forward: BTreeMap::from([
            ("aircraft".into(), id.aircraft_contact.clone()),
            ("robot_small".into(), id.robot_contact[0].clone()),
            ("robot_large".into(), id.robot_contact[1].clone()),
            ("store".into(), id.store_contact.clone()),
        ]),
        details: BTreeMap::from([
            ("robot_small_width_m".into(), id.robot_widths[0]),
            ("robot_large_width_m".into(), id.robot_widths[1]),
            ("roof_top_y_m".into(), p.roof.max.y),
            ("cessna_half_wingspan_m".into(), hangar_model::CESSNA_HALF_X),
            ("cessna_tail_m".into(), hangar_model::CESSNA_TAIL),
            ("cessna_nose_m".into(), hangar_model::CESSNA_NOSE),
            ("cessna_height_m".into(), hangar_model::CESSNA_HEIGHT),
            (
                "cessna_prop_sweep_radius_m".into(),
                hangar_model::CESSNA_PROP_SWEEP_RADIUS,
            ),
        ]),
    }
}

struct Survey<'a> {
    cfg: &'a CampaignSettings,
    values: &'a Balancing,
    home: &'a HomeBase,
    grid: &'a PlanetGrid,
    volume: &'a VolumeRound,
    players: &'a Players,
    fleet: Fleet,
    robots: Robots,
    buildings: Buildings,
    power: PowerNetwork,
    doors: BTreeSet<BerthId>,
}
impl Survey<'_> {
    fn workshop(&self, gas: &GasNetwork) -> Result<WorkshopState, String> {
        let w = WorkshopState::from_frozen(
            self.cfg,
            self.home,
            self.grid,
            self.volume,
            gas,
            self.values,
        )?;
        assert_eq!(w.stage(), StationStage::Base);
        Ok(w)
    }
    fn hangar(&self, w: &WorkshopState, gas: &GasNetwork) -> Result<HangarState, String> {
        let h = HangarState::from_frozen(
            self.cfg,
            &HangarContext {
                workshop: w,
                home: self.home,
                grid: self.grid,
                volume: self.volume,
                values: self.values,
                players: self.players,
                fleet: &self.fleet,
                robots: &self.robots,
                buildings: &self.buildings,
                gas,
                power: &self.power,
                open_doors: &self.doors,
            },
        )?;
        assert_eq!(h.stage(w), StationStage::Base);
        assert!(h.roster().is_empty());
        Ok(h)
    }
    /// A survey-only constraint probe. No actual world GasNetwork is modified.
    fn blockers(&self, points: &[DVec3]) -> GasNetwork {
        let mut gas = GasNetwork::default();
        for (i, &p) in points.iter().enumerate() {
            let dir = self.home.point(DVec3::new(p.x, 0., p.z)).normalize();
            gas.fields.push(GasField {
                id: GasFieldId(i as u32),
                hex: self.grid.hex_at(dir),
                pos: dir * self.grid.radius(),
                revealed: false,
            });
        }
        gas
    }
    /// Only actual planned envelope coordinates are sampled; the real selectors
    /// decide whether each site's gas-clearance rules allow a layout.
    fn candidates(&self, areas: impl IntoIterator<Item = LocalBounds>) -> Vec<DVec3> {
        let mut seen = BTreeSet::new();
        let mut points = vec![];
        for b in areas {
            for z_ratio in [0., 1., 0.5, 0.2, 0.8, 0.35, 0.65] {
                for x_ratio in [0.5, 0., 1., 0.25, 0.75] {
                    let p = DVec3::new(
                        b.min.x + (b.max.x - b.min.x) * x_ratio,
                        0.,
                        b.min.z + (b.max.z - b.min.z) * z_ratio,
                    );
                    if seen.insert(((p.x * 1e4).round() as i64, (p.z * 1e4).round() as i64)) {
                        points.push(p);
                    }
                }
            }
        }
        points
    }
}
#[derive(Clone, Debug, Serialize)]
struct SurveyReceipt {
    case: String,
    kind: &'static str,
    authored_asset_path: String,
    gas_field_count: usize,
    artificial_blockers_local_xyz_m: Vec<Point>,
}
fn record(
    modules: &mut BTreeMap<String, Module>,
    receipts: &mut BTreeMap<String, SurveyReceipt>,
    candidate: Module,
    stock: bool,
    gas: &GasNetwork,
    blockers: &[DVec3],
) {
    let path = candidate.asset_path.clone();
    if let Some(old) = modules.get(&path) {
        let mut same = candidate;
        same.source_case = old.source_case.clone();
        assert_eq!(
            &same, old,
            "same frozen profile and model path chose different actual dimensions"
        );
        return;
    }
    receipts.insert(
        path.clone(),
        SurveyReceipt {
            case: candidate.source_case.clone(),
            kind: if stock {
                "real stock Seed42 gas survey"
            } else {
                "isolated gas-clearance selector fixture"
            },
            authored_asset_path: path.clone(),
            gas_field_count: gas.fields.len(),
            artificial_blockers_local_xyz_m: blockers.iter().copied().map(point).collect(),
        },
    );
    modules.insert(path, candidate);
}
fn record_w(
    modules: &mut BTreeMap<String, Module>,
    receipts: &mut BTreeMap<String, SurveyReceipt>,
    w: &WorkshopState,
    case: &str,
    stock: bool,
    gas: &GasNetwork,
    blockers: &[DVec3],
) {
    record(
        modules,
        receipts,
        workshop_contract(w.plan(), case),
        stock,
        gas,
        blockers,
    )
}
fn record_h(
    modules: &mut BTreeMap<String, Module>,
    receipts: &mut BTreeMap<String, SurveyReceipt>,
    h: &HangarState,
    case: &str,
    stock: bool,
    gas: &GasNetwork,
    blockers: &[DVec3],
) {
    record(
        modules,
        receipts,
        hangar_contract(h.plan(), case),
        stock,
        gas,
        blockers,
    )
}
fn need_rear(modules: &BTreeMap<String, Module>, w: &WorkshopState) -> bool {
    !modules.contains_key(if w.plan().identity().side > 0 {
        runtime::HANGAR_REAR_LEFT
    } else {
        runtime::HANGAR_REAR_RIGHT
    })
}
fn try_rear(
    s: &Survey,
    modules: &mut BTreeMap<String, Module>,
    receipts: &mut BTreeMap<String, SurveyReceipt>,
    w: &WorkshopState,
    h: &HangarState,
    base_blockers: &[DVec3],
    probes: &mut usize,
) {
    if h.plan().identity().rear_site || !need_rear(modules, w) {
        return;
    }
    let mut bounds = vec![h.plan().roof];
    bounds.extend(h.plan().bays.values().map(|b| b.corridor));
    for p in s.candidates(bounds) {
        let mut blockers = base_blockers.to_vec();
        blockers.push(p);
        let gas = s.blockers(&blockers);
        *probes += 1;
        let Ok(next) = s.workshop(&gas) else {
            continue;
        };
        if next.plan().identity().side != w.plan().identity().side {
            continue;
        }
        let Ok(rear) = s.hangar(&next, &gas) else {
            continue;
        };
        if rear.plan().identity().rear_site {
            let case = format!(
                "selector_rear_{}",
                if next.plan().identity().side > 0 {
                    "left"
                } else {
                    "right"
                }
            );
            record_h(modules, receipts, &rear, &case, false, &gas, &blockers);
            return;
        }
    }
}
#[derive(Serialize)]
struct Metadata {
    profile_id: String,
    seed_decimal: String,
    profile_postcard_fnv1a64: String,
    campaign_postcard_fnv1a64: String,
    planet_radius_m: f64,
    target_hex_area_m2: f64,
    layout_version: u32,
    source_fnv1a64: BTreeMap<&'static str, String>,
    e81_home_settings: HomeBaseSettings,
    start_direction_xyz: Point,
    forward_exit_xyz: Point,
    right_xyz: Point,
    back_xyz: Point,
    world_origin_xyz_m: Point,
    /// Exact production marker basis, no orientation requirement is inferred for an individual named empty.
    e81_root_rotation_xyzw: [f32; 4],
    starter_depth_mm: u64,
    starter_radius_m: f64,
    starter_max_slope: f64,
    placement_clearance_m: f64,
    marker_position_tolerance_m: f64,
    foundation_sample_tolerance_m: f64,
    collider_weld_quantization_m: f64,
}
#[derive(Serialize)]
struct Contract {
    schema_version: u32,
    deliverable_kind: &'static str,
    art_approval: &'static str,
    coordinate_basis: &'static str,
    blender_z_up_inverse: &'static str,
    static_geometry_rule: &'static str,
    stock_workshop_result: String,
    stock_hangar_result: String,
    stock_gas_count: usize,
    stock_start_gas_local_xyz_m: Point,
    stock_ledger_money: f64,
    stock_tick: u64,
    selector_probe_count: usize,
    missing_variants: Vec<String>,
    metadata: Metadata,
    model_assets: Vec<Module>,
    surveys: Vec<SurveyReceipt>,
}
fn sources() -> BTreeMap<&'static str, String> {
    [
        ("assets/balancing.toml", BALANCING.as_bytes()),
        (
            "assets/campaign-profiles/standard.toml",
            CAMPAIGN.as_bytes(),
        ),
        (
            "src/models/base_workshop.rs",
            include_bytes!("../../src/models/base_workshop.rs").as_slice(),
        ),
        (
            "src/game/base_hangar.rs",
            include_bytes!("../../src/game/base_hangar.rs").as_slice(),
        ),
        (
            "src/game/home_base.rs",
            include_bytes!("../../src/game/home_base.rs").as_slice(),
        ),
        (
            "src/game/station_runtime.rs",
            include_bytes!("../../src/game/station_runtime.rs").as_slice(),
        ),
        (
            "src/models/home_base.rs",
            include_bytes!("../../src/models/home_base.rs").as_slice(),
        ),
    ]
    .into_iter()
    .map(|(p, bytes)| (p, fingerprint(bytes)))
    .collect()
}
/// Opt-in because it is meant to produce a real reproducible authoring handoff,
/// not run on every ordinary CPU suite or in a game session.
#[test]
#[ignore = "Explicit stock station authoring contract export; no GPU or live authority"]
fn e129_e130_export_actual_authoring_contract() {
    let cfg = CampaignSettings::parse_fragment(CAMPAIGN).unwrap();
    let (values, strata) = Balancing::parse_with_strata(BALANCING).unwrap();
    let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, SessionPlugin, LedgerPlugin))
        .init_resource::<GasNetwork>()
        .add_systems(
            RoundSetup,
            crate::supply::gas::place_fields.after(home_base::setup_base),
        );
    session::begin_campaign_volume_session(
        app.world_mut(),
        Role::Solo,
        PlayerId::HOST,
        values,
        profile,
        cfg.clone(),
    )
    .unwrap();
    let world = app.world();
    assert_eq!(*world.resource::<Role>(), Role::Solo);
    assert_eq!(world.resource::<FrozenCampaignProfile>().settings(), &cfg);
    let volume = world.resource::<IceWorld>().volume().unwrap();
    assert_eq!(volume.profile.seed, WorldSeed(42));
    let home = world.resource::<HomeBase>();
    let grid = world.resource::<PlanetGrid>();
    let values = world.resource::<Balancing>();
    let gas = world.resource::<GasNetwork>();
    let ledger = world.resource::<Ledger>();
    assert!(!gas.fields.is_empty() && home.enabled);
    let gas_before = gas.fields.clone();
    let ledger_before = postcard::to_stdvec(ledger).unwrap();
    let accounting_before = volume.accounting.clone();
    let tick_before = volume.simulation_tick;
    let s = Survey {
        cfg: &cfg,
        values,
        home,
        grid,
        volume,
        players: world.resource::<Players>(),
        fleet: Fleet::default(),
        robots: Robots::default(),
        buildings: Buildings::default(),
        power: PowerNetwork::default(),
        doors: BTreeSet::new(),
    };
    let mut modules = BTreeMap::new();
    let mut receipts = BTreeMap::new();
    let (stock_workshop_result, stock_hangar_result) = match s.workshop(gas) {
        Ok(w) => {
            let path = runtime::workshop_path(w.plan()).to_string();
            record_w(
                &mut modules,
                &mut receipts,
                &w,
                "seed42_stock",
                true,
                gas,
                &[],
            );
            let hpath = match s.hangar(&w, gas) {
                Ok(h) => {
                    let path = runtime::hangar_path(h.plan()).to_string();
                    record_h(
                        &mut modules,
                        &mut receipts,
                        &h,
                        "seed42_stock",
                        true,
                        gas,
                        &[],
                    );
                    path
                }
                Err(e) => format!("Unavailable: {e}"),
            };
            (path, hpath)
        }
        Err(e) => (
            format!("Unavailable: {e}"),
            "Unavailable: Workshop survey rejected".into(),
        ),
    };
    // Unblocked mathematical layout selection using the same actual frozen
    // world (the stock survey above still owns the genuine actual gas result).
    let empty = s.blockers(&[]);
    let right = s
        .workshop(&empty)
        .expect("unblocked right workshop geometry");
    assert_eq!(right.plan().identity().side, 1);
    record_w(
        &mut modules,
        &mut receipts,
        &right,
        "selector_unblocked",
        false,
        &empty,
        &[],
    );
    let left_hangar = s
        .hangar(&right, &empty)
        .expect("unblocked left hangar geometry");
    assert!(!left_hangar.plan().identity().rear_site);
    record_h(
        &mut modules,
        &mut receipts,
        &left_hangar,
        "selector_unblocked",
        false,
        &empty,
        &[],
    );
    let mut probes = 1usize;
    try_rear(
        &s,
        &mut modules,
        &mut receipts,
        &right,
        &left_hangar,
        &[],
        &mut probes,
    );
    for p in s.candidates([right.plan().ramp, right.plan().deck]) {
        if PATHS.iter().all(|path| modules.contains_key(*path)) {
            break;
        }
        let blockers = [p];
        let gas = s.blockers(&blockers);
        probes += 1;
        let Ok(w) = s.workshop(&gas) else {
            continue;
        };
        if w.plan().identity().side != -1 {
            continue;
        }
        record_w(
            &mut modules,
            &mut receipts,
            &w,
            "selector_left",
            false,
            &gas,
            &blockers,
        );
        if let Ok(h) = s.hangar(&w, &gas) {
            let case = if h.plan().identity().rear_site {
                "selector_rear_right"
            } else {
                "selector_right"
            };
            record_h(
                &mut modules,
                &mut receipts,
                &h,
                case,
                false,
                &gas,
                &blockers,
            );
            try_rear(
                &s,
                &mut modules,
                &mut receipts,
                &w,
                &h,
                &blockers,
                &mut probes,
            );
        }
    }
    // Same exact frozen world and read-only survey: no approval, stage purchase,
    // ledger entry, gas edits, thaw or world tick even for alternate placements.
    assert_eq!(gas.fields, gas_before);
    assert_eq!(postcard::to_stdvec(ledger).unwrap(), ledger_before);
    assert_eq!(volume.accounting, accounting_before);
    assert_eq!(volume.simulation_tick, tick_before);
    let layout: &LayoutIdentity = right.plan().identity();
    let missing = PATHS
        .into_iter()
        .filter(|path| !modules.contains_key(*path))
        .map(str::to_string)
        .collect::<Vec<_>>();
    let result = Contract {
        schema_version: 1,
        deliverable_kind: "Authoring measurement only; not a GLB, paid object, model review, ready-route proof or user save",
        art_approval: "None. Each of the six runtime paths needs its actual original approved native GLB; all paid readiness rules remain unchanged.",
        coordinate_basis: "Metres in the actual E81 HomeBase/glTF frame: +X right, +Y outward/up, +Z back. Marker positions are accumulated transforms relative to canonical HomeBase root, not world coordinates. Rotations/scales of individual marker empties are not specified by current importer.",
        blender_z_up_inverse: "For a Blender Z-up guide using standard glTF export, local game XYZ -> Blender (x,-z,y). Keep origin and apply real unit scale; do not mirror with negative scale or bake world placement into the model.",
        static_geometry_rule: "Only named COL_* solid closed meshes are collider geometry. All Zone_*, Bay_* and Min/Max markers are reference empty points; never fill sweep/parking/corridor envelopes with collision. Include original visible support, roof, authentic machinery and real open door/flush lift descendants. Anchor/corner +/-0.02m; closed solid edges at 1mm weld quantization; collider volume error <= 3% + 0.001m³ (actual current importer).",
        stock_workshop_result,
        stock_hangar_result,
        stock_gas_count: gas.fields.len(),
        stock_start_gas_local_xyz_m: point(home.local(gas.fields[0].pos)),
        stock_ledger_money: ledger.money,
        stock_tick: tick_before,
        selector_probe_count: probes,
        missing_variants: missing.clone(),
        metadata: Metadata {
            profile_id: cfg.profil_id.clone(),
            seed_decimal: "42".into(),
            profile_postcard_fnv1a64: fingerprint(&postcard::to_stdvec(&volume.profile).unwrap()),
            campaign_postcard_fnv1a64: fingerprint(&postcard::to_stdvec(&cfg).unwrap()),
            planet_radius_m: layout.radius_m,
            target_hex_area_m2: values.welt.hex_ziel_m2,
            layout_version: layout.version,
            source_fnv1a64: sources(),
            e81_home_settings: layout.spec.clone(),
            start_direction_xyz: point(home.anchor),
            forward_exit_xyz: point(home.forward),
            right_xyz: point(home.right()),
            back_xyz: point(home.back()),
            world_origin_xyz_m: point(home.origin()),
            e81_root_rotation_xyzw: home.rotation().to_array(),
            starter_depth_mm: layout.starter_depth_mm,
            starter_radius_m: layout.start_radius_m,
            starter_max_slope: layout.start_max_slope,
            placement_clearance_m: values.versorgung.bauabstand_m,
            marker_position_tolerance_m: 0.02,
            foundation_sample_tolerance_m: 0.005,
            collider_weld_quantization_m: 0.001,
        },
        model_assets: modules.into_values().collect(),
        surveys: receipts.into_values().collect(),
    };
    let text = toml::to_string_pretty(&result).expect("portable typed authoring TOML");
    let table = text.parse::<toml::Table>().expect("TOML parse roundtrip");
    assert_eq!(
        table["model_assets"].as_array().unwrap().len(),
        result.model_assets.len()
    );
    assert_eq!(toml::to_string_pretty(&result).unwrap(), text);
    println!("\n{BEGIN}\n{text}\n{END}");
    assert!(
        missing.is_empty(),
        "Actual frozen-profile selector could not certify these layouts: {missing:?}; inspect emitted partial measurement rather than inventing coordinates"
    );
}
