//! E202: deterministic *new* frozen fictional natural source catalogue,
//! authenticated one-transaction host lifecycle and read-only guest views.
//! Never classify a basalt prop as an existing hot source or borrow a
//! Player/Vehicle/Robot/Dev identity. No second simulation or economy.
use super::{
    biomes::Biome,
    excavation::{ExcavationReport, VolumeHit},
    grid::PlanetGrid,
    reactions::{
        BoundBatch, ReactionConfig, ReactionLayout, ReactionQueue, RegionSite, Source, SourceId,
        SourceKind, SourceState, authored_support_directions,
    },
    volume_round::VolumeRound,
};
use crate::{
    balancing::strata::MaterialId,
    economy::volume::VolumeReceipt,
    save::depth::{BoundedVec, checksum},
    session::{
        Role,
        types::{Cause, HexId, StateBlob},
    },
};
use bevy::{math::DVec3, prelude::Resource};
use serde::{
    Deserialize, Serialize,
    de::{self, SeqAccess, Visitor},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

const CATALOG_VERSION: u16 = 2;
const MAGIC: &[u8; 4] = b"ER03";
const ARCHIVE_VERSION: u16 = 3;
pub const NATURAL_SOURCE_KEY: &str = "__e202_sources_v3";
const NATURAL_PREFIX: &str = "__e202_sources_";
const N: usize = MaterialId::ALL.len();
const MAX_CATALOG_BYTES: usize = 512 << 10;
const MAX_NET_SAVE_BYTES: usize = 3 << 20;
const MAX_RECORDS: usize = 512;
const MAX_REGIONS: usize = 128;
const MAX_ACTIVE_TICKS: u64 = 1_000_000;

fn bounded_vec<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>, const N: usize>(
    de: D,
) -> Result<Vec<T>, D::Error> {
    struct Bounded<T, const N: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const N: usize> Visitor<'de> for Bounded<T, N> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "at most {N} frozen E202 records")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            if seq.size_hint().is_some_and(|n| n > N) {
                return Err(de::Error::custom("E202 record bound"));
            }
            let mut rows = Vec::new();
            while let Some(row) = seq.next_element()? {
                if rows.len() == N {
                    return Err(de::Error::custom("E202 record bound"));
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
    de.deserialize_seq(Bounded::<T, N>(std::marker::PhantomData))
}
fn records<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<SourceRecord>, D::Error> {
    bounded_vec::<D, SourceRecord, MAX_RECORDS>(de)
}
fn sites<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<RegionSite>, D::Error> {
    bounded_vec::<D, RegionSite, MAX_REGIONS>(de)
}
fn queue_bytes<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<u8>, D::Error> {
    // Network/save wrapper is independently byte bounded before decoding;
    // queue's own reader additionally guarantees exact decoded row caps.
    bounded_vec::<D, u8, { 2 << 20 }>(de)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceModelContract {
    pub family_key: &'static str,
    pub ground_anchor: &'static str,
    pub visible_source_anchor: &'static str,
    pub max_footprint_mm: u32,
    pub max_height_mm: u32,
}

/// Optional separate TOML-only source policy. Existing positional Balancing,
/// CampaignSettings, ExpeditionSettings and WorldProfile stay unchanged.
/// The exact accepted settings are persisted in the new source catalogue.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NaturalReactionSettings {
    pub active_ticks: u64,
    pub config: ReactionConfig,
}
impl NaturalReactionSettings {
    pub fn validate(&self, radius_m: f64) -> Result<(), String> {
        self.config.validate(radius_m)?;
        if self.active_ticks == 0
            || self.active_ticks > MAX_ACTIVE_TICKS
            || self.config.reveal_cover_mm != 0
            || self.config.min_volcanic_weight <= 0.
        {
            return Err(
                "natural_reactions: invalid lifetime, explicit volcanic weight or complete reveal"
                    .into(),
            );
        }
        Ok(())
    }
    pub fn is_official_stock(&self) -> Result<bool, String> {
        let table: toml::Table = toml::from_str(include_str!("../../assets/balancing.toml"))
            .map_err(|e| e.to_string())?;
        let stock: Self = table
            .get("natural_reactions")
            .cloned()
            .ok_or("stock natural_reactions missing")?
            .try_into()
            .map_err(|e: toml::de::Error| e.to_string())?;
        Ok(&stock == self)
    }
}

/// Canonical authored geometry measured by tools/nature/reaction_models.py
/// from the actual original GLBs (rounded outwards). Registry/import and
/// visual approval are separate gates, never inferred from constants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NaturalSourceArtSpec {
    pub family_key: &'static str,
    pub path: &'static str,
    pub asset_sha256: [u8; 32],
    pub footprint_mm: u32,
    pub height_mm: u32,
    pub visible_source_height_m: f32,
}
const NATURAL_SOURCE_ART: [NaturalSourceArtSpec; 2] = [
    NaturalSourceArtSpec {
        family_key: "natural_geothermal_vent",
        path: "nature/reactions/natural_geothermal_vent.glb",
        asset_sha256: [
            0xf9, 0xe3, 0xc5, 0x06, 0xcd, 0xf7, 0xae, 0xb1, 0x58, 0x41, 0x58, 0x56, 0xd9, 0x09,
            0xc8, 0x0c, 0x8e, 0x8d, 0x00, 0x0e, 0x6d, 0x9c, 0x16, 0x32, 0x3f, 0xd7, 0xf5, 0x3b,
            0x13, 0x2e, 0x1d, 0x4e,
        ],
        footprint_mm: 285,
        height_mm: 113,
        visible_source_height_m: 0.045,
    },
    NaturalSourceArtSpec {
        family_key: "natural_exposed_lava_pool",
        path: "nature/reactions/natural_exposed_lava_pool.glb",
        asset_sha256: [
            0xaa, 0x47, 0x9d, 0x52, 0xde, 0xd0, 0xec, 0x0a, 0x38, 0x90, 0x6c, 0xdd, 0xea, 0xd6,
            0x41, 0x32, 0x0f, 0x7b, 0xf5, 0x64, 0xb5, 0x29, 0xc3, 0x58, 0xee, 0xea, 0xe8, 0x08,
            0xac, 0x6c, 0x7d, 0xe6,
        ],
        footprint_mm: 274,
        height_mm: 22,
        visible_source_height_m: 0.012,
    },
];
pub fn source_art_spec(kind: SourceKind) -> &'static NaturalSourceArtSpec {
    &NATURAL_SOURCE_ART[match kind {
        SourceKind::Geothermal => 0,
        SourceKind::BuriedLava => 1,
    }]
}
impl NaturalSourceArtSpec {
    /// Existing ModelRegistry caches the genuine GLB. No stand-in, no
    /// simulation or dynamic geometry. The caller must validate Scene 0,
    /// actual GroundAnchor and EnvironmentSource before claiming approval.
    pub fn model_slot(self) -> crate::models::registry::ModelSlot {
        crate::models::registry::ModelSlot::new(self.family_key, self.path)
    }
}

