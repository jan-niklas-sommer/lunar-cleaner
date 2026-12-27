//! E104. Stable, cosmetic vegetation candidates on the actual thawed bed.
//! No RNG clock, camera-facing coordinates, global voxel array, or collision
//! changes. The host's frozen seed + settings + excavation state suffice.

use super::{
    grid::PlanetGrid,
    patch::{self, CELL_M, Outline, PatchKey, Rows},
    volume_round::{VolumeRound, VolumeSurfaceSample},
};
use crate::{game::home_base::HomeBase, session::types::HexId};
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Technical limits for *one local query*, not density/game balancing.
const MAX_QUERY_CELLS: u64 = 65_536;
const MAX_FACE_CELLS: u32 = 1_000_000;
const GROUP_CELLS: u32 = 8;
const ROW_CACHE_FIELDS: usize = 16;
const SQRT_THIRD: f64 = 0.5773502691896258;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegrowthSettings {
    /// Mean lattice spacing in meters at face center.
    pub abstand_m: f64,
    /// Deterministic minimum candidate separation in physical meters.
    pub mindestabstand_m: f64,
    /// Overall density on the equalized body-space lattice, [0,1].
    pub dichte: f64,
    /// Thin cover may tint, geometry requires fully exposed ice cells.
    pub toenung_rest_m: f64,
    pub max_steigung_grad: f64,
    /// Maximum bed deviation from the local model anchor plane.
    pub boden_toleranz_m: f64,
    pub basis_abstand_m: f64,
    pub spieler_abstand_m: f64,
    pub fahrzeug_abstand_m: f64,
    /// Additional completely bare area around upright tree/rock/bush models;
    /// narrow melt lanes therefore remain unobstructed.
    pub fahrweg_reserve_m: f64,
    pub skala_min: f64,
    pub skala_max: f64,
}

impl RegrowthSettings {
    pub fn validate(&self) -> Result<(), String> {
        for (key, value) in [
            ("abstand_m", self.abstand_m),
            ("mindestabstand_m", self.mindestabstand_m),
            ("boden_toleranz_m", self.boden_toleranz_m),
            ("skala_min", self.skala_min),
            ("skala_max", self.skala_max),
        ] {
            if !(value.is_finite() && value > 0.0) {
                return Err(format!(
                    "eisschichten.bewuchs.{key}: muss positiv und endlich sein"
                ));
            }
        }
        for (key, value) in [
            ("toenung_rest_m", self.toenung_rest_m),
            ("basis_abstand_m", self.basis_abstand_m),
            ("spieler_abstand_m", self.spieler_abstand_m),
            ("fahrzeug_abstand_m", self.fahrzeug_abstand_m),
            ("fahrweg_reserve_m", self.fahrweg_reserve_m),
        ] {
            if !(value.is_finite() && value >= 0.0) {
                return Err(format!(
                    "eisschichten.bewuchs.{key}: muss endlich/nichtnegativ sein"
                ));
            }
        }
        if !(0.0..=1.0).contains(&self.dichte) {
            return Err("eisschichten.bewuchs.dichte: erwartet 0 bis 1".into());
        }
        if !(self.max_steigung_grad.is_finite()
            && self.max_steigung_grad > 0.0
            && self.max_steigung_grad < 90.0)
        {
            return Err(
                "eisschichten.bewuchs.max_steigung_grad: erwartet 0 bis 90 exklusiv".into(),
            );
        }
        if self.mindestabstand_m > self.abstand_m {
            return Err("eisschichten.bewuchs.mindestabstand_m: größer als Rasterabstand".into());
        }
        if self.skala_min > self.skala_max {
            return Err("eisschichten.bewuchs.skala_min/max: falsche Reihenfolge".into());
        }
        Ok(())
    }
}

