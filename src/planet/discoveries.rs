//! E199. Frozen discovery placement and authoritative observation. The
//! catalogue is metadata only: no collider, terrain edit, payout, asset
//! spawning, or independently simulated thaw can originate here.
use super::{
    biomes::Biome,
    excavation::ExcavationReport,
    grid::PlanetGrid,
    patch::{CELL_M, Outline, PatchKey, Rows},
    regrowth::ExclusionZone,
    volume_round::VolumeRound,
};
use crate::{
    economy::volume::VolumeReceipt,
    game::home_base::HomeBase,
    models::registry::{ModelSlot, anchor},
    session::{
        Role,
        types::{Cause, HexId},
    },
};
use bevy::{math::DVec3, prelude::Resource};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Layout generation version is part of every world identity.
pub const LAYOUT_VERSION: u16 = 1;
// Technical caps, not recommended game density. A malformed local profile
// must not generate a planetwide raster or unbounded allocation.
const MAX_SITES: usize = 2048;
const MAX_ATTEMPTS: usize = 65_536;
const MAX_RESERVED: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum DiscoveryFamily {
    Fossil,
    Dinosaur,
    GiantCreature,
    Treasure,
    Wreck,
    ResearchStation,
    AlienTechnology,
}
impl DiscoveryFamily {
    pub const ALL: [Self; 7] = [
        Self::Fossil,
        Self::Dinosaur,
        Self::GiantCreature,
        Self::Treasure,
        Self::Wreck,
        Self::ResearchStation,
        Self::AlienTechnology,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::Fossil => "fossil",
            Self::Dinosaur => "dinosaur",
            Self::GiantCreature => "giant_creature",
            Self::Treasure => "treasure",
            Self::Wreck => "wreck",
            Self::ResearchStation => "research_station",
            Self::AlienTechnology => "alien_technology",
        }
    }
}

/// Geometry/placement depends only on the frozen input. E200 supplies actual
/// authored dimensions when art arrives. No economy values or implicit
/// defaults: a production adapter must freeze its chosen settings per world.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilySpec {
    pub family: DiscoveryFamily,
    pub count: u16,
    pub footprint_radius_m: f64,
    pub model_height_m: f64,
    /// Minimum sampled initial ice thickness *above* the authored envelope.
    pub burial_cover_m: f64,
    /// Local hint may become visible only after a real depth change and
    /// remaining cover above the authored envelope is within this distance.
    pub outline_cover_m: f64,
    /// Eligible weighted biomes (continuous climate, not a hex lookup).
    pub biomes: [bool; 6],
    pub min_biome_weight: f64,
    pub max_slope_deg: f64,
    pub bed_tolerance_m: f64,
    pub dry_bed: bool,
    pub scanner_min_level: u8,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryConfig {
    pub family: Vec<FamilySpec>,
    pub min_gap_m: f64,
    pub attempts_per_family: u32,
}
impl DiscoveryConfig {
    pub fn validate(&self, r: f64) -> Result<(), String> {
        if !r.is_finite()
            || r <= 0.
            || self.family.len() != DiscoveryFamily::ALL.len()
            || !self.min_gap_m.is_finite()
            || self.min_gap_m < 0.
            || self.attempts_per_family == 0
            || self.attempts_per_family as usize > MAX_ATTEMPTS
            || self
                .family
                .iter()
                .map(|f| usize::from(f.count))
                .sum::<usize>()
                > MAX_SITES
        {
            return Err("E199 invalid frozen discovery limits".into());
        }
        let mut kinds = BTreeSet::new();
        for f in &self.family {
            if !kinds.insert(f.family)
                || ![
                    f.footprint_radius_m,
                    f.model_height_m,
                    f.burial_cover_m,
                    f.outline_cover_m,
                    f.bed_tolerance_m,
                ]
                .into_iter()
                .all(|n| n.is_finite() && n > 0. && n < r * 0.25)
                || !(0. ..=90.).contains(&f.max_slope_deg)
                || !(0. ..=1.).contains(&f.min_biome_weight)
                || !f.biomes.iter().any(|b| *b)
                || f.footprint_radius_m + f.model_height_m + self.min_gap_m >= r * 0.25
            {
                return Err(format!(
                    "E199 invalid {} geometry/biome spec",
                    f.family.key()
                ));
            }
        }
        Ok(())
    }
}

