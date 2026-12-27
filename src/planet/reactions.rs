//! E202: finite, local, fictional environmental ice reactions. No separate
//! terrain simulation, payout, physics or actual-world heat/device model.
//! Host adapter must use the existing single `VolumeRound::process` transaction.
use super::{
    biomes::Biome,
    excavation::{ExcavationReport, VolumeHit},
    grid::PlanetGrid,
    volume_round::VolumeRound,
};
use crate::{
    balancing::strata::ToolFamily,
    economy::volume::VolumeReceipt,
    session::{
        Role,
        types::{Cause, HexId, HitShape, SurfaceHit},
    },
    tools::thermal::ThermalHit,
};
use bevy::{math::DVec3, prelude::Resource};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const LAYOUT_VERSION: u16 = 1;
const MAGIC: &[u8; 4] = b"RE01";
const MAX_SNAPSHOT_BYTES: usize = 2 << 20;
const MAX_REGIONS: usize = 128;
const MAX_SOURCES: usize = 512;
const MAX_CANDIDATES: usize = 4096;
const MAX_PER_REGION: usize = 8;
const MAX_OFFERS: usize = 16;
// These are bounded game bookkeeping values, not real heat-source specs.
const MAX_SOURCE_BUDGET: u64 = 1_000_000_000_000_000;
const MAX_TICK_BUDGET: u64 = 100_000_000_000_000;
const MAX_REGION_M: f64 = 32.;
const MAX_PULSE_M: f64 = 8.;
const MAX_INTERVAL: u16 = 900;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReactionConfig {
    pub max_regions: u16,
    pub sources_per_region: u8,
    pub region_radius_m: f64,
    pub pulse_radius_m: f64,
    pub reveal_cover_mm: u32,
    pub source_budget_uj: u64,
    pub pulse_uj: u64,
    pub interval_ticks: u16,
    pub max_offers_per_tick: u8,
    pub max_budget_per_tick_uj: u64,
    pub min_volcanic_weight: f64,
}
impl ReactionConfig {
    pub fn validate(&self, r: f64) -> Result<(), String> {
        let count = self.max_regions as usize * self.sources_per_region as usize;
        if !r.is_finite()
            || r <= 0.
            || self.max_regions == 0
            || self.max_regions as usize > MAX_REGIONS
            || self.sources_per_region == 0
            || self.sources_per_region as usize > MAX_PER_REGION
            || count > MAX_SOURCES
            || !self.region_radius_m.is_finite()
            || self.region_radius_m <= 0.
            || self.region_radius_m > MAX_REGION_M
            || self.region_radius_m >= r * 0.25
            || !self.pulse_radius_m.is_finite()
            || self.pulse_radius_m <= 0.
            || self.pulse_radius_m > MAX_PULSE_M
            || self.pulse_radius_m > self.region_radius_m
            || self.source_budget_uj == 0
            || self.source_budget_uj > MAX_SOURCE_BUDGET
            || self.pulse_uj == 0
            || self.pulse_uj > self.source_budget_uj
            || self.interval_ticks == 0
            || self.interval_ticks > MAX_INTERVAL
            || self.max_offers_per_tick == 0
            || self.max_offers_per_tick as usize > MAX_OFFERS
            || self.max_budget_per_tick_uj == 0
            || self.max_budget_per_tick_uj > MAX_TICK_BUDGET
            || !(0. ..=1.).contains(&self.min_volcanic_weight)
        {
            return Err("E202 invalid bounded frozen environment profile".into());
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RegionId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SourceId {
    pub region: RegionId,
    pub slot: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceKind {
    Geothermal,
    BuriedLava,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceSite {
    pub slot: u8,
    pub kind: SourceKind,
    pub center: DVec3,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionSite {
    pub id: RegionId,
    pub center: DVec3,
    pub sources: Vec<SourceSite>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    pub id: SourceId,
    pub kind: SourceKind,
    pub center: DVec3,
    pub hex: HexId,
}
#[derive(Clone, Debug)]
pub struct ReactionLayout {
    config: ReactionConfig,
    identity: u64,
    profile_hash: u64,
    seed: u64,
    radius_bits: u64,
    field_count: usize,
    sites: Vec<RegionSite>,
    sources: BTreeMap<SourceId, Source>,
    by_hex: BTreeMap<HexId, Vec<SourceId>>,
    reveal_support: BTreeMap<SourceId, Vec<DVec3>>,
}
fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
fn hash_bytes(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}
fn profile_hash(round: &VolumeRound) -> Result<u64, String> {
    Ok(hash_bytes(
        &postcard::to_stdvec(&round.profile).map_err(|e| e.to_string())?,
    ))
}
fn unit(d: DVec3) -> bool {
    d.is_finite() && (d.length_squared() - 1.).abs() < 1e-8
}
fn arc(a: DVec3, b: DVec3, r: f64) -> f64 {
    a.angle_between(b) * r
}
/// Exact authored rigid-source support in reference body coordinates.
/// Both frozen ground-fit validation and current confirmed reveal must use
/// these same 33 directions; legacy test-only layouts retain centre-only.
pub(crate) fn authored_support_directions(
    center: DVec3,
    ground_radius: f64,
    radius_mm: u32,
) -> Vec<DVec3> {
    let x = center.any_orthonormal_vector();
    let z = center.cross(x).normalize();
    let radius = f64::from(radius_mm) / 1000.;
    let mut support = Vec::with_capacity(33);
    support.push(center);
    for ring in [radius * 0.5, radius] {
        let angle = ring / ground_radius;
        for i in 0..16 {
            let a = std::f64::consts::TAU * f64::from(i) / 16.;
            support.push(
                (center * angle.cos() + (x * a.cos() + z * a.sin()) * angle.sin()).normalize(),
            );
        }
    }
    support
}
impl ReactionLayout {
    /// A deterministic candidate layout from the actual frozen E107 volcanic
    /// climate and actual relief. Source sites are metadata, not visible lava
    /// assets or a new lava MaterialId; approved world props/adapter are still owed.
    /// Work capped at generation (not a per-tick planet scan).
    pub fn generate(
        round: &VolumeRound,
        grid: &PlanetGrid,
        config: ReactionConfig,
    ) -> Result<Self, String> {
        Self::generate_filtered(round, grid, config, |_| true)
    }
    /// No all-planet candidate allocation/sort. Small fixtures retain the
    /// prior stable order; large worlds take a seed-permuted bounded sample.
    /// An actual rejected art site does not consume an otherwise free region.
    pub(crate) fn generate_filtered(
        round: &VolumeRound,
        grid: &PlanetGrid,
        config: ReactionConfig,
        mut eligible: impl FnMut(&Source) -> bool,
    ) -> Result<Self, String> {
        config.validate(grid.radius())?;
        let radius = grid.radius();
        let seed = round.profile.seed.0;
        let count = grid.len() as u64;
        if count == 0 || count > u64::from(u32::MAX) {
            return Err("E202 invalid candidate grid size".into());
        }
        let mut candidates: Vec<HexId> = if grid.len() <= MAX_CANDIDATES {
            grid.ids().collect()
        } else {
            fn gcd(mut a: u64, mut b: u64) -> u64 {
                while b != 0 {
                    (a, b) = (b, a % b);
                }
                a
            }
            let start = mix(seed ^ 0x202c_01d) % count;
            let mut stride = mix(seed ^ 0xb782_3519) % (count - 1) + 1;
            while gcd(stride, count) != 1 {
                stride = if stride + 1 < count { stride + 1 } else { 1 };
            }
            (0..MAX_CANDIDATES)
                .map(|i| HexId(((start + (i as u64) * stride) % count) as u32))
                .collect()
        };
        candidates.sort_unstable_by_key(|h| {
            (
                mix(seed ^ u64::from(h.0).wrapping_mul(0x9e3779b97f4a7c15) ^ 0x202c_01d),
                *h,
            )
        });
        let mut sites: Vec<RegionSite> = Vec::new();
        for h in candidates.into_iter().take(MAX_CANDIDATES) {
            if sites.len() >= config.max_regions as usize {
                break;
            }
            let center = grid.center(h);
            let Some(bed) = round.relief.sample(center) else {
                continue;
            };
            if bed.below_coast_level
                || bed.start_weight > 0.01
                || round.biome.weights(&bed).weight(Biome::Volcanic) < config.min_volcanic_weight
            {
                continue;
            }
            if sites
                .iter()
                .any(|r| arc(r.center, center, radius) < 2. * config.region_radius_m)
            {
                continue;
            }
            let region_id = RegionId(h.0);
            let geothermal = Source {
                id: SourceId {
                    region: region_id,
                    slot: 0,
                },
                kind: SourceKind::Geothermal,
                center,
                hex: h,
            };
            if !eligible(&geothermal) {
                continue;
            }
            let mut sources = vec![SourceSite {
                slot: 0,
                kind: SourceKind::Geothermal,
                center,
            }];
            let x = center.any_orthonormal_vector();
            let z = center.cross(x).normalize();
            let offset = (config.region_radius_m - config.pulse_radius_m) * 0.66 / radius;
            if offset > 1e-7 {
                for slot in 1..config.sources_per_region {
                    let a = std::f64::consts::TAU * f64::from(slot - 1)
                        / f64::from((config.sources_per_region - 1).max(1));
                    let direction = (center * offset.cos()
                        + (x * a.cos() + z * a.sin()) * offset.sin())
                    .normalize();
                    if round
                        .relief
                        .sample(direction)
                        .is_some_and(|s| !s.below_coast_level && s.start_weight <= 0.01)
                        && eligible(&Source {
                            id: SourceId {
                                region: region_id,
                                slot,
                            },
                            kind: SourceKind::BuriedLava,
                            center: direction,
                            hex: grid.hex_at(direction),
                        })
                    {
                        sources.push(SourceSite {
                            slot,
                            kind: SourceKind::BuriedLava,
                            center: direction,
                        });
                    }
                }
            }
            sites.push(RegionSite {
                id: RegionId(h.0),
                center,
                sources,
            });
        }
        Self::from_sites(round, grid, config, sites)
    }
    /// Authoritative frozen geology can also supply actual authored source
    /// sites. Validate every footprint is wholly inside its own local region.
    /// Sites are immutable world metadata, not player/network requests.
    pub fn from_sites(
        round: &VolumeRound,
        grid: &PlanetGrid,
        config: ReactionConfig,
        mut sites: Vec<RegionSite>,
    ) -> Result<Self, String> {
        let r = grid.radius();
        config.validate(r)?;
        if round.profile.radius_m.to_bits() != r.to_bits()
            || sites.len() > config.max_regions as usize
        {
            return Err("E202 wrong world or region count".into());
        }
        sites.sort_by_key(|x| x.id);
        let mut sources = BTreeMap::new();
        let mut by_hex: BTreeMap<HexId, Vec<SourceId>> = BTreeMap::new();
        let mut prior = None;
        for i in 0..sites.len() {
            let region = &sites[i];
            if prior == Some(region.id)
                || !unit(region.center)
                || region.sources.is_empty()
                || region.sources.len() > config.sources_per_region as usize
                || sites[..i].iter().any(|other| {
                    arc(other.center, region.center, r) < 2. * config.region_radius_m - 1e-8
                })
            {
                return Err("E202 invalid/overlapping region".into());
            }
            prior = Some(region.id);
            let mut previous = BTreeSet::new();
            for site in &region.sources {
                if site.slot >= config.sources_per_region
                    || !unit(site.center)
                    || !previous.insert(site.slot)
                    || arc(region.center, site.center, r) + config.pulse_radius_m
                        > config.region_radius_m + 1e-7
                    || region.sources.iter().any(|other| {
                        other.slot != site.slot && arc(other.center, site.center, r) < 1e-5
                    })
                    || round.relief.sample(site.center).is_none()
                {
                    return Err("E202 invalid or out-of-region source footprint".into());
                }
                let id = SourceId {
                    region: region.id,
                    slot: site.slot,
                };
                let hex = grid.hex_at(site.center);
                sources.insert(
                    id,
                    Source {
                        id,
                        kind: site.kind,
                        center: site.center,
                        hex,
                    },
                );
                by_hex.entry(hex).or_default().push(id);
            }
        }
        if sources.len() > MAX_SOURCES {
            return Err("E202 source count exceeded".into());
        }
        for site in &mut sites {
            site.sources.sort_by_key(|s| s.slot);
        }
        for ids in by_hex.values_mut() {
            ids.sort();
        }
        let profile_hash = profile_hash(round)?;
        let identity = hash_bytes(
            &postcard::to_stdvec(&(LAYOUT_VERSION, profile_hash, &config, &sites))
                .map_err(|e| e.to_string())?,
        );
        Ok(Self {
            config,
            identity,
            profile_hash,
            seed: round.profile.seed.0,
            radius_bits: r.to_bits(),
            field_count: grid.len(),
            sites,
            sources,
            by_hex,
            reveal_support: BTreeMap::new(),
        })
    }
    pub fn config(&self) -> &ReactionConfig {
        &self.config
    }
    pub fn identity(&self) -> u64 {
        self.identity
    }
    pub fn sites(&self) -> &[RegionSite] {
        &self.sites
    }
    pub fn sources(&self) -> impl Iterator<Item = &Source> {
        self.sources.values()
    }
    pub fn source(&self, id: SourceId) -> Option<&Source> {
        self.sources.get(&id)
    }

    /// The new authored-source catalogue supplies the exact local art
    /// footprint, not an arbitrary center-only candidate. Bind it into
    /// layout identity and index *all* sampled ownership fields (including
    /// a neighboring chart), so the final true exposure across the rim is
    /// considered once. The existing kernel-only layouts retain their
    /// original center witness and identity.
    pub(crate) fn bind_reveal_footprints(
        mut self,
        round: &VolumeRound,
        grid: &PlanetGrid,
        footprints: BTreeMap<SourceId, u32>,
    ) -> Result<Self, String> {
        if footprints.len() != self.sources.len()
            || !self.verified_world(round, grid)
            || footprints.iter().any(|(id, &r)| {
                !self.sources.contains_key(id)
                    || r == 0
                    || f64::from(r) / 1000. > self.config.pulse_radius_m
            })
        {
            return Err("E202 invalid actual source reveal footprints".into());
        }
        let mut support = BTreeMap::new();
        for src in self.sources() {
            let ground = round
                .relief
                .ground_radius(src.center)
                .filter(|r| r.is_finite() && *r > 0.)
                .ok_or("E202 missing actual model ground support")?;
            support.insert(
                src.id,
                authored_support_directions(src.center, ground, footprints[&src.id]),
            );
        }
        self.reveal_support = support;
        let mut by_hex: BTreeMap<HexId, Vec<SourceId>> = BTreeMap::new();
        for src in self.sources() {
            for hex in self.cover_hexes(grid, src) {
                by_hex.entry(hex).or_default().push(src.id);
            }
        }
        for ids in by_hex.values_mut() {
            ids.sort();
            ids.dedup();
        }
        self.by_hex = by_hex;
        self.identity = hash_bytes(
            &postcard::to_stdvec(&(self.identity, 2_u16, &footprints))
                .map_err(|e| e.to_string())?,
        );
        Ok(self)
    }
    pub(crate) fn cover_directions<'a>(&'a self, src: &'a Source) -> &'a [DVec3] {
        self.reveal_support
            .get(&src.id)
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(&src.center))
    }
    fn cover_hexes(&self, grid: &PlanetGrid, src: &Source) -> BTreeSet<HexId> {
        self.cover_directions(src)
            .iter()
            .copied()
            .map(|d| grid.hex_at(d))
            .collect()
    }

    pub(crate) fn unchanged_cover_matches(
        &self,
        round: &VolumeRound,
        grid: &PlanetGrid,
        rows: &[SourceState],
        fields: &[HexId],
        tick: u64,
        max_active_ticks: u64,
    ) -> Result<(), String> {
        let touched = fields
            .iter()
            .flat_map(|h| self.by_hex.get(h).into_iter().flatten().copied())
            .collect::<BTreeSet<_>>();
        for id in touched {
            let row = rows
                .binary_search_by_key(&id, |r| r.source)
                .ok()
                .map(|i| rows[i])
                .ok_or("E202 missing guest source")?;
            let src = self.source(id).ok_or("E202 missing frozen guest source")?;
            if cover(self, round, grid, src)? != row.observed_cover_mm
                || row.status == SourceStatus::Dormant
                    && self
                        .cover_hexes(grid, src)
                        .iter()
                        .any(|&h| round.excavation.is_complete(h))
            {
                return Err("E202 changed source cover without confirmed sidecar".into());
            }
        }
        if rows.iter().any(|r| {
            r.status == SourceStatus::Active
                && r.trigger
                    .is_some_and(|t| tick.saturating_sub(t.tick) >= max_active_ticks)
        }) {
            return Err("E202 expired source missing confirmed sidecar".into());
        }
        Ok(())
    }

    fn same_world(&self, round: &VolumeRound, grid: &PlanetGrid) -> bool {
        self.seed == round.profile.seed.0
            && self.radius_bits == round.profile.radius_m.to_bits()
            && self.radius_bits == grid.radius().to_bits()
            && self.field_count == grid.len()
    }
    fn verified_world(&self, round: &VolumeRound, grid: &PlanetGrid) -> bool {
        self.same_world(round, grid) && profile_hash(round).ok() == Some(self.profile_hash)
    }
    fn threshold(&self) -> u32 {
        self.config.reveal_cover_mm
    }
}
fn cover(
    layout: &ReactionLayout,
    round: &VolumeRound,
    grid: &PlanetGrid,
    source: &Source,
) -> Result<u32, String> {
    let mut remaining = 0_f64;
    let baseline = round.strata.baseline(grid, &round.relief);
    for &direction in layout.cover_directions(source) {
        // Read exact confirmed depth, not a graphics sample. Avoid computing
        // 33 unnecessary relief normals per actual touched source.
        let sample = round
            .excavation
            .sample_at(grid, &baseline, direction)?
            .remaining_m();
        if !sample.is_finite() || sample < 0. {
            return Err("E202 invalid observed cover sample".into());
        }
        remaining = remaining.max(sample);
    }
    let mm = if layout.reveal_support.contains_key(&source.id) {
        // Any actual positive remaining thickness keeps a new source covered.
        // Integer cells may round-trip through metres with a tiny fp error;
        // the authoritative depth is quantized to mm, round only numerical
        // noise at integral mm, not a physically positive fractional mm.
        let mm = remaining * 1000.;
        if remaining > 0. {
            (mm - 1e-8).ceil().max(1.)
        } else {
            0.
        }
    } else {
        (remaining * 1000.).round()
    };
    if !mm.is_finite() || mm < 0. || mm > u32::MAX as f64 {
        return Err("E202 invalid observed cover".into());
    }
    Ok(mm as u32)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceStatus {
    Dormant,
    Active,
    Exhausted,
    SuppressedBaseline,
    SuppressedCompletion,
    SuppressedUnproven,
    /// Finite local administrative lifetime; no fictitious offered work.
    Expired,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Origin {
    External(Cause),
    LocalSource(SourceId),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    pub tick: u64,
    pub receipt_seq: u64,
    pub origin: Origin,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceState {
    pub source: SourceId,
    pub observed_cover_mm: u32,
    pub status: SourceStatus,
    pub remaining_uj: u64,
    pub offered_uj: u64,
    pub next_tick: Option<u64>,
    pub trigger: Option<Trigger>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReactionSnapshot {
    version: u16,
    layout: u64,
    last_tick: u64,
    last_seq: Option<u64>,
    #[serde(deserialize_with = "bounded_states")]
    rows: Vec<SourceState>,
}
fn bounded_states<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<SourceState>, D::Error> {
    use serde::de::{Error, SeqAccess, Visitor};
    struct States;
    impl<'de> Visitor<'de> for States {
        type Value = Vec<SourceState>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("bounded sorted reaction states")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            if seq.size_hint().is_some_and(|n| n > MAX_SOURCES) {
                return Err(A::Error::custom("E202 too many rows"));
            }
            let mut rows = Vec::new();
            while let Some(row) = seq.next_element()? {
                if rows.len() >= MAX_SOURCES {
                    return Err(A::Error::custom("E202 too many rows"));
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(States)
}
#[derive(Resource, Clone, Debug)]
pub struct ReactionQueue {
    layout: u64,
    last_tick: u64,
    last_seq: Option<u64>,
    rows: BTreeMap<SourceId, SourceState>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PulseOffer {
    pub source: SourceId,
    pub kind: SourceKind,
    pub center: DVec3,
    pub radius_m: f64,
    pub energy_uj: u64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedBatch {
    layout: u64,
    before_tick: u64,
    before_seq: Option<u64>,
    offers: Vec<PulseOffer>,
}
#[derive(Clone, Debug)]
pub struct BoundBatch {
    plan: PreparedBatch,
    causes: Vec<Cause>,
}
impl PreparedBatch {
    pub fn offers(&self) -> &[PulseOffer] {
        &self.offers
    }
    /// Genuine natural attribution must be the exact frozen source identity.
    /// Player/Vehicle/Robot/Dev and cross-source aliases are never accepted.
    pub fn bind_natural(
        self,
        mut cause_for: impl FnMut(SourceId) -> Option<Cause>,
    ) -> Result<BoundBatch, String> {
        let mut seen = BTreeSet::new();
        let mut causes = Vec::new();
        for offer in &self.offers {
            let cause = cause_for(offer.source).ok_or("E202 natural cause adapter unavailable")?;
            if cause != Cause::Natural(offer.source) || !seen.insert(cause) {
                return Err("E202 distinct dedicated natural causes required".into());
            }
            causes.push(cause);
        }
        Ok(BoundBatch { plan: self, causes })
    }
    /// Explicit marked fixture only: one source per tick through the real
    /// existing E97/E101 accounting using the legacy test Dev cause. Never
    /// produces a runtime actor mapping or claims live natural attribution.
    #[cfg(test)]
    fn bind_fixture(self) -> Result<BoundBatch, String> {
        if self.offers.len() > 1 {
            return Err("E202 fixture only has one legacy test cause".into());
        }
        let causes = vec![Cause::Dev; self.offers.len()];
        Ok(BoundBatch { plan: self, causes })
    }
}
impl BoundBatch {
    pub(crate) fn prepared(&self) -> &PreparedBatch {
        &self.plan
    }
    pub(crate) fn matches_before(&self, round: &VolumeRound) -> bool {
        self.plan.before_tick == round.simulation_tick
            && self.plan.before_seq == round.accounting.last_seq()
    }

    pub fn volume_hits(&self) -> Vec<VolumeHit> {
        self.plan
            .offers
            .iter()
            .zip(&self.causes)
            .map(|(p, &cause)| {
                // Existing fictional game thermal family table; not a new physics or
                // real device model. Region, shape and budget are already frozen.
                let thermal = ThermalHit {
                    family: ToolFamily::Lava,
                    energy_uj: p.energy_uj,
                };
                VolumeHit {
                    surface: SurfaceHit {
                        cause,
                        shape: HitShape::Disc {
                            center: p.center,
                            radius_m: p.radius_m,
                        },
                        max_area_m2: None,
                        thermal: Some(thermal),
                    },
                    thermal,
                }
            })
            .collect()
    }
}
impl ReactionQueue {
    pub fn begin(
        layout: &ReactionLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
    ) -> Result<Self, String> {
        if !layout.verified_world(round, grid) {
            return Err("E202 frozen layout/world mismatch".into());
        }
        let mut rows = BTreeMap::new();
        for source in layout.sources() {
            let observed_cover_mm = cover(layout, round, grid, source)?;
            // Old already bare or auto-closed sites are not retroactively made
            // into a new chain. Every eligible activation needs a real receipt.
            let dormant = observed_cover_mm > layout.threshold()
                && !layout
                    .cover_hexes(grid, source)
                    .iter()
                    .any(|&h| round.excavation.is_complete(h));
            rows.insert(
                source.id,
                SourceState {
                    source: source.id,
                    observed_cover_mm,
                    status: if dormant {
                        SourceStatus::Dormant
                    } else {
                        SourceStatus::SuppressedBaseline
                    },
                    remaining_uj: if dormant {
                        layout.config.source_budget_uj
                    } else {
                        0
                    },
                    offered_uj: 0,
                    next_tick: None,
                    trigger: None,
                },
            );
        }
        Ok(Self {
            layout: layout.identity,
            last_tick: round.simulation_tick,
            last_seq: round.accounting.last_seq(),
            rows,
        })
    }
    pub fn state(&self, id: SourceId) -> Option<&SourceState> {
        self.rows.get(&id)
    }
    pub fn states(&self) -> impl Iterator<Item = &SourceState> {
        self.rows.values()
    }
    fn plan(&self, layout: &ReactionLayout) -> Result<PreparedBatch, String> {
        let tick = self.last_tick.checked_add(1).ok_or("E202 tick overflow")?;
        // Fair deterministic oldest-due first. No recursive processing or
        // processing of newly triggered source until a later actual tick.
        let mut due: Vec<_> = self
            .rows
            .values()
            .filter(|s| s.status == SourceStatus::Active && s.next_tick.is_some_and(|t| t <= tick))
            .collect();
        due.sort_by_key(|s| (s.next_tick, s.source));
        let mut remaining = layout.config.max_budget_per_tick_uj;
        let mut offers = Vec::new();
        for s in due
            .into_iter()
            .take(layout.config.max_offers_per_tick as usize)
        {
            if remaining == 0 {
                break;
            }
            let source = layout.source(s.source).ok_or("E202 active site missing")?;
            let amount = s.remaining_uj.min(layout.config.pulse_uj).min(remaining);
            if amount == 0 {
                return Err("E202 active zero budget".into());
            }
            remaining -= amount;
            offers.push(PulseOffer {
                source: s.source,
                kind: source.kind,
                center: source.center,
                radius_m: layout.config.pulse_radius_m,
                energy_uj: amount,
            });
        }
        Ok(PreparedBatch {
            layout: self.layout,
            before_tick: self.last_tick,
            before_seq: self.last_seq,
            offers,
        })
    }
    pub fn prepare(
        &self,
        role: Role,
        layout: &ReactionLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
    ) -> Result<PreparedBatch, String> {
        if role == Role::Guest
            || self.layout != layout.identity
            || !layout.same_world(round, grid)
            || self.last_tick != round.simulation_tick
            || self.last_seq != round.accounting.last_seq()
        {
            return Err("E202 stale/wrong/non-authoritative queue".into());
        }
        self.plan(layout)
    }
    fn verify_next(
        &self,
        role: Role,
        layout: &ReactionLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
        plan: &PreparedBatch,
    ) -> Result<(), String> {
        if role == Role::Guest
            || self.layout != layout.identity
            || !layout.same_world(round, grid)
            || *plan != self.plan(layout)?
            || self.last_tick.checked_add(1) != Some(round.simulation_tick)
        {
            return Err("E202 old/foreign/non-authoritative confirmed batch".into());
        }
        Ok(())
    }
    /// Commit once, after the single real atomic world+Ledger transaction.
    /// Partial/blocked/ground heat still consumes the finite offered budget;
    /// no ground-source retry loop. Exact report heat must match planned offers.
    /// New trigger requires confirmed direct contact, actual source-cover crossing,
    /// and never a field that just completed (98% remainder or otherwise).
    pub fn finish_confirmed(
        &mut self,
        role: Role,
        layout: &ReactionLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
        bound: &BoundBatch,
        report: &ExcavationReport,
        receipt: Option<&VolumeReceipt>,
    ) -> Result<(), String> {
        self.verify_next(role, layout, round, grid, &bound.plan)?;
        let tick = round.simulation_tick;
        if bound.causes.len() != bound.plan.offers.len() {
            return Err("E202 missing source cause".into());
        }
        let seq = match receipt {
            Some(r)
                if round.accounting.last_receipt.as_ref() == Some(r)
                    && round.accounting.last_seq() == Some(r.seq)
                    && self.last_seq.unwrap_or(0).checked_add(1) == Some(r.seq)
                    && !report.deltas.is_empty() =>
            {
                Some(r.seq)
            }
            None if round.accounting.last_seq() == self.last_seq && report.deltas.is_empty() => {
                self.last_seq
            }
            _ => return Err("E202 receipt is not the actual newly confirmed volume batch".into()),
        };
        let mut natural = BTreeMap::new();
        for (p, &cause) in bound.plan.offers.iter().zip(&bound.causes) {
            if natural.insert(cause, p.source).is_some() {
                return Err("E202 duplicate natural source cause".into());
            }
            let h = report
                .heat
                .get(&cause)
                .ok_or("E202 supplied environment offer not processed")?;
            if h.offered_uj != u128::from(p.energy_uj)
                || h.applied_uj
                    .checked_add(h.blocked_uj)
                    .and_then(|v| v.checked_add(h.ground_uj))
                    != Some(h.offered_uj)
            {
                return Err("E202 actual environmental heat differs from prepared offer".into());
            }
        }
        let mut touched = BTreeSet::new();
        let mut completed = BTreeSet::new();
        let mut direct = BTreeSet::new();
        for d in &report.deltas {
            if !layout.by_hex.contains_key(&d.hex) {
                continue;
            }
            let field = round
                .excavation
                .field(d.hex)
                .ok_or("E202 unconfirmed field")?;
            if field.removed_mm_cells != d.hex_removed_mm_cells
                || field.initial_mm_cells != d.initial_mm_cells
                || field.reference_cell_area_m2.to_bits() != d.reference_cell_area_m2.to_bits()
            {
                return Err("E202 report does not match actual field ledger".into());
            }
            touched.insert(d.hex);
            if d.completed || d.auto_mm_cells.iter().any(|&v| v > 0) {
                completed.insert(d.hex);
            }
            if d.direct_mm_cells.iter().any(|&v| v > 0) {
                direct.insert((d.hex, d.cause));
            }
        }
        if let Some(r) = receipt {
            if completed
                != r.completed
                    .iter()
                    .filter(|(h, _)| layout.by_hex.contains_key(h))
                    .map(|(h, _)| *h)
                    .collect()
            {
                return Err("E202 completed field receipt mismatch".into());
            }
        }
        if touched.is_empty() && bound.plan.offers.is_empty() {
            self.last_tick = tick;
            self.last_seq = seq;
            return Ok(());
        }
        let mut staged = self.clone();
        for p in &bound.plan.offers {
            let s = staged
                .rows
                .get_mut(&p.source)
                .ok_or("E202 active source missing")?;
            s.remaining_uj = s
                .remaining_uj
                .checked_sub(p.energy_uj)
                .ok_or("E202 finite budget exhausted")?;
            s.offered_uj = s
                .offered_uj
                .checked_add(p.energy_uj)
                .ok_or("E202 pulse overflow")?;
            if s.remaining_uj == 0 {
                s.status = SourceStatus::Exhausted;
                s.next_tick = None;
            } else {
                s.next_tick = Some(
                    tick.checked_add(u64::from(layout.config.interval_ticks))
                        .ok_or("E202 next tick overflow")?,
                );
            }
        }
        // Only actual touched fields, and indexed local source IDs. Completion
        // can update observed cover but is explicitly NOT a trigger or child.
        let touched_sources = touched
            .iter()
            .flat_map(|h| layout.by_hex.get(h).into_iter().flatten().copied())
            .collect::<BTreeSet<_>>();
        for id in &touched_sources {
            let source = layout.source(*id).ok_or("E202 local source missing")?;
            let footprint_fields = layout.cover_hexes(grid, source);
            let new_cover = cover(layout, round, grid, source)?;
            let state = staged.rows.get_mut(id).ok_or("E202 source state missing")?;
            if new_cover > state.observed_cover_mm {
                return Err("E202 nonmonotone observed cover".into());
            }
            let crossed =
                state.observed_cover_mm > layout.threshold() && new_cover <= layout.threshold();
            state.observed_cover_mm = new_cover;
            if state.status != SourceStatus::Dormant {
                continue;
            }
            if footprint_fields
                .iter()
                .any(|&h| completed.contains(&h) || round.excavation.is_complete(h))
            {
                suppress(state, SourceStatus::SuppressedCompletion);
                continue;
            }
            if !crossed {
                continue;
            }
            let origin = report
                .contacts
                .iter()
                .filter_map(|c| {
                    if !footprint_fields.contains(&c.key.hex)
                        || !direct.contains(&(c.key.hex, c.cause))
                        || !c.patch_direct_m3.is_finite()
                        || c.patch_direct_m3 <= 0.
                        || !unit(c.direction)
                        || arc(source.center, c.direction, grid.radius())
                            > layout.config.pulse_radius_m + 1e-7
                    {
                        return None;
                    }
                    if let Some(parent) = natural.get(&c.cause) {
                        (parent.region == id.region && parent != id)
                            .then_some(Origin::LocalSource(*parent))
                    } else if matches!(
                        c.cause,
                        Cause::Player(_) | Cause::Vehicle(_) | Cause::Robot(_)
                    ) {
                        Some(Origin::External(c.cause))
                    } else {
                        None
                    }
                })
                .min();
            if let (Some(origin), Some(seq)) = (origin, seq) {
                state.status = SourceStatus::Active;
                state.trigger = Some(Trigger {
                    tick,
                    receipt_seq: seq,
                    origin,
                });
                state.next_tick = Some(tick.checked_add(1).ok_or("E202 next activation overflow")?);
            } else {
                suppress(state, SourceStatus::SuppressedUnproven);
            }
        }
        staged.last_tick = tick;
        staged.last_seq = seq;
        *self = staged;
        Ok(())
    }
    /// The existing process rolls geometry/accounting back on failure but may
    /// advance its tick. Keep queue budget unchanged and only advance its
    /// time when the actual receipt and all local observed covers are unchanged.
    pub fn finish_rejected_tick(
        &mut self,
        role: Role,
        layout: &ReactionLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
        plan: &PreparedBatch,
    ) -> Result<(), String> {
        self.verify_next(role, layout, round, grid, plan)?;
        if self.last_seq != round.accounting.last_seq() {
            return Err("E202 rejected batch actually booked work".into());
        }
        for src in layout.sources() {
            if cover(layout, round, grid, src)? != self.rows[&src.id].observed_cover_mm {
                return Err("E202 rejected batch changed source cover".into());
            }
        }
        self.last_tick = round.simulation_tick;
        Ok(())
    }

    /// Terminal administrative expiry at an already confirmed world tick.
    /// This consumes no heat and books no receipt. Remaining *unoffered*
    /// budget is discarded rather than turned into fictitious work.
    pub(crate) fn expire_confirmed(
        &mut self,
        role: Role,
        layout: &ReactionLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
        max_active_ticks: u64,
    ) -> Result<usize, String> {
        if max_active_ticks == 0 || max_active_ticks > 1_000_000 {
            return Err("E202 invalid frozen source lifetime".into());
        }
        // prepare() validates actual current tick/receipt/role/layout without
        // consuming any budget or changing source state.
        self.prepare(role, layout, round, grid)?;
        let mut expired = 0;
        let current_tick = self.last_tick;
        for row in self.rows.values_mut() {
            if row.status == SourceStatus::Active
                && row
                    .trigger
                    .is_some_and(|t| current_tick.saturating_sub(t.tick) >= max_active_ticks)
            {
                row.status = SourceStatus::Expired;
                row.remaining_uj = 0;
                row.next_tick = None;
                expired += 1;
            }
        }
        Ok(expired)
    }

    /// The new frozen source-catalog wrapper additionally binds the actual
    /// configured lifetime to its RE01 state. Reject a premature terminal
    /// row or a live source that already elapsed its lifetime.
    pub(crate) fn validate_expiry(&self, max_active_ticks: u64) -> Result<(), String> {
        if max_active_ticks == 0 || max_active_ticks > 1_000_000 {
            return Err("E202 invalid frozen source lifetime".into());
        }
        for row in self.rows.values() {
            if let Some(t) = row.trigger {
                let elapsed = self.last_tick.saturating_sub(t.tick) >= max_active_ticks;
                if (row.status == SourceStatus::Expired && !elapsed)
                    || (row.status == SourceStatus::Active && elapsed)
                {
                    return Err("E202 source state conflicts with frozen lifetime".into());
                }
            }
        }
        Ok(())
    }

    pub(crate) fn confirmed_stamp(&self) -> (u64, Option<u64>) {
        (self.last_tick, self.last_seq)
    }
    pub fn snapshot(&self) -> ReactionSnapshot {
        ReactionSnapshot {
            version: LAYOUT_VERSION,
            layout: self.layout,
            last_tick: self.last_tick,
            last_seq: self.last_seq,
            rows: self.rows.values().copied().collect(),
        }
    }
    pub fn encode_snapshot(&self) -> Result<Vec<u8>, String> {
        let mut b = MAGIC.to_vec();
        b.extend(postcard::to_stdvec(&self.snapshot()).map_err(|e| e.to_string())?);
        if b.len() > MAX_SNAPSHOT_BYTES {
            return Err("E202 snapshot too large".into());
        }
        Ok(b)
    }
    pub fn restore(
        layout: &ReactionLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
        snapshot: ReactionSnapshot,
    ) -> Result<Self, String> {
        Self::restore_staged(
            layout,
            round,
            grid,
            snapshot,
            round.simulation_tick,
            round.accounting.last_seq(),
        )
    }
    /// Existing E103 reversible depth checkpoint already contains all
    /// candidate physical cells; its accounting/clock are not published yet.
    fn restore_staged(
        layout: &ReactionLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
        snapshot: ReactionSnapshot,
        candidate_tick: u64,
        candidate_seq: Option<u64>,
    ) -> Result<Self, String> {
        if snapshot.version != LAYOUT_VERSION
            || snapshot.layout != layout.identity
            || !layout.verified_world(round, grid)
            || snapshot.last_tick != candidate_tick
            || snapshot.last_seq != candidate_seq
            || snapshot.rows.len() != layout.sources.len()
        {
            return Err("E202 snapshot does not match exact confirmed world".into());
        }
        let mut rows = BTreeMap::new();
        let mut previous = None;
        for s in snapshot.rows {
            if previous.is_some_and(|p| s.source <= p) {
                return Err("E202 duplicate/unsorted source state".into());
            }
            let src = layout
                .source(s.source)
                .ok_or("E202 source not in frozen layout")?;
            if s.observed_cover_mm != cover(layout, round, grid, src)?
                || s.status == SourceStatus::SuppressedCompletion
                    && !layout
                        .cover_hexes(grid, src)
                        .iter()
                        .any(|&h| round.excavation.is_complete(h))
                || matches!(
                    s.status,
                    SourceStatus::SuppressedBaseline | SourceStatus::SuppressedUnproven
                ) && s.observed_cover_mm > layout.threshold()
                    && !layout
                        .cover_hexes(grid, src)
                        .iter()
                        .any(|&h| round.excavation.is_complete(h))
                || !valid_state(layout, s, snapshot.last_tick, snapshot.last_seq)
            {
                return Err("E202 invalid source state/budget/cover".into());
            }
            previous = Some(s.source);
            rows.insert(s.source, s);
        }
        // A chain parent must already have been activated inside the same
        // immutable region before its child, never a self-loop/cross-region.
        for s in rows.values() {
            if let Some(Trigger {
                tick,
                origin: Origin::LocalSource(parent),
                ..
            }) = s.trigger
            {
                let p = rows
                    .get(&parent)
                    .filter(|r| r.offered_uj > 0)
                    .and_then(|r| r.trigger)
                    .ok_or("E202 chain without actually spent parent pulse")?;
                if parent.region != s.source.region
                    || parent == s.source
                    || p.tick >= tick
                    || p.receipt_seq >= s.trigger.unwrap().receipt_seq
                {
                    return Err("E202 cyclic/out-of-region chain".into());
                }
            }
        }
        Ok(Self {
            layout: snapshot.layout,
            last_tick: snapshot.last_tick,
            last_seq: snapshot.last_seq,
            rows,
        })
    }
    pub fn decode_snapshot(
        layout: &ReactionLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
        bytes: &[u8],
    ) -> Result<Self, String> {
        Self::decode_staged_snapshot(
            layout,
            round,
            grid,
            bytes,
            round.simulation_tick,
            round.accounting.last_seq(),
        )
    }
    pub(crate) fn decode_staged_snapshot(
        layout: &ReactionLayout,
        round: &VolumeRound,
        grid: &PlanetGrid,
        bytes: &[u8],
        candidate_tick: u64,
        candidate_seq: Option<u64>,
    ) -> Result<Self, String> {
        if bytes.len() > MAX_SNAPSHOT_BYTES || !bytes.starts_with(MAGIC) {
            return Err("E202 snapshot header/length".into());
        }
        let (snapshot, rest): (ReactionSnapshot, &[u8]) =
            postcard::take_from_bytes(&bytes[4..]).map_err(|e| e.to_string())?;
        if !rest.is_empty() {
            return Err("E202 trailing bytes".into());
        }
        Self::restore_staged(layout, round, grid, snapshot, candidate_tick, candidate_seq)
    }
}
fn suppress(s: &mut SourceState, status: SourceStatus) {
    s.status = status;
    s.remaining_uj = 0;
    s.next_tick = None;
}
fn valid_state(
    layout: &ReactionLayout,
    s: SourceState,
    last_tick: u64,
    last_seq: Option<u64>,
) -> bool {
    let budget = layout.config.source_budget_uj;
    let trigger_valid = s.trigger.is_some_and(|t| {
        t.tick > 0
            && t.tick <= last_tick
            && t.receipt_seq > 0
            && last_seq.is_some_and(|seq| t.receipt_seq <= seq)
            && match t.origin {
                Origin::External(c) => {
                    matches!(c, Cause::Player(_) | Cause::Vehicle(_) | Cause::Robot(_))
                }
                Origin::LocalSource(id) => id.region == s.source.region && id != s.source,
            }
    });
    match s.status {
        SourceStatus::Dormant => {
            s.observed_cover_mm > layout.threshold()
                && s.remaining_uj == budget
                && s.offered_uj == 0
                && s.trigger.is_none()
                && s.next_tick.is_none()
        }
        SourceStatus::Active => {
            s.observed_cover_mm <= layout.threshold()
                && s.remaining_uj > 0
                && s.remaining_uj.checked_add(s.offered_uj) == Some(budget)
                && trigger_valid
                && s.next_tick.is_some_and(|t| {
                    t > s.trigger.unwrap().tick
                        && t <= last_tick
                            .saturating_add(u64::from(layout.config.interval_ticks))
                            .saturating_add(1)
                })
        }
        SourceStatus::Exhausted => {
            s.observed_cover_mm <= layout.threshold()
                && s.remaining_uj == 0
                && s.offered_uj == budget
                && trigger_valid
                && s.next_tick.is_none()
        }
        SourceStatus::Expired => {
            s.observed_cover_mm <= layout.threshold()
                && s.remaining_uj == 0
                && s.offered_uj < budget
                && trigger_valid
                && s.next_tick.is_none()
        }
        SourceStatus::SuppressedBaseline
        | SourceStatus::SuppressedCompletion
        | SourceStatus::SuppressedUnproven => {
            s.remaining_uj == 0 && s.offered_uj == 0 && s.trigger.is_none() && s.next_tick.is_none()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{
            Balancing,
            strata::{GeneratorVersion, WorldSeed},
        },
        economy::ledger::Ledger,
        game::home_base::HomeBase,
        save::format_v4::{SaveSnapshot, SavedWorld, VolumeSave, decode_payload, encode_payload},
        session::{
            RoundInfo,
            types::{PlayerId, StateBlob},
        },
        tools::use_tool::travel,
    };
    struct Fixture {
        values: Balancing,
        grid: PlanetGrid,
        home: HomeBase,
        world: VolumeRound,
    }
    fn fixture() -> Fixture {
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let mut strata = strata.unwrap();
        strata.generator_version = GeneratorVersion::DEPOSITION;
        let profile = strata.freeze(WorldSeed(77), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let world = VolumeRound::new(profile, &grid, &home).unwrap();
        Fixture {
            values,
            grid,
            home,
            world,
        }
    }
    fn config(reveal_cover_mm: u32) -> ReactionConfig {
        ReactionConfig {
            max_regions: 4,
            sources_per_region: 3,
            region_radius_m: 1.6,
            pulse_radius_m: 0.6,
            reveal_cover_mm,
            source_budget_uj: 300_000_000,
            pulse_uj: 100_000_000,
            interval_ticks: 1,
            max_offers_per_tick: 1,
            max_budget_per_tick_uj: 100_000_000,
            min_volcanic_weight: 0.2,
        }
    }
    // Existing virtual E97 work fixture, not a weapon implementation.
    fn work(center: DVec3, radius_m: f64, player: PlayerId, energy_uj: u64) -> VolumeHit {
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj,
        };
        VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(player),
                shape: HitShape::Disc { center, radius_m },
                max_area_m2: None,
                thermal: Some(thermal),
            },
            thermal,
        }
    }
    fn initial_cover(world: &VolumeRound, grid: &PlanetGrid, dir: DVec3) -> u32 {
        (world.sample(grid, dir).unwrap().remaining_m * 1000.).round() as u32
    }
    const A: SourceId = SourceId {
        region: RegionId(7),
        slot: 0,
    };
    const B: SourceId = SourceId {
        region: RegionId(7),
        slot: 1,
    };
    fn sites(a: DVec3, b: Option<DVec3>) -> Vec<RegionSite> {
        let mut sources = vec![SourceSite {
            slot: 0,
            kind: SourceKind::Geothermal,
            center: a,
        }];
        if let Some(b) = b {
            sources.push(SourceSite {
                slot: 1,
                kind: SourceKind::BuriedLava,
                center: b,
            });
        }
        vec![RegionSite {
            id: A.region,
            center: a,
            sources,
        }]
    }
    fn roundtrip(f: &Fixture) -> VolumeRound {
        let w = &f.world;
        let saved = VolumeSave::from_excavation(
            &w.profile,
            &w.excavation,
            &w.accounting,
            w.simulation_tick,
        )
        .unwrap();
        let body = encode_payload(&SaveSnapshot {
            balancing: f.values.clone(),
            states: vec![StateBlob {
                key: "runde".into(),
                data: postcard::to_stdvec(&RoundInfo {
                    seed: w.profile.seed.0,
                })
                .unwrap(),
            }],
            world: SavedWorld::Volume(saved),
        })
        .unwrap();
        let SavedWorld::Volume(saved) = decode_payload(&body).unwrap().world else {
            panic!("actual V4 volume fixture")
        };
        let mut resumed = VolumeRound::new(saved.profile.clone(), &f.grid, &f.home).unwrap();
        resumed.excavation = saved.stage_generated_excavation(&f.grid, &resumed).unwrap();
        resumed.accounting = saved.accounting;
        resumed.simulation_tick = saved.simulation_tick;
        resumed
    }
    #[test]
    fn e202_real_boundary_exposure_combined_receipts_finite_save_resume_and_guest_guard() {
        let mut f = fixture();
        let h = f.grid.hex_at(f.home.anchor);
        let center = f.grid.center(h);
        let border = (f.grid.corners(h)[0] + f.grid.corners(h)[1]).normalize();
        let anchor = border.lerp(center, 0.12).normalize();
        let before = initial_cover(&f.world, &f.grid, anchor);
        assert!(before > 1);
        let layout =
            ReactionLayout::from_sites(&f.world, &f.grid, config(before - 1), sites(anchor, None))
                .unwrap();
        let mut q = ReactionQueue::begin(&layout, &f.world, &f.grid).unwrap();
        let mut wallet = Ledger::default();
        assert_eq!(q.state(A).unwrap().status, SourceStatus::Dormant);
        assert!(q.prepare(Role::Guest, &layout, &f.world, &f.grid).is_err());
        let plan = q.prepare(Role::Host, &layout, &f.world, &f.grid).unwrap();
        assert!(plan.offers().is_empty());
        let bound = plan.bind_fixture().unwrap();
        let (report, receipt) = f
            .world
            .process(
                &f.grid,
                &f.values,
                &mut wallet,
                &[work(anchor, 0.07, PlayerId::HOST, 1_000_000_000_000)],
            )
            .unwrap();
        assert!(receipt.is_some());
        assert!(!report.deltas.iter().any(|d| d.completed));
        assert!(initial_cover(&f.world, &f.grid, anchor) < before);
        q.finish_confirmed(
            Role::Host,
            &layout,
            &f.world,
            &f.grid,
            &bound,
            &report,
            receipt.as_ref(),
        )
        .unwrap();
        assert_eq!(q.state(A).unwrap().status, SourceStatus::Active);
        assert!(
            q.finish_confirmed(
                Role::Host,
                &layout,
                &f.world,
                &f.grid,
                &bound,
                &report,
                receipt.as_ref()
            )
            .is_err(),
            "repeated actual receipt rejected"
        );
        let plan = q.prepare(Role::Host, &layout, &f.world, &f.grid).unwrap();
        assert_eq!(plan.offers().len(), 1);
        assert!(
            plan.clone().bind_natural(|_| Some(Cause::Dev)).is_err(),
            "never permit Dev cause in production"
        );
        assert!(
            plan.clone()
                .bind_natural(|_| Some(Cause::Player(PlayerId::HOST)))
                .is_err()
        );
        let bound = plan.bind_fixture().unwrap();
        let mut hits = bound.volume_hits();
        let other = travel(
            anchor,
            anchor.any_orthonormal_vector(),
            0.9,
            f.grid.radius(),
        );
        hits.push(work(other, 0.07, PlayerId::GUEST, 1_000_000_000_000));
        let money = wallet.money;
        let (report, receipt) = f
            .world
            .process(&f.grid, &f.values, &mut wallet, &hits)
            .unwrap();
        let receipt = receipt.unwrap();
        assert!(receipt.total_money() > 0. && wallet.money > money);
        assert!(report.deltas.iter().any(|d| d.cause == Cause::Dev));
        assert!(
            report
                .deltas
                .iter()
                .any(|d| d.cause == Cause::Player(PlayerId::GUEST))
        );
        assert!(
            report
                .deltas
                .iter()
                .any(|d| d.cause == Cause::Dev && d.hex != layout.source(A).unwrap().hex),
            "local natural test pulse legitimately spans field boundary"
        );
        q.finish_confirmed(
            Role::Host,
            &layout,
            &f.world,
            &f.grid,
            &bound,
            &report,
            Some(&receipt),
        )
        .unwrap();
        assert_eq!(q.state(A).unwrap().remaining_uj, 200_000_000);
        assert_eq!(q.state(A).unwrap().offered_uj, 100_000_000);
        let bytes = q.encode_snapshot().unwrap();
        let mut resumed = roundtrip(&f);
        let mut q2 = ReactionQueue::decode_snapshot(&layout, &resumed, &f.grid, &bytes).unwrap();
        assert_eq!(q2.snapshot(), q.snapshot());
        assert_eq!(q2.encode_snapshot().unwrap(), bytes);
        let mut wallet2 = wallet.clone();
        // Both actual worlds consume precisely the same remaining game pulses
        // and receipts after an ordinary real V4 world roundtrip + queue metadata.
        for _ in 0..4 {
            let a = q.prepare(Role::Host, &layout, &f.world, &f.grid).unwrap();
            let b = q2.prepare(Role::Host, &layout, &resumed, &f.grid).unwrap();
            assert_eq!(a, b);
            let a = a.bind_fixture().unwrap();
            let b = b.bind_fixture().unwrap();
            let (ra, pa) = f
                .world
                .process(&f.grid, &f.values, &mut wallet, &a.volume_hits())
                .unwrap();
            let (rb, pb) = resumed
                .process(&f.grid, &f.values, &mut wallet2, &b.volume_hits())
                .unwrap();
            assert_eq!(ra.deltas, rb.deltas);
            assert_eq!(ra.heat, rb.heat);
            assert_eq!(pa, pb);
            q.finish_confirmed(Role::Host, &layout, &f.world, &f.grid, &a, &ra, pa.as_ref())
                .unwrap();
            q2.finish_confirmed(Role::Host, &layout, &resumed, &f.grid, &b, &rb, pb.as_ref())
                .unwrap();
            assert_eq!(q.snapshot(), q2.snapshot());
            assert_eq!(wallet.money.to_bits(), wallet2.money.to_bits());
        }
        assert_eq!(q.state(A).unwrap().status, SourceStatus::Exhausted);
        assert_eq!(
            q.state(A).unwrap().offered_uj,
            layout.config().source_budget_uj
        );
        assert!(
            q.prepare(Role::Host, &layout, &f.world, &f.grid)
                .unwrap()
                .offers()
                .is_empty()
        );
        assert_eq!(f.world.accounting, resumed.accounting);
        eprintln!(
            "E202 actual boundary+simultaneous work, original V4 resumed at receipt {}, finite {} game budget exhausted, queue {} bytes",
            receipt.seq,
            layout.config().source_budget_uj,
            bytes.len()
        );
    }
    #[test]
    fn e202_actual_completion_does_not_activate_source_or_neighbor() {
        let mut f = fixture();
        let h = f.grid.hex_at(f.home.anchor);
        let center = f.grid.center(h);
        let adjacent = f.grid.neighbors(h)[0];
        let other = f.grid.center(adjacent);
        let before = initial_cover(&f.world, &f.grid, center);
        assert!(before > 1);
        // The second region begins outside the first region's permitted extent.
        let radius = f
            .grid
            .corners(h)
            .iter()
            .map(|&d| arc(center, d, f.grid.radius()))
            .fold(0., f64::max)
            + 0.01;
        let mut cfg = config(before - 1);
        cfg.region_radius_m = 0.35;
        cfg.pulse_radius_m = 0.18;
        let mut s = sites(center, None);
        s.push(RegionSite {
            id: RegionId(8),
            center: other,
            sources: vec![SourceSite {
                slot: 0,
                kind: SourceKind::BuriedLava,
                center: other,
            }],
        });
        let layout = ReactionLayout::from_sites(&f.world, &f.grid, cfg, s).unwrap();
        let neighbor = SourceId {
            region: RegionId(8),
            slot: 0,
        };
        let mut q = ReactionQueue::begin(&layout, &f.world, &f.grid).unwrap();
        assert_eq!(q.state(A).unwrap().status, SourceStatus::Dormant);
        let neighbor_before = q.state(neighbor).unwrap().status;
        let mut wallet = Ledger::default();
        let p = q
            .prepare(Role::Host, &layout, &f.world, &f.grid)
            .unwrap()
            .bind_fixture()
            .unwrap();
        let (report, receipt) = f
            .world
            .process(
                &f.grid,
                &f.values,
                &mut wallet,
                &[work(center, radius, PlayerId::HOST, 10_000_000_000_000_000)],
            )
            .unwrap();
        assert!(receipt.is_some() && f.world.excavation.is_complete(h));
        assert!(report.deltas.iter().any(|d| d.hex == h && d.completed));
        q.finish_confirmed(
            Role::Host,
            &layout,
            &f.world,
            &f.grid,
            &p,
            &report,
            receipt.as_ref(),
        )
        .unwrap();
        assert_eq!(
            q.state(A).unwrap().status,
            SourceStatus::SuppressedCompletion
        );
        assert_eq!(q.state(neighbor).unwrap().status, neighbor_before);
        assert!(
            q.prepare(Role::Host, &layout, &f.world, &f.grid)
                .unwrap()
                .offers()
                .is_empty()
        );
        let old = ReactionQueue::begin(&layout, &f.world, &f.grid).unwrap();
        assert_eq!(
            old.state(A).unwrap().status,
            SourceStatus::SuppressedBaseline
        );
    }
    #[test]
    fn e202_deterministic_layout_budget_caps_and_malformed_snapshot_rejection() {
        let f = fixture();
        let c = config(0);
        let a = ReactionLayout::generate(&f.world, &f.grid, c.clone()).unwrap();
        let b = ReactionLayout::generate(&f.world, &f.grid, c.clone()).unwrap();
        assert_eq!(a.identity(), b.identity());
        assert_eq!(a.sites(), b.sites());
        let center = f.grid.center(HexId(0));
        let second = travel(
            center,
            center.any_orthonormal_vector(),
            0.5,
            f.grid.radius(),
        );
        let mut c = c;
        c.max_offers_per_tick = 1;
        c.max_budget_per_tick_uj = 30_000_000;
        let layout =
            ReactionLayout::from_sites(&f.world, &f.grid, c.clone(), sites(center, Some(second)))
                .unwrap();
        let mut q = ReactionQueue::begin(&layout, &f.world, &f.grid).unwrap();
        // Scheduler-only fixture of two already active, equally due rows. The
        // actual activation/accounting path is covered by the real tests above.
        for s in q.rows.values_mut() {
            s.status = SourceStatus::Active;
            s.next_tick = Some(1);
            s.remaining_uj = c.source_budget_uj;
        }
        let plan = q.prepare(Role::Host, &layout, &f.world, &f.grid).unwrap();
        assert_eq!(plan.offers().len(), 1);
        assert_eq!(plan.offers()[0].source, A);
        assert_eq!(plan.offers()[0].energy_uj, c.max_budget_per_tick_uj);
        assert_eq!(
            q.prepare(Role::Host, &layout, &f.world, &f.grid).unwrap(),
            plan
        );
        assert_eq!(
            q.state(B).unwrap().remaining_uj,
            c.source_budget_uj,
            "prepare cannot spend deferred source"
        );
        let real = ReactionQueue::begin(&layout, &f.world, &f.grid).unwrap();
        let bytes = real.encode_snapshot().unwrap();
        assert_eq!(
            ReactionQueue::decode_snapshot(&layout, &f.world, &f.grid, &bytes)
                .unwrap()
                .snapshot(),
            real.snapshot()
        );
        for n in 0..bytes.len() {
            assert!(
                ReactionQueue::decode_snapshot(&layout, &f.world, &f.grid, &bytes[..n]).is_err()
            );
        }
        let mut bad = bytes.clone();
        bad.push(0);
        assert!(ReactionQueue::decode_snapshot(&layout, &f.world, &f.grid, &bad).is_err());
        let mut bad = real.snapshot();
        bad.rows[0].remaining_uj = u64::MAX;
        assert!(ReactionQueue::restore(&layout, &f.world, &f.grid, bad).is_err());
        let mut bad = real.snapshot();
        bad.rows[0].observed_cover_mm ^= 1;
        assert!(ReactionQueue::restore(&layout, &f.world, &f.grid, bad).is_err());
        let mut bad = real.snapshot();
        bad.rows[1] = bad.rows[0];
        assert!(ReactionQueue::restore(&layout, &f.world, &f.grid, bad).is_err());
        let outside = travel(
            center,
            center.any_orthonormal_vector(),
            c.region_radius_m,
            f.grid.radius(),
        );
        assert!(
            ReactionLayout::from_sites(&f.world, &f.grid, c.clone(), sites(center, Some(outside)))
                .is_err()
        );
    }

    #[test]
    fn e202_authored_support_partial_real_removal_is_not_full_source_reveal() {
        let mut f = fixture();
        let h = f.grid.hex_at(f.home.anchor);
        let center = f.grid.center(h);
        let border = (f.grid.corners(h)[0] + f.grid.corners(h)[1]).normalize();
        let anchor = border.lerp(center, 0.12).normalize();
        let layout = ReactionLayout::from_sites(&f.world, &f.grid, config(0), sites(anchor, None))
            .unwrap()
            .bind_reveal_footprints(&f.world, &f.grid, BTreeMap::from([(A, 285)]))
            .unwrap();
        let source = layout.source(A).unwrap();
        let dirs = layout.cover_directions(source);
        assert_eq!(dirs.len(), 33);
        assert_eq!(dirs[0], anchor);
        let ground = f.world.relief.ground_radius(anchor).unwrap();
        assert_eq!(dirs, authored_support_directions(anchor, ground, 285));
        assert_eq!(
            layout.cover_hexes(&f.grid, source),
            dirs.iter().map(|&d| f.grid.hex_at(d)).collect()
        );
        let before = initial_cover(&f.world, &f.grid, anchor);
        assert!(before > 1);
        let old_max = cover(&layout, &f.world, &f.grid, source).unwrap();
        let mut queue = ReactionQueue::begin(&layout, &f.world, &f.grid).unwrap();
        let mut wallet = Ledger::default();
        let bound = queue
            .prepare(Role::Host, &layout, &f.world, &f.grid)
            .unwrap()
            .bind_fixture()
            .unwrap();
        let (report, paid) = f
            .world
            .process(
                &f.grid,
                &f.values,
                &mut wallet,
                &[work(anchor, 0.07, PlayerId::HOST, 1_000_000_000_000)],
            )
            .unwrap();
        assert!(paid.is_some() && !report.deltas.iter().any(|d| d.completed));
        assert!(initial_cover(&f.world, &f.grid, anchor) < before);
        let max = dirs
            .iter()
            .map(|&d| initial_cover(&f.world, &f.grid, d))
            .max()
            .unwrap();
        assert!(max > 0 && max <= old_max);
        queue
            .finish_confirmed(
                Role::Host,
                &layout,
                &f.world,
                &f.grid,
                &bound,
                &report,
                paid.as_ref(),
            )
            .unwrap();
        assert_eq!(queue.state(A).unwrap().observed_cover_mm, max);
        assert_eq!(queue.state(A).unwrap().status, SourceStatus::Dormant);
        assert!(
            queue
                .prepare(Role::Host, &layout, &f.world, &f.grid)
                .unwrap()
                .offers()
                .is_empty()
        );
        eprintln!(
            "E202 confirmed partial centre {} -> {}mm; original 33-point cover remains {}mm, no queue activation",
            before,
            initial_cover(&f.world, &f.grid, anchor),
            max
        );
    }

    #[test]
    fn e202_actual_confirmed_exposure_source_lifetime_expiry_never_books_extra_work() {
        let mut f = fixture();
        let h = f.grid.hex_at(f.home.anchor);
        let center = f.grid.center(h);
        let border = (f.grid.corners(h)[0] + f.grid.corners(h)[1]).normalize();
        let anchor = border.lerp(center, 0.12).normalize();
        let before = initial_cover(&f.world, &f.grid, anchor);
        assert!(before > 1);
        // Existing isolated known boundary fixture, not a production source.
        let layout =
            ReactionLayout::from_sites(&f.world, &f.grid, config(before - 1), sites(anchor, None))
                .unwrap();
        let mut q = ReactionQueue::begin(&layout, &f.world, &f.grid).unwrap();
        let mut wallet = Ledger::default();
        let plan = q
            .prepare(Role::Host, &layout, &f.world, &f.grid)
            .unwrap()
            .bind_fixture()
            .unwrap();
        let (r, paid) = f
            .world
            .process(
                &f.grid,
                &f.values,
                &mut wallet,
                &[work(anchor, 0.07, PlayerId::HOST, 1_000_000_000_000)],
            )
            .unwrap();
        assert!(paid.is_some());
        q.finish_confirmed(
            Role::Host,
            &layout,
            &f.world,
            &f.grid,
            &plan,
            &r,
            paid.as_ref(),
        )
        .unwrap();
        assert_eq!(q.state(A).unwrap().status, SourceStatus::Active);
        assert_eq!(
            q.expire_confirmed(Role::Host, &layout, &f.world, &f.grid, 1)
                .unwrap(),
            0
        );
        let plan = q.prepare(Role::Host, &layout, &f.world, &f.grid).unwrap();
        assert!(plan.clone().bind_natural(|_| Some(Cause::Dev)).is_err());
        let bound = plan.bind_fixture().unwrap();
        let (r, paid) = f
            .world
            .process(&f.grid, &f.values, &mut wallet, &bound.volume_hits())
            .unwrap();
        q.finish_confirmed(
            Role::Host,
            &layout,
            &f.world,
            &f.grid,
            &bound,
            &r,
            paid.as_ref(),
        )
        .unwrap();
        let before_expiry = (
            wallet.money,
            f.world.accounting.clone(),
            f.world.removed_m3(),
        );
        assert_eq!(q.state(A).unwrap().offered_uj, layout.config().pulse_uj);
        assert_eq!(
            q.expire_confirmed(Role::Host, &layout, &f.world, &f.grid, 1)
                .unwrap(),
            1
        );
        let terminal = q.state(A).unwrap();
        assert_eq!(terminal.status, SourceStatus::Expired);
        assert_eq!(terminal.offered_uj, layout.config().pulse_uj);
        assert_eq!(terminal.remaining_uj, 0);
        assert_eq!(
            before_expiry,
            (
                wallet.money,
                f.world.accounting.clone(),
                f.world.removed_m3()
            )
        );
        assert!(
            q.prepare(Role::Host, &layout, &f.world, &f.grid)
                .unwrap()
                .offers()
                .is_empty()
        );
        assert_eq!(
            q.expire_confirmed(Role::Host, &layout, &f.world, &f.grid, 1)
                .unwrap(),
            0
        );
        let restored = ReactionQueue::decode_snapshot(
            &layout,
            &f.world,
            &f.grid,
            &q.encode_snapshot().unwrap(),
        )
        .unwrap();
        assert_eq!(restored.snapshot(), q.snapshot());
        assert!(restored.validate_expiry(1).is_ok());
        assert!(restored.validate_expiry(2).is_err());
    }
}
