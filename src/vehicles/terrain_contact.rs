//! E109: bounded, deterministic contact in the authoritative volume world.
//! Legacy surface-mode kinematics remain unchanged. The existing mover first
//! proposes its pose; this module accepts only the traversable part of it.
use crate::{
    balancing::strata::WorldProfile,
    planet::{grid::PlanetGrid, ice::IceWorld, volume_round::VolumeRound},
    vehicles::fleet::{Vehicle, VehicleKind},
};
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Actual model contact points, x=-left/+right, z=positive forward. Values
/// are frozen from balancing.toml with all other generation/equipment rules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactSpec {
    pub aufstand_m: Vec<[f64; 2]>,
    pub stufe_m: f64,
    pub neigung_grad: f64,
    pub unebenheit_m: f64,
    pub waten_m: f64,
    pub schwebend: bool,
    pub abstand_m: f64,
    /// Baseline model scale; wheels of upgraded robot visual scale with
    /// configurable width, vehicle wheelbase does not scale with burner width.
    pub modell_breite_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainContactSettings {
    pub absinken_m_pro_s: f64,
    pub umweg_m: f64,
    pub leitungsauflager_m: f64,
    pub fahrzeuge: BTreeMap<String, ContactSpec>,
    pub roboter: BTreeMap<String, ContactSpec>,
    pub fundamente: BTreeMap<String, ContactSpec>,
}