/// A new logically existing geological feature, independent of render
/// visibility. Art contract is an explicit requirement, NOT an assertion
/// native presentation has been approved. Actual direction/ground/cover are
/// derived from frozen terrain; stable ID and envelope are persisted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRecord {
    pub source: SourceId,
    pub kind: SourceKind,
    pub direction: DVec3,
    pub ground_mm: u64,
    pub normal: DVec3,
    pub initial_cover_mm: u32,
    pub max_footprint_mm: u32,
    pub max_height_mm: u32,
}
impl SourceRecord {
    pub fn model_contract(&self) -> SourceModelContract {
        SourceModelContract {
            family_key: source_art_spec(self.kind).family_key,
            ground_anchor: "GroundAnchor",
            visible_source_anchor: "EnvironmentSource",
            max_footprint_mm: self.max_footprint_mm,
            max_height_mm: self.max_height_mm,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrozenReactionCatalog {
    version: u16,
    layout: u64,
    config: ReactionConfig,
    max_active_ticks: u64,
    #[serde(deserialize_with = "sites")]
    sites: Vec<RegionSite>,
    #[serde(deserialize_with = "records")]
    records: Vec<SourceRecord>,
}

fn rounded_mm(m: f64) -> Option<u64> {
    let mm = (m * 1000.).round();
    (mm.is_finite() && mm >= 0. && mm < (u64::MAX as f64)).then_some(mm as u64)
}

fn record_for(
    world: &VolumeRound,
    grid: &PlanetGrid,
    config: &ReactionConfig,
    s: &Source,
) -> Option<SourceRecord> {
    let bed = world.relief.sample(s.center)?;
    // True volcanic, dry, non-starter geological location, not any model
    // or neighboring arbitrary region. Every source's own footprint agrees.
    let footprint = (config.pulse_radius_m * 0.5).clamp(0.01, 1.0);
    if footprint > config.pulse_radius_m {
        return None;
    }
    // Immutable upper envelope relative to the authored exact model size.
    let height = match s.kind {
        SourceKind::Geothermal => footprint * 0.45,
        SourceKind::BuriedLava => footprint * 0.10,
    };
    let width_mm = u32::try_from(rounded_mm(footprint)?).ok()?;
    let height_mm = u32::try_from(rounded_mm(height)?).ok()?;
    let art = source_art_spec(s.kind);
    if width_mm < art.footprint_mm || height_mm < art.height_mm {
        // Cannot resize a previously authored family or silently protrude
        // beyond the selected frozen source profile.
        return None;
    }
    let footprint = f64::from(width_mm) / 1000.;
    let x = s.center.any_orthonormal_vector();
    let z = s.center.cross(x).normalize();
    let angle = footprint / grid.radius();
    let mut min_cover = u32::MAX;
    let mut directions = vec![s.center];
    for tangent in [x, -x, z, -z] {
        directions.push((s.center * angle.cos() + tangent * angle.sin()).normalize());
    }
    // Ground contact is the actual body-space oriented tangent plane of
    // the imported rigid sculpture; raw radial height differences would
    // wrongly reject clean sloped ground and accept deep clipping on bumps.
    let ground_point = s.center * bed.ground_radius_m;
    // Actual model extends below y=0 by 24mm/17.65mm. A stricter support
    // tolerance retains a buried base and visible shallow molten centre.
    // Same exact 33 points later checked against confirmed ice remaining;
    // only one generation-time ground-fit check, not a per-frame scan.
    let support = authored_support_directions(s.center, bed.ground_radius_m, art.footprint_mm);
    for &d in &support {
        let h = world.relief.ground_radius(d)?;
        let signed_plane_error = (d * h - ground_point).dot(bed.normal);
        if !signed_plane_error.is_finite() || signed_plane_error.abs() > 0.008 {
            return None;
        }
    }
    directions.extend(support.into_iter().skip(1));
    for d in directions {
        let local = world.relief.sample(d)?;
        if local.below_coast_level
            || local.start_weight > 0.01
            || world.biome.weights(&local).weight(Biome::Volcanic) < config.min_volcanic_weight
            || local.normal.dot(d) < 0.80
            || (local.ground_radius_m - bed.ground_radius_m).abs() > footprint * 0.6
        {
            return None;
        }
        let actual = world.sample(grid, d).ok()?;
        // Initial thickness stays the same on restore/rejoin; never choose
        // new sites from current visual coverage.
        let initial = u32::try_from(rounded_mm(actual.remaining_m + actual.removed_m)?).ok()?;
        if initial <= config.reveal_cover_mm.checked_add(height_mm)? {
            return None;
        }
        min_cover = min_cover.min(initial);
    }
    Some(SourceRecord {
        source: s.id,
        kind: s.kind,
        direction: s.center,
        ground_mm: rounded_mm(bed.ground_radius_m)?,
        normal: bed.normal,
        initial_cover_mm: min_cover,
        max_footprint_mm: width_mm,
        max_height_mm: height_mm,
    })
}

impl FrozenReactionCatalog {
    /// Explicit new-world generator path only. A reload without this
    /// persisted catalogue has no verified earlier source identity; don't
    /// create a retrospective new source because old ice has already melted.
    pub fn generate_new(
        role: Role,
        world: &VolumeRound,
        grid: &PlanetGrid,
        config: ReactionConfig,
        max_active_ticks: u64,
    ) -> Result<Self, String> {
        if role == Role::Guest
            || world.simulation_tick != 0
            || world.accounting.last_seq().is_some()
            || world.excavation.field_ledgers().next().is_some()
        {
            return Err("E202 source catalogue requires new authoritative world".into());
        }
        Self::derive(world, grid, config, max_active_ticks)
    }
    fn derive(
        world: &VolumeRound,
        grid: &PlanetGrid,
        config: ReactionConfig,
        max_active_ticks: u64,
    ) -> Result<Self, String> {
        config.validate(grid.radius())?;
        if max_active_ticks == 0
            || max_active_ticks > MAX_ACTIVE_TICKS
            || config.min_volcanic_weight <= 0.
            || config.reveal_cover_mm != 0
        {
            return Err("E202 invalid frozen source lifetime/volcanic gate".into());
        }
        let layout = ReactionLayout::generate_filtered(world, grid, config.clone(), |source| {
            record_for(world, grid, &config, source).is_some()
        })?;
        let records = layout
            .sources()
            .map(|s| {
                record_for(world, grid, &config, s)
                    .ok_or("E202 accepted geological source became invalid".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let layout = layout.bind_reveal_footprints(
            world,
            grid,
            records
                .iter()
                .map(|r| (r.source, source_art_spec(r.kind).footprint_mm))
                .collect(),
        )?;
        Ok(Self {
            version: CATALOG_VERSION,
            layout: layout.identity(),
            config,
            max_active_ticks,
            sites: layout.sites().to_vec(),
            records,
        })
    }
    pub fn records(&self) -> &[SourceRecord] {
        &self.records
    }
    pub fn identity(&self) -> u64 {
        self.layout
    }
    pub fn lifetime_ticks(&self) -> u64 {
        self.max_active_ticks
    }
    pub fn validate_world(
        &self,
        world: &VolumeRound,
        grid: &PlanetGrid,
    ) -> Result<ReactionLayout, String> {
        // This is a one-time verify of the persisted catalog, not new
        // placement on load. The actual generated baseline evidence is
        // compared exactly to the already frozen records.
        if self.version != CATALOG_VERSION
            || self.records.len() > MAX_RECORDS
            || self.sites.len() > MAX_REGIONS
        {
            return Err("E202 catalogue version/bounds".into());
        }
        let expected = Self::derive(world, grid, self.config.clone(), self.max_active_ticks)?;
        if &expected != self {
            return Err(
                "E202 persisted source identity/placement differs from actual frozen geology"
                    .into(),
            );
        }
        ReactionLayout::from_sites(world, grid, self.config.clone(), self.sites.clone())?
            .bind_reveal_footprints(
                world,
                grid,
                self.records
                    .iter()
                    .map(|r| (r.source, source_art_spec(r.kind).footprint_mm))
                    .collect(),
            )
    }
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        postcard::to_io(self, BoundedVec::new(MAX_CATALOG_BYTES))
            .map(|b| b.into_inner())
            .map_err(|e| e.to_string())
    }
    pub fn decode(bytes: &[u8], world: &VolumeRound, grid: &PlanetGrid) -> Result<Self, String> {
        if bytes.len() > MAX_CATALOG_BYTES {
            return Err("E202 catalogue exceeds bound".into());
        }
        let (catalog, rest): (Self, &[u8]) =
            postcard::take_from_bytes(bytes).map_err(|e| e.to_string())?;
        if !rest.is_empty() {
            return Err("E202 trailing catalogue bytes".into());
        }
        catalog.validate_world(world, grid)?;
        Ok(catalog)
    }
}

/// Verified by the actual asset importer from original authored GLB
/// registration/anchors/bounds. The canonical art is present; manifest
/// alone is not import or visual approval. Never use a basalt prop.
/// The central importer supplies these facts only after actual checks.
#[derive(Clone, Debug)]
pub struct ApprovedSourceAsset {
    pub family_key: String,
    pub asset_sha256: [u8; 32],
    pub ground_anchor: String,
    pub visible_source_anchor: String,
    pub footprint_mm: u32,
    pub height_mm: u32,
}
/// Exact original authored file witness at local host preflight. Compare
/// actual deployed bytes against the small compiled reference pair, whose
/// anchors/bounds/hash are validated by the reproducible authoring audit.
/// This does not claim Bevy-native visual acceptance: renderer verifies its
/// own Scene 0 and anchors before displaying it. No alternate art/fallback.
pub(crate) fn verified_packaged_art(
    catalog: &FrozenReactionCatalog,
) -> Result<Vec<ApprovedSourceAsset>, String> {
    const VENT: &[u8] = include_bytes!("../../assets/nature/reactions/natural_geothermal_vent.glb");
    const POOL: &[u8] =
        include_bytes!("../../assets/nature/reactions/natural_exposed_lava_pool.glb");
    let mut verified = Vec::<ApprovedSourceAsset>::new();
    for r in catalog.records() {
        let spec = source_art_spec(r.kind);
        if verified.iter().any(|a| a.family_key == spec.family_key) {
            continue;
        }
        let original = match r.kind {
            SourceKind::Geothermal => VENT,
            SourceKind::BuriedLava => POOL,
        };
        let path = std::path::Path::new("assets").join(spec.path);
        // Bounded before allocation, then recheck exact bytes; no uncontrolled
        // user-supplied path or arbitrary file format.
        if std::fs::metadata(&path)
            .map_err(|e| format!("{}: {e}", spec.path))?
            .len()
            != original.len() as u64
        {
            return Err(format!(
                "E202 original source file length differs: {}",
                spec.path
            ));
        }
        if std::fs::read(&path).map_err(|e| format!("{}: {e}", spec.path))? != original {
            return Err(format!(
                "E202 original source file bytes differ: {}",
                spec.path
            ));
        }
        verified.push(ApprovedSourceAsset {
            family_key: spec.family_key.into(),
            asset_sha256: spec.asset_sha256,
            ground_anchor: "GroundAnchor".into(),
            visible_source_anchor: "EnvironmentSource".into(),
            footprint_mm: spec.footprint_mm,
            height_mm: spec.height_mm,
        });
    }
    Ok(verified)
}

fn verify_asset(records: &[SourceRecord], assets: &[ApprovedSourceAsset]) -> Result<(), String> {
    if records.is_empty() {
        return Err("E202 no eligible actual frozen geological sources".into());
    }
    if assets.len() > 2 {
        return Err("E202 duplicate/foreign source asset proofs".into());
    }
    let mut distinct = BTreeSet::new();
    for a in assets {
        if !records
            .iter()
            .any(|r| r.model_contract().family_key == a.family_key)
            || !distinct.insert(a.family_key.as_str())
            || a.asset_sha256 == [0; 32]
            || a.footprint_mm == 0
            || a.height_mm == 0
        {
            return Err("E202 invalid actual authored source proof".into());
        }
    }
    for row in records {
        let m = row.model_contract();
        let a = assets
            .iter()
            .find(|a| a.family_key == m.family_key)
            .ok_or_else(|| format!("E202 missing approved actual {} asset", m.family_key))?;
        let art = source_art_spec(row.kind);
        if a.ground_anchor != m.ground_anchor
            || a.visible_source_anchor != m.visible_source_anchor
            || a.asset_sha256 != art.asset_sha256
            || a.footprint_mm != art.footprint_mm
            || a.height_mm != art.height_mm
            || a.footprint_mm > m.max_footprint_mm
            || a.height_mm > m.max_height_mm
        {
            return Err(format!(
                "E202 authored {} violates frozen source/model envelope",
                m.family_key
            ));
        }
    }
    Ok(())
}
fn natural_bindings(
    catalog: &FrozenReactionCatalog,
    mut cause_for: impl FnMut(SourceId) -> Option<Cause>,
) -> Result<BTreeMap<SourceId, Cause>, String> {
    let mut distinct = BTreeSet::new();
    let mut bindings = BTreeMap::new();
    for s in catalog.records() {
        let cause =
            cause_for(s.source).ok_or("E202 dedicated natural attribution not installed")?;
        if cause != Cause::Natural(s.source) || !distinct.insert(cause) {
            return Err("E202 natural source cannot impersonate existing actor or Dev".into());
        }
        bindings.insert(s.source, cause);
    }
    Ok(bindings)
}

/// Independent exact cumulative physical natural removal. E128's actual
/// no-credit accounting sidecar must match both arrays, including a zero-rank
/// campaign. No reconstruction from budget offered or current geometry.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NaturalMass {
    pub direct: [u128; N],
    pub auto: [u128; N],
}
impl NaturalMass {
    fn observe(
        &mut self,
        report: &ExcavationReport,
        batch: &BoundBatch,
        paid: Option<&VolumeReceipt>,
    ) -> Result<(), String> {
        for d in &report.deltas {
            let Cause::Natural(id) = d.cause else {
                continue;
            };
            if paid.is_none() || !batch.prepared().offers().iter().any(|p| p.source == id) {
                return Err(
                    "E202 natural amount lacks the actual prepared confirmed source".into(),
                );
            }
            for i in 0..N {
                self.direct[i] = self.direct[i]
                    .checked_add(d.direct_mm_cells[i])
                    .ok_or("E202 direct natural mass overflow")?;
                self.auto[i] = self.auto[i]
                    .checked_add(d.auto_mm_cells[i])
                    .ok_or("E202 automatic natural mass overflow")?;
            }
        }
        Ok(())
    }
    pub fn verify(
        &self,
        audit: Option<&crate::economy::geology_income::GeologyIncome>,
    ) -> Result<(), String> {
        crate::economy::geology_income::verify_natural_mass(audit, self.direct, self.auto)
    }
    fn extends(&self, prior: &Self) -> bool {
        (0..N).all(|i| self.direct[i] >= prior.direct[i] && self.auto[i] >= prior.auto[i])
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Persisted {
    version: u16,
    catalog: FrozenReactionCatalog,
    mass: NaturalMass,
    #[serde(deserialize_with = "queue_bytes")]
    queue: Vec<u8>,
}
fn encode_state(
    catalog: &FrozenReactionCatalog,
    queue: &ReactionQueue,
    mass: &NaturalMass,
) -> Result<Vec<u8>, String> {
    let staged = Persisted {
        version: ARCHIVE_VERSION,
        catalog: catalog.clone(),
        mass: mass.clone(),
        queue: queue.encode_snapshot()?,
    };
    let bytes = postcard::to_io(&staged, BoundedVec::new(MAX_NET_SAVE_BYTES - 4))
        .map_err(|e| e.to_string())?
        .into_inner();
    let mut result = MAGIC.to_vec();
    result.extend_from_slice(&bytes);
    Ok(result)
}
fn decode_payload(bytes: &[u8]) -> Result<Persisted, String> {
    if bytes.len() > MAX_NET_SAVE_BYTES || !bytes.starts_with(MAGIC) {
        return Err("E202 persisted runtime bounds/header".into());
    }
    let (state, rest): (Persisted, &[u8]) =
        postcard::take_from_bytes(&bytes[4..]).map_err(|e| e.to_string())?;
    if !rest.is_empty() || state.version != ARCHIVE_VERSION {
        return Err("E202 persisted runtime version/trailing data".into());
    }
    Ok(state)
}
fn decode_state(
    bytes: &[u8],
    world: &VolumeRound,
    grid: &PlanetGrid,
) -> Result<
    (
        FrozenReactionCatalog,
        ReactionLayout,
        ReactionQueue,
        NaturalMass,
    ),
    String,
> {
    let state = decode_payload(bytes)?;
    let layout = state.catalog.validate_world(world, grid)?;
    let queue = ReactionQueue::decode_snapshot(&layout, world, grid, &state.queue)?;
    queue.validate_expiry(state.catalog.max_active_ticks)?;
    state.mass.verify(world.geology_income.as_ref())?;
    Ok((state.catalog, layout, queue, state.mass))
}

struct Installed {
    epoch: u64,
    catalog: FrozenReactionCatalog,
    layout: ReactionLayout,
    queue: ReactionQueue,
    mass: NaturalMass,
    causes: BTreeMap<SourceId, Cause>,
    pending: Option<BoundBatch>,
    revision: u64,
}

/// Host-only authority. The ordinary default is inactive, even if a
/// volcanic region exists, until both actual persistent source catalog and
/// verified dedicated natural attribution/approved art are provided.
#[derive(Resource, Default)]
pub struct ReactionRuntime {
    installed: Option<Installed>,
    fault: Option<String>,
}
impl ReactionRuntime {
    pub(crate) fn prepare_fresh(
        settings: &NaturalReactionSettings,
        world: &VolumeRound,
        grid: &PlanetGrid,
    ) -> Result<Option<Self>, String> {
        settings.validate(grid.radius())?;
        let catalog = FrozenReactionCatalog::generate_new(
            Role::Host,
            world,
            grid,
            settings.config.clone(),
            settings.active_ticks,
        )?;
        if catalog.records().is_empty() {
            return Ok(None);
        }
        let assets = verified_packaged_art(&catalog)?;
        Self::install_new(Role::Host, 0, catalog, world, grid, &assets, |id| {
            Some(Cause::Natural(id))
        })
        .map(Some)
    }
    pub fn install_new(
        role: Role,
        epoch: u64,
        catalog: FrozenReactionCatalog,
        world: &VolumeRound,
        grid: &PlanetGrid,
        assets: &[ApprovedSourceAsset],
        cause_for: impl FnMut(SourceId) -> Option<Cause>,
    ) -> Result<Self, String> {
        if role == Role::Guest
            || world.simulation_tick != 0
            || world.accounting.last_seq().is_some()
        {
            return Err("E202 new source runtime only on true fresh authoritative world".into());
        }
        let layout = catalog.validate_world(world, grid)?;
        verify_asset(catalog.records(), assets)?;
        let causes = natural_bindings(&catalog, cause_for)?;
        let queue = ReactionQueue::begin(&layout, world, grid)?;
        Ok(Self {
            installed: Some(Installed {
                epoch,
                catalog,
                layout,
                queue,
                mass: NaturalMass::default(),
                causes,
                pending: None,
                revision: 0,
            }),
            fault: None,
        })
    }
    pub fn restore(
        role: Role,
        epoch: u64,
        bytes: &[u8],
        world: &VolumeRound,
        grid: &PlanetGrid,
        assets: &[ApprovedSourceAsset],
        cause_for: impl FnMut(SourceId) -> Option<Cause>,
    ) -> Result<Self, String> {
        if role == Role::Guest {
            return Err("E202 guest cannot install host queue".into());
        }
        let (catalog, layout, queue, mass) = decode_state(bytes, world, grid)?;
        verify_asset(catalog.records(), assets)?;
        let causes = natural_bindings(&catalog, cause_for)?;
        Ok(Self {
            installed: Some(Installed {
                epoch,
                catalog,
                layout,
                queue,
                mass,
                causes,
                pending: None,
                revision: 0,
            }),
            fault: None,
        })
    }
    pub fn active(&self, epoch: u64) -> bool {
        self.fault.is_none() && self.installed.as_ref().is_some_and(|i| i.epoch == epoch)
    }
    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }
    pub fn revision(&self, epoch: u64) -> Option<u64> {
        self.installed
            .as_ref()
            .filter(|i| i.epoch == epoch && self.fault.is_none())
            .map(|i| i.revision)
    }
    /// Append exactly once immediately before existing VolumeRound::process.
    /// No new transaction; no budget spend yet. A failed stage faults queue;
    /// ordinary gameplay remains owned by the core.
    pub fn prepare_tick(
        &mut self,
        role: Role,
        epoch: u64,
        world: &VolumeRound,
        grid: &PlanetGrid,
    ) -> Result<Vec<VolumeHit>, String> {
        if self.installed.is_none() {
            return Ok(Vec::new());
        }
        if role == Role::Guest || !self.active(epoch) {
            return Err("E202 stale/non-authoritative runtime".into());
        }
        let result: Result<Vec<VolumeHit>, String> = (|| {
            let i = self.installed.as_mut().unwrap();
            if i.pending.is_some() {
                return Err("E202 duplicate pending source stage".to_string());
            }
            let expired = i.queue.expire_confirmed(
                role,
                &i.layout,
                world,
                grid,
                i.catalog.max_active_ticks,
            )?;
            if expired > 0 {
                i.revision = i.revision.checked_add(1).ok_or("E202 revision overflow")?;
            }
            let batch = i
                .queue
                .prepare(role, &i.layout, world, grid)?
                .bind_natural(|id| i.causes.get(&id).copied())?;
            let hits = batch.volume_hits();
            i.pending = Some(batch);
            Ok(hits)
        })();
        if let Err(e) = &result {
            self.fault = Some(e.clone());
        }
        result
    }
    pub(crate) fn authorized_pending_offers(
        &self,
        role: Role,
        epoch: u64,
        world: &VolumeRound,
    ) -> Result<Vec<VolumeHit>, String> {
        if role == Role::Guest || !self.active(epoch) {
            return Err("E202 no active host source authority".into());
        }
        let i = self.installed.as_ref().unwrap();
        let batch = i
            .pending
            .as_ref()
            .filter(|b| b.matches_before(world))
            .ok_or("E202 stale/missing real prepared source batch")?;
        Ok(batch.volume_hits())
    }
    pub fn natural_mass(&self, epoch: u64) -> Option<&NaturalMass> {
        self.installed
            .as_ref()
            .filter(|i| i.epoch == epoch && self.fault.is_none())
            .map(|i| &i.mass)
    }
    pub fn frozen_records(&self, epoch: u64) -> Option<(u64, &[SourceRecord])> {
        self.installed
            .as_ref()
            .filter(|i| i.epoch == epoch && self.fault.is_none())
            .map(|i| (i.catalog.identity(), i.catalog.records()))
    }
    pub fn confirmed_rows(&self, epoch: u64) -> Option<(&[SourceRecord], Vec<SourceState>)> {
        self.installed
            .as_ref()
            .filter(|i| i.epoch == epoch && self.fault.is_none())
            .map(|i| (i.catalog.records(), i.queue.states().copied().collect()))
    }
    pub(crate) fn rebind_epoch(&mut self, epoch: u64) {
        if let Some(i) = self.installed.as_mut() {
            i.epoch = epoch;
        }
    }

    pub fn finish_confirmed(
        &mut self,
        role: Role,
        epoch: u64,
        world: &VolumeRound,
        grid: &PlanetGrid,
        report: &ExcavationReport,
        receipt: Option<&VolumeReceipt>,
    ) -> Result<(), String> {
        self.finish(role, epoch, world, grid, Some((report, receipt)))
    }
    pub fn finish_rejected(
        &mut self,
        role: Role,
        epoch: u64,
        world: &VolumeRound,
        grid: &PlanetGrid,
    ) -> Result<(), String> {
        self.finish(role, epoch, world, grid, None)
    }
    fn finish(
        &mut self,
        role: Role,
        epoch: u64,
        world: &VolumeRound,
        grid: &PlanetGrid,
        confirmed: Option<(&ExcavationReport, Option<&VolumeReceipt>)>,
    ) -> Result<(), String> {
        if self.installed.is_none() {
            return Ok(());
        }
        if role == Role::Guest || !self.active(epoch) {
            return Err("E202 stale/non-authoritative runtime".into());
        }
        let result: Result<(), String> = (|| {
            let i = self.installed.as_mut().unwrap();
            let batch = i
                .pending
                .take()
                .ok_or("E202 missing prepared batch; never rebook an already confirmed world")?;
            // Only compare rows when actual touched work or offers can change
            // them; ordinary empty ticks advance queue time but no transport
            // revision. Expiry is an independent confirmed-tick state change.
            let changed_candidates = confirmed.is_some_and(|(r, _)| !r.deltas.is_empty())
                || !batch.prepared().offers().is_empty();
            let before = changed_candidates.then(|| i.queue.states().copied().collect::<Vec<_>>());
            let mut natural_mass = i.mass.clone();
            match confirmed {
                Some((report, receipt)) => {
                    natural_mass.observe(report, &batch, receipt)?;
                    natural_mass.verify(world.geology_income.as_ref())?;
                    i.queue
                        .finish_confirmed(role, &i.layout, world, grid, &batch, report, receipt)?;
                }
                None => {
                    i.queue
                        .finish_rejected_tick(role, &i.layout, world, grid, batch.prepared())?
                }
            }
            let expired = i.queue.expire_confirmed(
                role,
                &i.layout,
                world,
                grid,
                i.catalog.max_active_ticks,
            )?;
            if expired > 0
                || natural_mass != i.mass
                || before.is_some_and(|b| !b.iter().copied().eq(i.queue.states().copied()))
            {
                i.revision = i.revision.checked_add(1).ok_or("E202 revision overflow")?;
            }
            i.mass = natural_mass;
            Ok(())
        })();
        if let Err(e) = &result {
            self.fault = Some(e.clone());
        }
        result
    }
    /// Invoke only on actual completed tick for save/snapshot. A runtime
    /// fault or half-prepared batch is an explicit error, never silently
    /// omit the already observed lifetime/finite spend.
    pub fn capture(
        &self,
        role: Role,
        epoch: u64,
        world: &VolumeRound,
        grid: &PlanetGrid,
    ) -> Result<Option<Vec<u8>>, String> {
        let Some(i) = self.installed.as_ref() else {
            return Ok(None);
        };
        if role == Role::Guest || !self.active(epoch) || i.pending.is_some() {
            return Err("E202 invalid/pending/faulted confirmed runtime capture".into());
        }
        i.queue.prepare(role, &i.layout, world, grid)?;
        i.queue.validate_expiry(i.catalog.max_active_ticks)?;
        i.mass.verify(world.geology_income.as_ref())?;
        Ok(Some(encode_state(&i.catalog, &i.queue, &i.mass)?))
    }
}

/// Immutable display-only guest snapshot. Integrator must install only
/// the actual authenticated matching atomic volume/receipt state, and
/// discard on new local SnapshotEpoch. No methods to plan or mutate work.
#[derive(Resource, Clone)]
pub struct GuestReactionView {
    epoch: u64,
    catalog: FrozenReactionCatalog,
    layout: ReactionLayout,
    rows: Vec<SourceState>,
    mass: NaturalMass,
    last_tick: u64,
    last_seq: Option<u64>,
    digest: u64,
}
impl GuestReactionView {
    pub fn from_confirmed(
        role: Role,
        epoch: u64,
        bytes: &[u8],
        world: &VolumeRound,
        grid: &PlanetGrid,
    ) -> Result<Self, String> {
        if role != Role::Guest {
            return Err("E202 guest display requires guest role".into());
        }
        let (catalog, layout, queue, mass) = decode_state(bytes, world, grid)?;
        Ok(Self {
            epoch,
            catalog,
            layout,
            rows: queue.states().copied().collect(),
            mass,
            last_tick: world.simulation_tick,
            last_seq: world.accounting.last_seq(),
            digest: checksum(bytes),
        })
    }
    /// On source-state revision in the same authenticated session, keep the
    /// already verified immutable catalogue; don't rescan candidate regions
    /// each pulse. Exact cover/receipt/queue verification still happens once
    /// when the atomic host delta has actually installed the matching world.
    pub fn apply_confirmed(
        &mut self,
        role: Role,
        epoch: u64,
        bytes: &[u8],
        world: &VolumeRound,
        grid: &PlanetGrid,
    ) -> Result<(), String> {
        *self = self.stage_successor(
            role,
            epoch,
            Some(bytes),
            world,
            grid,
            world.simulation_tick,
            world.accounting.last_seq(),
            &[],
            world.geology_income.as_ref(),
        )?;
        Ok(())
    }
    /// Called within existing reversible E97 depth checkpoint, with the
    /// exact prospective E101 tick, receipt floor and E128 audit sidecar.
    pub(crate) fn stage_successor(
        &self,
        role: Role,
        epoch: u64,
        bytes: Option<&[u8]>,
        world: &VolumeRound,
        grid: &PlanetGrid,
        candidate_tick: u64,
        candidate_seq: Option<u64>,
        changed_fields: &[HexId],
        audit: Option<&crate::economy::geology_income::GeologyIncome>,
    ) -> Result<Self, String> {
        if role != Role::Guest
            || epoch != self.epoch
            || candidate_tick < self.last_tick
            || candidate_seq < self.last_seq
        {
            return Err("E202 stale guest source view".into());
        }
        let mut next = self.clone();
        if let Some(bytes) = bytes {
            let state = decode_payload(bytes)?;
            if state.catalog != self.catalog || !state.mass.extends(&self.mass) {
                return Err(
                    "E202 changed/reversed immutable guest catalogue or natural mass".into(),
                );
            }
            let queue = ReactionQueue::decode_staged_snapshot(
                &self.layout,
                world,
                grid,
                &state.queue,
                candidate_tick,
                candidate_seq,
            )?;
            queue.validate_expiry(self.catalog.max_active_ticks)?;
            let rows = queue.states().copied().collect::<Vec<_>>();
            validate_rows_forward(&self.rows, &rows)?;
            next.rows = rows;
            next.mass = state.mass;
            next.digest = checksum(bytes);
        } else {
            self.layout.unchanged_cover_matches(
                world,
                grid,
                &self.rows,
                changed_fields,
                candidate_tick,
                self.catalog.max_active_ticks,
            )?;
        }
        next.mass.verify(audit)?;
        next.last_tick = candidate_tick;
        next.last_seq = candidate_seq;
        Ok(next)
    }
    pub(crate) fn rebind_epoch(&mut self, epoch: u64) {
        self.epoch = epoch;
    }
    pub fn frozen_records(&self, epoch: u64) -> Option<(u64, &[SourceRecord])> {
        (self.epoch == epoch).then_some((self.catalog.identity(), self.catalog.records()))
    }
    pub fn natural_mass(&self, epoch: u64) -> Option<&NaturalMass> {
        (self.epoch == epoch).then_some(&self.mass)
    }
    pub fn confirmed(&self, epoch: u64) -> Option<(&[SourceRecord], &[SourceState])> {
        (self.epoch == epoch).then_some((self.catalog.records(), self.rows.as_slice()))
    }
    pub fn witness_identity(&self) -> (u64, u64) {
        (self.layout.identity(), self.digest)
    }
}

/// Existing save and atomic E103 extensions use one bounded key. A missing
/// sidecar is valid only for a world without actual natural removal/audit.
pub(crate) fn take_archive(blobs: &mut Vec<StateBlob>) -> Result<Option<Vec<u8>>, String> {
    let indices = blobs
        .iter()
        .enumerate()
        .filter(|(_, b)| b.key.starts_with(NATURAL_PREFIX))
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    match indices.as_slice() {
        [] => Ok(None),
        [i] if blobs[*i].key == NATURAL_SOURCE_KEY
            && blobs[*i].data.len() <= MAX_NET_SAVE_BYTES =>
        {
            let data = blobs.remove(*i).data;
            decode_payload(&data)?;
            Ok(Some(data))
        }
        _ => Err("E202 incompatible, duplicate or oversized source state".into()),
    }
}
fn require_campaign_source(
    mode: Option<&crate::session::mode::ModeRecord>,
    frozen: Option<&crate::session::FrozenCampaignProfile>,
    research: Option<&crate::economy::research::ResearchState>,
) -> Result<(), String> {
    if mode.is_none_or(|m| m.mode() != crate::session::mode::WorldMode::Campaign)
        || frozen.is_none()
        || research.is_none()
    {
        return Err("E202 source archive requires exact campaign authority".into());
    }
    research
        .unwrap()
        .confirmed_geology_rank(frozen.unwrap().settings())?;
    Ok(())
}
pub(crate) fn append_confirmed_archive(
    world: &bevy::prelude::World,
    blobs: &mut Vec<StateBlob>,
    prior: Option<u64>,
    force: bool,
) -> Result<Option<u64>, String> {
    if blobs.iter().any(|b| b.key.starts_with(NATURAL_PREFIX)) {
        return Err("E202 duplicate source sidecar".into());
    }
    let volume = world
        .get_resource::<super::ice::IceWorld>()
        .and_then(|i| i.volume());
    let Some(runtime) = world.get_resource::<ReactionRuntime>() else {
        if prior.is_some() {
            return Err("E202 lost active source in same transfer".into());
        }
        NaturalMass::default().verify(volume.and_then(|v| v.geology_income.as_ref()))?;
        return Ok(None);
    };
    require_campaign_source(
        world.get_resource::<crate::session::mode::ModeRecord>(),
        world.get_resource::<crate::session::FrozenCampaignProfile>(),
        world.get_resource::<crate::economy::research::ResearchState>(),
    )?;
    let volume = volume.ok_or("E202 source has no actual volume round")?;
    let epoch = world.resource::<crate::session::SnapshotEpoch>().0;
    let role = *world.resource::<Role>();
    if role == Role::Guest {
        return Err("E202 guest cannot emit source archive".into());
    }
    let revision = runtime
        .revision(epoch)
        .ok_or("E202 missing/faulted active source revision")?;
    runtime
        .natural_mass(epoch)
        .ok_or("E202 source mass missing")?
        .verify(volume.geology_income.as_ref())?;
    if force || prior != Some(revision) {
        let data = runtime
            .capture(role, epoch, volume, world.resource::<PlanetGrid>())?
            .ok_or("E202 active source archive missing")?;
        blobs.push(StateBlob {
            key: NATURAL_SOURCE_KEY.into(),
            data,
        });
    }
    Ok(Some(revision))
}
pub(crate) fn host_source_changed(world: &bevy::prelude::World, prior: Option<u64>) -> bool {
    let revision = world.get_resource::<ReactionRuntime>().and_then(|r| {
        world
            .get_resource::<crate::session::SnapshotEpoch>()
            .and_then(|e| r.revision(e.0))
    });
    revision != prior
}
pub(crate) fn prepare_saved_archive(
    bytes: Option<Vec<u8>>,
    volume: Option<&VolumeRound>,
    grid: &PlanetGrid,
    mode: Option<&crate::session::mode::ModeRecord>,
    frozen: Option<&crate::session::FrozenCampaignProfile>,
    research: Option<&crate::economy::research::ResearchState>,
) -> Result<Option<ReactionRuntime>, String> {
    let Some(bytes) = bytes else {
        NaturalMass::default().verify(volume.and_then(|v| v.geology_income.as_ref()))?;
        return Ok(None);
    };
    require_campaign_source(mode, frozen, research)?;
    let volume = volume.ok_or("E202 source archive without physical volume")?;
    let payload = decode_payload(&bytes)?;
    let assets = verified_packaged_art(&payload.catalog)?;
    ReactionRuntime::restore(Role::Host, 0, &bytes, volume, grid, &assets, |id| {
        Some(Cause::Natural(id))
    })
    .map(Some)
}
pub(crate) fn prepare_guest_archive(
    bytes: Option<Vec<u8>>,
    volume: &VolumeRound,
    grid: &PlanetGrid,
    mode: Option<&crate::session::mode::ModeRecord>,
    frozen: Option<&crate::session::FrozenCampaignProfile>,
    research: Option<&crate::economy::research::ResearchState>,
) -> Result<Option<GuestReactionView>, String> {
    let Some(bytes) = bytes else {
        NaturalMass::default().verify(volume.geology_income.as_ref())?;
        return Ok(None);
    };
    require_campaign_source(mode, frozen, research)?;
    let payload = decode_payload(&bytes)?;
    verified_packaged_art(&payload.catalog)?;
    GuestReactionView::from_confirmed(Role::Guest, 0, &bytes, volume, grid).map(Some)
}
pub(crate) fn preserve_saved_archive(
    old: Option<&ReactionRuntime>,
    next: Option<&ReactionRuntime>,
) -> Result<(), String> {
    match (
        old.and_then(|r| r.installed.as_ref()),
        next.and_then(|r| r.installed.as_ref()),
    ) {
        (None, None) => Ok(()),
        (Some(old), Some(next)) => {
            let before = old.queue.states().copied().collect::<Vec<_>>();
            let after = next.queue.states().copied().collect::<Vec<_>>();
            // Records and queue snapshots are immutable owner history, not
            // new generated sites from the current save path.
            if old.catalog != next.catalog
                || !next.mass.extends(&old.mass)
                || next.queue.confirmed_stamp().0 < old.queue.confirmed_stamp().0
                || next.queue.confirmed_stamp().1 < old.queue.confirmed_stamp().1
            {
                return Err("E202 persisted source catalogue/mass changed".into());
            }
            validate_rows_forward(&before, &after)
        }
        _ => Err("E202 persisted planet added/removed frozen source catalogue".into()),
    }
}
pub(crate) fn preserve_guest_archive(
    old: Option<&GuestReactionView>,
    next: Option<&GuestReactionView>,
) -> Result<(), String> {
    match (old, next) {
        (None, None) => Ok(()),
        (Some(old), Some(next)) => {
            if old.catalog != next.catalog
                || next.last_tick < old.last_tick
                || next.last_seq < old.last_seq
                || !next.mass.extends(&old.mass)
            {
                return Err("E202 same-world source snapshot rewrites frozen state".into());
            }
            validate_rows_forward(&old.rows, &next.rows)
        }
        // New source data is not introduced retrospectively by rejoin and
        // prior installed data cannot disappear from the same world.
        _ => Err("E202 same-world source snapshot added/removed a frozen catalogue".into()),
    }
}
pub(crate) fn prepare_guest_delta(
    world: &bevy::prelude::World,
    bytes: Option<Vec<u8>>,
    volume: &VolumeRound,
    grid: &PlanetGrid,
    tick: u64,
    seq: Option<u64>,
    changed_fields: &[HexId],
    audit: Option<&crate::economy::geology_income::GeologyIncome>,
) -> Result<Option<GuestReactionView>, String> {
    match world.get_resource::<GuestReactionView>() {
        None if bytes.is_none() => {
            NaturalMass::default().verify(audit)?;
            Ok(None)
        }
        None => Err("E202 live delta has a new source catalogue; require baseline snapshot".into()),
        Some(old) => old
            .stage_successor(
                *world.resource::<Role>(),
                world.resource::<crate::session::SnapshotEpoch>().0,
                bytes.as_deref(),
                volume,
                grid,
                tick,
                seq,
                changed_fields,
                audit,
            )
            .map(Some),
    }
}
pub(crate) fn install_guest_archive(
    world: &mut bevy::prelude::World,
    next: Option<GuestReactionView>,
) {
    world.remove_resource::<GuestReactionView>();
    if let Some(mut view) = next {
        view.rebind_epoch(world.resource::<crate::session::SnapshotEpoch>().0);
        world.insert_resource(view);
    }
}
pub(crate) fn install_saved_archive(
    world: &mut bevy::prelude::World,
    next: Option<ReactionRuntime>,
) {
    world.remove_resource::<ReactionRuntime>();
    if let Some(mut runtime) = next {
        runtime.rebind_epoch(world.resource::<crate::session::SnapshotEpoch>().0);
        world.insert_resource(runtime);
    }
}
fn validate_rows_forward(old: &[SourceState], new: &[SourceState]) -> Result<(), String> {
    if old.len() != new.len() {
        return Err("E202 source row count changed".into());
    }
    use super::reactions::SourceStatus::*;
    for (old, new) in old.iter().zip(new) {
        let transition = match old.status {
            Dormant => true,
            Active => matches!(new.status, Active | Expired | Exhausted),
            terminal => new.status == terminal,
        };
        if old.source != new.source
            || !transition
            || new.observed_cover_mm > old.observed_cover_mm
            || new.remaining_uj > old.remaining_uj
            || new.offered_uj < old.offered_uj
            || old.trigger.is_some() && new.trigger != old.trigger
        {
            return Err("E202 changed prior confirmed source status or budget".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{
            Balancing,
            strata::{GeneratorVersion, WorldSeed},
        },
        game::home_base::HomeBase,
    };

    fn new_world(seed: u64) -> (PlanetGrid, VolumeRound) {
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let mut strata = strata.unwrap();
        strata.generator_version = GeneratorVersion::DEPOSITION;
        let profile = strata.freeze(WorldSeed(seed), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let world = VolumeRound::new(profile, &grid, &home).unwrap();
        (grid, world)
    }
    fn config() -> ReactionConfig {
        // Pure fictional technical test limits from existing E202 fixture.
        ReactionConfig {
            max_regions: 16,
            sources_per_region: 3,
            region_radius_m: 1.6,
            pulse_radius_m: 0.6,
            reveal_cover_mm: 0,
            source_budget_uj: 300_000_000,
            pulse_uj: 100_000_000,
            interval_ticks: 1,
            max_offers_per_tick: 1,
            max_budget_per_tick_uj: 100_000_000,
            min_volcanic_weight: 0.01,
        }
    }

    #[test]
    fn e202_true_source_activation_actual_ordinary_and_zero_credit_natural_receipts() {
        use super::super::reactions::SourceStatus;
        use crate::{
            balancing::strata::ToolFamily,
            economy::{ledger::Ledger, research::ResearchState},
            session::types::{HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let bundle =
            Balancing::parse_campaign_bundle(include_str!("../../assets/balancing.toml")).unwrap();
        let frozen = bundle.campaign.as_ref().unwrap();
        let research = ResearchState::from_frozen(frozen).unwrap();
        let mut values = bundle.values;
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let mut cfg = config();
        cfg.source_budget_uj = 90_000_000_000;
        cfg.pulse_uj = 30_000_000_000;
        cfg.max_budget_per_tick_uj = 30_000_000_000;
        let (grid, mut world, catalog) = [42_u64, 77, 202]
            .into_iter()
            .find_map(|seed| {
                let (g, w) = new_world(seed);
                let c = FrozenReactionCatalog::generate_new(Role::Host, &w, &g, cfg.clone(), 180)
                    .unwrap();
                c.records()
                    .iter()
                    .any(|r| r.kind == SourceKind::Geothermal)
                    .then_some((g, w, c))
            })
            .expect("actual generated volcanic anchored source");
        let r = *catalog
            .records()
            .iter()
            .find(|r| r.kind == SourceKind::Geothermal)
            .map(|r| &r.source)
            .unwrap();
        let direction = catalog
            .records()
            .iter()
            .find(|v| v.source == r)
            .unwrap()
            .direction;
        let assets = verified_packaged_art(&catalog).unwrap();
        let mut runtime =
            ReactionRuntime::install_new(Role::Host, 7, catalog, &world, &grid, &assets, |id| {
                Some(Cause::Natural(id))
            })
            .unwrap();
        let mut wallet = Ledger::default();
        wallet.money = values.wirtschaft.startgeld;
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 8_000_000_000_000,
        };
        let ordinary = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: direction,
                    radius_m: 0.43,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            },
            thermal,
        };
        // A normal call cannot impersonate the dedicated natural actor.
        let mut injected = ordinary;
        injected.surface.cause = Cause::Natural(r);
        assert!(
            world
                .process_with_research(
                    &grid,
                    &values,
                    &mut wallet,
                    &[injected],
                    Some(frozen),
                    Some(&research)
                )
                .is_err()
        );
        assert_eq!(world.simulation_tick, 0);
        // Real source activation requires genuine purchased-independent local
        // confirmed environmental cover crossing caused by existing actor work.
        for _ in 0..8 {
            runtime.prepare_tick(Role::Host, 7, &world, &grid).unwrap();
            let (report, receipt) = world
                .process_with_environment(
                    &grid,
                    &values,
                    &mut wallet,
                    &[ordinary],
                    frozen,
                    &research,
                    &runtime,
                    Role::Host,
                    7,
                )
                .unwrap();
            runtime
                .finish_confirmed(Role::Host, 7, &world, &grid, &report, receipt.as_ref())
                .unwrap();
            let state = runtime
                .confirmed_rows(7)
                .unwrap()
                .1
                .into_iter()
                .find(|s| s.source == r)
                .unwrap();
            if state.status == SourceStatus::Active {
                break;
            }
        }
        assert!(
            runtime
                .confirmed_rows(7)
                .unwrap()
                .1
                .iter()
                .any(|s| s.source == r && s.status == SourceStatus::Active),
            "real complete source footprint crossed via direct confirmed work"
        );
        let original_income = world.accounting.income_totals();
        let prior_mass = world.removed_m3();
        let mut confirmed = None;
        // File-backed real source has no player credit. Pure actual natural
        // pulses can remove ice, advance physical field accounting, no money.
        for _ in 0..4 {
            let offers = runtime.prepare_tick(Role::Host, 7, &world, &grid).unwrap();
            assert!(
                offers
                    .iter()
                    .all(|h| matches!(h.surface.cause, Cause::Natural(_)))
            );
            let (report, receipt) = world
                .process_with_environment(
                    &grid,
                    &values,
                    &mut wallet,
                    &[],
                    frozen,
                    &research,
                    &runtime,
                    Role::Host,
                    7,
                )
                .unwrap();
            runtime
                .finish_confirmed(Role::Host, 7, &world, &grid, &report, receipt.as_ref())
                .unwrap();
            if let Some(paid) = receipt {
                assert!(
                    report
                        .deltas
                        .iter()
                        .all(|d| matches!(d.cause, Cause::Natural(_)))
                );
                assert_eq!(paid.total_money(), 0.);
                confirmed = Some(paid);
                break;
            }
        }
        let confirmed = confirmed.expect("actual positive environmental melt, never a no-op");
        assert!(world.removed_m3() > prior_mass);
        assert_eq!(world.accounting.income_totals(), original_income);
        let mass = runtime.natural_mass(7).unwrap().clone();
        assert!(mass.direct.iter().any(|&v| v > 0));
        mass.verify(world.geology_income.as_ref()).unwrap();
        assert!(
            NaturalMass::default()
                .verify(world.geology_income.as_ref())
                .is_err()
        );
        let bytes = runtime
            .capture(Role::Host, 7, &world, &grid)
            .unwrap()
            .unwrap();
        let restored =
            ReactionRuntime::restore(Role::Host, 8, &bytes, &world, &grid, &assets, |id| {
                Some(Cause::Natural(id))
            })
            .unwrap();
        assert_eq!(restored.natural_mass(8), Some(&mass));
        let guest =
            GuestReactionView::from_confirmed(Role::Guest, 9, &bytes, &world, &grid).unwrap();
        assert_eq!(guest.natural_mass(9), Some(&mass));
        assert!(GuestReactionView::from_confirmed(Role::Host, 9, &bytes, &world, &grid).is_err());
        assert_eq!(world.accounting.last_seq(), Some(confirmed.seq));
        let mut bad = bytes.clone();
        bad.truncate(bad.len() - 1);
        assert!(GuestReactionView::from_confirmed(Role::Guest, 9, &bad, &world, &grid).is_err());
        eprintln!(
            "E202 real natural source {:?}, confirmed receipt {} physical m3 {:.6} -> {:.6}, exact zero credit and host/guest archived source mass",
            r,
            confirmed.seq,
            prior_mass,
            world.removed_m3()
        );
    }

    #[test]
    fn e202_real_new_source_catalog_reproduces_frozen_geology_and_no_runtime_impersonation() {
        // Actual generated climate/relief. Pick a representative genuinely
        // eligible seed; never inject a target location into a catalogue.
        let (grid, world, catalog) = [42_u64, 77, 202]
            .into_iter()
            .find_map(|seed| {
                let (grid, world) = new_world(seed);
                let catalog =
                    FrozenReactionCatalog::generate_new(Role::Host, &world, &grid, config(), 180)
                        .unwrap();
                (!catalog.records().is_empty()).then_some((grid, world, catalog))
            })
            .expect("actual volcanic geological candidate within representative seeds");
        let identical =
            FrozenReactionCatalog::generate_new(Role::Host, &world, &grid, config(), 180).unwrap();
        assert_eq!(catalog, identical);
        let bytes = catalog.encode().unwrap();
        let stored = FrozenReactionCatalog::decode(&bytes, &world, &grid).unwrap();
        assert_eq!(catalog, stored);
        for r in stored.records() {
            let surface = world.sample_full(&grid, r.direction).unwrap();
            assert!(surface.biome.weight(Biome::Volcanic) >= config().min_volcanic_weight);
            assert!(r.initial_cover_mm > r.max_height_mm);
            assert_eq!(
                r.ground_mm,
                rounded_mm(surface.surface.ground_radius_m).unwrap()
            );
            assert!(r.model_contract().family_key.starts_with("natural_"));
            assert!(r.model_contract().max_footprint_mm <= 600);
            let art = source_art_spec(r.kind);
            assert!(art.footprint_mm <= r.max_footprint_mm && art.height_mm <= r.max_height_mm);
            // Source database did not merely assume a flat radial tile.
            let bed = world.relief.sample(r.direction).unwrap();
            let point = r.direction * bed.ground_radius_m;
            let x = r.direction.any_orthonormal_vector();
            let z = r.direction.cross(x).normalize();
            for i in 0..16 {
                let a = std::f64::consts::TAU * f64::from(i) / 16.;
                let angle = f64::from(art.footprint_mm) / (1000. * bed.ground_radius_m);
                let d = (r.direction * angle.cos() + (x * a.cos() + z * a.sin()) * angle.sin())
                    .normalize();
                let actual = world.relief.ground_radius(d).unwrap();
                assert!(((d * actual - point).dot(r.normal)).abs() <= 0.008);
            }
        }
        let mut damaged = stored.clone();
        damaged.records[0].ground_mm += 100;
        assert!(damaged.validate_world(&world, &grid).is_err());
        assert!(
            FrozenReactionCatalog::generate_new(Role::Guest, &world, &grid, config(), 180).is_err()
        );
        // Original authored GLBs exist; a manifest/hash alone is not a
        // native registry and visual proof. Existing actor identities never
        // pass the independent gate, regardless of any future art proof.
        assert!(
            ReactionRuntime::install_new(Role::Host, 1, stored.clone(), &world, &grid, &[], |_| {
                None
            })
            .is_err()
        );
        let mut unapproved = Vec::new();
        for r in stored.records() {
            let spec = source_art_spec(r.kind);
            if !unapproved
                .iter()
                .any(|a: &ApprovedSourceAsset| a.family_key == spec.family_key)
            {
                unapproved.push(ApprovedSourceAsset {
                    family_key: spec.family_key.into(),
                    asset_sha256: [0xAA; 32],
                    ground_anchor: "GroundAnchor".into(),
                    visible_source_anchor: "EnvironmentSource".into(),
                    footprint_mm: spec.footprint_mm,
                    height_mm: spec.height_mm,
                });
            }
        }
        assert!(verify_asset(stored.records(), &unapproved).is_err());
        assert!(natural_bindings(&stored, |_| Some(Cause::Dev)).is_err());
        assert!(!ReactionRuntime::default().active(1));
        assert!(
            ReactionRuntime::default()
                .capture(Role::Host, 1, &world, &grid)
                .unwrap()
                .is_none()
        );
        let layout = stored.validate_world(&world, &grid).unwrap();
        let queue = ReactionQueue::begin(&layout, &world, &grid).unwrap();
        // Actual persisted new logical source rows, still dormant. This
        // checks guest read-only codec/identity, not that any art is visible
        // or a new natural actor has been implemented by a different team.
        let persisted = encode_state(&stored, &queue, &NaturalMass::default()).unwrap();
        let mut guest =
            GuestReactionView::from_confirmed(Role::Guest, 5, &persisted, &world, &grid).unwrap();
        let (records, rows) = guest.confirmed(5).unwrap();
        assert_eq!(records, stored.records());
        assert_eq!(rows.len(), records.len());
        assert!(
            rows.iter()
                .all(|r| r.status == super::super::reactions::SourceStatus::Dormant)
        );
        assert!(guest.confirmed(6).is_none());
        assert!(
            guest
                .apply_confirmed(Role::Guest, 6, &persisted, &world, &grid)
                .is_err()
        );
        guest
            .apply_confirmed(Role::Guest, 5, &persisted, &world, &grid)
            .unwrap();
        let mut bad = persisted.clone();
        bad.push(0);
        assert!(
            guest
                .apply_confirmed(Role::Guest, 5, &bad, &world, &grid)
                .is_err()
        );
        let (other_grid, other) = new_world(world.profile.seed.0.wrapping_add(1));
        assert!(FrozenReactionCatalog::decode(&bytes, &other, &other_grid).is_err());
    }
}