/// Pure frozen initial-layout reservations, never dynamic actor locations.
/// Reference-sphere meters match the shared Regrowth exclusion contract.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReservedDisk {
    pub direction: DVec3,
    pub radius_ref_m: f64,
}
impl ReservedDisk {
    fn valid(self, r: f64) -> bool {
        self.direction.is_finite()
            && (self.direction.length_squared() - 1.).abs() < 1e-8
            && self.radius_ref_m.is_finite()
            && self.radius_ref_m >= 0.
            && self.radius_ref_m < r * 0.5
    }
    fn overlaps(self, other: Self, gap: f64, r: f64) -> bool {
        self.direction.angle_between(other.direction) * r
            < self.radius_ref_m + other.radius_ref_m + gap
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DiscoveryId {
    pub world: u64,
    pub family: DiscoveryFamily,
    pub field: HexId,
}
#[derive(Clone, Debug, PartialEq)]
pub struct DiscoverySite {
    pub id: DiscoveryId,
    pub biome: Biome,
    pub direction: DVec3,
    pub ground_pos: DVec3,
    pub normal: DVec3,
    pub yaw_rad: f64,
    pub footprint_radius_m: f64,
    pub height_m: f64,
    /// Conservatively tilted/enlarged footprint on the reference sphere.
    pub footprint_ref_m: f64,
    /// Audit result of sampled virgin thickness, not current remaining mass.
    pub initial_sample_min_m: f64,
    pub fields: Vec<HexId>,
    outline_cover_m: f64,
    scanner_min_level: u8,
}
impl DiscoverySite {
    fn disk(&self) -> ReservedDisk {
        ReservedDisk {
            direction: self.direction,
            radius_ref_m: self.footprint_ref_m,
        }
    }
    pub fn nature_exclusion(&self) -> ExclusionZone {
        ExclusionZone {
            direction: self.direction,
            radius_m: self.footprint_ref_m,
        }
    }
}
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct DiscoveryLayout {
    pub world: u64,
    profile: crate::balancing::strata::WorldProfile,
    grid_len: usize,
    sites: BTreeMap<DiscoveryId, DiscoverySite>,
    by_field: BTreeMap<HexId, Vec<DiscoveryId>>,
}
fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
fn unit(x: u64) -> f64 {
    (x >> 11) as f64 * (1. / 9007199254740992.)
}
fn signature(
    round: &VolumeRound,
    config: &DiscoveryConfig,
    home: &HomeBase,
    reserved: &[ReservedDisk],
) -> Result<u64, String> {
    // Serialization is canonical here: family and reservations are sorted,
    // the frozen profile uses stable maps. This is a namespace (not a MAC).
    let bytes = postcard::to_stdvec(&(
        LAYOUT_VERSION,
        &round.profile,
        config,
        home.enabled,
        home.anchor,
        home.forward,
        home.radius_m,
        &home.spec,
        reserved,
    ))
    .map_err(|e| format!("E199 frozen signature: {e}"))?;
    Ok(bytes.into_iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    }))
}
fn virgin_depth(round: &VolumeRound, grid: &PlanetGrid, d: DVec3) -> Result<f64, String> {
    // sample_at returns the immutable generated column even for a completed
    // field. Rejoining a partially or fully melted planet cannot move finds.
    let baseline = round.strata.baseline(grid, &round.relief);
    Ok(f64::from(
        round
            .excavation
            .sample_at(grid, &baseline, d)?
            .baseline
            .total_depth_mm(),
    ) / 1000.)
}