impl ContactSpec {
    fn validate(&self, key: &str) -> Result<(), String> {
        let values = [
            self.stufe_m,
            self.unebenheit_m,
            self.waten_m,
            self.abstand_m,
            self.modell_breite_m,
        ];
        if values.iter().any(|v| !v.is_finite() || *v < 0.0)
            || self.stufe_m <= 0.0
            || self.unebenheit_m <= 0.0
            || self.modell_breite_m <= 0.0
            || !self.neigung_grad.is_finite()
            || !(0.0..89.0).contains(&self.neigung_grad)
            || self.neigung_grad <= 0.0
        {
            return Err(format!(
                "{key}: ungültige Stufen-, Neigungs-, Aufstands- oder Wassergrenze"
            ));
        }
        if !(3..=16).contains(&self.aufstand_m.len())
            || self
                .aufstand_m
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || v.abs() > 100.0)
        {
            return Err(format!("{key}: 3–16 endliche Aufstandspunkte erforderlich"));
        }
        let [a, b] = point_spread(&self.aufstand_m);
        if a * b <= 1e-12 || plane_determinant(&self.aufstand_m) <= 1e-12 {
            return Err(format!(
                "{key}: Aufstandspunkte bilden keine tragende Fläche"
            ));
        }
        Ok(())
    }
    pub fn scaled(&self, actual_width: f64) -> Self {
        let mut out = self.clone();
        let scale = actual_width / self.modell_breite_m;
        for p in &mut out.aufstand_m {
            p[0] *= scale;
            p[1] *= scale;
        }
        out
    }
    pub fn half_extent(&self) -> f64 {
        self.aufstand_m
            .iter()
            .map(|p| p[0].hypot(p[1]))
            .fold(0., f64::max)
    }
}
fn point_spread(points: &[[f64; 2]]) -> [f64; 2] {
    std::array::from_fn(|i| {
        points
            .iter()
            .map(|p| p[i])
            .fold(f64::NEG_INFINITY, f64::max)
            - points.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min)
    })
}
fn plane_determinant(points: &[[f64; 2]]) -> f64 {
    let n = points.len() as f64;
    let mx = points.iter().map(|p| p[0]).sum::<f64>() / n;
    let mz = points.iter().map(|p| p[1]).sum::<f64>() / n;
    let (a, b, c) = points.iter().fold((0., 0., 0.), |(a, b, c), p| {
        let x = p[0] - mx;
        let z = p[1] - mz;
        (a + x * x, b + x * z, c + z * z)
    });
    a * c - b * b
}
impl TerrainContactSettings {
    pub fn validate(&self) -> Result<(), String> {
        for (key, value) in [
            ("absinken_m_pro_s", self.absinken_m_pro_s),
            ("umweg_m", self.umweg_m),
            ("leitungsauflager_m", self.leitungsauflager_m),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(format!("{key}: muss endlich und positiv sein"));
            }
        }
        for (group, map, keys) in [
            (
                "fahrzeuge",
                &self.fahrzeuge,
                &["g_klasse", "unimog", "cessna", "hovercraft", "raumschiff"][..],
            ),
            (
                "roboter",
                &self.roboter,
                &["kleiner_roboter", "grosser_roboter"][..],
            ),
            (
                "fundamente",
                &self.fundamente,
                &["gasanschluss", "pipeline", "speicher", "solarzelle"][..],
            ),
        ] {
            if map.len() != keys.len() || keys.iter().any(|key| !map.contains_key(*key)) {
                return Err(format!(
                    "{group}: genau die existierenden Katalog-IDs konfigurieren"
                ));
            }
            for (key, spec) in map {
                spec.validate(&format!("{group}.{key}"))?;
            }
        }
        Ok(())
    }
    pub fn vehicle(&self, kind: VehicleKind) -> &ContactSpec {
        &self.fahrzeuge[kind.key()]
    }
    pub fn robot(&self, key: &str, width: f64) -> Option<ContactSpec> {
        self.roboter.get(key).map(|p| p.scaled(width))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GroundSample {
    pub terrain_radius_m: f64,
    pub water_radius_m: Option<f64>,
    pub cleared: bool,
}
impl GroundSample {
    fn valid(self) -> bool {
        self.terrain_radius_m.is_finite()
            && self.terrain_radius_m > 0.0
            && self
                .water_radius_m
                .is_none_or(|r| r.is_finite() && r >= self.terrain_radius_m)
    }
    fn water_depth(self) -> f64 {
        self.water_radius_m
            .map_or(0.0, |r| r - self.terrain_radius_m)
    }
    fn radius(self, float: bool) -> f64 {
        if float {
            self.water_radius_m.unwrap_or(self.terrain_radius_m)
        } else {
            self.terrain_radius_m
        }
    }
}

/// Finite ground/sea support samples independent of camera or mesh LOD.
pub trait ContactSurface {
    fn reference_radius_m(&self) -> f64;
    fn sample_step_m(&self) -> f64;
    fn sample(&self, dir: DVec3) -> Option<GroundSample>;
}
/// Existing volume contract, with cheap outer-radius query in the dry hot
/// path; the E108 hydrology predicate is the only water decision.
pub struct VolumeContact<'a> {
    pub grid: &'a PlanetGrid,
    pub volume: &'a VolumeRound,
}
impl<'a> VolumeContact<'a> {
    pub fn new(grid: &'a PlanetGrid, ice: Option<&'a IceWorld>) -> Option<Self> {
        Some(Self {
            grid,
            volume: ice?.volume()?,
        })
    }
    pub fn profile(&self) -> &WorldProfile {
        &self.volume.profile
    }
}
impl ContactSurface for VolumeContact<'_> {
    fn reference_radius_m(&self) -> f64 {
        self.grid.radius()
    }
    fn sample_step_m(&self) -> f64 {
        crate::planet::patch::CELL_M * 0.49
    }
    fn sample(&self, dir: DVec3) -> Option<GroundSample> {
        let dir = dir.try_normalize()?;
        let outer = self.volume.outer_radius(self.grid, dir)?;
        let sea = self.grid.radius() + self.volume.profile.strata.relief.kueste_hoehe_m;
        // E108 water exists only on actually cleared bed; no inferred water
        // under remaining ice, including cases with low ice surface.
        if outer < sea {
            let surface = self.volume.sample(self.grid, dir).ok()?;
            let water = crate::planet::coast::water_sample(
                &self.volume.profile,
                self.volume.relief.start_direction(),
                dir,
                &surface,
            );
            Some(GroundSample {
                terrain_radius_m: outer,
                water_radius_m: water.map(|s| s.water_radius_m),
                cleared: surface.remaining_m <= 0.0,
            })
        } else {
            let bed = self.volume.relief.ground_radius(dir)?;
            Some(GroundSample {
                terrain_radius_m: outer,
                water_radius_m: None,
                cleared: (outer - bed).abs() < 0.0001,
            })
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BlockReason {
    Invalid,
    Step,
    Slope,
    Rough,
    Water,
    Settling,
}
#[derive(Clone, Copy, Debug)]
pub struct ContactFrame {
    pub radius_m: f64,
    pub normal: DVec3,
    pub slope_deg: f64,
    pub roughness_m: f64,
    pub water_depth_m: f64,
    pub all_cleared: bool,
}
impl ContactFrame {
    pub fn obstruction(self, spec: &ContactSpec) -> Option<BlockReason> {
        if !spec.schwebend && self.water_depth_m > spec.waten_m {
            return Some(BlockReason::Water);
        }
        if self.slope_deg > spec.neigung_grad {
            return Some(BlockReason::Slope);
        }
        if self.roughness_m > spec.unebenheit_m {
            return Some(BlockReason::Rough);
        }
        None
    }
    fn violation(self, spec: &ContactSpec) -> f64 {
        let water = if spec.schwebend {
            0.0
        } else {
            (self.water_depth_m - spec.waten_m).max(0.0)
        };
        (self.slope_deg / spec.neigung_grad - 1.0).max(0.0)
            + (self.roughness_m / spec.unebenheit_m - 1.0).max(0.0)
            + water
    }
}

fn tangent(direction: DVec3, wish: DVec3) -> Option<DVec3> {
    (wish - direction * wish.dot(direction)).try_normalize()
}
fn arc(a: DVec3, b: DVec3, r: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * r
}

/// Fit support plane to the model's real load points, including a central
/// clearance sample. Placing the plane at its highest sampled residual
/// ensures no sampled contact penetrates ice. The local normal is derived
/// from the same authoritative heights, never from triangles.
pub fn support_frame(
    surface: &impl ContactSurface,
    spec: &ContactSpec,
    direction: DVec3,
    forward: DVec3,
) -> Option<ContactFrame> {
    support_frame_mode(surface, spec, direction, forward, spec.schwebend)
}
fn support_frame_mode(
    surface: &impl ContactSurface,
    spec: &ContactSpec,
    direction: DVec3,
    forward: DVec3,
    floating: bool,
) -> Option<ContactFrame> {
    let up = direction.try_normalize()?;
    let forward = tangent(up, forward)?;
    let right = forward.cross(up);
    let r = surface.reference_radius_m();
    if !r.is_finite() || r <= 0.0 || spec.aufstand_m.len() < 3 {
        return None;
    }
    let center = surface.sample(up)?;
    if !center.valid() {
        return None;
    }
    let mut heights = [0.0; 16];
    let mut cleared = center.cleared;
    let mut water = center.water_depth();
    let base = center.radius(floating);
    if spec.aufstand_m.len() > heights.len() {
        return None;
    }
    let n = spec.aufstand_m.len();
    let mut mx = 0.;
    let mut mz = 0.;
    let mut mh = 0.;
    for (i, p) in spec.aufstand_m.iter().enumerate() {
        let dir = (up * r + right * p[0] + forward * p[1]).try_normalize()?;
        let sample = surface.sample(dir)?;
        if !sample.valid() {
            return None;
        }
        let h = sample.radius(floating) - base;
        heights[i] = h;
        mx += p[0];
        mz += p[1];
        mh += h;
        water = water.max(sample.water_depth());
        cleared &= sample.cleared;
    }
    let count = n as f64;
    mx /= count;
    mz /= count;
    mh /= count;
    let (mut xx, mut xz, mut zz, mut xh, mut zh) = (0., 0., 0., 0., 0.);
    for (p, h) in spec.aufstand_m.iter().zip(heights) {
        let x = p[0] - mx;
        let z = p[1] - mz;
        let y = h - mh;
        xx += x * x;
        xz += x * z;
        zz += z * z;
        xh += x * y;
        zh += z * y;
    }
    let determinant = xx * zz - xz * xz;
    if !determinant.is_finite() || determinant <= 1e-12 {
        return None;
    }
    let gx = (xh * zz - zh * xz) / determinant;
    let gz = (zh * xx - xh * xz) / determinant;
    let intercept = mh - gx * mx - gz * mz;
    let mut min_residual = -intercept;
    let mut max_residual = -intercept;
    let mut absolute_top = 0.0f64;
    for (p, h) in spec.aufstand_m.iter().zip(heights) {
        let residual = h - intercept - gx * p[0] - gz * p[1];
        min_residual = min_residual.min(residual);
        max_residual = max_residual.max(residual);
        absolute_top = absolute_top.max(h);
    }
    let slope = gx.hypot(gz).atan().to_degrees();
    let normal = if floating {
        up
    } else {
        (up - right * gx - forward * gz).try_normalize()?
    };
    let radius_m = base
        + if floating {
            absolute_top
        } else {
            intercept + max_residual
        };
    let roughness = max_residual - min_residual;
    if !radius_m.is_finite() || radius_m <= 0.0 || !slope.is_finite() || !roughness.is_finite() {
        return None;
    }
    Some(ContactFrame {
        radius_m,
        normal,
        slope_deg: slope,
        roughness_m: roughness,
        water_depth_m: water,
        all_cleared: cleared,
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Traversal {
    pub pos: DVec3,
    pub forward: DVec3,
    pub normal: DVec3,
    pub fraction: f64,
    pub blocked: Option<BlockReason>,
    pub supported: bool,
}
const MAX_STEPS: usize = 8192; // numerical safety bound, not gameplay range/button
const EPS: f64 = 1e-7;
fn stopped(pos: DVec3, forward: DVec3, reason: BlockReason) -> Traversal {
    Traversal {
        pos,
        forward,
        normal: pos.normalize_or(DVec3::Y),
        fraction: 0.,
        blocked: Some(reason),
        supported: false,
    }
}
fn lerp_direction(a: DVec3, b: DVec3, t: f64) -> DVec3 {
    a.lerp(b, t).normalize_or(a)
}

/// Ground/hover move is a short swept path, with sampling at authoritative
/// gameplay resolution. No destination-only tunnel or hidden extra lane.
/// In-place rotation is swept across the load-point extent as well.
pub fn traverse_ground(
    surface: &impl ContactSurface,
    spec: &ContactSpec,
    before: DVec3,
    old_forward: DVec3,
    wanted: DVec3,
    wanted_forward: DVec3,
    dt: f64,
    settle_m_s: f64,
) -> Traversal {
    let (Some(a), Some(b)) = (before.try_normalize(), wanted.try_normalize()) else {
        return stopped(before, old_forward, BlockReason::Invalid);
    };
    let r = surface.reference_radius_m();
    let step = surface.sample_step_m();
    if !dt.is_finite() || dt <= 0.0 || !step.is_finite() || step <= 0.0 {
        return stopped(before, old_forward, BlockReason::Invalid);
    }
    let Some(mut old) = support_frame(surface, spec, a, old_forward) else {
        return stopped(before, old_forward, BlockReason::Invalid);
    };
    let target_radius = old.radius_m + spec.abstand_m;
    // Partner's excavation under a parked vehicle is a genuine descent,
    // never a horizontal teleport. During settling it cannot emit work.
    let gap = before.length() - target_radius;
    if gap.abs() > spec.stufe_m {
        let y = if gap > 0.0 {
            (before.length() - settle_m_s * dt).max(target_radius)
        } else {
            target_radius
        };
        return Traversal {
            pos: a * y,
            forward: old_forward,
            normal: old.normal,
            fraction: 0.0,
            blocked: Some(BlockReason::Settling),
            supported: (y - target_radius).abs() <= EPS && old.obstruction(spec).is_none(),
        };
    }
    let length = arc(a, b, r);
    let yaw = old_forward.angle_between(wanted_forward).abs() * spec.half_extent();
    let count = ((length.max(yaw) / step).ceil().max(1.0)) as usize;
    if count > MAX_STEPS {
        return stopped(before, old_forward, BlockReason::Invalid);
    }
    let mut result = Traversal {
        pos: a * target_radius,
        forward: old_forward,
        normal: old.normal,
        fraction: 0.,
        blocked: None,
        supported: old.obstruction(spec).is_none(),
    };
    for i in 1..=count {
        let t = i as f64 / count as f64;
        let dir = lerp_direction(a, b, t);
        let Some(heading) = tangent(dir, old_forward.lerp(wanted_forward, t)) else {
            result.blocked = Some(BlockReason::Invalid);
            break;
        };
        let Some(frame) = support_frame(surface, spec, dir, heading) else {
            result.blocked = Some(BlockReason::Invalid);
            break;
        };
        // A trapped machine may reverse towards improving support, but cannot
        // enter a new hazard or deepen its existing violation.
        if let Some(reason) = frame.obstruction(spec) {
            if old.obstruction(spec).is_none() || frame.violation(spec) >= old.violation(spec) - EPS
            {
                result.blocked = Some(reason);
                break;
            }
        }
        if (frame.radius_m - old.radius_m).abs() > spec.stufe_m {
            result.blocked = Some(BlockReason::Step);
            break;
        }
        old = frame;
        result = Traversal {
            pos: dir * (frame.radius_m + spec.abstand_m),
            forward: heading,
            normal: frame.normal,
            fraction: t,
            blocked: None,
            supported: frame.obstruction(spec).is_none(),
        };
    }
    if result.fraction < 1.0 && result.blocked.is_none() {
        result.blocked = Some(BlockReason::Invalid);
    }
    result
}

/// Apply the accepted portion to the authoritative actual vehicle. Legacy
/// movement calls this only when a VolumeContact was constructed.
pub fn constrain_ground(
    contact: &VolumeContact<'_>,
    before: &Vehicle,
    vehicle: &mut Vehicle,
    dt: f64,
) -> Traversal {
    let settings = &contact.profile().strata.fahrwerk;
    let spec = settings.vehicle(vehicle.kind);
    let result = traverse_ground(
        contact,
        spec,
        before.pos,
        before.forward,
        vehicle.pos,
        vehicle.forward,
        dt,
        settings.absinken_m_pro_s,
    );
    vehicle.pos = result.pos;
    vehicle.forward = result.forward;
    if result.blocked.is_some() || !result.supported {
        vehicle.speed = 0.;
        vehicle.working = false;
    }
    result
}

/// Actual valid resting support; work/supply must not treat a settling or
/// embedded body as a fully supported machine.
pub fn work_ready(contact: &VolumeContact<'_>, vehicle: &Vehicle) -> bool {
    let spec = contact.profile().strata.fahrwerk.vehicle(vehicle.kind);
    support_frame(contact, spec, vehicle.pos, vehicle.forward).is_some_and(|frame| {
        frame.obstruction(spec).is_none()
            && (vehicle.pos.length() - (frame.radius_m + spec.abstand_m)).abs() <= 1e-4
    })
}

/// Maximum actual terrain or sea level under the aircraft/hover footprint,
/// suitable for comparing absolute airborne altitude without claiming a safe landing.
pub fn flight_floor(
    surface: &impl ContactSurface,
    spec: &ContactSpec,
    direction: DVec3,
    forward: DVec3,
) -> Option<f64> {
    support_frame_mode(surface, spec, direction, forward, true).map(|f| f.radius_m)
}

/// Airborne proposal checked along the complete finite path. A safe intended
/// landing is allowed only on a dry/within-ford, gentle, supported footprint;
/// terrain rises are not silently teleported through or used to create heat.
pub fn constrain_flight(
    contact: &VolumeContact<'_>,
    before: &Vehicle,
    vehicle: &mut Vehicle,
    landing: bool,
) -> bool {
    let spec = contact.profile().strata.fahrwerk.vehicle(vehicle.kind);
    let (Some(a), Some(b)) = (before.pos.try_normalize(), vehicle.pos.try_normalize()) else {
        *vehicle = before.clone();
        vehicle.speed = 0.;
        return false;
    };
    let count = (arc(a, b, contact.reference_radius_m()) / contact.sample_step_m())
        .ceil()
        .max(1.) as usize;
    if count > MAX_STEPS {
        *vehicle = before.clone();
        vehicle.speed = 0.;
        return false;
    }
    let mut last_pos = before.pos;
    let mut last_heading = before.forward;
    for i in 1..=count {
        let t = i as f64 / count as f64;
        let dir = lerp_direction(a, b, t);
        let Some(heading) = tangent(dir, before.forward.lerp(vehicle.forward, t)) else {
            break;
        };
        let Some(floor) = flight_floor(contact, spec, dir, heading) else {
            break;
        };
        let altitude = before.pos.length() + (vehicle.pos.length() - before.pos.length()) * t;
        if altitude < floor + spec.abstand_m - EPS {
            if landing && !spec.schwebend && vehicle.pos.length() <= before.pos.length() {
                if let Some(frame) = support_frame(contact, spec, dir, heading)
                    .filter(|frame| frame.obstruction(spec).is_none())
                {
                    vehicle.pos = dir * (frame.radius_m + spec.abstand_m);
                    vehicle.forward = heading;
                    vehicle.flying = false;
                    return true;
                }
            }
            break;
        }
        last_pos = dir * altitude;
        last_heading = heading;
        if i == count {
            vehicle.pos = last_pos;
            vehicle.forward = last_heading;
            if vehicle.kind == VehicleKind::Cessna {
                // A former sphere-relative landing request over a lower valley
                // must not label a still-airborne plane landed.
                let landed = landing
                    && support_frame(contact, spec, dir, heading).is_some_and(|frame| {
                        frame.obstruction(spec).is_none()
                            && (altitude - (frame.radius_m + spec.abstand_m)).abs() <= 1e-4
                    });
                vehicle.flying = !landed;
            }
            return true;
        }
    }
    vehicle.pos = last_pos;
    vehicle.forward = last_heading;
    vehicle.speed = 0.;
    vehicle.working = false;
    vehicle.flying = before.flying;
    false
}

/// Small deterministic bypass following local support. This isn't teleportation:
/// route pilots must physically reach the selected point with work off. Called
/// only after a blocked real move, not for every terrain cell each tick.
/// A low-speed start or pending gear change is not a terrain collision.
/// Read-only probe of the actual road kinematics in the requested direction;
/// ordinary starts continue when the swept footprint is clear. Settling and
/// invalid samples are handled by ordinary stopping/retry rather than an
/// unproved emergency reverse.
pub(crate) fn road_command_blocked(contact: &VolumeContact<'_>, vehicle: &Vehicle) -> bool {
    let candidate =
        crate::vehicles::drive::probe_road_motion(vehicle, contact.reference_radius_m());
    let settings = &contact.profile().strata.fahrwerk;
    let result = traverse_ground(
        contact,
        settings.vehicle(vehicle.kind),
        vehicle.pos,
        vehicle.forward,
        candidate.pos,
        candidate.forward,
        0.25,
        settings.absinken_m_pro_s,
    );
    matches!(
        result.blocked,
        Some(BlockReason::Step | BlockReason::Slope | BlockReason::Rough | BlockReason::Water)
    )
}

/// A road vehicle cannot instantaneously turn into a geometric bypass.
/// Prove a straight backward segment with the *existing forward heading*,
/// which is realizable by negative pedal and zero steer. Keep a little short
/// of the last clear sample if the rear has its own obstacle.
pub fn reverse_escape(
    contact: &VolumeContact<'_>,
    spec: &ContactSpec,
    pos: DVec3,
    forward: DVec3,
) -> Option<DVec3> {
    let up = pos.try_normalize()?;
    let heading = tangent(up, forward)?;
    let settings = &contact.profile().strata.fahrwerk;
    let distance = settings.umweg_m.max(spec.half_extent() * 1.25);
    let r = contact.reference_radius_m();
    let (sin, cos) = (distance / r).sin_cos();
    let wanted = (up * cos - heading * sin).normalize() * pos.length();
    // Parallel-transport the heading along the backward arc. Do not rotate
    // the whole vehicle by 180 degrees just to ask whether it can reverse.
    let wanted_forward = (heading * cos + up * sin).normalize();
    let result = traverse_ground(
        contact,
        spec,
        pos,
        heading,
        wanted,
        wanted_forward,
        1.0,
        settings.absinken_m_pro_s,
    );
    let accepted = arc(up, result.pos.normalize(), r);
    if !result.supported || accepted < spec.half_extent().max(1.0) {
        return None;
    }
    let usable = if result.blocked.is_some() {
        accepted - 0.18
    } else {
        accepted
    };
    if usable < 1.0 {
        return None;
    }
    let (sin, cos) = (usable / r).sin_cos();
    Some((up * cos - heading * sin).normalize())
}

pub fn detour(
    contact: &VolumeContact<'_>,
    spec: &ContactSpec,
    pos: DVec3,
    forward: DVec3,
    goal: DVec3,
) -> Option<DVec3> {
    let up = pos.try_normalize()?;
    let desired = tangent(up, goal).or_else(|| tangent(up, forward))?;
    let right = desired.cross(up);
    let distance = contact
        .profile()
        .strata
        .fahrwerk
        .umweg_m
        .max(spec.half_extent() * 1.25);
    let r = contact.reference_radius_m();
    let (sin, cos) = (distance / r).sin_cos();
    let settle = contact.profile().strata.fahrwerk.absinken_m_pro_s;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    let mut best: Option<(f64, DVec3)> = None;
    for turn in [
        FRAC_PI_4,
        -FRAC_PI_4,
        FRAC_PI_2,
        -FRAC_PI_2,
        3. * FRAC_PI_4,
        -3. * FRAC_PI_4,
        PI,
    ] {
        let heading = desired * turn.cos() + right * turn.sin();
        let wanted = (up * cos + heading * sin).normalize() * pos.length();
        let move_result =
            traverse_ground(contact, spec, pos, forward, wanted, heading, 1.0, settle);
        if move_result.blocked.is_some() || !move_result.supported || move_result.fraction < 1.0 {
            continue;
        }
        let score = arc(wanted.normalize(), goal.normalize_or(up), r);
        if best.as_ref().is_none_or(|(old, _)| score < *old) {
            best = Some((score, wanted.normalize()));
        }
    }
    best.map(|(_, dir)| dir)
}

/// On a parking/build preview, actual support is determined before booking.
/// Never buy an object that would initialize inside water/terrain.
pub fn parking_pose(
    contact: &VolumeContact<'_>,
    spec: &ContactSpec,
    direction: DVec3,
    forward: DVec3,
) -> Option<DVec3> {
    let frame = support_frame(contact, spec, direction, forward)?;
    frame
        .obstruction(spec)
        .is_none()
        .then(|| direction.normalize() * (frame.radius_m + spec.abstand_m))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Cliff {
        height: f64,
        water: bool,
    }
    impl ContactSurface for Cliff {
        fn reference_radius_m(&self) -> f64 {
            1000.0
        }
        fn sample_step_m(&self) -> f64 {
            0.0125
        }
        fn sample(&self, dir: DVec3) -> Option<GroundSample> {
            let high = dir.x >= 0.0;
            let terrain_radius_m = 1000.0 + if high { self.height } else { 0. };
            Some(GroundSample {
                terrain_radius_m,
                water_radius_m: if self.water && !high {
                    Some(1000.8)
                } else {
                    None
                },
                cleared: true,
            })
        }
    }
    fn spec() -> ContactSpec {
        ContactSpec {
            aufstand_m: vec![[-0.5, -0.5], [-0.5, 0.5], [0.5, -0.5], [0.5, 0.5]],
            stufe_m: 0.25,
            neigung_grad: 20.,
            unebenheit_m: 0.25,
            waten_m: 0.2,
            schwebend: false,
            abstand_m: 0.,
            modell_breite_m: 1.,
        }
    }
    fn point(m: f64, r: f64) -> DVec3 {
        let (sin, cos) = (m / 1000.).sin_cos();
        DVec3::new(sin, cos, 0.) * r
    }
    #[test]
    fn tall_wall_blocks_real_swept_path_and_shallow_step_passes() {
        let s = spec();
        let a = point(-1.5, 1000.);
        let b = point(1.5, 1000.);
        let f = DVec3::X;
        let wall = traverse_ground(
            &Cliff {
                height: 2.0,
                water: false,
            },
            &s,
            a,
            f,
            b,
            f,
            1.,
            2.,
        );
        assert!(wall.blocked.is_some());
        assert!(wall.fraction < 1.);
        assert!(wall.pos.x < 0.);
        let shallow = traverse_ground(
            &Cliff {
                height: 0.06,
                water: false,
            },
            &s,
            a,
            f,
            b,
            f,
            1.,
            2.,
        );
        assert!(shallow.blocked.is_none());
        assert_eq!(shallow.fraction, 1.);
        assert!((shallow.pos.length() - 1000.06).abs() < 0.001);
    }
    #[test]
    fn water_is_not_a_road_but_floating_support_uses_actual_surface() {
        let mut s = spec();
        let world = Cliff {
            height: 0.,
            water: true,
        };
        let dir = point(-2., 1000.);
        let frame = support_frame(&world, &s, dir, DVec3::X).unwrap();
        assert_eq!(frame.obstruction(&s), Some(BlockReason::Water));
        s.schwebend = true;
        s.abstand_m = 0.5;
        let frame = support_frame(&world, &s, dir, DVec3::X).unwrap();
        assert!(frame.obstruction(&s).is_none());
        assert!((frame.radius_m - 1000.8).abs() < 1e-8);
    }
    #[test]
    fn parked_machine_settles_without_invented_horizontal_work() {
        let s = spec();
        let pos = point(-2., 1002.);
        let result = traverse_ground(
            &Cliff {
                height: 0.,
                water: false,
            },
            &s,
            pos,
            DVec3::X,
            pos,
            DVec3::X,
            0.25,
            2.,
        );
        assert_eq!(result.blocked, Some(BlockReason::Settling));
        assert_eq!(result.fraction, 0.);
        assert!((result.pos.length() - 1001.5).abs() < 1e-8);
        assert!(!result.supported);
    }
}
