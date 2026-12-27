//! E133 fictional ice-work profiles and vehicle-only paint. Original E226
//! art is reused; no substitute meshes, real-world equipment specifications or
//! independent heat/accounting paths. The actual garage/host owns actions.
use crate::{
    balancing::{
        Balancing,
        campaign::{CampaignSettings, PurchaseCurve},
    },
    economy::ledger::{BuyError, Ledger},
    session::{
        Players, Role,
        types::{Cause, HitShape, OrderId, SurfaceHit, VehicleId},
    },
    tools::{thermal, use_tool::arc_m},
    vehicles::{
        fleet::{Fleet, Vehicle, VehicleKind},
        powertrain_parts::GarageReadiness,
        terrain_contact::{VolumeContact, work_ready},
    },
};
use bevy::{asset::AssetId, math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

const MAGIC: &[u8; 4] = b"AT01";
const VERSION: u16 = 1;
pub const MAX_SNAPSHOT_BYTES: usize = 8 << 20;
const MAX_ROWS: usize = 100_000;
const MAX_FACTOR: f64 = 4.;
const PARKED_SPEED: f64 = 0.035;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkMode {
    #[default]
    Standard,
    Wide,
    Focused,
}
impl WorkMode {
    pub const ALL: [Self; 3] = [Self::Standard, Self::Wide, Self::Focused];
}
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum Paint {
    #[default]
    Factory,
    MineralMint,
    Apricot,
    Petrol,
    Glacier,
    Plum,
}
impl Paint {
    pub const ALL: [Self; 6] = [
        Self::Factory,
        Self::MineralMint,
        Self::Apricot,
        Self::Petrol,
        Self::Glacier,
        Self::Plum,
    ];
    pub fn rgb(self) -> Option<[u8; 3]> {
        match self {
            Self::Factory => None,
            Self::MineralMint => Some([113, 160, 139]),
            Self::Apricot => Some([232, 158, 92]),
            Self::Petrol => Some([49, 118, 131]),
            Self::Glacier => Some([151, 195, 206]),
            Self::Plum => Some([114, 99, 148]),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub rank: u8,
    pub work: WorkMode,
    pub paint: Paint,
}
impl Selection {
    fn is_default(self) -> bool {
        self == Self::default()
    }
}

/// The exact existing E226 model aliases and paint material, all three LODs.
/// Neither a generic tint nor a replacement geometry is authorized. The
/// adapter must resolve closest VehicleModel/ModelSlot owner (not nested driver).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArtContract {
    pub kind: VehicleKind,
    pub meshes: [&'static str; 3],
    pub original_paint: &'static str,
    pub beam: Option<BeamContract>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeamContract {
    pub base_m: f64,
    pub min_m: f64,
    pub max_m: f64,
    pub nozzle_count: u8,
    pub ship_scaled: bool,
    pub beam_left: &'static str,
    pub beam_right: &'static str,
    pub effect: &'static str,
}
impl BeamContract {
    /// Existing visual joint names, verified in original LOD0/1/2.
    pub fn nozzle(self, i: u8) -> Option<String> {
        (i < self.nozzle_count).then(|| format!("Joint_Nozzle_{i}"))
    }
    fn contains(self, w: f64) -> bool {
        w.is_finite() && w >= self.min_m - 1e-8 && w <= self.max_m + 1e-8
    }
}
pub fn art_contract(kind: VehicleKind) -> ArtContract {
    let beam = |base, max, count, ship| {
        Some(BeamContract {
            base_m: base,
            min_m: base,
            max_m: max,
            nozzle_count: count,
            ship_scaled: ship,
            beam_left: "Joint_Beam_L",
            beam_right: "Joint_Beam_R",
            effect: "Effect",
        })
    };
    let (meshes, beam) = match kind {
        VehicleKind::GKlasse => (
            [
                "models/e226/gelaendewagen_lod0.glb",
                "models/e226/gelaendewagen_lod1.glb",
                "models/e226/gelaendewagen_lod2.glb",
            ],
            None,
        ),
        VehicleKind::Cessna => (
            [
                "models/e226/buschflugzeug_lod0.glb",
                "models/e226/buschflugzeug_lod1.glb",
                "models/e226/buschflugzeug_lod2.glb",
            ],
            None,
        ),
        VehicleKind::Unimog => (
            [
                "models/e226/unimog_lod0.glb",
                "models/e226/unimog_lod1.glb",
                "models/e226/unimog_lod2.glb",
            ],
            beam(5., 8., 9, false),
        ),
        VehicleKind::Hovercraft => (
            [
                "models/e226/hovercraft_lod0.glb",
                "models/e226/hovercraft_lod1.glb",
                "models/e226/hovercraft_lod2.glb",
            ],
            beam(10., 16., 9, false),
        ),
        VehicleKind::Raumschiff => (
            [
                "models/e226/raumschiff_lod0.glb",
                "models/e226/raumschiff_lod1.glb",
                "models/e226/raumschiff_lod2.glb",
            ],
            beam(20., 50., 11, true),
        ),
    };
    ArtContract {
        kind,
        meshes,
        original_paint: "Paint",
        beam,
    }
}
/// A physically distinct replacement head is NOT present in Claude's current
/// files. Only the existing adjustable stock beam is usable now. This flag
/// keeps the separate-art requirement explicit instead of falsely selling it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DedicatedHeadStatus {
    TransportNotCompatible,
    StockOnlyAwaitingClaude,
}
pub fn dedicated_head_status(kind: VehicleKind) -> DedicatedHeadStatus {
    if art_contract(kind).beam.is_some() {
        DedicatedHeadStatus::StockOnlyAwaitingClaude
    } else {
        DedicatedHeadStatus::TransportNotCompatible
    }
}

/// Existing source-material handle + fixed palette. Clone a shared variant,
/// never recolor an Assets entry from the imported original, never affect
/// rubber/glass/trim/emissive/driver materials or rebuild the model. The adapter
/// retains ORIGINAL source handle across color/LOD changes and uses only
/// closest actual VehicleModel/ModelSlot ancestry with matching asset path.
#[derive(Resource, Default)]
pub struct PaintVariants {
    variants: HashMap<(AssetId<StandardMaterial>, Paint), Handle<StandardMaterial>>,
}
impl PaintVariants {
    /// Release cached variants for source assets no longer present, e.g.
    /// deliberate asset reload. Original Paint handles stay immutable.
    pub(crate) fn prune(&mut self, assets: &Assets<StandardMaterial>) {
        self.variants.retain(|(source, _), variant| {
            assets.get(*source).is_some() && assets.get(&*variant).is_some()
        });
    }
    pub fn variant(
        &mut self,
        kind: VehicleKind,
        path: &str,
        material_name: &str,
        source: &Handle<StandardMaterial>,
        paint: Paint,
        assets: &mut Assets<StandardMaterial>,
    ) -> Option<Handle<StandardMaterial>> {
        let contract = art_contract(kind);
        if material_name != contract.original_paint || !contract.meshes.contains(&path) {
            return None;
        }
        let Some(rgb) = paint.rgb() else {
            return Some(source.clone());
        };
        let key = (source.id(), paint);
        if let Some(h) = self.variants.get(&key).filter(|h| assets.get(*h).is_some()) {
            return Some(h.clone());
        }
        let mut variant = assets.get(source)?.clone();
        // Current source Paint in all 15 originals has no base-color texture.
        // A later changed asset with baked pigment needs its own art adapter.
        if variant.base_color_texture.is_some() {
            return None;
        }
        variant.base_color = Color::srgb_u8(rgb[0], rgb[1], rgb[2]);
        let handle = assets.add(variant);
        self.variants.insert(key, handle.clone());
        Some(handle)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeBlock {
    Transport,
    NotPurchased,
    OutOfOriginalBeamSpan,
    InvalidConfiguredFactor,
    InvalidWidth,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModePreview {
    pub mode: WorkMode,
    pub width_m: Option<f64>,
    pub available: bool,
    pub block: Option<ModeBlock>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkPreview {
    pub vehicle: VehicleId,
    pub kind: VehicleKind,
    pub requested: WorkMode,
    pub active: WorkMode,
    pub rank: u8,
    pub stock_width_m: f64,
    pub effective_width_m: f64,
    pub fallback: Option<ModeBlock>,
    pub modes: [ModePreview; 3],
}
impl WorkPreview {
    /// Bind the same resolved Width to appearance and the real environment
    /// lane producer. Existing beam transforms are local, presentation only.
    pub fn visual(self) -> Option<BeamVisual> {
        art_contract(self.kind).beam.map(|beam| BeamVisual {
            beam,
            width_m: self.effective_width_m,
        })
    }
    pub fn selected(self, mode: WorkMode) -> ModePreview {
        self.modes[mode as usize]
    }
    /// The original game energy/time-limited unexpanded lane supplies exactly
    /// its existing nominal width budget. Wide distributes it over a broader
    /// terrain row; Focused distributes it over a narrower row. No additional
    /// heat, payout, projectile, synthetic resource or new collision query.
    /// Used only in explicit volume campaign, after the existing actual contact
    /// and fuel share, not as a second work producer. Overlap is visual/geometric
    /// coverage, never charged as extra work. The given paid_from/end are the
    /// original authoritative partial-energy endpoints from the producer.
    pub fn confirmed_lane(
        self,
        contact: &VolumeContact<'_>,
        vehicle: &Vehicle,
        geometry_from: DVec3,
        paid_from: DVec3,
        to: DVec3,
    ) -> Result<SurfaceHit, String> {
        if self.vehicle != vehicle.id
            || self.kind != vehicle.kind
            || !vehicle.kind.is_worker()
            || vehicle.flying
            || !work_ready(contact, vehicle)
        {
            return Err("E133 no actual supported work vehicle contact".into());
        }
        let norm = |d: DVec3| {
            d.try_normalize()
                .filter(|_| (d.length_squared() - 1.).abs() < 1e-6)
                .ok_or("E133 invalid real lane direction")
        };
        let g = norm(geometry_from)?;
        let p = norm(paid_from)?;
        let end = norm(to)?;
        let radius = contact.grid.radius();
        let paid = arc_m(p, end, radius);
        let coverage = arc_m(g, end, radius);
        if !paid.is_finite()
            || paid <= 0.
            || !coverage.is_finite()
            || paid > coverage + 1e-6
            || !self.effective_width_m.is_finite()
            || self.effective_width_m <= 0.
            || !self.stock_width_m.is_finite()
            || self.stock_width_m <= 0.
        {
            return Err("E133 invalid work-path extent".into());
        }
        let area = self.stock_width_m * paid;
        if !area.is_finite() || area <= 0. {
            return Err("E133 invalid existing work budget".into());
        }
        let thermal = thermal::vehicle_hit(contact.profile(), vehicle.kind.key(), area)
            .map_err(|e| e.to_string())?;
        Ok(SurfaceHit {
            cause: Cause::Vehicle(vehicle.id),
            shape: HitShape::Lane {
                from: g,
                to: end,
                width_m: self.effective_width_m,
            },
            max_area_m2: None,
            thermal: Some(thermal),
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeamVisual {
    pub beam: BeamContract,
    pub width_m: f64,
}
impl BeamVisual {
    pub fn side_translation_x(self, right: bool, retracted_width: Option<f64>) -> Option<f32> {
        if self.beam.ship_scaled {
            return None;
        }
        let w = retracted_width.unwrap_or(self.width_m);
        Some(((w - self.beam.base_m) * if right { 0.5 } else { -0.5 }) as f32)
    }
    pub fn ship_scale_x(self, retracted_width: Option<f64>) -> Option<f32> {
        self.beam
            .ship_scaled
            .then(|| (retracted_width.unwrap_or(self.width_m) / self.beam.base_m) as f32)
    }
    pub fn nozzle_x(self, i: u8, retracted_width: Option<f64>) -> Option<f32> {
        (i < self.beam.nozzle_count).then(|| {
            (((f64::from(i) + 0.5) / f64::from(self.beam.nozzle_count) - 0.5)
                * retracted_width.unwrap_or(self.width_m)) as f32
        })
    }
}
fn mode_preview(
    mode: WorkMode,
    stock: f64,
    beam: Option<BeamContract>,
    rank: u8,
    curve: &PurchaseCurve,
) -> ModePreview {
    if mode == WorkMode::Standard {
        return ModePreview {
            mode,
            width_m: Some(stock),
            available: true,
            block: None,
        };
    }
    let block = |why| ModePreview {
        mode,
        width_m: None,
        available: false,
        block: Some(why),
    };
    let Some(beam) = beam else {
        return block(ModeBlock::Transport);
    };
    if rank == 0 {
        return block(ModeBlock::NotPurchased);
    }
    let Some(f) = curve
        .effect(rank)
        .filter(|f| f.is_finite() && (1. ..=MAX_FACTOR).contains(f))
    else {
        return block(ModeBlock::InvalidConfiguredFactor);
    };
    let width = if mode == WorkMode::Wide {
        stock * f
    } else {
        stock / f
    };
    if !width.is_finite() || width <= 0. {
        return block(ModeBlock::InvalidWidth);
    }
    // Existing rail/nozzle span is the only supported art. Upgrade never
    // extrapolates wider/narrower into fictional rails or fake couplings.
    if !beam.contains(width) {
        return ModePreview {
            mode,
            width_m: Some(width),
            available: false,
            block: Some(ModeBlock::OutOfOriginalBeamSpan),
        };
    }
    if (width - stock).abs() < 1e-8 {
        return block(ModeBlock::InvalidWidth);
    }
    ModePreview {
        mode,
        width_m: Some(width),
        available: true,
        block: None,
    }
}
fn work_preview(
    vehicle: &Vehicle,
    values: &Balancing,
    selection: Selection,
    curve: &PurchaseCurve,
) -> Result<WorkPreview, String> {
    if vehicle.breite_stufe > 3 || selection.rank > 3 {
        return Err("E133 invalid old/new ranks".into());
    }
    let settings = values
        .fahrzeuge
        .get(vehicle.kind.key())
        .ok_or("E133 missing vehicle type")?;
    let stock_width_m = settings.breite_m[vehicle.breite_stufe as usize];
    if !stock_width_m.is_finite()
        || stock_width_m < 0.
        || (vehicle.kind.is_worker() && stock_width_m <= 0.)
        || (!vehicle.kind.is_worker() && stock_width_m != 0.)
    {
        return Err("E133 invalid stock width".into());
    }
    let beam = art_contract(vehicle.kind).beam;
    if beam.is_none() && (selection.rank != 0 || selection.work != WorkMode::Standard) {
        return Err("E133 transport remains transport".into());
    }
    let modes = WorkMode::ALL.map(|m| mode_preview(m, stock_width_m, beam, selection.rank, curve));
    let requested = modes[selection.work as usize];
    let (active, effective_width_m, fallback) = if requested.available {
        (selection.work, requested.width_m.unwrap(), None)
    } else {
        (WorkMode::Standard, stock_width_m, requested.block)
    };
    // An E28 Width upgrade or future art change may bring a formerly selected
    // setting outside range. Explicit fallback is displayed; stored request
    // survives, can be changed at the garage and is not silently discarded.
    Ok(WorkPreview {
        vehicle: vehicle.id,
        kind: vehicle.kind,
        requested: selection.work,
        active,
        rank: selection.rank,
        stock_width_m,
        effective_width_m,
        fallback,
        modes,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpgradeTarget {
    pub vehicle: VehicleId,
    pub rank: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpgradeRequest {
    pub order: OrderId,
    pub target: UpgradeTarget,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Ready,
    Purchased,
    Applied,
    AlreadySelected,
    AlreadyOwned,
    PreviousRank,
    InvalidRank,
    UnknownVehicle,
    Transport,
    NotPurchased,
    OutsideOriginalSpan,
    ArtPending,
    InvalidState,
    GarageLocked,
    NotInBay,
    Unsafe,
    Unauthorized,
    InvalidPrice,
    NotEnoughMoney,
    DuplicateOrder,
    CapacityLimit,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quote {
    pub target: UpgradeTarget,
    pub status: Status,
    pub price: Option<f64>,
    pub current: Option<WorkPreview>,
    pub proposed: Option<WorkPreview>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Receipt {
    pub request: UpgradeRequest,
    pub status: Status,
    pub charged: f64,
    pub rank: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    vehicle: VehicleId,
    kind: VehicleKind,
    selection: Selection,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttachmentSnapshot {
    version: u16,
    profile_id: String,
    curve: PurchaseCurve,
    #[serde(deserialize_with = "bounded_entries")]
    entries: Vec<Entry>,
}
fn bounded_entries<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Entry>, D::Error> {
    use serde::de::{Error, SeqAccess, Visitor};
    struct Entries;
    impl<'de> Visitor<'de> for Entries {
        type Value = Vec<Entry>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("bounded sorted attachment rows")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            if seq.size_hint().is_some_and(|n| n > MAX_ROWS) {
                return Err(A::Error::custom("E133 too many rows"));
            }
            let mut rows = Vec::new();
            while let Some(row) = seq.next_element()? {
                if rows.len() >= MAX_ROWS {
                    return Err(A::Error::custom("E133 too many rows"));
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Entries)
}
#[derive(Resource, Clone, Debug)]
pub struct AttachmentState {
    profile_id: String,
    curve: PurchaseCurve,
    entries: BTreeMap<VehicleId, Entry>,
}
impl AttachmentState {
    pub(crate) fn is_empty(&self) -> bool { self.entries.is_empty() }
    pub fn from_frozen(settings: &CampaignSettings) -> Result<Self, String> {
        settings.validate()?;
        let curve = settings.fahrzeuge.anbau.clone();
        if curve
            .wirkungsfaktoren
            .iter()
            .any(|f| !f.is_finite() || !(1. ..=MAX_FACTOR).contains(f))
        {
            return Err("E133 unsupported attachment effect bounds".into());
        }
        Ok(Self {
            profile_id: settings.profil_id.clone(),
            curve,
            entries: BTreeMap::new(),
        })
    }
    pub fn matches_frozen(&self, settings: &CampaignSettings) -> bool {
        self.profile_id == settings.profil_id && self.curve == settings.fahrzeuge.anbau
    }
    pub fn selection(&self, id: VehicleId) -> Selection {
        self.entries
            .get(&id)
            .map_or(Selection::default(), |e| e.selection)
    }
    pub fn preview(&self, v: &Vehicle, values: &Balancing) -> Result<WorkPreview, String> {
        if self.entries.get(&v.id).is_some_and(|e| e.kind != v.kind) {
            return Err("E133 ID belongs to another kind".into());
        }
        work_preview(v, values, self.selection(v.id), &self.curve)
    }
    pub fn quote(
        &self,
        target: UpgradeTarget,
        garage: GarageReadiness,
        fleet: &Fleet,
        ledger: &Ledger,
        values: &Balancing,
    ) -> Quote {
        let mut q = Quote {
            target,
            status: Status::InvalidRank,
            price: None,
            current: None,
            proposed: None,
        };
        if !(1..=3).contains(&target.rank) {
            return q;
        }
        let Some(v) = fleet
            .all
            .get(&target.vehicle)
            .filter(|v| v.id == target.vehicle)
        else {
            q.status = Status::UnknownVehicle;
            return q;
        };
        let Ok(current) = self.preview(v, values) else {
            q.status = Status::InvalidState;
            return q;
        };
        q.current = Some(current);
        if !v.kind.is_worker() {
            q.status = Status::Transport;
            return q;
        }
        if target.rank <= current.rank {
            q.status = Status::AlreadyOwned;
            return q;
        }
        q.price = self.curve.upgrade_price(target.rank - 1);
        let mut next = self.selection(v.id);
        next.rank = target.rank;
        let Ok(proposed) = work_preview(v, values, next, &self.curve) else {
            q.status = Status::InvalidState;
            return q;
        };
        q.proposed = Some(proposed);
        if target.rank != current.rank + 1 {
            q.status = Status::PreviousRank;
            return q;
        }
        if !proposed.modes[1..].iter().any(|m| m.available) {
            q.status = Status::OutsideOriginalSpan;
            return q;
        }
        if let Err(status) = garage_gate(garage, v) {
            q.status = status;
            return q;
        }
        if !self.entries.contains_key(&v.id) && self.entries.len() >= MAX_ROWS {
            q.status = Status::CapacityLimit;
            return q;
        }
        q.status = match q.price {
            None => Status::InvalidPrice,
            Some(price) => match ledger.affordability(price) {
                Ok(()) => Status::Ready,
                Err(BuyError::NotEnoughMoney) => Status::NotEnoughMoney,
                _ => Status::InvalidPrice,
            },
        };
        q
    }
    pub fn purchase(
        &mut self,
        request: UpgradeRequest,
        role: Role,
        players: &Players,
        garage: GarageReadiness,
        fleet: &Fleet,
        ledger: &mut Ledger,
        values: &Balancing,
    ) -> Receipt {
        let t = request.target;
        let mut result = Receipt {
            request,
            status: Status::Unauthorized,
            charged: 0.,
            rank: self.selection(t.vehicle).rank,
        };
        if !authorized(role, players, request.order) {
            return result;
        }
        let q = self.quote(t, garage, fleet, ledger, values);
        result.status = q.status;
        if q.status != Status::Ready {
            return result;
        }
        let price = q.price.expect("ready typed E133 quote");
        let v = &fleet.all[&t.vehicle];
        let mut selection = self.selection(v.id);
        selection.rank = t.rank;
        if let Err(e) = ledger.buy(request.order, price) {
            result.status = match e {
                BuyError::Duplicate => Status::DuplicateOrder,
                BuyError::InvalidPrice => Status::InvalidPrice,
                BuyError::NotEnoughMoney => Status::NotEnoughMoney,
            };
            return result;
        }
        self.store(v, selection);
        result.status = Status::Purchased;
        result.rank = t.rank;
        result.charged = price;
        result
    }
    fn store(&mut self, v: &Vehicle, s: Selection) {
        if s.is_default() {
            self.entries.remove(&v.id);
        } else {
            self.entries.insert(
                v.id,
                Entry {
                    vehicle: v.id,
                    kind: v.kind,
                    selection: s,
                },
            );
        }
    }
    /// Selection itself has no invented price. The frozen Anbau rank has
    /// already been purchased once. Absolute free selection via authenticated
    /// ordered action, no mutable fleet state or cash.
    pub fn select_work(
        &mut self,
        order: OrderId,
        role: Role,
        players: &Players,
        garage: GarageReadiness,
        fleet: &Fleet,
        values: &Balancing,
        id: VehicleId,
        mode: WorkMode,
    ) -> Status {
        if !authorized(role, players, order) {
            return Status::Unauthorized;
        }
        let Some(v) = fleet.all.get(&id).filter(|v| v.id == id) else {
            return Status::UnknownVehicle;
        };
        if !v.kind.is_worker() {
            return Status::Transport;
        }
        if let Err(s) = garage_gate(garage, v) {
            return s;
        }
        let Ok(preview) = self.preview(v, values) else {
            return Status::InvalidState;
        };
        let choice = preview.selected(mode);
        if !choice.available {
            return match choice.block {
                Some(ModeBlock::NotPurchased) => Status::NotPurchased,
                Some(ModeBlock::OutOfOriginalBeamSpan) => Status::OutsideOriginalSpan,
                Some(ModeBlock::Transport) => Status::Transport,
                _ => Status::InvalidState,
            };
        }
        let mut s = self.selection(id);
        if s.work == mode {
            return Status::AlreadySelected;
        }
        s.work = mode;
        self.store(v, s);
        Status::Applied
    }
    /// Cosmetic colors are free because E113 contains no paint price. They
    /// do not touch vehicle art originals, fleet gameplay, or Ledger.
    pub fn set_paint(
        &mut self,
        order: OrderId,
        role: Role,
        players: &Players,
        garage: GarageReadiness,
        fleet: &Fleet,
        values: &Balancing,
        id: VehicleId,
        paint: Paint,
    ) -> Status {
        if !authorized(role, players, order) {
            return Status::Unauthorized;
        }
        let Some(v) = fleet.all.get(&id).filter(|v| v.id == id) else {
            return Status::UnknownVehicle;
        };
        if let Err(s) = garage_gate(garage, v) {
            return s;
        }
        if self.preview(v, values).is_err() {
            return Status::InvalidState;
        }
        let mut s = self.selection(id);
        if s.paint == paint {
            return Status::AlreadySelected;
        }
        if !self.entries.contains_key(&id) && self.entries.len() >= MAX_ROWS {
            return Status::CapacityLimit;
        }
        s.paint = paint;
        self.store(v, s);
        Status::Applied
    }
    pub fn snapshot(&self) -> AttachmentSnapshot {
        AttachmentSnapshot {
            version: VERSION,
            profile_id: self.profile_id.clone(),
            curve: self.curve.clone(),
            entries: self.entries.values().copied().collect(),
        }
    }
    pub fn restore(
        settings: &CampaignSettings,
        snapshot: AttachmentSnapshot,
        fleet: &Fleet,
        values: &Balancing,
    ) -> Result<Self, String> {
        let mut state = Self::from_frozen(settings)?;
        if snapshot.version != VERSION
            || snapshot.profile_id != state.profile_id
            || snapshot.curve != state.curve
            || snapshot.entries.len() > MAX_ROWS
        {
            return Err("E133 does not match frozen campaign profile".into());
        }
        let mut last = None;
        for e in snapshot.entries {
            if last.is_some_and(|id| e.vehicle <= id)
                || e.selection.is_default()
                || e.selection.rank > 3
                || e.selection.rank == 0 && e.selection.work != WorkMode::Standard
            {
                return Err("E133 invalid/duplicate stored row".into());
            }
            let v = fleet
                .all
                .get(&e.vehicle)
                .filter(|v| v.id == e.vehicle && v.kind == e.kind)
                .ok_or("E133 unknown or mismatched fleet ID")?;
            work_preview(v, values, e.selection, &state.curve)?;
            last = Some(e.vehicle);
            state.entries.insert(e.vehicle, e);
        }
        Ok(state)
    }
    pub fn encode_snapshot(&self) -> Result<Vec<u8>, String> {
        let mut b = MAGIC.to_vec();
        b.extend(postcard::to_stdvec(&self.snapshot()).map_err(|e| e.to_string())?);
        if b.len() > MAX_SNAPSHOT_BYTES {
            return Err("E133 snapshot too large".into());
        }
        Ok(b)
    }
    pub fn decode_snapshot(
        settings: &CampaignSettings,
        bytes: &[u8],
        fleet: &Fleet,
        values: &Balancing,
    ) -> Result<Self, String> {
        if bytes.len() > MAX_SNAPSHOT_BYTES || !bytes.starts_with(MAGIC) {
            return Err("E133 invalid snapshot header".into());
        }
        let (snapshot, rest): (AttachmentSnapshot, &[u8]) =
            postcard::take_from_bytes(&bytes[4..]).map_err(|e| e.to_string())?;
        if !rest.is_empty() {
            return Err("E133 trailing snapshot bytes".into());
        }
        Self::restore(settings, snapshot, fleet, values)
    }
}
fn authorized(role: Role, players: &Players, order: OrderId) -> bool {
    role != Role::Guest && order.seq != 0 && players.get(order.player).is_some_and(|p| p.connected)
}
fn garage_gate(garage: GarageReadiness, v: &Vehicle) -> Result<(), Status> {
    match garage {
        GarageReadiness::GarageLocked => Err(Status::GarageLocked),
        GarageReadiness::NotInBay => Err(Status::NotInBay),
        GarageReadiness::OccupiedOrUnsafe => Err(Status::Unsafe),
        GarageReadiness::Ready { vehicle } if vehicle != v.id => Err(Status::NotInBay),
        GarageReadiness::Ready { .. } => {
            if v.speed.is_finite()
                && v.speed.abs() <= PARKED_SPEED
                && v.driver.is_none()
                && !v.flying
                && !v.working
                && v.intent.throttle == 0.
                && v.intent.steer == 0.
                && v.intent.climb == 0.
                && !v.intent.work
                && !v.intent.fly
            {
                Ok(())
            } else {
                Err(Status::Unsafe)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        session::types::{DriveIntent, PlayerId, PlayerPose},
        vehicles::fleet::Driver,
    };
    const KINDS: [VehicleKind; 5] = [
        VehicleKind::GKlasse,
        VehicleKind::Cessna,
        VehicleKind::Unimog,
        VehicleKind::Hovercraft,
        VehicleKind::Raumschiff,
    ];
    fn settings() -> CampaignSettings {
        CampaignSettings::parse_fragment(include_str!(
            "../../assets/campaign-profiles/playtest_kompakt.toml"
        ))
        .unwrap()
    }
    fn values() -> Balancing {
        Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap()
    }
    fn make_vehicle(kind: VehicleKind, id: VehicleId) -> Vehicle {
        Vehicle {
            id,
            kind,
            pos: DVec3::Y * 2000.,
            last_pos: DVec3::Y * 2000.,
            forward: DVec3::X,
            speed: 0.,
            tempo_stufe: 2,
            breite_stufe: 1,
            driver: None,
            intent: DriveIntent::default(),
            energy: if kind.is_worker() { 7.25 } else { 0. },
            working: false,
            flying: false,
        }
    }
    fn fleet() -> Fleet {
        let mut f = Fleet::default();
        for (i, kind) in KINDS.into_iter().enumerate() {
            let v = make_vehicle(kind, VehicleId(i as u32));
            f.all.insert(v.id, v);
        }
        f.next = 5;
        f
    }
    fn players() -> Players {
        let mut p = Players::default();
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            p.join(
                id,
                PlayerPose {
                    pos: DVec3::Y * 2000.,
                    look: DVec3::X,
                },
            );
        }
        p
    }
    fn order(player: PlayerId, seq: u32) -> OrderId {
        OrderId { player, seq }
    }
    fn ready(vehicle: VehicleId) -> GarageReadiness {
        GarageReadiness::Ready { vehicle }
    }
    fn req(vehicle: VehicleId, rank: u8, player: PlayerId, seq: u32) -> UpgradeRequest {
        UpgradeRequest {
            order: order(player, seq),
            target: UpgradeTarget { vehicle, rank },
        }
    }
    #[test]
    fn e133_actual_host_ledger_work_profiles_transport_and_absolute_paint() {
        let values = values();
        let config = settings();
        let mut fleet = fleet();
        let original = fleet.all.clone();
        let players = players();
        let mut state = AttachmentState::from_frozen(&config).unwrap();
        let mut ledger = Ledger::default();
        ledger.money = 100_000.;
        let id = VehicleId(2);
        let r = req(id, 1, PlayerId::HOST, 1);
        let before = ledger.money;
        assert_eq!(
            state
                .quote(
                    r.target,
                    GarageReadiness::GarageLocked,
                    &fleet,
                    &ledger,
                    &values
                )
                .status,
            Status::GarageLocked
        );
        assert_eq!(
            state
                .quote(r.target, ready(VehicleId(4)), &fleet, &ledger, &values)
                .status,
            Status::NotInBay
        );
        assert_eq!(
            state
                .purchase(
                    r,
                    Role::Guest,
                    &players,
                    ready(id),
                    &fleet,
                    &mut ledger,
                    &values
                )
                .status,
            Status::Unauthorized
        );
        fleet.all.get_mut(&id).unwrap().driver = Some(Driver::Helper);
        assert_eq!(
            state
                .quote(r.target, ready(id), &fleet, &ledger, &values)
                .status,
            Status::Unsafe
        );
        fleet.all.get_mut(&id).unwrap().driver = None;
        assert_eq!(
            state.select_work(
                order(PlayerId::HOST, 2),
                Role::Host,
                &players,
                ready(id),
                &fleet,
                &values,
                id,
                WorkMode::Wide
            ),
            Status::NotPurchased
        );
        let unpaid = state.quote(
            UpgradeTarget {
                vehicle: id,
                rank: 2,
            },
            ready(id),
            &fleet,
            &ledger,
            &values,
        );
        assert_eq!(unpaid.status, Status::PreviousRank);
        let q = state.quote(r.target, ready(id), &fleet, &ledger, &values);
        assert_eq!(q.price, config.fahrzeuge.anbau.upgrade_price(0));
        assert_eq!(q.status, Status::Ready);
        let receipt = state.purchase(
            r,
            Role::Host,
            &players,
            ready(id),
            &fleet,
            &mut ledger,
            &values,
        );
        assert_eq!(receipt.status, Status::Purchased);
        assert_eq!(ledger.money, before - receipt.charged);
        let money = ledger.money;
        assert_eq!(
            state
                .purchase(
                    r,
                    Role::Host,
                    &players,
                    ready(id),
                    &fleet,
                    &mut ledger,
                    &values
                )
                .status,
            Status::AlreadyOwned
        );
        assert_eq!(
            state
                .purchase(
                    req(id, 2, PlayerId::HOST, 1),
                    Role::Host,
                    &players,
                    ready(id),
                    &fleet,
                    &mut ledger,
                    &values
                )
                .status,
            Status::DuplicateOrder
        );
        assert_eq!(ledger.buy(r.order, 1.), Err(BuyError::Duplicate));
        assert_eq!(ledger.money, money);
        let initial = state.preview(&fleet.all[&id], &values).unwrap();
        assert_eq!(initial.active, WorkMode::Standard);
        assert_eq!(
            state.select_work(
                order(PlayerId::HOST, 3),
                Role::Host,
                &players,
                ready(id),
                &fleet,
                &values,
                id,
                WorkMode::Wide
            ),
            Status::Applied
        );
        let wide = state.preview(&fleet.all[&id], &values).unwrap();
        let fx = config.fahrzeuge.anbau.effect(1).unwrap();
        assert_eq!(wide.effective_width_m, wide.stock_width_m * fx);
        assert_eq!(wide.visual().unwrap().width_m, wide.effective_width_m);
        assert_eq!(
            state.select_work(
                order(PlayerId::HOST, 4),
                Role::Host,
                &players,
                ready(id),
                &fleet,
                &values,
                id,
                WorkMode::Focused
            ),
            Status::Applied
        );
        let focused = state.preview(&fleet.all[&id], &values).unwrap();
        assert_eq!(focused.effective_width_m, focused.stock_width_m / fx);
        assert!(focused.effective_width_m < wide.effective_width_m);
        assert_eq!(focused.stock_width_m, wide.stock_width_m);
        // Free paint selection for ALL five classes; no fabricated E113 price.
        for (i, kind) in KINDS.into_iter().enumerate() {
            let vehicle = VehicleId(i as u32);
            let p = state.preview(&fleet.all[&vehicle], &values).unwrap();
            if !kind.is_worker() {
                assert_eq!(p.effective_width_m, 0.);
                assert_eq!(
                    state
                        .quote(
                            UpgradeTarget { vehicle, rank: 1 },
                            ready(vehicle),
                            &fleet,
                            &ledger,
                            &values
                        )
                        .status,
                    Status::Transport
                );
                assert_eq!(
                    state.select_work(
                        order(PlayerId::GUEST, i as u32 + 10),
                        Role::Host,
                        &players,
                        ready(vehicle),
                        &fleet,
                        &values,
                        vehicle,
                        WorkMode::Focused
                    ),
                    Status::Transport
                );
            }
            assert_eq!(
                state.set_paint(
                    order(PlayerId::GUEST, i as u32 + 10),
                    Role::Host,
                    &players,
                    ready(vehicle),
                    &fleet,
                    &values,
                    vehicle,
                    Paint::Petrol
                ),
                Status::Applied
            );
            assert_eq!(state.selection(vehicle).paint, Paint::Petrol);
        }
        assert_eq!(ledger.money, money);
        assert_eq!(fleet.all, original, "no vehicle fuel/old rank/pose changes");
        // Later legacy Width upgrades stay intact and visibly make an
        // unsupported selected stock profile fall back to Standard.
        assert_eq!(
            state.select_work(
                order(PlayerId::HOST, 5),
                Role::Host,
                &players,
                ready(id),
                &fleet,
                &values,
                id,
                WorkMode::Wide
            ),
            Status::Applied
        );
        fleet.all.get_mut(&id).unwrap().breite_stufe = 3;
        let fallback = state.preview(&fleet.all[&id], &values).unwrap();
        assert_eq!(fallback.requested, WorkMode::Wide);
        assert_eq!(fallback.active, WorkMode::Standard);
        assert_eq!(fallback.fallback, Some(ModeBlock::OutOfOriginalBeamSpan));
        let raw = state.encode_snapshot().unwrap();
        let loaded = AttachmentState::decode_snapshot(&config, &raw, &fleet, &values).unwrap();
        assert_eq!(loaded.snapshot(), state.snapshot());
        assert_eq!(loaded.preview(&fleet.all[&id], &values).unwrap(), fallback);
        assert_eq!(loaded.selection(id).paint, Paint::Petrol);
    }
    #[test]
    fn e133_real_supported_slope_volume_lane_exact_preview_same_existing_budget() {
        use crate::{
            balancing::strata::{GeneratorVersion, WorldSeed},
            game::home_base::HomeBase,
            planet::{
                excavation::VolumeHit, grid::PlanetGrid, ice::IceWorld, volume_round::VolumeRound,
            },
            tools::use_tool::travel,
            vehicles::terrain_contact::vehicle_support_frame,
        };
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let mut settings = strata.unwrap();
        settings.generator_version = GeneratorVersion::DEPOSITION;
        let profile = settings.freeze(WorldSeed(77), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let build = || VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        ice.install_volume(build());
        let contact = VolumeContact::new(&grid, Some(&ice)).unwrap();
        let kind = VehicleKind::Hovercraft;
        let spec = contact.profile().strata.fahrwerk.vehicle(kind);
        let anchor = home.anchor;
        let x = home.forward;
        let z = home.right();
        let mut selected = None;
        'search: for meters in [50., 65., 80., 95., 110., 130., 150., 175.] {
            for i in 0..8 {
                let a = i as f64 * std::f64::consts::TAU / 8.;
                let direction = travel(anchor, x * a.cos() + z * a.sin(), meters, grid.radius());
                let heading = direction.any_orthonormal_vector();
                if let Some(frame) =
                    vehicle_support_frame(&contact, spec, kind, direction, heading, 0.)
                {
                    if frame.obstruction(spec).is_none() && frame.slope_deg > 0.05 {
                        selected = Some((direction, heading, frame));
                        break 'search;
                    }
                }
            }
        }
        let (direction, heading, frame) =
            selected.expect("actual generated safe sloped work contact");
        let mut vehicle = make_vehicle(kind, VehicleId(3));
        vehicle.pos = direction * (frame.radius_m + spec.abstand_m);
        vehicle.last_pos = vehicle.pos;
        vehicle.forward = heading;
        assert!(work_ready(&contact, &vehicle));
        assert!(frame.slope_deg > 0.05);
        let mut fleet = Fleet::default();
        fleet.all.insert(vehicle.id, vehicle.clone());
        fleet.next = 4;
        let mut state = AttachmentState::from_frozen(&self::settings()).unwrap();
        let p = players();
        let mut money = Ledger::default();
        money.money = 10_000.;
        assert_eq!(
            state
                .purchase(
                    req(vehicle.id, 1, PlayerId::HOST, 1),
                    Role::Host,
                    &p,
                    ready(vehicle.id),
                    &fleet,
                    &mut money,
                    &values
                )
                .status,
            Status::Purchased
        );
        let a = travel(direction, heading, -0.5, grid.radius());
        let overlap = travel(direction, heading, -0.6, grid.radius());
        assert_eq!(
            state.select_work(
                order(PlayerId::HOST, 2),
                Role::Host,
                &p,
                ready(vehicle.id),
                &fleet,
                &values,
                vehicle.id,
                WorkMode::Wide
            ),
            Status::Applied
        );
        let wide = state.preview(&vehicle, &values).unwrap();
        let wide_hit = wide
            .confirmed_lane(&contact, &vehicle, overlap, a, direction)
            .unwrap();
        assert_eq!(
            state.select_work(
                order(PlayerId::HOST, 3),
                Role::Host,
                &p,
                ready(vehicle.id),
                &fleet,
                &values,
                vehicle.id,
                WorkMode::Focused
            ),
            Status::Applied
        );
        let focused = state.preview(&vehicle, &values).unwrap();
        let focused_hit = focused
            .confirmed_lane(&contact, &vehicle, overlap, a, direction)
            .unwrap();
        assert_eq!(
            wide_hit.thermal, focused_hit.thermal,
            "same existing funded work budget, no additional heat or payout"
        );
        for (preview, hit) in [(wide, wide_hit), (focused, focused_hit)] {
            let HitShape::Lane { width_m, from, to } = hit.shape else {
                panic!("actual lane required")
            };
            assert_eq!(width_m, preview.effective_width_m);
            assert_eq!(preview.visual().unwrap().width_m, width_m);
            assert!((arc_m(from, to, grid.radius()) - 0.6).abs() < 1e-5);
            let visual = preview.visual().unwrap();
            assert!(visual.nozzle_x(0, None).unwrap() < 0.);
            assert!(visual.nozzle_x(8, None).unwrap() > 0.);
            let mut world = build();
            let mut ledger = Ledger::default();
            let thermal = hit.thermal.unwrap();
            let (report, receipt) = world
                .process(
                    &grid,
                    &values,
                    &mut ledger,
                    &[VolumeHit {
                        surface: hit,
                        thermal,
                    }],
                )
                .unwrap();
            assert!(
                !report.deltas.is_empty() && receipt.is_some(),
                "actual excavation receipt"
            );
            assert!(world.removed_m3() > 0. && ledger.earned > 0.);
        }
        let mut airborne = vehicle.clone();
        airborne.pos *= 1.02;
        assert!(
            wide.confirmed_lane(&contact, &airborne, overlap, a, direction)
                .is_err()
        );
        let mut transport = vehicle.clone();
        transport.kind = VehicleKind::GKlasse;
        assert!(
            focused
                .confirmed_lane(&contact, &transport, overlap, a, direction)
                .is_err()
        );
        eprintln!(
            "E133 seed77 actual slope {:.3} deg; supported width {:.3}/{:.3} m; actual E97 identical funded heat offer",
            frame.slope_deg, wide.effective_width_m, focused.effective_width_m
        );
    }
    #[test]
    fn e133_e226_original_lod_contract_and_material_cache_does_not_recolor_shared_original() {
        use std::{fs, path::Path};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut checked = 0;
        for kind in KINDS {
            let c = art_contract(kind);
            for path in c.meshes {
                let bytes = fs::read(root.join(path)).unwrap();
                assert_eq!(&bytes[..4], b"glTF");
                let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
                assert_eq!(&bytes[16..20], b"JSON");
                let text = std::str::from_utf8(&bytes[20..20 + n]).unwrap();
                assert!(text.contains("\"Paint\""));
                if let Some(b) = c.beam {
                    for name in [b.beam_left, b.beam_right, b.effect] {
                        assert!(text.contains(&format!("\"{name}\"")));
                    }
                    for i in 0..b.nozzle_count {
                        assert!(text.contains(&format!("\"{}\"", b.nozzle(i).unwrap())));
                    }
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 15);
        let mut materials = Assets::<StandardMaterial>::default();
        let original = materials.add(StandardMaterial {
            base_color: Color::srgb(0.7, 0.1, 0.2),
            perceptual_roughness: 0.42,
            metallic: 0.19,
            ..default()
        });
        let source = materials.get(&original).unwrap().clone();
        let mut cache = PaintVariants::default();
        let c = art_contract(VehicleKind::Unimog);
        let first = cache
            .variant(
                c.kind,
                c.meshes[0],
                "Paint",
                &original,
                Paint::MineralMint,
                &mut materials,
            )
            .unwrap();
        let same = cache
            .variant(
                c.kind,
                c.meshes[1],
                "Paint",
                &original,
                Paint::MineralMint,
                &mut materials,
            )
            .unwrap();
        assert_eq!(first, same);
        let other = cache
            .variant(
                c.kind,
                c.meshes[2],
                "Paint",
                &original,
                Paint::Apricot,
                &mut materials,
            )
            .unwrap();
        assert_ne!(first, other);
        assert_ne!(first, original);
        assert_eq!(
            materials.get(&original).unwrap().base_color,
            source.base_color
        );
        assert_eq!(
            materials.get(&first).unwrap().perceptual_roughness,
            source.perceptual_roughness
        );
        assert_eq!(materials.get(&first).unwrap().metallic, source.metallic);
        assert_eq!(
            cache
                .variant(
                    c.kind,
                    c.meshes[2],
                    "Paint",
                    &original,
                    Paint::Factory,
                    &mut materials
                )
                .unwrap(),
            original
        );
        assert!(
            cache
                .variant(
                    c.kind,
                    c.meshes[0],
                    "Glass",
                    &original,
                    Paint::Apricot,
                    &mut materials
                )
                .is_none()
        );
        assert!(
            cache
                .variant(
                    c.kind,
                    "models/bots/robot.glb",
                    "Paint",
                    &original,
                    Paint::Apricot,
                    &mut materials
                )
                .is_none()
        );
        assert_eq!(
            dedicated_head_status(c.kind),
            DedicatedHeadStatus::StockOnlyAwaitingClaude
        );
    }
    #[test]
    fn e133_bounded_snapshot_rejects_tampered_fleet_rows_and_transport_upgrade() {
        let values = values();
        let c = settings();
        let p = players();
        let f = fleet();
        let mut state = AttachmentState::from_frozen(&c).unwrap();
        let id = VehicleId(0);
        assert_eq!(
            state.set_paint(
                order(PlayerId::HOST, 1),
                Role::Host,
                &p,
                ready(id),
                &f,
                &values,
                id,
                Paint::Glacier
            ),
            Status::Applied
        );
        let good = state.snapshot();
        let bytes = state.encode_snapshot().unwrap();
        for n in 0..bytes.len() {
            assert!(AttachmentState::decode_snapshot(&c, &bytes[..n], &f, &values).is_err());
        }
        let mut bad = bytes.clone();
        bad.push(0);
        assert!(AttachmentState::decode_snapshot(&c, &bad, &f, &values).is_err());
        let mut bad = good.clone();
        bad.entries[0].selection.rank = 1;
        assert!(AttachmentState::restore(&c, bad, &f, &values).is_err());
        let mut bad = good.clone();
        bad.entries[0].kind = VehicleKind::Hovercraft;
        assert!(AttachmentState::restore(&c, bad, &f, &values).is_err());
        let mut bad = good.clone();
        bad.entries.push(bad.entries[0]);
        assert!(AttachmentState::restore(&c, bad, &f, &values).is_err());
        let mut bad = good.clone();
        bad.entries[0].vehicle = VehicleId(99);
        assert!(AttachmentState::restore(&c, bad, &f, &values).is_err());
        let mut different = c.clone();
        different.profil_id = "another".into();
        assert!(AttachmentState::decode_snapshot(&different, &bytes, &f, &values).is_err());
    }
}