fn candidate(
    round: &VolumeRound,
    grid: &PlanetGrid,
    world: u64,
    spec: &FamilySpec,
    h: HexId,
    hash: u64,
) -> Result<Option<DiscoverySite>, String> {
    let center = grid.center(h);
    let corners = grid.corners(h);
    let d = center
        .lerp(
            corners[(hash % corners.len() as u64) as usize],
            0.16 + unit(mix(hash)) * 0.31,
        )
        .normalize();
    if grid.hex_at(d) != h {
        return Ok(None);
    }
    let sample = round
        .relief
        .sample(d)
        .ok_or("E199 invalid generated direction")?;
    let weights = round.biome.weights(&sample);
    let biome = Biome::ALL
        .into_iter()
        .filter(|b| spec.biomes[b.index()])
        .max_by(|a, b| weights.weight(*a).total_cmp(&weights.weight(*b)))
        .ok_or("E199 missing eligible biome")?;
    if weights.weight(biome) < spec.min_biome_weight {
        return Ok(None);
    }
    let r = grid.radius();
    let slope = sample.normal.dot(d).clamp(-1., 1.);
    if slope < spec.max_slope_deg.to_radians().cos() || sample.ground_radius_m <= 0. {
        return Ok(None);
    }
    let pos = d * sample.ground_radius_m;
    let extent =
        spec.footprint_radius_m + spec.model_height_m * (1. - slope * slope).max(0.).sqrt();
    let footprint_ref =
        (extent * r / sample.ground_radius_m) * 1.05 + CELL_M * std::f64::consts::SQRT_2;
    if footprint_ref >= r * 0.25 {
        return Ok(None);
    }
    let sea = r + round.profile.strata.relief.kueste_hoehe_m;
    let mut min_depth = f64::INFINITY;
    // Bounded center + interior rings of the true model envelope; no dense
    // per-voxel world generation. Exact clearance is checked separately.
    let tx = sample.normal.any_orthonormal_vector();
    let ty = sample.normal.cross(tx).normalize();
    for ring in 0..=3 {
        for i in 0..if ring == 0 { 1 } else { 12 } {
            let a = i as f64 * std::f64::consts::TAU / 12.;
            let expected = pos + (tx * a.cos() + ty * a.sin()) * (extent * ring as f64 / 3.);
            let direction = expected.normalize();
            let bed = round
                .relief
                .ground_radius(direction)
                .ok_or("E199 missing footprint bed")?;
            if (direction * bed - expected).dot(sample.normal).abs() > spec.bed_tolerance_m
                || (spec.dry_bed && bed <= sea)
            {
                return Ok(None);
            }
            let cover = virgin_depth(round, grid, direction)?;
            min_depth = min_depth.min(cover);
            if cover < spec.model_height_m + spec.burial_cover_m {
                return Ok(None);
            }
        }
    }
    let shape = Outline::disc(d, footprint_ref, r).ok_or("E199 footprint outline invalid")?;
    let mut fields = shape.hexes(grid);
    fields.sort();
    fields.dedup();
    Ok(Some(DiscoverySite {
        id: DiscoveryId {
            world,
            family: spec.family,
            field: h,
        },
        biome,
        direction: d,
        ground_pos: pos,
        normal: sample.normal,
        yaw_rad: unit(mix(hash ^ 0x796177)) * std::f64::consts::TAU,
        footprint_radius_m: spec.footprint_radius_m,
        height_m: spec.model_height_m,
        footprint_ref_m: footprint_ref,
        initial_sample_min_m: min_depth,
        fields,
        outline_cover_m: spec.outline_cover_m,
        scanner_min_level: spec.scanner_min_level,
    }))
}
impl DiscoveryLayout {
    pub fn generate(
        round: &VolumeRound,
        grid: &PlanetGrid,
        home: &HomeBase,
        mut config: DiscoveryConfig,
        occupied: &[ReservedDisk],
    ) -> Result<Self, String> {
        let r = grid.radius();
        config.validate(r)?;
        if r != round.profile.radius_m
            || occupied.len() > MAX_RESERVED
            || occupied.iter().any(|d| !d.valid(r))
        {
            return Err("E199 mismatched frozen grid or invalid reserved area".into());
        }
        config.family.sort_by_key(|s| s.family);
        let mut reserved = occupied.to_vec();
        reserved.sort_by(|a, b| {
            a.direction
                .x
                .total_cmp(&b.direction.x)
                .then(a.direction.y.total_cmp(&b.direction.y))
                .then(a.direction.z.total_cmp(&b.direction.z))
                .then(a.radius_ref_m.total_cmp(&b.radius_ref_m))
        });
        let world = signature(round, &config, home, &reserved)?;
        let starter = &round.profile.strata.relief;
        if home.enabled {
            let deck = home
                .spec
                .deck_width_m
                .max(home.spec.deck_length_m + 2. * home.spec.ramp_length_m);
            let d = ReservedDisk {
                direction: home.anchor,
                radius_ref_m: (starter.start_korridor_radius_m + starter.start_uebergang_m)
                    .max(deck),
            };
            if !d.valid(r) {
                return Err("E199 protected base outside valid world".into());
            }
            reserved.push(d);
        }
        let mut layout = Self {
            world,
            profile: round.profile.clone(),
            grid_len: grid.len(),
            sites: BTreeMap::new(),
            by_field: BTreeMap::new(),
        };
        for spec in config.family {
            // Seeded permutation, visiting at most the configured number of
            // distinct fields without sorting/allocating a planet-scale array.
            let n = grid.len() as u64;
            let seed = mix(round.profile.seed.decoration() ^ ((spec.family as u64) << 48));
            let start = seed % n;
            let mut stride = (mix(seed) % n).max(1);
            let gcd = |mut a: u64, mut b: u64| {
                while b != 0 {
                    (a, b) = (b, a % b);
                }
                a
            };
            while gcd(stride, n) != 1 {
                stride = (stride + 1) % n;
                if stride == 0 {
                    stride = 1;
                }
            }
            let mut added = 0;
            for step in 0..n.min(u64::from(config.attempts_per_family)) {
                let h = HexId(((start + step * stride) % n) as u32);
                let hash = mix(seed ^ u64::from(h.0));
                if added == spec.count {
                    break;
                }
                let Some(site) = candidate(round, grid, world, &spec, h, hash)? else {
                    continue;
                };
                let disk = site.disk();
                if reserved
                    .iter()
                    .any(|a| a.overlaps(disk, config.min_gap_m, r))
                    || layout
                        .sites
                        .values()
                        .any(|a| a.disk().overlaps(disk, config.min_gap_m, r))
                {
                    continue;
                }
                for &field in &site.fields {
                    layout.by_field.entry(field).or_default().push(site.id);
                }
                layout.sites.insert(site.id, site);
                added += 1;
            }
            if added != spec.count {
                // Honest failure rather than silently relocating, changing
                // density, or inserting an overlapping placeholder.
                return Err(format!(
                    "E199 {}: {added}/{} within frozen search budget",
                    spec.family.key(),
                    spec.count
                ));
            }
        }
        Ok(layout)
    }
    pub(crate) fn matches_frozen_inputs(
        &self,
        round: &VolumeRound,
        config: &DiscoveryConfig,
        home: &HomeBase,
        reserved: &[ReservedDisk],
    ) -> Result<bool, String> {
        Ok(self.world == signature(round, config, home, reserved)?)
    }
    pub(crate) fn same_world(&self, round: &VolumeRound, grid: &PlanetGrid) -> bool {
        self.profile == round.profile
            && self.grid_len == grid.len()
            && grid.radius() == self.profile.radius_m
    }
    pub fn sites(&self) -> impl Iterator<Item = &DiscoverySite> {
        self.sites.values()
    }
    pub fn site(&self, id: DiscoveryId) -> Option<&DiscoverySite> {
        self.sites.get(&id)
    }
    pub fn nature_exclusions(&self) -> Vec<ExclusionZone> {
        self.sites().map(DiscoverySite::nature_exclusion).collect()
    }
    pub fn field_sites(&self, hex: HexId) -> impl Iterator<Item = DiscoveryId> + '_ {
        self.by_field.get(&hex).into_iter().flatten().copied()
    }
    /// Locally authorized scanner cue only; caller supplies actual scanner
    /// range and level. Never return every buried coordinate to a UI by
    /// default. A cue contains no name/model category until the log reveals it.
    pub fn scanner(
        &self,
        round: &VolumeRound,
        grid: &PlanetGrid,
        eye: DVec3,
        range_m: f64,
        level: u8,
        journal: &DiscoveryJournal,
    ) -> Result<Vec<ScannerCue>, String> {
        if !self.same_world(round, grid)
            || self.world != journal.world
            || !eye.is_finite()
            || !(range_m.is_finite() && range_m > 0.)
        {
            return Err("E199 invalid scanner observation".into());
        }
        let mut out = Vec::new();
        for s in self.sites() {
            if level < s.scanner_min_level || journal.entries.contains_key(&s.id) {
                continue;
            }
            // Include the real top of the object's envelope, not the full
            // hidden model, when deciding whether it is remotely in range.
            let p = s.ground_pos + s.normal * s.height_m;
            let distance = eye.distance(p);
            if distance > range_m {
                continue;
            }
            let sample = round.sample(grid, s.direction)?;
            out.push(ScannerCue {
                token: s.id,
                direction: s.direction,
                remaining_cover_m: (sample.remaining_m - s.height_m).max(0.),
                distance_m: distance,
            });
        }
        out.sort_by(|a, b| {
            a.distance_m
                .total_cmp(&b.distance_m)
                .then(a.token.cmp(&b.token))
        });
        Ok(out)
    }
}
/// Scanner token stays internal until reveal; views should not format ID fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScannerCue {
    token: DiscoveryId,
    pub direction: DVec3,
    pub remaining_cover_m: f64,
    pub distance_m: f64,
}
impl ScannerCue {
    pub(crate) fn id(&self) -> DiscoveryId {
        self.token
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevealStage {
    Buried,
    Thin,
    Exposed,
}
impl DiscoverySite {
    pub(crate) fn fully_clear(
        &self,
        round: &VolumeRound,
        grid: &PlanetGrid,
    ) -> Result<bool, String> {
        if round.sample(grid, self.direction)?.remaining_m != 0. {
            return Ok(false);
        }
        let shape = Outline::disc(self.direction, self.footprint_ref_m, grid.radius())
            .ok_or("E199 invalid clearance footprint")?;
        let baseline = round.strata.baseline(grid, &round.relief);
        for &hex in &self.fields {
            if round.excavation.is_complete(hex) {
                continue;
            }
            let rows = Rows::of_hex(grid, hex);
            for piece in shape.raster(grid, hex, &rows) {
                let mut clear = Ok(true);
                piece.for_each_patch(None, |x, y, bits| {
                    if matches!(clear, Ok(true)) {
                        clear = round
                            .excavation
                            .depth()
                            .measure_mask(PatchKey { hex, x, y }, bits, &baseline)
                            .map(|s| s.remaining_mm_cells.iter().all(|&n| n == 0))
                            .map_err(|e| e.to_string());
                    }
                });
                if !clear? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
    pub fn stage(&self, round: &VolumeRound, grid: &PlanetGrid) -> Result<RevealStage, String> {
        let sample = round.sample(grid, self.direction)?;
        if sample.remaining_m == 0. && self.fully_clear(round, grid)? {
            return Ok(RevealStage::Exposed);
        }
        if sample.removed_m > 0. && sample.remaining_m <= self.height_m + self.outline_cover_m {
            Ok(RevealStage::Thin)
        } else {
            Ok(RevealStage::Buried)
        }
    }
    /// Dynamic clearance only. A matching confirmed journal entry already
    /// proves full E97 release; the volume never refreezes that footprint.
    pub(crate) fn visual_clear_of(
        &self,
        grid: &PlanetGrid,
        occupied: &[ReservedDisk],
    ) -> Result<bool, String> {
        if occupied.iter().any(|d| !d.valid(grid.radius())) {
            return Err("E199 invalid dynamic occupancy".into());
        }
        Ok(!occupied
            .iter()
            .any(|d| d.overlaps(self.disk(), 0., grid.radius())))
    }
    /// A cosmetic full model is still suppressed where a current actor or
    /// building would intersect it. This never undoes exposure or the log.
    pub fn display_full(
        &self,
        round: &VolumeRound,
        grid: &PlanetGrid,
        occupied: &[ReservedDisk],
    ) -> Result<bool, String> {
        Ok(self.stage(round, grid)? == RevealStage::Exposed
            && self.visual_clear_of(grid, occupied)?)
    }
    /// Bounded local proxy; only after actual confirmed thaw. This is
    /// metadata for E227 material + E200 authored visual adapter, not a
    /// transparent world, and never a duplicate full mesh.
    pub fn outline_at(
        &self,
        round: &VolumeRound,
        grid: &PlanetGrid,
        eye: DVec3,
        near_m: f64,
    ) -> Result<bool, String> {
        if !(eye.is_finite() && near_m.is_finite() && near_m > 0.) {
            return Ok(false);
        }
        Ok(
            eye.distance(self.ground_pos + self.normal * self.height_m) < near_m
                && self.stage(round, grid)? == RevealStage::Thin,
        )
    }
}

/// Authoritative observation journaling; no second money or interaction state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryEntry {
    pub id: DiscoveryId,
    pub confirmed_seq: u64,
    /// Causes contributing actual material to this footprint's fields in
    /// this batch. The current report does not imply a precise last ray hit.
    pub batch_causes: Vec<Cause>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoverySnapshot {
    pub world: u64,
    pub last_seen_seq: Option<u64>,
    pub entries: Vec<DiscoveryEntry>,
}
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct DiscoveryJournal {
    world: u64,
    last_seen_seq: Option<u64>,
    entries: BTreeMap<DiscoveryId, DiscoveryEntry>,
}
impl DiscoveryJournal {
    pub fn new(layout: &DiscoveryLayout) -> Self {
        Self {
            world: layout.world,
            last_seen_seq: None,
            entries: BTreeMap::new(),
        }
    }
    pub fn entries(&self) -> impl Iterator<Item = &DiscoveryEntry> {
        self.entries.values()
    }
    pub fn entry(&self, id: DiscoveryId) -> Option<&DiscoveryEntry> {
        self.entries.get(&id)
    }
    pub fn last_seen_seq(&self) -> Option<u64> {
        self.last_seen_seq
    }
    pub fn snapshot(&self) -> DiscoverySnapshot {
        DiscoverySnapshot {
            world: self.world,
            last_seen_seq: self.last_seen_seq,
            entries: self.entries.values().cloned().collect(),
        }
    }
    /// Install persisted/host state *silently*. Do not emit announcement
    /// callbacks on snapshot, save or rejoin.
    pub fn restore(
        layout: &DiscoveryLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
        snapshot: DiscoverySnapshot,
    ) -> Result<Self, String> {
        if !layout.same_world(round, grid)
            || snapshot.world != layout.world
            || snapshot.last_seen_seq > round.accounting.last_seq()
            || snapshot.entries.len() > layout.sites.len()
        {
            return Err("E199 invalid snapshot namespace or receipt".into());
        }
        let mut entries = BTreeMap::new();
        for e in snapshot.entries {
            let site = layout
                .site(e.id)
                .ok_or("E199 snapshot refers to unknown discovery")?;
            if Some(e.confirmed_seq) > snapshot.last_seen_seq
                || e.batch_causes.is_empty()
                || e.batch_causes.windows(2).any(|p| p[0] >= p[1])
                || !site.fully_clear(round, grid)?
                || entries.insert(e.id, e).is_some()
            {
                return Err("E199 duplicate, unconfirmed or still-covered discovery".into());
            }
        }
        Ok(Self {
            world: snapshot.world,
            last_seen_seq: snapshot.last_seen_seq,
            entries,
        })
    }
    /// Strict incremental validation against the actual candidate excavation
    /// before its sparse checkpoint is committed. A previous validated guest
    /// journal remains the proof for untouched fields; newly affected sites
    /// must match the new committed depth, and old entries never disappear.
    pub(crate) fn stage_guest_delta(
        &self, layout:&DiscoveryLayout, round:&VolumeRound, grid:&PlanetGrid,
        snapshot:DiscoverySnapshot, confirmed_floor:Option<u64>, fields:&[HexId],
    ) -> Result<Self,String> {
        if !layout.same_world(round,grid) || snapshot.world != layout.world || self.world != layout.world
            || snapshot.last_seen_seq != confirmed_floor || snapshot.last_seen_seq < self.last_seen_seq
            || snapshot.entries.len() > layout.sites.len() {
            return Err("E199 invalid incremental journal scope or receipt".into());
        }
        let affected = fields.iter().flat_map(|&f| layout.field_sites(f)).collect::<BTreeSet<_>>();
        let mut entries = BTreeMap::new();
        for e in snapshot.entries {
            let site=layout.site(e.id).ok_or("E199 unknown delta discovery")?;
            if self.entries.get(&e.id).is_some_and(|prior| prior!=&e)
                || Some(e.confirmed_seq)>confirmed_floor || e.batch_causes.is_empty()
                || e.batch_causes.windows(2).any(|p|p[0]>=p[1])
                || (!self.entries.contains_key(&e.id)
                    && (!affected.contains(&e.id) || Some(e.confirmed_seq)<=self.last_seen_seq
                        || !site.fully_clear(round,grid)?))
                || entries.insert(e.id,e).is_some() {
                return Err("E199 invalid or rewritten incremental discovery".into());
            }
        }
        if self.entries.keys().any(|id|!entries.contains_key(id)){
            return Err("E199 delta dropped a confirmed discovery".into());
        }
        for id in affected {
            let site=layout.site(id).ok_or("E199 invalid field index")?;
            if site.fully_clear(round,grid)? != entries.contains_key(&id) {
                return Err("E199 changed field has omitted or invented discovery".into());
            }
        }
        Ok(Self{world:snapshot.world,last_seen_seq:snapshot.last_seen_seq,entries})
    }
    /// Call once after the ordinary authoritative E97/E101 transaction and
    /// before the confirmed report goes away. Guests never originate logs,
    /// and replaying a receipt is idempotent. Return only newly added entries.
    pub fn observe_confirmed(
        &mut self,
        role: Role,
        layout: &DiscoveryLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
        report: &ExcavationReport,
        receipt: &VolumeReceipt,
    ) -> Result<Vec<DiscoveryEntry>, String> {
        self.observe_confirmed_deltas(role, layout, round, grid, &report.deltas, receipt)
    }
    /// Real FixedUpdate TickVolume adapter: no fabricated heat report, no copy
    /// of the mass ledger. The original slice and receipt are the committed ones.
    pub fn observe_confirmed_deltas(
        &mut self,
        role: Role,
        layout: &DiscoveryLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
        deltas: &[super::excavation::VolumeDelta],
        receipt: &VolumeReceipt,
    ) -> Result<Vec<DiscoveryEntry>, String> {
        if role == Role::Guest || self.world != layout.world || !layout.same_world(round, grid) {
            return Err("E199 only host of matching world may originate discovery".into());
        }
        if self.last_seen_seq.is_some_and(|seq| receipt.seq <= seq) {
            return Ok(Vec::new());
        }
        if round.accounting.last_seq() != Some(receipt.seq)
            || round.accounting.last_receipt.as_ref() != Some(receipt)
            || deltas.is_empty()
        {
            return Err(
                "E199 discovery observation requires actual current committed receipt".into(),
            );
        }
        let mut touched = BTreeMap::<HexId, BTreeSet<Cause>>::new();
        for delta in deltas {
            let f = round
                .excavation
                .field(delta.hex)
                .ok_or("E199 confirmed batch field missing")?;
            if f.removed_mm_cells != delta.hex_removed_mm_cells
                || f.initial_mm_cells != delta.initial_mm_cells
                || f.reference_cell_area_m2.to_bits() != delta.reference_cell_area_m2.to_bits()
                || !delta
                    .direct_mm_cells
                    .iter()
                    .chain(delta.auto_mm_cells.iter())
                    .any(|&v| v > 0)
            {
                return Err("E199 confirmed batch does not match applied depth ledger".into());
            }
            touched.entry(delta.hex).or_default().insert(delta.cause);
        }
        let pending = touched
            .keys()
            .flat_map(|&hex| layout.field_sites(hex))
            .collect::<BTreeSet<_>>();
        let mut added = Vec::new();
        for id in pending {
            if self.entries.contains_key(&id) {
                continue;
            }
            let site = layout.site(id).ok_or("E199 invalid site index")?;
            if !site.fully_clear(round, grid)? {
                continue;
            }
            let mut causes = BTreeSet::new();
            for f in &site.fields {
                if let Some(c) = touched.get(f) {
                    causes.extend(c.iter().copied());
                }
            }
            if !causes.is_empty() {
                added.push(DiscoveryEntry {
                    id,
                    confirmed_seq: receipt.seq,
                    batch_causes: causes.into_iter().collect(),
                })
            }
        }
        // Validate every pending result before updating the single journal.
        self.last_seen_seq = Some(receipt.seq);
        self.entries
            .extend(added.iter().cloned().map(|e| (e.id, e)));
        Ok(added)
    }
}

/// E200 asset ownership. An actual existing registered intact ship may be
/// referenced in the wreck design study, never silently rendered as a wreck.
/// Other families have no matching authored model in this repository yet.
pub fn existing_reference(f: DiscoveryFamily) -> Option<ModelSlot> {
    if f == DiscoveryFamily::Wreck {
        Some(
            ModelSlot::new("raumschiff", "models/e226/raumschiff_lod0.glb")
                .with_lod("models/e226/raumschiff_lod1.glb", 135.)
                .with_lod("models/e226/raumschiff_lod2.glb", 405.),
        )
    } else {
        None
    }
}
pub const REQUIRED_MODEL_ANCHOR: &str = anchor::GROUND;
/// Only E200's approved authored model slots belong in this binding table.
/// RegistryPlugin owns actual import/visibility; absence means no model.
#[derive(Resource, Default)]
pub struct DiscoveryArt {
    approved: BTreeMap<DiscoveryFamily, ModelSlot>,
}
impl DiscoveryArt {
    /// Caller must first verify the actual drawable GLB and Ground anchor
    /// with the registry; this validates only the stable key/path boundary.
    pub fn install_approved(
        &mut self,
        family: DiscoveryFamily,
        slot: ModelSlot,
    ) -> Result<(), String> {
        if slot.key != family.key()
            || !slot.path.starts_with("models/discoveries/")
            || !slot.path.ends_with(".glb")
            || slot.path.contains("..")
            || slot.path.contains('\\')
        {
            return Err("E199 authored discovery model path/key contract not satisfied".into());
        }
        self.approved.insert(family, slot);
        Ok(())
    }
    pub fn model(&self, family: DiscoveryFamily) -> Option<ModelSlot> {
        self.approved.get(&family).copied()
    }
    pub(crate) fn revoke(&mut self, family: DiscoveryFamily) {
        self.approved.remove(&family);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{
            Balancing,
            strata::{ToolFamily, WorldSeed},
        },
        economy::ledger::Ledger,
        planet::{
            excavation::{VolumeHit, melt_cell},
            patch,
        },
        save::format_v4::VolumeSave,
        session::types::{HitShape, PlayerId, SurfaceHit},
        tools::thermal::ThermalHit,
    };

    // Test envelopes only, not approved production sizes or rarity settings.
    fn config() -> DiscoveryConfig {
        DiscoveryConfig {
            min_gap_m: 4.,
            attempts_per_family: 512,
            family: DiscoveryFamily::ALL
                .into_iter()
                .enumerate()
                .map(|(i, f)| {
                    let mut biomes = [false; 6];
                    biomes[i % 6] = true;
                    biomes[(i + 1) % 6] = true;
                    FamilySpec {
                        family: f,
                        count: 1,
                        footprint_radius_m: 0.6 + i as f64 * 0.08,
                        model_height_m: 0.5 + i as f64 * 0.08,
                        burial_cover_m: 2.5,
                        outline_cover_m: 0.8,
                        biomes,
                        min_biome_weight: 0.18,
                        max_slope_deg: 45.,
                        bed_tolerance_m: 0.35,
                        dry_bed: true,
                        scanner_min_level: 2,
                    }
                })
                .collect(),
        }
    }
    fn world(seed: u64) -> (Balancing, PlanetGrid, HomeBase, VolumeRound) {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(seed), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let round = VolumeRound::new(profile, &grid, &home).unwrap();
        (values, grid, home, round)
    }

    #[test]
    fn e199_three_seed_layouts_are_frozen_disjoint_and_actual_biomes() {
        let mut keys = BTreeSet::new();
        for seed in [42, 1729, 991] {
            let (_, grid, home, round) = world(seed);
            let config = config();
            let occupied = [
                ReservedDisk {
                    direction: grid.center(HexId(12)),
                    radius_ref_m: 18.,
                },
                ReservedDisk {
                    direction: grid.center(HexId(20)),
                    radius_ref_m: 12.,
                },
            ];
            let a =
                DiscoveryLayout::generate(&round, &grid, &home, config.clone(), &occupied).unwrap();
            let mut reversed = config.clone();
            reversed.family.reverse();
            let b = DiscoveryLayout::generate(
                &round,
                &grid,
                &home,
                reversed,
                &[occupied[1], occupied[0]],
            )
            .unwrap();
            assert_eq!(a, b);
            assert!(keys.insert(a.world));
            let sites = a.sites().collect::<Vec<_>>();
            assert_eq!(sites.len(), 7);
            assert_eq!(a.nature_exclusions().len(), 7);
            for (i, s) in sites.iter().enumerate() {
                let spec = config
                    .family
                    .iter()
                    .find(|f| f.family == s.id.family)
                    .unwrap();
                assert!(spec.biomes[s.biome.index()]);
                assert!(
                    round
                        .sample_full(&grid, s.direction)
                        .unwrap()
                        .biome
                        .weight(s.biome)
                        >= spec.min_biome_weight
                );
                assert!(keys.insert(
                    s.id.world ^ mix(u64::from(s.id.field.0) ^ ((s.id.family as u64) << 48))
                ));
                assert!(s.initial_sample_min_m >= spec.model_height_m + spec.burial_cover_m);
                assert!(
                    (s.ground_pos.length() - round.relief.ground_radius(s.direction).unwrap())
                        .abs()
                        < 1e-8
                );
                assert_eq!(s.stage(&round, &grid).unwrap(), RevealStage::Buried);
                assert!(!s.display_full(&round, &grid, &[]).unwrap());
                assert!(occupied.iter().all(|d| !d.overlaps(
                    s.disk(),
                    config.min_gap_m,
                    grid.radius()
                )));
                assert!(sites[..i].iter().all(|p| !p.disk().overlaps(
                    s.disk(),
                    config.min_gap_m,
                    grid.radius()
                )));
                assert!(
                    s.fields
                        .iter()
                        .all(|h| a.field_sites(*h).any(|id| id == s.id))
                );
            }
            println!(
                "E199 seed={seed} world={} families={} canonical stable layout; verified true bed/biome/cover and non-overlap",
                a.world,
                sites.len()
            );
        }
    }

    fn confirmed_heat(center: DVec3, radius_m: f64, owner: PlayerId, energy_uj: u64) -> VolumeHit {
        let thermal = ThermalHit {
            family: ToolFamily::GasMachine,
            energy_uj,
        };
        VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(owner),
                shape: HitShape::Disc { center, radius_m },
                thermal: Some(thermal),
                max_area_m2: None,
            },
            thermal,
        }
    }
    /// Accelerated test-only generic thaw via the existing fictional heat
    /// transaction. Plans one sample dose, never writes a depth or log record.
    fn thin_root(round: &VolumeRound, grid: &PlanetGrid, site: &DiscoverySite) -> VolumeHit {
        let baseline = round.strata.baseline(grid, &round.relief);
        let col = round
            .excavation
            .sample_at(grid, &baseline, site.direction)
            .unwrap();
        let area = grid.area_m2(col.key.hex) / Rows::of_hex(grid, col.key.hex).cells() as f64;
        let rules = round.rules.for_cell_area(area).unwrap();
        let (mut lo, mut hi) = (0u64, 1_000_000_000u64);
        while lo < hi {
            let m = lo + (hi - lo) / 2;
            let c = melt_cell(&col.baseline, col.cell, ToolFamily::GasMachine, m, &rules).unwrap();
            if col.baseline.remaining_mm(c.next) <= 250 {
                hi = m
            } else {
                lo = m + 1
            }
        }
        let gx = i32::from(col.key.x) * 64 + i32::from(col.x);
        let gy = i32::from(col.key.y) * 64 + i32::from(col.y);
        confirmed_heat(
            grid.from_local(col.key.hex, patch::cell_center(gx, gy)),
            CELL_M * 0.4,
            PlayerId::HOST,
            lo,
        )
    }

    #[test]
    fn e199_confirmed_thaw_reveals_once_and_snapshot_rejoin_stays_silent() {
        let (values, grid, home, mut round) = world(42);
        let config = config();
        let layout = DiscoveryLayout::generate(&round, &grid, &home, config.clone(), &[]).unwrap();
        let mut journal = DiscoveryJournal::new(&layout);
        let site = layout.sites().next().unwrap();
        let eye = site.ground_pos + site.normal * (site.height_m + 1.);
        assert!(
            layout
                .scanner(&round, &grid, eye, 5., 1, &journal)
                .unwrap()
                .is_empty()
        );
        assert!(
            layout
                .scanner(&round, &grid, -eye, 5., 2, &journal)
                .unwrap()
                .is_empty()
        );
        assert!(
            layout
                .scanner(&round, &grid, eye, 5., 2, &journal)
                .unwrap()
                .iter()
                .any(|m| m.id() == site.id)
        );
        assert!(!site.outline_at(&round, &grid, eye, 5.).unwrap());
        let mut ledger = Ledger::default();
        let pulse = thin_root(&round, &grid, site);
        let (report, receipt) = round
            .process(&grid, &values, &mut ledger, &[pulse])
            .unwrap();
        let receipt = receipt.unwrap();
        let sample = round.sample(&grid, site.direction).unwrap();
        assert!(
            (sample.remaining_m - 0.250).abs() < 0.002 && sample.removed_m > 0.,
            "{sample:?}"
        );
        assert_eq!(site.stage(&round, &grid).unwrap(), RevealStage::Thin);
        assert!(site.outline_at(&round, &grid, eye, 5.).unwrap());
        assert!(!site.outline_at(&round, &grid, -eye, 5.).unwrap());
        assert!(!site.display_full(&round, &grid, &[]).unwrap());
        assert!(
            journal
                .observe_confirmed(Role::Guest, &layout, &round, &grid, &report, &receipt)
                .is_err()
        );
        assert!(
            journal
                .observe_confirmed(Role::Host, &layout, &round, &grid, &report, &receipt)
                .unwrap()
                .is_empty()
        );

        // Both actual causes may contribute to this one ordinary confirmed
        // excavation batch. Their discovery result is one event, not two.
        let radius = site.footprint_ref_m + 0.25;
        let (report, receipt) = round
            .process(
                &grid,
                &values,
                &mut ledger,
                &[
                    confirmed_heat(site.direction, radius, PlayerId::HOST, 1_000_000),
                    confirmed_heat(site.direction, radius, PlayerId::GUEST, 400_000_000_000),
                ],
            )
            .unwrap();
        let receipt = receipt.unwrap();
        assert_eq!(site.stage(&round, &grid).unwrap(), RevealStage::Exposed);
        assert!(!site.outline_at(&round, &grid, eye, 5.).unwrap());
        assert!(site.display_full(&round, &grid, &[]).unwrap());
        assert!(
            !site
                .display_full(
                    &round,
                    &grid,
                    &[ReservedDisk {
                        direction: site.direction,
                        radius_ref_m: 1.
                    }]
                )
                .unwrap()
        );
        let first = journal
            .observe_confirmed(Role::Host, &layout, &round, &grid, &report, &receipt)
            .unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].id, site.id);
        assert_eq!(
            first[0].batch_causes,
            vec![
                Cause::Player(PlayerId::HOST),
                Cause::Player(PlayerId::GUEST)
            ]
        );
        assert!(
            journal
                .observe_confirmed(Role::Host, &layout, &round, &grid, &report, &receipt)
                .unwrap()
                .is_empty()
        );
        assert!(
            layout
                .scanner(&round, &grid, eye, 5., 2, &journal)
                .unwrap()
                .iter()
                .all(|m| m.id() != site.id)
        );

        // Use the ordinary detached V4 excavation restore used by rejoin.
        // Reconstruction reuses the unchanged virgin layout and the
        // serialized journal; snapshot installation emits no event.
        let saved = VolumeSave::from_excavation(
            &round.profile,
            &round.excavation,
            &round.accounting,
            round.simulation_tick,
        )
        .unwrap();
        let bytes = postcard::to_stdvec(&journal.snapshot()).unwrap();
        let snap: DiscoverySnapshot = postcard::from_bytes(&bytes).unwrap();
        let mut joined = VolumeRound::new(round.profile.clone(), &grid, &home).unwrap();
        joined.excavation = saved.stage_generated_excavation(&grid, &joined).unwrap();
        joined.accounting = saved.accounting.clone();
        joined.simulation_tick = saved.simulation_tick;
        let rebuilt = DiscoveryLayout::generate(&joined, &grid, &home, config, &[]).unwrap();
        assert_eq!(rebuilt, layout);
        let mut restored =
            DiscoveryJournal::restore(&rebuilt, &joined, &grid, snap.clone()).unwrap();
        assert_eq!(restored, journal);
        assert!(
            restored
                .observe_confirmed(Role::Host, &rebuilt, &joined, &grid, &report, &receipt)
                .unwrap()
                .is_empty()
        );
        let mut duplicate = snap.clone();
        duplicate.entries.push(duplicate.entries[0].clone());
        assert!(DiscoveryJournal::restore(&rebuilt, &joined, &grid, duplicate).is_err());
        let mut other_world = snap;
        other_world.world ^= 1;
        assert!(DiscoveryJournal::restore(&rebuilt, &joined, &grid, other_world).is_err());
        assert_eq!(restored.entries().count(), 1);
        println!(
            "E199 {:?}: two committed contributors, one log across receipt replay and detached V4 rejoin, actual {:.3}m3 removed",
            site.id,
            round.removed_m3()
        );
    }

    #[test]
    fn e199_no_invented_discovery_models() {
        let art = DiscoveryArt::default();
        assert!(
            DiscoveryFamily::ALL
                .into_iter()
                .all(|f| art.model(f).is_none())
        );
        assert!(
            DiscoveryFamily::ALL
                .into_iter()
                .filter(|f| *f != DiscoveryFamily::Wreck)
                .all(|f| existing_reference(f).is_none())
        );
        let r = existing_reference(DiscoveryFamily::Wreck).unwrap();
        assert!(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .join(r.path)
                .is_file()
        );
        assert_eq!(REQUIRED_MODEL_ANCHOR, "Ground");
        // The intact playable spaceship is a reference, never a wreck model.
        let mut art = DiscoveryArt::default();
        assert!(art.install_approved(DiscoveryFamily::Wreck, r).is_err());
    }
}