/// Kind indices are a stable shared E107 habitat/manifest interface.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GrowthKind {
    Moss = 0,
    Grass = 1,
    Rock = 2,
    Tree = 3,
    Bush = 4,
}
impl GrowthKind {
    pub const ALL: [Self; 5] = [Self::Moss, Self::Grass, Self::Rock, Self::Tree, Self::Bush];
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn upright(self) -> bool {
        matches!(self, Self::Rock | Self::Tree | Self::Bush)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CandidateId {
    pub face: u8,
    pub x: u32,
    pub y: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GrowthGroup {
    pub hex: HexId,
    pub face: u8,
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub id: CandidateId,
    pub hex: HexId,
    pub group: GrowthGroup,
    pub direction: DVec3,
    /// Independent stable selector for biome/model/scale/yaw.
    pub selector: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrowthStage {
    Tint,
    Released,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReleasedGrowth {
    pub candidate: Candidate,
    pub kind: GrowthKind,
    pub stage: GrowthStage,
    pub ground_pos: DVec3,
    pub normal: DVec3,
    pub yaw_rad: f64,
    pub scale: f64,
    /// Actual selected/scaled model canopy/footprint projected to bed,
    /// excludes the additional road buffer used for static ice clearance.
    pub clearance_radius_m: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Habitat {
    pub weights: [f64; 5],
    pub density: f64,
    /// Radius and height of the chosen manifest model per kind, in meters.
    /// E107 must choose the *same* variant using Candidate.selector to render.
    pub clear_radius_m: [f64; 5],
    pub heights_m: [f64; 5],
}

impl Habitat {
    fn choose(&self, candidate: Candidate) -> Result<Option<GrowthKind>, String> {
        if !(0.0..=1.0).contains(&self.density)
            || self.weights.iter().any(|&v| !v.is_finite() || v < 0.0)
            || self
                .clear_radius_m
                .iter()
                .chain(self.heights_m.iter())
                .any(|&v| !v.is_finite() || v <= 0.0)
        {
            return Err("Bewuchs: ungültige Habitatgewichte oder Modellmaße".into());
        }
        let sum: f64 = self.weights.iter().sum();
        if !sum.is_finite() {
            return Err("Bewuchs: Habitatgewichte übergelaufen".into());
        }
        if sum <= 0.0 || unit_hash(mix(candidate.selector ^ 0x981e_b79b_9078_c081)) >= self.density
        {
            return Ok(None);
        }
        let mut sample = unit_hash(mix(candidate.selector ^ 0x1759_5f72_151d_5786)) * sum;
        for kind in GrowthKind::ALL {
            if sample < self.weights[kind.index()] {
                return Ok(Some(kind));
            }
            sample -= self.weights[kind.index()];
        }
        // Only possible at a rounded floating-point endpoint: choose the
        // final nonzero weight, never a zero-weight kind.
        Ok(GrowthKind::ALL
            .into_iter()
            .rev()
            .find(|k| self.weights[k.index()] > 0.0))
    }
}

/// Stable protected ground disks for buildings, gas access, route corridors.
/// Radius is real meters on the *reference* sphere. Caller owns placement.
#[derive(Clone, Copy, Debug)]
pub struct ExclusionZone {
    pub direction: DVec3,
    pub radius_m: f64,
}
/// Dynamic actual body-space actor exclusion; an airborne actor far above
/// the bed does not hide plants on the ground.
#[derive(Clone, Copy, Debug)]
pub struct ActorZone {
    pub position: DVec3,
    pub radius_m: f64,
}
#[derive(Clone, Debug, Default)]
pub struct ExclusionZones {
    pub protected: Vec<ExclusionZone>,
    pub players: Vec<ActorZone>,
    pub vehicles: Vec<ActorZone>,
}

impl ReleasedGrowth {
    /// A cosmetic temporary suppression only. Renderer retains this stable
    /// released record (and ID) while a player/vehicle is standing beside it.
    /// No camera-dependent simulation or disappearing saved vegetation.
    pub fn visible(&self, settings: &RegrowthSettings, zones: &ExclusionZones) -> bool {
        if self.stage != GrowthStage::Released {
            return false;
        }
        let outside = |actor: &ActorZone, extra: f64| {
            if !actor.position.is_finite() || !(actor.radius_m.is_finite() && actor.radius_m >= 0.0)
            {
                return false;
            }
            let radius = self.clearance_radius_m + actor.radius_m + extra;
            self.ground_pos.distance_squared(actor.position) > radius * radius
        };
        zones
            .players
            .iter()
            .all(|actor| outside(actor, settings.spieler_abstand_m))
            && zones
                .vehicles
                .iter()
                .all(|actor| outside(actor, settings.fahrzeug_abstand_m))
    }
}

fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}
fn unit_hash(x: u64) -> f64 {
    ((x >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
}
fn normal(direction: DVec3) -> Option<DVec3> {
    let len = direction.length();
    (len.is_finite() && len > 0.0).then(|| direction / len)
}

/// Fixed cubemap axis assignment (body space; never camera/render origin).
fn face_axes(face: u8) -> (usize, f64, usize, usize) {
    match face {
        0 => (0, 1.0, 1, 2),
        1 => (0, -1.0, 1, 2),
        2 => (1, 1.0, 2, 0),
        3 => (1, -1.0, 2, 0),
        4 => (2, 1.0, 0, 1),
        5 => (2, -1.0, 0, 1),
        _ => unreachable!(),
    }
}

pub struct RegrowthSampler {
    seed: u64,
    radius_m: f64,
    face_cells: u32,
    settings: RegrowthSettings,
}
impl RegrowthSampler {
    /// Seed must be the saved WorldSeed::decoration(), not a session RNG.
    pub fn new(seed: u64, radius_m: f64, settings: RegrowthSettings) -> Result<Self, String> {
        settings.validate()?;
        let n = (2.0 * radius_m / settings.abstand_m).ceil().max(1.0);
        if !radius_m.is_finite()
            || radius_m <= 0.0
            || !n.is_finite()
            || n > f64::from(MAX_FACE_CELLS)
        {
            return Err("Bewuchs: Radius/Abstand außerhalb des Kandidatenrasters".into());
        }
        Ok(Self {
            seed,
            radius_m,
            face_cells: n as u32,
            settings,
        })
    }
    pub fn settings(&self) -> &RegrowthSettings {
        &self.settings
    }

    fn rank(&self, id: CandidateId) -> u64 {
        // face (3 bits), two 20-bit face coordinates; collision-free input
        // tuple under MAX_FACE_CELLS. Fixed mixing independent of traversal.
        mix(self.seed ^ ((u64::from(id.face) << 40) | (u64::from(id.x) << 20) | u64::from(id.y)))
    }
    fn site(&self, id: CandidateId) -> Option<(DVec3, u64)> {
        let hash = self.rank(id);
        let n = f64::from(self.face_cells);
        let jitter = |v: u64| 0.25 + 0.5 * unit_hash(mix(hash ^ v));
        let u = -1.0 + 2.0 * (f64::from(id.x) + jitter(0xa734_d002_f538_979b)) / n;
        let v = -1.0 + 2.0 * (f64::from(id.y) + jitter(0x100b_a9b4_d712_c0f9)) / n;
        let (axis, sign, a, b) = face_axes(id.face);
        let mut xyz = [0.0; 3];
        xyz[axis] = sign;
        xyz[a] = u;
        xyz[b] = v;
        let raw = DVec3::from_array(xyz);
        let length2 = raw.length_squared();
        // Cube projection has density variation; thin by the exact
        // area-Jacobian without platform sin/atan/pow.
        let density = self.settings.dichte / (length2 * length2.sqrt());
        if unit_hash(mix(hash ^ 0x63ad_37c8_c9be_005b)) >= density {
            return None;
        }
        Some((raw / length2.sqrt(), mix(hash ^ 0x01a6_c84f_90ff_3d21)))
    }

    /// Conservative face coordinate ranges for a spherical cap. A dominant
    /// face coordinate is >=1/sqrt(3), so projection denominators stay finite.
    /// Bounds use all possible component intervals, not a few corner samples.
    fn cap_ids(&self, center: DVec3, chord: f64) -> Result<Vec<CandidateId>, String> {
        let mut out = Vec::new();
        let c = center.to_array();
        let n = f64::from(self.face_cells);
        let idx = |v: f64| {
            (((v.clamp(-1.0, 1.0) + 1.0) * 0.5 * n).floor() as i64)
                .clamp(0, i64::from(self.face_cells) - 1) as u32
        };
        for face in 0..6 {
            let (axis, sign, a, b) = face_axes(face);
            let d0 = (sign * c[axis] - chord).max(SQRT_THIRD);
            let d1 = (sign * c[axis] + chord).min(1.0);
            if d1 < d0 {
                continue;
            }
            let extent = |i: usize| {
                let lo = c[i] - chord;
                let hi = c[i] + chord;
                let v = [lo / d0, lo / d1, hi / d0, hi / d1];
                let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
                let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                // one-cell pad contains jitter and floating boundary ties.
                (
                    idx(lo).saturating_sub(1),
                    idx(hi).saturating_add(1).min(self.face_cells - 1),
                )
            };
            let (x0, x1) = extent(a);
            let (y0, y1) = extent(b);
            let rows = u64::from(y1 - y0 + 1);
            let cols = u64::from(x1 - x0 + 1);
            if rows * cols + out.len() as u64 > MAX_QUERY_CELLS {
                return Err(
                    "Bewuchs: lokaler Kandidatenbereich überschreitet technisches Limit".into(),
                );
            }
            for y in y0..=y1 {
                for x in x0..=x1 {
                    out.push(CandidateId { face, x, y });
                }
            }
        }
        Ok(out)
    }

    fn wins_spacing(&self, id: CandidateId, direction: DVec3) -> Result<bool, String> {
        // Deterministic local priority: even across cube-face/hex borders,
        // two accepted centers never violate the minimum distance.
        let chord = (self.settings.mindestabstand_m / self.radius_m).min(2.0);
        let rank = (self.rank(id), id);
        for other in self.cap_ids(direction, chord)? {
            if (self.rank(other), other) >= rank {
                continue;
            }
            if let Some((point, _)) = self.site(other) {
                if direction.distance_squared(point) < chord * chord {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// Enumerate exactly this HexId's candidate centers; no seam margin,
    /// no global 6*N² traversal. Convex spherical field is inside the cap
    /// through its farthest corner. Ownership and rank filters are stable.
    pub fn candidates(&self, grid: &PlanetGrid, hex: HexId) -> Result<Vec<Candidate>, String> {
        if hex.0 as usize >= grid.len() || (grid.radius() - self.radius_m).abs() > 1e-8 {
            return Err("Bewuchs: Kandidatenraster passt nicht zum PlanetGrid".into());
        }
        if self.settings.dichte == 0.0 {
            return Ok(Vec::new());
        }
        let center = grid.center(hex);
        let chord = grid
            .corners(hex)
            .iter()
            .map(|&d| d.distance(center))
            .fold(0.0, f64::max)
            + 1e-10;
        let mut out = Vec::new();
        for id in self.cap_ids(center, chord)? {
            let Some((direction, selector)) = self.site(id) else {
                continue;
            };
            if direction.distance_squared(center) > chord * chord
                || grid.hex_at_from(hex, direction) != hex
            {
                continue;
            }
            if !self.wins_spacing(id, direction)? {
                continue;
            }
            let group = GrowthGroup {
                hex,
                face: id.face,
                x: id.x / GROUP_CELLS,
                y: id.y / GROUP_CELLS,
            };
            out.push(Candidate {
                id,
                hex,
                group,
                direction,
                selector,
            });
        }
        out.sort_unstable_by_key(|c| c.id);
        Ok(out)
    }
}

/// Frozen seed-selected visual placement, computed on demand. No ECS object,
/// GLB, collider, saved record, or growth stage exists just by inspecting it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ReviewGrowthSite {
    pub kind: GrowthKind,
    pub ground_pos: DVec3,
    pub normal: DVec3,
    pub yaw_rad: f64,
    pub scale: f64,
    pub model_height_m: f64,
    pub clearance_radius_m: f64,
    pub required_clear_ref_m: f64,
    root_radius_m: f64,
    clear_ref_m: f64,
}
impl ReviewGrowthSite {
    fn record(self, candidate: Candidate, stage: GrowthStage) -> ReleasedGrowth {
        ReleasedGrowth {
            candidate,
            kind: self.kind,
            stage,
            ground_pos: self.ground_pos,
            normal: self.normal,
            yaw_rad: self.yaw_rad,
            scale: self.scale,
            clearance_radius_m: self.clearance_radius_m,
        }
    }
}

/// Local production adapter. Reuse its bounded raster cache for a refreshed hex.
pub struct RegrowthEvaluator<'a> {
    grid: &'a PlanetGrid,
    volume: &'a VolumeRound,
    home: Option<&'a HomeBase>,
    sampler: &'a RegrowthSampler,
    rows: BTreeMap<HexId, Rows>,
}
impl<'a> RegrowthEvaluator<'a> {
    pub fn new(
        grid: &'a PlanetGrid,
        volume: &'a VolumeRound,
        home: Option<&'a HomeBase>,
        sampler: &'a RegrowthSampler,
    ) -> Self {
        Self {
            grid,
            volume,
            home,
            sampler,
            rows: BTreeMap::new(),
        }
    }

    /// Exact material mass proof: no positive remaining mm-cells inside an
    /// inflated, field-clipped footprint. Inflate for lattice centers and the
    /// inscribed polygon (technical margin; not geometric model enlargement).
    /// Completed fields have no details and count as entirely bare.
    fn all_clear(&mut self, dir: DVec3, radius_m: f64) -> Result<bool, String> {
        let radius = radius_m * 1.05 + CELL_M * std::f64::consts::SQRT_2;
        if radius > self.grid.radius() * 0.5 {
            return Ok(false);
        }
        let Some(shape) = Outline::disc(dir, radius, self.grid.radius()) else {
            return Ok(false);
        };
        let baseline = self.volume.strata.baseline(self.grid, &self.volume.relief);
        for hex in shape.hexes(self.grid) {
            if self.volume.excavation.is_complete(hex) {
                continue;
            }
            if !self.rows.contains_key(&hex) && self.rows.len() >= ROW_CACHE_FIELDS {
                self.rows.pop_first();
            }
            let rows = self
                .rows
                .entry(hex)
                .or_insert_with(|| Rows::of_hex(self.grid, hex));
            for piece in shape.raster(self.grid, hex, rows) {
                let mut clear = Ok(true);
                piece.for_each_patch(None, |x, y, mask| {
                    if !matches!(clear, Ok(true)) {
                        return;
                    }
                    clear = match self.volume.excavation.depth().measure_mask(
                        PatchKey { hex, x, y },
                        mask,
                        &baseline,
                    ) {
                        Ok(sum) => Ok(sum.remaining_mm_cells.iter().all(|&n| n == 0)),
                        Err(err) => Err(err.to_string()),
                    };
                });
                if !clear? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn protected(&self, dir: DVec3, clearance_ref_m: f64, zones: &ExclusionZones) -> bool {
        let settings = self.sampler.settings();
        if let Some(home) = self.home.filter(|h| h.enabled) {
            let local = home.local(dir * self.grid.radius());
            // Only the actual deck/ramp and straight leave-base corridor,
            // not the entire 40m smooth starter patch; a clearing beside
            // that corridor may regrow early.
            let p = clearance_ref_m + settings.basis_abstand_m;
            let deck_half_x = home.spec.deck_width_m * 0.5 + p;
            let deck_half_z = home.spec.deck_length_m * 0.5 + p;
            let deck = local.x.abs() <= deck_half_x && local.z.abs() <= deck_half_z;
            let corridor_half = home.spec.ramp_width_m * 0.5 + p + settings.fahrweg_reserve_m;
            let start_z = -self
                .volume
                .relief
                .start_radius_m()
                .max(-home.ramp_front_z());
            let corridor = local.x.abs() <= corridor_half
                && local.z >= start_z - p
                && local.z <= -home.spec.deck_length_m * 0.5 + p;
            // Do not mistake opposite hemisphere for local tangent plane.
            if dir.dot(home.anchor) > 0.0 && (deck || corridor) {
                return true;
            }
        }
        zones.protected.iter().any(|zone| {
            let Some(zone_dir) = normal(zone.direction) else {
                return true;
            };
            if !(zone.radius_m.is_finite() && zone.radius_m >= 0.0) {
                return true;
            }
            let r = zone.radius_m + clearance_ref_m;
            dir.distance_squared(zone_dir) * self.grid.radius() * self.grid.radius() < r * r
        })
    }

    /// Ground anchor plane is actual relief, never ice surface. Probe the
    /// model's root-scale radius for severe bed curvature/discontinuity.
    fn stable_anchor(&self, sample: &VolumeSurfaceSample, dir: DVec3, root_radius_m: f64) -> bool {
        let tx = sample.normal.any_orthonormal_vector();
        let ty = sample.normal.cross(tx).normalize_or(dir);
        let center = dir * sample.ground_radius_m;
        // Eight compass points in the physical local tangent plane.
        for i in 0..8 {
            let angle = f64::from(i) * std::f64::consts::TAU / 8.0;
            let offset = (tx * angle.cos() + ty * angle.sin()) * root_radius_m;
            let expected = center + offset;
            let Some(direction) = normal(expected) else {
                return false;
            };
            let Some(radius) = self.volume.relief.ground_radius(direction) else {
                return false;
            };
            let actual = direction * radius;
            if (actual - expected).dot(sample.normal).abs()
                > self.sampler.settings().boden_toleranz_m
            {
                return false;
            }
        }
        true
    }

    /// One model envelope and transform for the frozen seed, the marker, and
    /// the released GLB. Does not read remaining ice or acquire an asset.
    fn bed_site(
        &self,
        candidate: Candidate,
        kind: GrowthKind,
        habitat: Habitat,
        sample: &VolumeSurfaceSample,
        zones: &ExclusionZones,
    ) -> Option<ReviewGrowthSite> {
        let settings = self.sampler.settings();
        let dir = candidate.direction;
        if sample.ground_radius_m <= 0. {
            return None;
        }
        let slope = sample.normal.dot(dir).clamp(-1., 1.);
        let scale = settings.skala_min
            + (settings.skala_max - settings.skala_min)
                * unit_hash(mix(candidate.selector ^ 0xffd8_2112_399d_3777));
        let root_radius_m = habitat.clear_radius_m[kind.index()] * scale;
        let model_height_m = habitat.heights_m[kind.index()] * scale;
        let clearance_radius_m =
            root_radius_m + model_height_m * (1. - slope * slope).max(0.).sqrt();
        let extra = if kind.upright() {
            settings.fahrweg_reserve_m
        } else {
            0.
        };
        let clear_ref_m =
            (clearance_radius_m + extra) * (self.grid.radius() / sample.ground_radius_m);
        (!self.protected(dir, clear_ref_m, zones)).then(|| ReviewGrowthSite {
            kind,
            ground_pos: dir * sample.ground_radius_m,
            normal: sample.normal,
            yaw_rad: std::f64::consts::TAU
                * unit_hash(mix(candidate.selector ^ 0x66ce_1c18_d4d3_4dcb)),
            scale,
            model_height_m,
            clearance_radius_m,
            root_radius_m,
            clear_ref_m,
            required_clear_ref_m: clear_ref_m * 1.05 + CELL_M * std::f64::consts::SQRT_2,
        })
    }

    fn supported(&self, site: ReviewGrowthSite, sample: &VolumeSurfaceSample, dir: DVec3) -> bool {
        sample.normal.dot(dir) >= self.sampler.settings().max_steigung_grad.to_radians().cos()
            && self.stable_anchor(sample, dir, site.root_radius_m)
    }

    /// Native review resolves exactly the same seeded bed site as production.
    pub(crate) fn review_site(
        &self,
        candidate: Candidate,
        habitat: Habitat,
        zones: &ExclusionZones,
    ) -> Result<Option<ReviewGrowthSite>, String> {
        let Some(kind) = habitat.choose(candidate)? else {
            return Ok(None);
        };
        let sample = self.volume.sample(self.grid, candidate.direction)?;
        Ok(self
            .bed_site(candidate, kind, habitat, &sample, zones)
            .filter(|s| self.supported(*s, &sample, candidate.direction)))
    }

    /// The E104 release/physics contract stays unchanged. Native reviews may
    /// use this legacy view: thin-bed pigment is not early GLB release.
    pub fn evaluate(
        &mut self,
        candidate: Candidate,
        habitat: Habitat,
        zones: &ExclusionZones,
    ) -> Result<Option<ReleasedGrowth>, String> {
        self.evaluate_coverage(candidate, habitat, zones, false)
    }
    /// A preview of an actual, eligible upright model may be carried by the
    /// ice material before the legacy bed tint is reached. Only the local
    /// thinned footprint, never a new entity or a globally transparent shell.
    pub(crate) fn evaluate_for_view(
        &mut self,
        candidate: Candidate,
        habitat: Habitat,
        zones: &ExclusionZones,
    ) -> Result<Option<ReleasedGrowth>, String> {
        self.evaluate_coverage(candidate, habitat, zones, true)
    }
    fn evaluate_coverage(
        &mut self,
        candidate: Candidate,
        habitat: Habitat,
        zones: &ExclusionZones,
        preview: bool,
    ) -> Result<Option<ReleasedGrowth>, String> {
        let Some(kind) = habitat.choose(candidate)? else {
            return Ok(None);
        };
        let dir = candidate.direction;
        let sample = self.volume.sample(self.grid, dir)?;
        if preview && kind.upright() && sample.remaining_m > 0. && sample.removed_m <= 0. {
            return Ok(None); // A touched neighbour alone must never expose an untouched candidate.
        }
        let thin_bed = sample.remaining_m <= self.sampler.settings().toenung_rest_m;
        // No cache population or neighborhood support/raster probes for opaque untouched ice.
        if !thin_bed && !(preview && kind.upright() && sample.removed_m > 0.) {
            return Ok(None);
        }
        let Some(site) = self.bed_site(candidate, kind, habitat, &sample, zones) else {
            return Ok(None);
        };
        // A physically buried crown can be visible through a thin cap of
        // ice ABOVE its envelope. Do not wait until all but the trunk has
        // been removed; only the view marker is advanced. Keep matching
        // optics in the material's finite near-range lens.
        let top_cap = if preview && kind.upright() {
            (site.model_height_m * 0.30).min(0.8)
        } else {
            0.
        };
        if !thin_bed && sample.remaining_m >= site.model_height_m + top_cap {
            return Ok(None);
        }
        let needs_support = sample.remaining_m == 0. || (preview && kind.upright());
        let supported = needs_support && self.supported(site, &sample, dir);
        // No tree/rock silhouettes on slopes that could never support their GLB.
        if preview && kind.upright() && !supported {
            return Ok(None);
        }
        let stage =
            if sample.remaining_m == 0. && supported && self.all_clear(dir, site.clear_ref_m)? {
                GrowthStage::Released
            } else {
                GrowthStage::Tint
            };
        Ok(Some(site.record(candidate, stage)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, strata::WorldSeed},
        planet::depth_store::DepthCell,
    };
    use std::collections::{BTreeMap, BTreeSet};

    fn settings() -> RegrowthSettings {
        RegrowthSettings {
            abstand_m: 3.0,
            mindestabstand_m: 1.2,
            dichte: 1.0,
            toenung_rest_m: 0.02,
            max_steigung_grad: 32.0,
            boden_toleranz_m: 0.25,
            basis_abstand_m: 2.0,
            spieler_abstand_m: 1.5,
            fahrzeug_abstand_m: 2.5,
            fahrweg_reserve_m: 1.5,
            skala_min: 1.0,
            skala_max: 1.0,
        }
    }

    #[test]
    fn small_world_all_face_edges_match_brute_oracle_and_spacing() {
        let grid = PlanetGrid::new(12.0, 40.0);
        let seed = 0x9dab_256a_f335_4456;
        let sampler = RegrowthSampler::new(seed, grid.radius(), settings()).unwrap();
        let rejoin = RegrowthSampler::new(seed, grid.radius(), settings()).unwrap();
        // Full scan is *only* small-world test oracle (8×8×6 cells),
        // never used by the game sampler.
        let mut oracle = BTreeMap::new();
        for face in 0..6 {
            for y in 0..sampler.face_cells {
                for x in 0..sampler.face_cells {
                    let id = CandidateId { face, x, y };
                    if let Some((dir, selector)) = sampler.site(id) {
                        if sampler.wins_spacing(id, dir).unwrap() {
                            oracle.insert(id, (grid.hex_at(dir), dir, selector));
                        }
                    }
                }
            }
        }
        let mut seen = BTreeMap::new();
        for hex in grid.ids() {
            let list = sampler.candidates(&grid, hex).unwrap();
            assert_eq!(list, rejoin.candidates(&grid, hex).unwrap());
            for candidate in list {
                assert!(
                    seen.insert(
                        candidate.id,
                        (candidate.hex, candidate.direction, candidate.selector)
                    )
                    .is_none()
                );
                assert_eq!(candidate.group.hex, hex);
            }
        }
        assert_eq!(seen, oracle);
        assert!(seen.len() > 30);
        let points: Vec<_> = seen.values().map(|(_, d, _)| *d).collect();
        for (i, &a) in points.iter().enumerate() {
            for &b in &points[..i] {
                assert!(a.distance(b) * grid.radius() + 1e-10 >= settings().mindestabstand_m);
            }
        }
        let other = RegrowthSampler::new(seed + 1, grid.radius(), settings()).unwrap();
        assert_ne!(
            other.candidates(&grid, HexId(0)).unwrap(),
            sampler.candidates(&grid, HexId(0)).unwrap()
        );
    }

    #[test]
    fn e90_local_pentagon_and_cube_corner_candidates_are_bounded() {
        let grid = PlanetGrid::new(2000.0, 10_000.0);
        let sampler = RegrowthSampler::new(42, grid.radius(), settings()).unwrap();
        assert_eq!(grid.len(), 4842);
        let sample_fields = BTreeSet::from([
            HexId(0),
            grid.hex_at(DVec3::Y),
            grid.hex_at(DVec3::ONE.normalize()),
            grid.hex_at(DVec3::new(-1., 1., -1.).normalize()),
            grid.hex_at(DVec3::new(1., 0.99999, 0.2).normalize()),
        ]);
        let mut checked = 0;
        for hex in sample_fields {
            let candidates = sampler.candidates(&grid, hex).unwrap();
            assert!(candidates.len() > 100 && candidates.len() < 5000);
            let mut ids = BTreeSet::new();
            for c in candidates {
                assert!(ids.insert(c.id));
                assert_eq!(grid.hex_at(c.direction), hex);
                assert!((c.direction.length() - 1.0).abs() < 1e-12);
                checked += 1;
            }
        }
        assert!(checked > 500);
        let mut invalid = settings();
        invalid.mindestabstand_m = invalid.abstand_m + 1.0;
        assert!(RegrowthSampler::new(42, grid.radius(), invalid).is_err());
        let mut invalid = settings();
        invalid.dichte = f64::NAN;
        assert!(RegrowthSampler::new(42, grid.radius(), invalid).is_err());
    }

    fn world(tiny: bool) -> (PlanetGrid, HomeBase, VolumeRound) {
        let (mut values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut settings = settings.expect("volume profile");
        if tiny {
            values.welt.radius_m = 12.0;
            values.welt.hex_ziel_m2 = 100.0;
            settings.relief.start_korridor_radius_m = 1.0;
            settings.relief.start_uebergang_m = 2.0;
        }
        let profile = settings.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let volume = VolumeRound::new(profile, &grid, &home).unwrap();
        (grid, home, volume)
    }

    fn habitat() -> Habitat {
        Habitat {
            weights: [0., 1., 0., 0., 0.],
            density: 1.0,
            clear_radius_m: [0.12; 5],
            heights_m: [0.1; 5],
        }
    }
    fn probe(dir: DVec3, hex: HexId) -> Candidate {
        // Deliberate fixed local test probe (not a generated candidate).
        Candidate {
            id: CandidateId {
                face: 0,
                x: 0,
                y: 0,
            },
            hex,
            group: GrowthGroup {
                hex,
                face: 0,
                x: 0,
                y: 0,
            },
            direction: dir,
            selector: 42,
        }
    }

    #[test]
    fn actual_volume_thin_tint_then_exact_bare_footprint_and_rejoin() {
        let (grid, home, mut volume) = world(true);
        assert!(!home.enabled);
        let sampler =
            RegrowthSampler::new(volume.profile.seed.decoration(), grid.radius(), settings())
                .unwrap();
        let zones = ExclusionZones::default();
        let initial_dir = volume.relief.start_direction();
        let initial = {
            let baseline = volume.strata.baseline(&grid, &volume.relief);
            volume
                .excavation
                .sample_at(&grid, &baseline, initial_dir)
                .unwrap()
        };
        let gx = i32::from(initial.key.x) * 64 + i32::from(initial.x);
        let gy = i32::from(initial.key.y) * 64 + i32::from(initial.y);
        let dir = grid.from_local(initial.key.hex, patch::cell_center(gx, gy));
        let candidate = probe(dir, initial.key.hex);
        let one = {
            let mut mask = patch::EMPTY;
            mask[usize::from(initial.y)] = 1u64 << initial.x;
            mask
        };
        let mut eval = RegrowthEvaluator::new(&grid, &volume, Some(&home), &sampler);
        assert_eq!(eval.evaluate(candidate, habitat(), &zones).unwrap(), None);
        drop(eval);
        {
            let baseline = volume.strata.baseline(&grid, &volume.relief);
            volume
                .excavation
                .depth_mut()
                .edit_mask(initial.key, &one, &baseline, |col, _, _| DepthCell {
                    removed_mm: col.total_depth_mm() - 10,
                    residual_heat_uj: 0,
                })
                .unwrap();
        }
        let mut eval = RegrowthEvaluator::new(&grid, &volume, Some(&home), &sampler);
        assert_eq!(
            eval.evaluate(candidate, habitat(), &zones)
                .unwrap()
                .unwrap()
                .stage,
            GrowthStage::Tint
        );
        drop(eval);
        {
            let baseline = volume.strata.baseline(&grid, &volume.relief);
            volume
                .excavation
                .depth_mut()
                .edit_mask(initial.key, &one, &baseline, |_, _, _| DepthCell::FINISHED)
                .unwrap();
        }
        // Just the center is bare. Every other cell below the actual model
        // footprint is still thick ice, so no geometry is allowed.
        let mut eval = RegrowthEvaluator::new(&grid, &volume, Some(&home), &sampler);
        assert_eq!(
            eval.evaluate(candidate, habitat(), &zones)
                .unwrap()
                .unwrap()
                .stage,
            GrowthStage::Tint
        );
        drop(eval);

        // Controlled exact-mask fixture (not economy): expose a real disc
        // under the model, with the same E06/E94 raster & field boundaries.
        let clearing = Outline::disc(dir, 0.45, grid.radius()).unwrap();
        {
            let baseline = volume.strata.baseline(&grid, &volume.relief);
            for hex in clearing.hexes(&grid) {
                let rows = Rows::of_hex(&grid, hex);
                for piece in clearing.raster(&grid, hex, &rows) {
                    piece.for_each_patch(None, |x, y, mask| {
                        volume
                            .excavation
                            .depth_mut()
                            .edit_mask(PatchKey { hex, x, y }, mask, &baseline, |_, _, _| {
                                DepthCell::FINISHED
                            })
                            .unwrap();
                    });
                }
            }
        }
        let mut eval = RegrowthEvaluator::new(&grid, &volume, Some(&home), &sampler);
        let released = eval
            .evaluate(candidate, habitat(), &zones)
            .unwrap()
            .unwrap();
        assert_eq!(released.stage, GrowthStage::Released);
        assert_eq!(released.kind, GrowthKind::Grass);
        assert!(
            (released.ground_pos.length() - volume.relief.ground_radius(dir).unwrap()).abs()
                < 1e-10
        );
        assert!(released.visible(sampler.settings(), &zones));
        let occupied = ExclusionZones {
            players: vec![ActorZone {
                position: released.ground_pos,
                radius_m: 0.3,
            }],
            ..Default::default()
        };
        assert!(!released.visible(sampler.settings(), &occupied));
        let distant = ExclusionZones {
            players: vec![ActorZone {
                position: released.ground_pos + dir * 20.0,
                radius_m: 0.3,
            }],
            ..Default::default()
        };
        assert!(released.visible(sampler.settings(), &distant));
        let protected = ExclusionZones {
            protected: vec![ExclusionZone {
                direction: dir,
                radius_m: 0.3,
            }],
            ..Default::default()
        };
        assert_eq!(
            eval.evaluate(candidate, habitat(), &protected).unwrap(),
            None
        );
        drop(eval);

        // Staged replica of exactly those modified masks. No global
        // decoration state is saved or re-rolled.
        let (_, home2, mut joined) = world(true);
        for key in volume.excavation.depth().changed_keys() {
            joined
                .excavation
                .depth_mut()
                .install_patch(key, &volume.excavation.depth().snapshot_patch(key))
                .unwrap();
        }
        let mut eval = RegrowthEvaluator::new(&grid, &joined, Some(&home2), &sampler);
        assert_eq!(
            eval.evaluate(candidate, habitat(), &zones).unwrap(),
            Some(released)
        );
    }

    #[test]
    fn base_deck_and_corridor_protected_but_side_clearing_allowed() {
        let (grid, home, volume) = world(false);
        assert!(home.enabled);
        let sampler = RegrowthSampler::new(42, grid.radius(), settings()).unwrap();
        let eval = RegrowthEvaluator::new(&grid, &volume, Some(&home), &sampler);
        let zones = ExclusionZones::default();
        assert!(eval.protected(home.anchor, 1.0, &zones));
        let ahead = home
            .point(DVec3::new(0.0, 0.0, home.ramp_front_z() - 5.0))
            .normalize();
        assert!(eval.protected(ahead, 1.0, &zones));
        let side = home
            .point(DVec3::new(home.spec.deck_width_m * 0.5 + 10.0, 0.0, 0.0))
            .normalize();
        assert!(!eval.protected(side, 1.0, &zones));
    }
}
