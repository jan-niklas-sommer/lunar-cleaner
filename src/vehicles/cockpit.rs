//! E134 cockpit presentation for the five actual Claude vehicle imports.
//! No physics, input producer, replication, custom camera or model changes.
//! Every value is either an audited visual anchor/pivot or confirmed fleet,
//! gearbox, research and support-surface data from existing systems.
use super::{
    fleet::{Vehicle, VehicleKind},
    gearbox::RoadGearboxes,
    terrain_contact::{VolumeContact,station_flight_floor},
};
use crate::{
    balancing::Balancing,
    economy::research::ResearchState,
    planet::{grid::PlanetGrid, ice::IceWorld},
};
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};

pub const ALL_COCKPITS: [VehicleKind; 5] = [
    VehicleKind::GKlasse,
    VehicleKind::Cessna,
    VehicleKind::Unimog,
    VehicleKind::Hovercraft,
    VehicleKind::Raumschiff,
];
pub const CHASE_NEAR_M: f32 = 0.05;
const CABIN_NEAR_M: f32 = 0.035;
const CABIN_MIN_NEAR_M: f32 = 0.018;
const CLEARANCE_MARGIN_M: f32 = 0.030;

fn index(kind: VehicleKind) -> usize {
    match kind {
        VehicleKind::GKlasse => 0,
        VehicleKind::Cessna => 1,
        VehicleKind::Unimog => 2,
        VehicleKind::Hovercraft => 3,
        VehicleKind::Raumschiff => 4,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gauge {
    Speed,
    Rpm,
    Energy,
    Work,
    Height,
}
impl Gauge {
    pub const fn node(self) -> &'static str {
        match self {
            Self::Speed => "Joint_Gauge_Speed",
            Self::Rpm => "Joint_Gauge_Load",
            Self::Energy => "Joint_Gauge_Energy",
            Self::Work => "Joint_Gauge_Work",
            Self::Height => "Joint_Gauge_Height",
        }
    }
    pub fn from_node(name: &str) -> Option<Self> {
        [
            Self::Speed,
            Self::Rpm,
            Self::Energy,
            Self::Work,
            Self::Height,
        ]
        .into_iter()
        .find(|g| g.node() == name)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct GaugeAnchor {
    pub gauge: Gauge,
    pub position_m: Vec3,
}
const fn gauge(gauge: Gauge, x: f32, y: f32, z: f32) -> GaugeAnchor {
    GaugeAnchor {
        gauge,
        position_m: Vec3::new(x, y, z),
    }
}
const G_GAUGES: &[GaugeAnchor] = &[
    gauge(Gauge::Speed, -0.43, 1.545, -0.578),
    gauge(Gauge::Rpm, -0.25, 1.545, -0.578),
];
const PLANE_GAUGES: &[GaugeAnchor] = &[
    gauge(Gauge::Speed, -0.42, 1.80, -1.293),
    gauge(Gauge::Height, -0.22, 1.80, -1.293),
];
const TRUCK_GAUGES: &[GaugeAnchor] = &[
    gauge(Gauge::Speed, -0.62, 2.16, -2.069),
    gauge(Gauge::Rpm, -0.42, 2.16, -2.069),
];
const HOVER_GAUGES: &[GaugeAnchor] = &[
    gauge(Gauge::Speed, -0.735, 1.665, -2.523),
    gauge(Gauge::Energy, -0.465, 1.665, -2.523),
    gauge(Gauge::Work, -0.60, 1.715, -2.523),
];
const SHIP_GAUGES: &[GaugeAnchor] = &[
    gauge(Gauge::Speed, -0.8, 2.49, -5.932),
    gauge(Gauge::Energy, -0.5, 2.49, -5.932),
    gauge(Gauge::Work, -0.65, 2.555, -5.932),
    gauge(Gauge::Height, 0., 2.445, -5.95),
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RearView {
    ExternalChaseOnly,
}
#[derive(Clone, Copy, Debug)]
pub struct CockpitSpec {
    pub kind: VehicleKind,
    pub model_stem: &'static str,
    /// Original neutral GLB root positions in metres, not virtual mounts.
    pub camera_m: Vec3,
    pub seat_m: Vec3,
    pub control_m: Vec3,
    pub grip_l_m: Vec3,
    pub grip_r_m: Vec3,
    pub gauges: &'static [GaugeAnchor],
    /// Lower bound from true triangle distances across all three authored
    /// LODs, including current steering/needle joint endstops. Rounded down.
    pub clearance_m: f32,
    pub trim_limit_m: Vec3,
    pub max_fov_deg: f32,
    /// Existing visual body articulation at maximum confirmed steering/climb.
    pub anchor_rotation_limit_rad: f32,
    pub rear_view: RearView,
}
const fn rig(
    kind: VehicleKind,
    model_stem: &'static str,
    camera_m: Vec3,
    seat_m: Vec3,
    control_m: Vec3,
    grip_l_m: Vec3,
    grip_r_m: Vec3,
    gauges: &'static [GaugeAnchor],
    clearance_m: f32,
    trim_limit_m: Vec3,
    max_fov_deg: f32,
    anchor_rotation_limit_rad: f32,
) -> CockpitSpec {
    CockpitSpec {
        kind,
        model_stem,
        camera_m,
        seat_m,
        control_m,
        grip_l_m,
        grip_r_m,
        gauges,
        clearance_m,
        trim_limit_m,
        max_fov_deg,
        anchor_rotation_limit_rad,
        rear_view: RearView::ExternalChaseOnly,
    }
}
const SPECS: [CockpitSpec; 5] = [
    rig(
        VehicleKind::GKlasse,
        "gelaendewagen",
        Vec3::new(-0.34, 2.04, -0.41),
        Vec3::new(-0.34, 1.26, -0.25),
        Vec3::new(-0.34, 1.56, -0.43),
        Vec3::new(-0.185, 0., 0.),
        Vec3::new(0.185, 0., 0.),
        G_GAUGES,
        0.197,
        Vec3::new(0.035, 0.040, 0.030),
        92.,
        0.07,
    ),
    rig(
        VehicleKind::Cessna,
        "buschflugzeug",
        Vec3::new(-0.32, 2.30, -0.80),
        Vec3::new(-0.32, 1.55, -0.65),
        Vec3::new(-0.32, 1.68, -1.12),
        Vec3::new(-0.18, 0.07, 0.01),
        Vec3::new(0.18, 0.07, 0.01),
        PLANE_GAUGES,
        0.198,
        Vec3::new(0.040, 0.040, 0.035),
        94.,
        0.57,
    ),
    rig(
        VehicleKind::Unimog,
        "unimog",
        Vec3::new(-0.52, 2.63, -1.66),
        Vec3::new(-0.52, 1.85, -1.50),
        Vec3::new(-0.52, 2.15, -1.95),
        Vec3::new(-0.20, 0., 0.),
        Vec3::new(0.20, 0., 0.),
        TRUCK_GAUGES,
        0.229,
        Vec3::new(0.050, 0.050, 0.040),
        96.,
        0.07,
    ),
    rig(
        VehicleKind::Hovercraft,
        "hovercraft",
        Vec3::new(-0.60, 2.20, -1.96),
        Vec3::new(-0.60, 1.46, -1.80),
        Vec3::new(-0.60, 1.545, -2.29),
        Vec3::new(-0.175, 0., 0.),
        Vec3::new(0.175, 0., 0.),
        HOVER_GAUGES,
        0.209,
        Vec3::new(0.045, 0.045, 0.035),
        94.,
        0.07,
    ),
    rig(
        VehicleKind::Raumschiff,
        "raumschiff",
        Vec3::new(-0.65, 3.03, -5.36),
        Vec3::new(-0.65, 2.25, -5.20),
        Vec3::new(-0.65, 2.30, -5.68),
        Vec3::new(-0.185, 0.07, 0.01),
        Vec3::new(0.185, 0.07, 0.01),
        SHIP_GAUGES,
        0.405,
        Vec3::new(0.080, 0.080, 0.075),
        105.,
        0.07,
    ),
];
pub fn spec(kind: VehicleKind) -> &'static CockpitSpec {
    &SPECS[index(kind)]
}

/// Maximum local resting head tilt, independent from physical body articulation.
pub const PITCH_TRIM_LIMIT_DEG: f32 = 12.;

/// Audited local eyes, not a physical displacement of the driver, control or
/// passenger model. Plain fields use stable TOML names; no ordinal vehicle
/// mapping and no optional scalar inside a TOML array.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct ComfortTrim {
    offset_m: [f32; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    fov_deg: Option<f32>,
    pitch_deg: f32,
    look_gain: f32,
}
impl Default for ComfortTrim {
    fn default() -> Self {
        Self {
            offset_m: [0.; 3],
            fov_deg: None,
            pitch_deg: 0.,
            look_gain: 1.,
        }
    }
}

/// Local and non-replicated. Preferences owns the serialized copy; the existing
/// Drive camera resource is the sole applied copy. Stable named vehicle fields
/// permit old and partially populated local settings documents.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CockpitSettings {
    g_klasse: ComfortTrim,
    cessna: ComfortTrim,
    unimog: ComfortTrim,
    hovercraft: ComfortTrim,
    raumschiff: ComfortTrim,
}
impl CockpitSettings {
    fn entry(&self, kind: VehicleKind) -> &ComfortTrim {
        match kind {
            VehicleKind::GKlasse => &self.g_klasse,
            VehicleKind::Cessna => &self.cessna,
            VehicleKind::Unimog => &self.unimog,
            VehicleKind::Hovercraft => &self.hovercraft,
            VehicleKind::Raumschiff => &self.raumschiff,
        }
    }
    fn entry_mut(&mut self, kind: VehicleKind) -> &mut ComfortTrim {
        match kind {
            VehicleKind::GKlasse => &mut self.g_klasse,
            VehicleKind::Cessna => &mut self.cessna,
            VehicleKind::Unimog => &mut self.unimog,
            VehicleKind::Hovercraft => &mut self.hovercraft,
            VehicleKind::Raumschiff => &mut self.raumschiff,
        }
    }
    pub fn trim(&self, kind: VehicleKind) -> Vec3 {
        Vec3::from_array(self.entry(kind).offset_m)
    }
    pub fn set_trim_m(&mut self, kind: VehicleKind, requested: Vec3) -> bool {
        if !requested.is_finite() {
            return false;
        }
        let cap = spec(kind).trim_limit_m;
        self.entry_mut(kind).offset_m = requested.clamp(-cap, cap).to_array();
        true
    }
    pub fn reset_trim(&mut self, kind: VehicleKind) {
        self.entry_mut(kind).offset_m = [0.; 3];
    }
    pub fn fov_override(&self, kind: VehicleKind) -> Option<f32> {
        self.entry(kind).fov_deg
    }
    pub fn set_fov_deg(&mut self, kind: VehicleKind, value: Option<f32>) -> bool {
        if value.is_some_and(|v| !v.is_finite()) {
            return false;
        }
        self.entry_mut(kind).fov_deg = value.map(|v| v.clamp(50., spec(kind).max_fov_deg));
        true
    }
    pub fn requested_fov_deg(&self, kind: VehicleKind, global: f32) -> f32 {
        self.fov_override(kind).unwrap_or(global)
    }
    pub fn set_look_gain(&mut self, kind: VehicleKind, gain: f32) -> bool {
        if !gain.is_finite() {
            return false;
        }
        self.entry_mut(kind).look_gain = gain.clamp(0.25, 2.);
        true
    }
    pub fn look_gain(&self, kind: VehicleKind) -> f32 {
        self.entry(kind).look_gain
    }
    pub fn pitch_trim_deg(&self, kind: VehicleKind) -> f32 {
        self.entry(kind).pitch_deg
    }
    pub fn set_pitch_trim_deg(&mut self, kind: VehicleKind, pitch: f32) -> bool {
        if !pitch.is_finite() {
            return false;
        }
        self.entry_mut(kind).pitch_deg = pitch.clamp(-PITCH_TRIM_LIMIT_DEG, PITCH_TRIM_LIMIT_DEG);
        true
    }
    pub fn reset(&mut self, kind: VehicleKind) {
        *self.entry_mut(kind) = ComfortTrim::default();
    }
    pub fn is_default(&self, kind: VehicleKind) -> bool {
        *self.entry(kind) == ComfortTrim::default()
    }
    /// A valid but damaged local scalar only resets its own subsetting. Existing
    /// user preferences and other vehicles are preserved. Clamp again at import,
    /// never directly rotate/translate an unchecked saved number.
    pub(crate) fn normalize(&mut self) {
        for kind in ALL_COCKPITS {
            let saved = *self.entry(kind);
            let finite = |v: f32, d: f32| if v.is_finite() { v } else { d };
            self.set_trim_m(
                kind,
                Vec3::from_array(saved.offset_m.map(|n| finite(n, 0.))),
            );
            self.set_fov_deg(kind, saved.fov_deg.filter(|n| n.is_finite()));
            self.set_pitch_trim_deg(kind, finite(saved.pitch_deg, 0.));
            self.set_look_gain(kind, finite(saved.look_gain, 1.));
        }
    }
}

/// Mouse and controller look continue to use the single existing input
/// delta; only its local camera sensitivity and previous angle clamps apply.
pub fn adjust_look(
    kind: VehicleKind,
    settings: &CockpitSettings,
    yaw: f64,
    pitch: f64,
    delta: bevy::math::DVec2,
    radians_per_pixel: f64,
) -> (f64, f64) {
    let (yaw, pitch) = (
        if yaw.is_finite() {
            yaw.clamp(-1.45, 1.45)
        } else {
            0.
        },
        if pitch.is_finite() {
            pitch.clamp(-1., 0.65)
        } else {
            -0.32
        },
    );
    if !delta.is_finite() || !radians_per_pixel.is_finite() || radians_per_pixel <= 0. {
        return (yaw, pitch);
    }
    let rate = radians_per_pixel * f64::from(settings.look_gain(kind));
    (
        (yaw + delta.x * rate).clamp(-1.45, 1.45),
        (pitch - delta.y * rate).clamp(-1., 0.65),
    )
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CockpitPose {
    pub body_position: Vec3,
    pub body_rotation: Quat,
    pub trim_m: Vec3,
}
/// Validate the *current loaded* Camera anchor; its articulated chassis or
/// Cessna roll/pitch is already composed by drive::cockpit_anchor. Undo that
/// same rotation to compare with the original neutral GLB rather than reject
/// correct banking or make the camera drift through the cabin. Missing or
/// malformed anchor returns None so the actual existing chase remains active.
pub fn resolved_pose(
    kind: VehicleKind,
    point: Vec3,
    orientation: Quat,
    yaw: f64,
    pitch: f64,
    settings: &CockpitSettings,
) -> Option<CockpitPose> {
    let s = spec(kind);
    if !point.is_finite()
        || !orientation.is_finite()
        || !yaw.is_finite()
        || !pitch.is_finite()
        || (orientation.length_squared() - 1.).abs() > 0.01
    {
        return None;
    }
    let q = orientation.normalize();
    if q.dot(Quat::IDENTITY).abs() < (s.anchor_rotation_limit_rad * 0.5).cos() - 1e-5 {
        return None;
    }
    // All five actual rigs articulate about their root origin, not by
    // unexplained cabinet translation. Small import tolerance only.
    if (q.inverse() * point).distance(s.camera_m) > 0.025 {
        return None;
    }
    let trim = settings.trim(kind).clamp(-s.trim_limit_m, s.trim_limit_m);
    if !trim.is_finite() || !settings.pitch_trim_deg(kind).is_finite() {
        return None;
    }
    let (yaw, pitch) = (yaw.clamp(-1.45, 1.45), pitch.clamp(-1., 0.65));
    // Tilt is the resting local look offset, not a vehicle torque, not an
    // accumulated mouse delta. The existing final pitch limits remain binding.
    let trim_pitch = settings.pitch_trim_deg(kind).to_radians() as f64;
    let tilted_pitch = (pitch + trim_pitch).clamp(-1., 0.65);
    let rotation =
        q * Quat::from_rotation_y(-yaw as f32) * Quat::from_rotation_x(tilted_pitch as f32);
    Some(CockpitPose {
        body_position: point + q * trim,
        body_rotation: rotation,
        trim_m: trim,
    })
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CockpitLens {
    pub fov_rad: f32,
    pub near_m: f32,
    pub near_corner_radius_m: f32,
}
/// Bound the entire near clipping plane in a sphere about the camera anchor.
/// Unlike a guessed box, this is valid for looking sideways/up or banking at
/// the same actual anchor. Retain the audited 30mm reserve and seat clearance
/// even at 32:9. Existing camera_motion remains the sole FOV writer.
pub fn lens(
    kind: VehicleKind,
    requested_fov_deg: f32,
    aspect: f32,
    trim_m: Vec3,
) -> Option<CockpitLens> {
    let s = spec(kind);
    if !requested_fov_deg.is_finite()
        || !aspect.is_finite()
        || !(0.1..=10.).contains(&aspect)
        || !trim_m.is_finite()
        || trim_m.abs().cmpgt(s.trim_limit_m + Vec3::splat(1e-6)).any()
    {
        return None;
    }
    let available = s.clearance_m - CLEARANCE_MARGIN_M - trim_m.length();
    let requested = requested_fov_deg.clamp(50., s.max_fov_deg).to_radians();
    let corner_factor = |fov: f32| (1. + (1. + aspect * aspect) * (fov * 0.5).tan().powi(2)).sqrt();
    let near = CABIN_NEAR_M.min(available / corner_factor(50_f32.to_radians()) * 0.995);
    if !near.is_finite() || near < CABIN_MIN_NEAR_M {
        return None;
    }
    let max_tan = (((available / near).powi(2) - 1.) / (1. + aspect * aspect))
        .max(0.)
        .sqrt();
    let fov = requested.min(2. * max_tan.atan());
    if fov < 50_f32.to_radians() - 1e-5 {
        return None;
    }
    let radius = near * corner_factor(fov);
    (radius + trim_m.length() + CLEARANCE_MARGIN_M <= s.clearance_m + 1e-5).then_some(CockpitLens {
        fov_rad: fov,
        near_m: near,
        near_corner_radius_m: radius,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnergyUnit {
    Litres,
    KWh,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnergyReadout {
    pub amount: f64,
    pub capacity: f64,
    pub unit: EnergyUnit,
}
impl EnergyReadout {
    pub fn fraction(self) -> f32 {
        (self.amount / self.capacity).clamp(0., 1.) as f32
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadReadout {
    pub gear: i8,
    pub target_gear: i8,
    pub rpm: f32,
    pub max_rpm: f32,
    pub load: f32,
    pub shifting: bool,
    pub shift_remaining_s: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlightMode {
    Ground,
    Taxi,
    Airborne,
    Hover,
    FlightRequested,
    Flight,
    ReturningToHover,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkMode {
    NotFitted,
    Off,
    Ready,
    WaitingForEnergy,
    FlightInhibited,
    Working,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CockpitSample {
    pub kind: VehicleKind,
    pub signed_speed_m_s: f64,
    pub speed_km_h: f64,
    /// Stable analogue gauge range across upgrades and hover/flight. Current
    /// movement cap is separate; never divide a flying ship by its hover cap.
    pub speed_scale_m_s: f64,
    pub mode_speed_cap_m_s: f64,
    pub road: Option<RoadReadout>,
    pub energy: Option<EnergyReadout>,
    pub altitude_m: Option<f64>,
    pub altitude_scale_m: Option<f64>,
    pub flight: FlightMode,
    pub work: WorkMode,
    pub steer: f32,
}
impl CockpitSample {
    /// `floor_radius_m` must come from the actual support query (see below),
    /// not camera altitude or cosmetic planet reference sphere in volume mode.
    /// Missing telemetry stays absent instead of pretending zero RPM/floor.
    pub fn from_vehicle(
        v: &Vehicle,
        values: &Balancing,
        road: &RoadGearboxes,
        research: Option<&ResearchState>,
        floor_radius_m: Option<f64>,
    ) -> Option<Self> {
        Self::from_vehicle_upgraded(v,values,road,research,floor_radius_m,None)
    }
    pub fn from_vehicle_upgraded(v:&Vehicle,values:&Balancing,road:&RoadGearboxes,research:Option<&ResearchState>,floor_radius_m:Option<f64>,parts:Option<&super::powertrain_parts::PowertrainState>)->Option<Self>{
        let s = values.fahrzeuge.get(v.kind.key())?;
        if !v.speed.is_finite()
            || !v.pos.is_finite()
            || v.pos.length() <= 0.
            || !v.energy.is_finite()
            || v.energy < 0.
            || !v.intent.steer.is_finite()
            || !s.tempo_m_pro_s.iter().all(|n| n.is_finite() && *n > 0.)
        {
            return None;
        }
        let factor=parts.map_or(Ok(1.),|p|p.drive_factor(v)).ok()?;
        let flight_cap=v.flight_speed_upgraded(values,parts).ok()?.filter(|n|n.is_finite()&&*n>0.);
        let current_cap = if v.kind == VehicleKind::Raumschiff && v.intent.fly {
            flight_cap?
        } else {
            v.max_speed_upgraded(values,parts).ok()?
        };
        let speed_scale = s
            .tempo_m_pro_s
            .iter()
            .map(|&base|base*factor)
            .chain(flight_cap)
            .fold(0., f64::max);
        if !(speed_scale.is_finite()
            && speed_scale > 0.
            && current_cap.is_finite()
            && current_cap > 0.)
        {
            return None;
        }
        let road = road
            .get(v.id)
            .zip(values.strassenantrieb.get(v.kind.key()))
            .and_then(|(r, p)| {
                if !(-1..=6).contains(&r.gear)
                    || !(-1..=6).contains(&r.target_gear)
                    || !r.rpm.is_finite()
                    || r.rpm < 0.
                    || !r.load.is_finite()
                    || !r.shift_remaining_s.is_finite()
                    || r.shift_remaining_s < 0.
                    || !p.max_rpm.is_finite()
                    || p.max_rpm <= 0.
                {
                    return None;
                }
                Some(RoadReadout {
                    gear: r.gear,
                    target_gear: r.target_gear,
                    rpm: r.rpm,
                    max_rpm: p.max_rpm as f32,
                    load: r.load.clamp(0., 1.),
                    shifting: r.shifting(),
                    shift_remaining_s: r.shift_remaining_s,
                })
            });
        let energy = if s.tank_l.is_some() || s.akku_kwh.is_some() {
            let capacity=v.capacity_upgraded(values,research,parts).ok()?;
            (capacity.is_finite() && capacity > 0.).then_some(EnergyReadout {
                amount: v.energy,
                capacity,
                unit: if s.tank_l.is_some() {
                    EnergyUnit::Litres
                } else {
                    EnergyUnit::KWh
                },
            })
        } else {
            None
        };
        let altitude_scale_m = s.flughoehe_m.filter(|n| n.is_finite() && *n > 0.);
        let altitude_m = altitude_scale_m.and_then(|_| {
            floor_radius_m
                .filter(|r| r.is_finite() && *r > 0.)
                .map(|r| (v.pos.length() - r).max(0.))
        });
        let flight = match (v.kind, v.intent.fly, v.flying) {
            (VehicleKind::Cessna, _, true) => FlightMode::Airborne,
            (VehicleKind::Cessna, _, false) => FlightMode::Taxi,
            (VehicleKind::Raumschiff, false, false) => FlightMode::Hover,
            (VehicleKind::Raumschiff, true, false) => FlightMode::FlightRequested,
            (VehicleKind::Raumschiff, true, true) => FlightMode::Flight,
            (VehicleKind::Raumschiff, false, true) => FlightMode::ReturningToHover,
            _ => FlightMode::Ground,
        };
        let work = if !v.kind.is_worker() {
            WorkMode::NotFitted
        } else if v.working {
            WorkMode::Working
        } else if !v.intent.work {
            WorkMode::Off
        } else if v.kind == VehicleKind::Raumschiff && (v.flying || v.intent.fly) {
            WorkMode::FlightInhibited
        } else if v.energy <= 0. {
            WorkMode::WaitingForEnergy
        } else {
            WorkMode::Ready
        };
        Some(Self {
            kind: v.kind,
            signed_speed_m_s: v.speed,
            speed_km_h: v.speed.abs() * 3.6,
            speed_scale_m_s: speed_scale,
            mode_speed_cap_m_s: current_cap,
            road,
            energy,
            altitude_m,
            altitude_scale_m,
            flight,
            work,
            steer: v.intent.steer.clamp(-1., 1.),
        })
    }
    pub fn has_gauge(&self, gauge: Gauge) -> bool {
        spec(self.kind).gauges.iter().any(|a| a.gauge == gauge)
    }
    pub fn gauge_ratio(&self, name: &str) -> Option<f32> {
        let gauge = Gauge::from_node(name)?;
        if !self.has_gauge(gauge) {
            return None;
        }
        let value = match gauge {
            Gauge::Speed => (self.signed_speed_m_s.abs() / self.speed_scale_m_s) as f32,
            Gauge::Rpm => {
                let r = self.road?;
                r.rpm / r.max_rpm
            }
            Gauge::Energy => self.energy?.fraction(),
            Gauge::Height => (self.altitude_m? / self.altitude_scale_m?) as f32,
            Gauge::Work => {
                if self.work == WorkMode::Working {
                    1.
                } else {
                    0.
                }
            }
        };
        value.is_finite().then_some(value.clamp(0., 1.))
    }
    pub fn gauge_rotation(&self, name: &str) -> Option<Quat> {
        self.gauge_ratio(name)
            .map(|ratio| Quat::from_rotation_z((0.5 - ratio) * 1.5 * std::f32::consts::PI))
    }
    pub fn control_rotation(&self) -> Quat {
        Quat::from_rotation_z(-self.steer * 1.05)
    }
}
/// Drop-in replacement for the existing cabin gauge/control branches. A
/// real gauge temporarily missing telemetry retains its last confirmed
/// orientation; it is not shown as a fictitious zero. Chassis, engine and
/// all other articulation remain with their current owner.
pub fn animate_joint(
    name: &str,
    transform: &mut Transform,
    sample: &CockpitSample,
    dt: f32,
) -> bool {
    let target = if name == "Joint_Control" {
        Some(sample.control_rotation())
    } else if let Some(g) = Gauge::from_node(name) {
        if !sample.has_gauge(g) {
            return false;
        }
        sample.gauge_rotation(name)
    } else {
        return false;
    };
    if let Some(target) = target {
        if dt.is_finite() && dt > 0. {
            let blend = 1. - (-14. * dt.min(0.25)).exp();
            transform.rotation = if transform.rotation.is_finite()
                && (transform.rotation.length_squared() - 1.).abs() < 0.01
            {
                transform.rotation.slerp(target, blend).normalize()
            } else {
                target
            };
        }
    }
    true
}

/// Same real support floor used by Cessna and ship movement. Only the two
/// actual aircraft height gauges ask for it; a missing volume support sample
/// stays missing. The legacy flat world retains its actual spherical floor.
pub fn sample_ground_radius(v: &Vehicle, grid: &PlanetGrid, ice: Option<&IceWorld>) -> Option<f64> {
    sample_ground_radius_with_station(v, grid, ice, None)
}
pub(crate) fn sample_ground_radius_with_station(
    v: &Vehicle,
    grid: &PlanetGrid,
    ice: Option<&IceWorld>,
    home: Option<&crate::game::home_base::HomeBase>,
) -> Option<f64> {
    if !matches!(v.kind, VehicleKind::Cessna | VehicleKind::Raumschiff) {
        return None;
    }
    match VolumeContact::new(grid, ice) {
        Some(contact) => station_flight_floor(&contact, home, v),
        None => Some(grid.radius()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::WorldSeed,
        game::home_base::HomeBase,
        planet::volume_round::VolumeRound,
        session::{
            Role, TICK_HZ,
            types::{DriveIntent, PlayerId, VehicleId},
        },
        vehicles::fleet::Driver,
    };
    fn values() -> Balancing {
        Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap()
    }
    fn vehicle(kind: VehicleKind) -> Vehicle {
        Vehicle {
            id: VehicleId(index(kind) as u32 + 10),
            kind,
            pos: DVec3::Y * 2000.,
            last_pos: DVec3::Y * 2000.,
            forward: DVec3::NEG_Z,
            speed: 0.,
            breite_stufe: 0,
            tempo_stufe: 0,
            driver: Some(Driver::Player(PlayerId::HOST)),
            intent: DriveIntent::default(),
            energy: 0.,
            working: false,
            flying: false,
        }
    }
    // These are inspection fixtures, not a loader or a new JSON dependency.
    // The full asset-byte FNV gate forces clearance remeasurement when even
    // one approved authored geometry changes rather than silently reusing a
    // stale certificate. All named anchors below are read from actual GLBs.
    const CLEARANCE_WITNESS: [[u64; 3]; 5] = [
        [0xad078f90ae94bf0d, 0x2db0af83aea7354f, 0xb4f4ec15fb36f8fb],
        [0x961b35156282d48f, 0x62ab53d932efa6ac, 0xe64228a16fcbe802],
        [0x681f5fe89d889094, 0x8f588f7b3ef36c16, 0x960cc4f926738dfd],
        [0x852b7b3098d02181, 0xda5d18537a8443b6, 0x8fd804ef60a85ca4],
        [0x541b034b5a5583fb, 0xea6a7ac843afc943, 0x77fd5995840fa057],
    ];
    fn fnv(b: &[u8]) -> u64 {
        b.iter().fold(0xcbf29ce484222325_u64, |h, &v| {
            (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
        })
    }
    fn json(b: &[u8]) -> &str {
        assert_eq!(&b[..4], b"glTF");
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()), 2);
        assert_eq!(&b[16..20], b"JSON");
        let n = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
        std::str::from_utf8(&b[20..20 + n]).unwrap()
    }
    fn node_translation(j: &str, name: &str) -> Vec3 {
        let token = format!(r#""name":"{name}""#);
        let (_, after) = j
            .split_once(&token)
            .unwrap_or_else(|| panic!("missing {name}"));
        let node = after.split_once('}').unwrap().0;
        let text = node
            .split_once(r#""translation":["#)
            .unwrap_or_else(|| panic!("missing translation {name}"))
            .1
            .split_once(']')
            .unwrap()
            .0;
        let xyz = text
            .split(',')
            .map(|x| x.parse::<f32>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(xyz.len(), 3);
        Vec3::new(xyz[0], xyz[1], xyz[2])
    }
    #[test]
    fn e134_actual_fifteen_glb_vetted_clearance_anchors_and_gauges() {
        for kind in ALL_COCKPITS {
            let s = spec(kind);
            for lod in 0..3 {
                let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join(format!("assets/models/e226/{}_lod{lod}.glb", s.model_stem));
                let bytes = std::fs::read(&path).unwrap();
                assert_eq!(
                    fnv(&bytes),
                    CLEARANCE_WITNESS[index(kind)][lod],
                    "{} changed; remeasure physical cockpit clearance",
                    path.display()
                );
                let j = json(&bytes);
                for (name, expected) in [
                    ("Camera", s.camera_m),
                    ("Seat_Driver", s.seat_m),
                    ("Joint_Control", s.control_m),
                    ("ControlGrip_L", s.grip_l_m),
                    ("ControlGrip_R", s.grip_r_m),
                ] {
                    assert!(
                        node_translation(j, name).distance(expected) < 1e-5,
                        "{kind:?} lod{lod} {name}"
                    );
                }
                for g in s.gauges {
                    assert!(node_translation(j, g.gauge.node()).distance(g.position_m) < 1e-5);
                }
                for g in [
                    Gauge::Speed,
                    Gauge::Rpm,
                    Gauge::Energy,
                    Gauge::Work,
                    Gauge::Height,
                ] {
                    assert_eq!(
                        j.contains(&format!(r#""name":"{}""#, g.node())),
                        s.gauges.iter().any(|a| a.gauge == g)
                    );
                }
                assert!(!j.contains(r#""name":"Mirror""#));
            }
            assert_eq!(s.rear_view, RearView::ExternalChaseOnly);
            assert!(s.camera_m.distance(s.seat_m) > 0.70 && s.camera_m.distance(s.seat_m) < 0.85);
            assert!(s.trim_limit_m.length() + CLEARANCE_MARGIN_M < s.clearance_m);
        }
    }
    #[test]
    fn e134_five_actual_pose_envelopes_bank_trim_lens_and_invalid_anchor() {
        let mut settings = CockpitSettings::default();
        for kind in ALL_COCKPITS {
            let s = spec(kind);
            for trim in [Vec3::splat(-1.), Vec3::splat(1.), Vec3::ZERO] {
                assert!(settings.set_trim_m(kind, trim));
                let actual = settings.trim(kind);
                assert!(actual.abs().cmple(s.trim_limit_m).all());
                let q = if kind == VehicleKind::Cessna {
                    Quat::from_rotation_x(0.20) * Quat::from_rotation_z(-0.45)
                } else if matches!(kind, VehicleKind::GKlasse | VehicleKind::Unimog) {
                    Quat::from_rotation_z(0.013) * Quat::from_rotation_x(-0.014)
                } else {
                    Quat::IDENTITY
                };
                for (yaw, pitch) in [(0., -0.32), (1.45, 0.65), (-1.45, -1.)] {
                    let pose =
                        resolved_pose(kind, q * s.camera_m, q, yaw, pitch, &settings).unwrap();
                    assert!(
                        (q.inverse() * pose.body_position - s.camera_m).distance(actual) < 1e-5
                    );
                    assert!(
                        pose.body_rotation.is_finite()
                            && (pose.body_rotation.length_squared() - 1.).abs() < 1e-5
                    );
                    for aspect in [9. / 16., 4. / 3., 16. / 9., 21. / 9., 32. / 9., 8.] {
                        for f in [50., 75., 105.] {
                            let l = lens(kind, f, aspect, pose.trim_m).unwrap();
                            assert!(
                                l.near_m >= CABIN_MIN_NEAR_M
                                    && l.fov_rad.to_degrees() >= 49.99
                                    && l.fov_rad.to_degrees() <= s.max_fov_deg + 0.001
                            );
                            assert!(
                                l.near_corner_radius_m + actual.length() + CLEARANCE_MARGIN_M
                                    <= s.clearance_m + 1e-5
                            );
                        }
                    }
                }
            }
            settings.reset_trim(kind);
            assert_eq!(settings.trim(kind), Vec3::ZERO);
            assert!(resolved_pose(kind, s.seat_m, Quat::IDENTITY, 0., 0., &settings).is_none());
            assert!(
                resolved_pose(
                    kind,
                    s.camera_m + Vec3::X * 0.15,
                    Quat::IDENTITY,
                    0.,
                    0.,
                    &settings
                )
                .is_none()
            );
            assert!(!settings.set_trim_m(kind, Vec3::NAN));
            assert!(!settings.set_fov_deg(kind, Some(f32::NAN)));
            assert!(lens(kind, 75., f32::NAN, Vec3::ZERO).is_none());
            settings.set_fov_deg(kind, Some(68.));
            assert_eq!(settings.requested_fov_deg(kind, 90.), 68.);
            settings.set_fov_deg(kind, None);
            assert_eq!(settings.requested_fov_deg(kind, 90.), 90.);
        }
    }
    #[test]
    fn e134_comfort_resting_tilt_retains_all_five_real_model_clearance_envelopes() {
        for kind in ALL_COCKPITS {
            let spec = spec(kind);
            let mut c = CockpitSettings::default();
            // Deliberately request every positive/negative cap and both sides of
            // the actual pitch limit. The earlier complete FNV/triangle witness
            // fixes the physically available eye sphere for these fifteen GLBs.
            for trim in [-spec.trim_limit_m, spec.trim_limit_m] {
                assert!(c.set_trim_m(kind, trim));
                let q = if kind == VehicleKind::Cessna {
                    Quat::from_rotation_x(0.20) * Quat::from_rotation_z(-0.45)
                } else {
                    Quat::IDENTITY
                };
                for requested in [-90., 90., 0.] {
                    assert!(c.set_pitch_trim_deg(kind, requested));
                    let bias = requested.clamp(-PITCH_TRIM_LIMIT_DEG, PITCH_TRIM_LIMIT_DEG);
                    assert_eq!(c.pitch_trim_deg(kind), bias);
                    for (yaw, pitch) in [(0.5_f64, -0.32_f64), (1.45, 0.65), (-1.45, -1.)] {
                        let pose =
                            resolved_pose(kind, q * spec.camera_m, q, yaw, pitch, &c).unwrap();
                        assert!(
                            (q.inverse() * pose.body_position - spec.camera_m).distance(trim)
                                < 1e-5
                        );
                        let final_pitch = (pitch + f64::from(bias.to_radians())).clamp(-1., 0.65);
                        let expected = q
                            * Quat::from_rotation_y(-yaw as f32)
                            * Quat::from_rotation_x(final_pitch as f32);
                        assert!(pose.body_rotation.dot(expected).abs() > 1. - 1e-6);
                        for aspect in [16. / 9., 32. / 9., 8.] {
                            let lens = lens(kind, 105., aspect, pose.trim_m).unwrap();
                            assert!(
                                lens.near_corner_radius_m + trim.length() + CLEARANCE_MARGIN_M
                                    <= spec.clearance_m + 1e-5
                            );
                            assert!(lens.near_m >= CABIN_MIN_NEAR_M);
                        }
                    }
                }
            }
            assert!(!c.set_pitch_trim_deg(kind, f32::NAN));
            c.reset(kind);
            assert!(c.is_default(kind));
        }
    }
    #[test]
    fn e134_confirmed_road_gears_shift_reverse_and_actual_rpm_needles() {
        let b = values();
        let dt = 1. / TICK_HZ;
        for kind in [VehicleKind::GKlasse, VehicleKind::Unimog] {
            let mut v = vehicle(kind);
            let mut road = RoadGearboxes::default();
            v.energy = v.capacity(&b);
            let blank = CockpitSample::from_vehicle(&v, &b, &road, None, None).unwrap();
            assert!(blank.road.is_none() && blank.gauge_ratio("Joint_Gauge_Load").is_none());
            let mut shifted = false;
            v.intent.throttle = 1.;
            for _ in 0..(TICK_HZ * 150.) as usize {
                let (next, _, _) = road.step(&v, &b, dt);
                v.speed = next;
                let sample = CockpitSample::from_vehicle(&v, &b, &road, None, None).unwrap();
                let confirmed = *road.get(v.id).unwrap();
                let r = sample.road.unwrap();
                assert_eq!(
                    (r.gear, r.target_gear, r.rpm, r.shifting),
                    (
                        confirmed.gear,
                        confirmed.target_gear,
                        confirmed.rpm,
                        confirmed.shifting()
                    )
                );
                assert_eq!(sample.signed_speed_m_s, v.speed);
                assert_eq!(
                    sample.gauge_ratio("Joint_Gauge_Load"),
                    Some((confirmed.rpm / r.max_rpm).clamp(0., 1.))
                );
                shifted |= r.shifting;
                if r.gear == 6 && !r.shifting {
                    break;
                }
            }
            assert!(
                shifted && road.get(v.id).unwrap().gear >= 2,
                "actual gearbox never changed gear: {kind:?}"
            );
            v.intent.throttle = -1.;
            for _ in 0..(TICK_HZ * 60.) as usize {
                let (next, _, _) = road.step(&v, &b, dt);
                v.speed = next;
                if v.speed < -0.5 && road.get(v.id).unwrap().gear == -1 {
                    break;
                }
            }
            let actual = CockpitSample::from_vehicle(&v, &b, &road, None, None).unwrap();
            assert!(actual.signed_speed_m_s < -0.5);
            assert_eq!(actual.road.unwrap().gear, -1);
            assert!(
                actual.speed_km_h > 0. && actual.gauge_ratio("Joint_Gauge_Speed").unwrap() > 0.
            );
        }
    }
    #[test]
    fn e134_actual_seed42_support_height_and_confirmed_worker_flight_modes() {
        let (b, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &b.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &b.homebase);
        let volume = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let dir = volume.relief.start_direction();
        let mut ice = IceWorld::new(&grid, profile.abschluss_prozent);
        ice.install_volume(volume);
        let road = RoadGearboxes::default();
        for kind in ALL_COCKPITS {
            let mut v = vehicle(kind);
            v.pos = dir * grid.radius();
            v.forward = dir.any_orthonormal_vector();
            v.energy = v.capacity(&b) * 0.4;
            let floor = sample_ground_radius(&v, &grid, Some(&ice));
            if let Some(floor) = floor {
                v.pos = dir * floor;
            }
            let base = CockpitSample::from_vehicle(&v, &b, &road, None, floor).unwrap();
            assert_eq!(base.speed_km_h, 0.);
            assert_eq!(base.gauge_ratio("Joint_Gauge_Speed"), Some(0.));
            if kind.is_worker() {
                assert_eq!(base.work, WorkMode::Off);
                v.intent.work = true;
                v.working = true;
                let now = CockpitSample::from_vehicle(&v, &b, &road, None, floor).unwrap();
                assert_eq!(now.work, WorkMode::Working);
                assert_eq!(now.energy.unwrap().fraction(), 0.4);
            }
            if matches!(kind, VehicleKind::Cessna | VehicleKind::Raumschiff) {
                let ground = floor.expect("actual seed42 start support floor");
                let h = v.settings(&b).flughoehe_m.unwrap() * 0.5;
                v.pos = dir * (ground + h);
                v.flying = true;
                v.working = false;
                if kind == VehicleKind::Raumschiff {
                    v.intent.fly = true;
                    v.speed = v.settings(&b).flugtempo_m_pro_s.unwrap() * 0.5;
                } else {
                    v.speed = v.max_speed(&b) * 0.75;
                }
                let fly = CockpitSample::from_vehicle(&v, &b, &road, None, Some(ground)).unwrap();
                assert!((fly.altitude_m.unwrap() - h).abs() < 1e-7);
                assert!((fly.gauge_ratio("Joint_Gauge_Height").unwrap() - 0.5).abs() < 1e-6);
                assert!(fly.road.is_none());
                if kind == VehicleKind::Raumschiff {
                    assert_eq!(fly.flight, FlightMode::Flight);
                    assert_eq!(fly.work, WorkMode::FlightInhibited);
                    assert_eq!(
                        fly.mode_speed_cap_m_s,
                        v.settings(&b).flugtempo_m_pro_s.unwrap()
                    );
                    v.intent.fly = false;
                    let descending =
                        CockpitSample::from_vehicle(&v, &b, &road, None, Some(ground)).unwrap();
                    assert_eq!(descending.flight, FlightMode::ReturningToHover);
                    assert_eq!(descending.speed_scale_m_s, fly.speed_scale_m_s);
                } else {
                    assert_eq!(fly.flight, FlightMode::Airborne);
                }
                v.flying = false;
                v.pos = dir * ground;
                let land = CockpitSample::from_vehicle(&v, &b, &road, None, Some(ground)).unwrap();
                assert_eq!(land.gauge_ratio("Joint_Gauge_Height"), Some(0.));
                assert_eq!(
                    land.flight,
                    if kind == VehicleKind::Cessna {
                        FlightMode::Taxi
                    } else {
                        FlightMode::Hover
                    }
                );
                assert!(
                    CockpitSample::from_vehicle(&v, &b, &road, None, None)
                        .unwrap()
                        .gauge_ratio("Joint_Gauge_Height")
                        .is_none()
                );
            } else {
                assert!(base.altitude_m.is_none());
            }
        }
    }
    #[test]
    fn e134_real_keyboard_and_pad_axis_drive_same_steering_pose() {
        use crate::{
            input::{
                gamepad::{ControllerFrame, producer_fixture as f},
                movement_axes,
            },
            preferences::WalkLayout,
        };
        use bevy::input::gamepad::GamepadAxis;
        let b = values();
        let road = RoadGearboxes::default();
        let settings = CockpitSettings::default();
        for kind in ALL_COCKPITS {
            let mut a = f::app(Role::Host);
            let id = VehicleId(7);
            f::vehicle(&mut a, id, kind, true);
            let pad = f::connect(&mut a);
            f::axis(&mut a, pad, GamepadAxis::LeftStickX, 1.0);
            f::axis(&mut a, pad, GamepadAxis::RightStickX, 1.0);
            let frame = a.world().resource::<ControllerFrame>();
            assert!(frame.current_for(PlayerId::HOST, 7) && frame.vehicle_context(id, kind));
            let mut keys = ButtonInput::<KeyCode>::default();
            keys.press(KeyCode::KeyD);
            let keyboard = movement_axes(&keys, WalkLayout::Wasd);
            let analog = frame.choose_move(Vec2::ZERO);
            assert!((keyboard.x - analog.x).abs() < 1e-6 && keyboard.x > 0.9);
            let mut vk = vehicle(kind);
            vk.intent.steer = keyboard.x;
            let mut vp = vk.clone();
            vp.intent.steer = analog.x;
            let k = CockpitSample::from_vehicle(&vk, &b, &road, None, None).unwrap();
            let p = CockpitSample::from_vehicle(&vp, &b, &road, None, None).unwrap();
            assert_eq!(k.control_rotation(), p.control_rotation());
            // The producer turns actual pad angular rate into the same
            // local pixel delta a mouse can supply. Both paths apply the
            // cockpit look gain once, not twice or pseudo-key events.
            let rate = 0.002;
            let dt = 0.05;
            let pad_delta = frame.look_pixels(dt, rate).as_dvec2();
            let mouse_delta = bevy::math::DVec2::new(2. * f64::from(dt) / rate, 0.);
            let ka = adjust_look(kind, &settings, 0., 0., mouse_delta, rate);
            let pa = adjust_look(kind, &settings, 0., 0., pad_delta, rate);
            assert!((ka.0 - pa.0).abs() < 1e-6 && (ka.1 - pa.1).abs() < 1e-6 && pa.0 > 0.09);
        }
    }
}
