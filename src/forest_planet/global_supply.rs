//! E268 host-side ForestSurfaceV1 supply. Real litres, kWh, ground metres
//! and stable supply IDs; no terrain mutation, old volume cells, wallet or
//! area payout. The native host supplies grounded scene witnesses and the
//! existing authenticated purchase/receipt owner.
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, sync::Arc};

const MAX_BUILDINGS: usize = 512; // bounded topology/query work, not pricing
const MAX_REQUESTS: usize = 128;
const MAX_TICK_S: f64 = 1.0; // no unbounded offline catch-up
const MIN_PIPE_M: f64 = 1.0; // existing supply/placement.rs route minimum

macro_rules! id {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
        pub struct $name(pub u32);
    };
}
id!(BuildingId);
id!(GasFieldId);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct OrderId {
    pub player: u8,
    pub seq: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildKind {
    Gasanschluss { field: GasFieldId },
    Pipeline { from: BuildingId },
    Speicher,
    Solarzelle { speicher: BuildingId },
}

#[derive(Clone, Debug, Deserialize)]
pub struct SupplySettings {
    pub gasanschluss_preis: f64,
    pub pipeline_preis_pro_m: f64,
    pub gas_l_pro_s: f64,
    pub solarzelle_preis: f64,
    pub solarzelle_kw: f64,
    pub speicher_preis: f64,
    pub speicher_kwh: f64,
    pub ladeleistung_kw: f64,
    pub baureichweite_m: f64,
    pub versorgungsradius_m: f64,
    pub bauabstand_m: f64,
    pub kabel_max_m: f64,
}
impl SupplySettings {
    pub fn from_toml(source: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Config { versorgung: SupplySettings }
        let cfg: Config = toml::from_str(source).map_err(|e| e.to_string())?;
        cfg.versorgung.validate()?;
        Ok(cfg.versorgung)
    }
    fn validate(&self) -> Result<(), String> {
        let terms = [
            self.gasanschluss_preis, self.pipeline_preis_pro_m, self.gas_l_pro_s,
            self.solarzelle_preis, self.solarzelle_kw, self.speicher_preis,
            self.speicher_kwh, self.ladeleistung_kw, self.baureichweite_m,
            self.versorgungsradius_m, self.bauabstand_m, self.kabel_max_m,
        ];
        if terms.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Err("invalid frozen supply settings".into());
        }
        Ok(())
    }
}

pub(crate) fn surface_distance(a: DVec3, b: DVec3, radius_m: f64) -> Option<f64> {
    let a = a.try_normalize()?;
    let b = b.try_normalize()?;
    let d = a.cross(b).length().atan2(a.dot(b)) * radius_m;
    d.is_finite().then_some(d)
}
fn valid_position(p: DVec3) -> bool {
    p.is_finite() && p.try_normalize().is_some()
}
#[derive(Clone, Debug)]
pub struct Building {
    pub id: BuildingId,
    pub kind: BuildKind,
    pub ground: DVec3,
}

/// One validated placement proposal. Consumed on purchase; obsolete topology
/// cannot be charged. The debit callback is the canonical host's existing
/// transaction owner, not a balance implemented here.
pub struct BuildQuote {
    owner: Arc<()>,
    revision: u64,
    building: Building,
    price: f64,
    gas_root: Option<BuildingId>,
}
impl BuildQuote {
    pub fn price(&self) -> f64 { self.price }
    pub fn building(&self) -> &Building { &self.building }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ConsumerId {
    Vehicle(u32),
    Robot(u32),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Commodity { Gas, Power }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ServiceNeed {
    GasLitres(f64),
    PowerKwh(f64),
}
impl ServiceNeed {
    fn parts(self) -> (Commodity, f64) {
        match self {
            Self::GasLitres(v) => (Commodity::Gas, v),
            Self::PowerKwh(v) => (Commodity::Power, v),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct ServiceRequest {
    pub consumer: ConsumerId,
    pub ground: DVec3,
    pub need: ServiceNeed,
}
/// Non-Clone, one returned grant per accepted demand in one monotone host
/// tick. The canonical consumer consumes it once, never converts litres or
/// kWh directly to thaw metres squared.
#[derive(Debug)]
pub struct ServiceGrant {
    owner: Arc<()>,
    tick: u64,
    consumer: ConsumerId,
    source: BuildingId,
    tap: BuildingId,
    delivered: ServiceNeed,
}
impl ServiceGrant {
    pub fn source(&self) -> BuildingId { self.source }
    pub fn tap(&self) -> BuildingId { self.tap }
}
pub struct SupplyFrame {
    pub grants: Vec<ServiceGrant>,
    pub gas_flow: BTreeSet<BuildingId>,
    pub solar_flow: BTreeSet<BuildingId>,
    pub storage_flow: BTreeSet<BuildingId>,
}

/// Only the host owns this state. Read-only render/replica adapters consume
/// the actual accepted topology and flow, not an extra simulated supply net.
pub struct GlobalSupply {
    owner: Arc<()>, // ephemeral provenance for quotes, not a saved object identity
    settings: SupplySettings,
    radius_m: f64,
    buildings: BTreeMap<BuildingId, Building>,
    revealed: BTreeMap<GasFieldId, DVec3>,
    gas_roots: BTreeMap<BuildingId, BuildingId>,
    stored_kwh: BTreeMap<BuildingId, f64>,
    next_id: u32,
    revision: u64,
    orders: [Option<u32>; 2],
    last_tick: Option<u64>,
}
impl GlobalSupply {
    pub fn new(settings: SupplySettings, radius_m: f64) -> Result<Self, String> {
        settings.validate()?;
        if !radius_m.is_finite() || radius_m <= 0.0 {
            return Err("invalid supply sphere".into());
        }
        Ok(Self {
            owner: Arc::new(()), settings, radius_m, buildings: BTreeMap::new(), revealed: BTreeMap::new(),
            gas_roots: BTreeMap::new(), stored_kwh: BTreeMap::new(), next_id: 0,
            revision: 0, orders: [None; 2], last_tick: None,
        })
    }
    pub fn buildings(&self) -> &BTreeMap<BuildingId, Building> { &self.buildings }
    pub fn stored_kwh(&self, id: BuildingId) -> Option<f64> { self.stored_kwh.get(&id).copied() }

    /// The canonical field discovery owner calls this after actual exposure;
    /// never reveal an invented field from a render query.
    pub fn reveal_confirmed(&mut self, id: GasFieldId, ground: DVec3) -> Result<(), String> {
        if !valid_position(ground) { return Err("invalid exposed field anchor".into()); }
        if let Some(old) = self.revealed.get(&id) {
            return if *old == ground { Ok(()) } else { Err("field identity changed".into()) };
        }
        if self.revealed.len() >= MAX_BUILDINGS { return Err("field capacity exceeded".into()); }
        let revision = self.revision.checked_add(1).ok_or("supply revision exhausted")?;
        self.revealed.insert(id, ground);
        self.revision = revision;
        Ok(())
    }

    /// Resolve actual ground/clearance via the native scene witness, including
    /// the complete pipeline/cable segment where applicable. Paths use the
    /// same stable topology and great-circle distance as the old supply owner.
    pub fn quote(
        &self, player_ground: DVec3, requested: DVec3, kind: BuildKind,
        verified_placement: impl FnOnce(DVec3, BuildKind, Option<DVec3>) -> bool,
    ) -> Result<BuildQuote, String> {
        if self.buildings.len() >= MAX_BUILDINGS
            || !valid_position(player_ground) || !valid_position(requested)
        {
            return Err("invalid or full supply placement".into());
        }
        let id = BuildingId(self.next_id);
        let mut ground = requested;
        let mut source = None;
        let mut link = None;
        let price = match kind {
            BuildKind::Gasanschluss { field } => {
                ground = *self.revealed.get(&field).ok_or("gas field not exposed")?;
                if self.buildings.values().any(|b| b.kind == kind) {
                    return Err("gas field already connected".into());
                }
                source = Some(id);
                self.settings.gasanschluss_preis
            }
            BuildKind::Pipeline { from } => {
                let b = self.buildings.get(&from).ok_or("missing upstream tap")?;
                source = Some(*self.gas_roots.get(&from).ok_or("upstream is not gas")?);
                let length = surface_distance(b.ground, ground, self.radius_m).ok_or("invalid pipe")?;
                if length < MIN_PIPE_M || length > std::f64::consts::PI * self.radius_m - MIN_PIPE_M {
                    return Err("invalid pipe length".into());
                }
                link = Some(b.ground);
                length * self.settings.pipeline_preis_pro_m
            }
            BuildKind::Speicher => self.settings.speicher_preis,
            BuildKind::Solarzelle { speicher } => {
                let b = self.buildings.get(&speicher).ok_or("missing storage")?;
                if b.kind != BuildKind::Speicher
                    || !surface_distance(b.ground, ground, self.radius_m)
                        .is_some_and(|d| d <= self.settings.kabel_max_m)
                {
                    return Err("invalid solar connection".into());
                }
                link = Some(b.ground);
                self.settings.solarzelle_preis
            }
        };
        let connected = match kind { BuildKind::Pipeline { from } => Some(from), _ => None };
        let close = |p| surface_distance(p, ground, self.radius_m)
            .is_none_or(|d| d < self.settings.bauabstand_m);
        if !price.is_finite() || price <= 0.0
            || !surface_distance(player_ground, ground, self.radius_m)
                .is_some_and(|d| d <= self.settings.baureichweite_m)
            || self.buildings.values().any(|b| Some(b.id) != connected && close(b.ground))
            || self.revealed.iter().any(|(field, p)| {
                kind != (BuildKind::Gasanschluss { field: *field }) && close(*p)
            })
            || !verified_placement(ground, kind, link)
        {
            return Err("unverified or obstructed supply placement".into());
        }
        Ok(BuildQuote { owner: Arc::clone(&self.owner), revision: self.revision, building: Building { id, kind, ground }, price, gas_root: source })
    }

    /// After rechecking the quote's topology frontier, call the authenticated
    /// host order once. All fallible local validation precedes the debit; only
    /// an accepted real receipt installs a building. The external ledger
    /// must also enforce the shared cross-category order-ID frontier.
    pub fn confirm_purchase(
        &mut self, quote: BuildQuote, order: OrderId, current_player_ground: DVec3,
        verified_placement: impl FnOnce(DVec3, BuildKind, Option<DVec3>) -> bool,
        debit_once: impl FnOnce(OrderId, f64) -> Result<(), String>,
    ) -> Result<BuildingId, String> {
        let idx = usize::from(order.player);
        if !Arc::ptr_eq(&quote.owner, &self.owner) || idx >= self.orders.len() || self.orders[idx].is_some_and(|n| order.seq <= n)
            || quote.revision != self.revision || quote.building.id != BuildingId(self.next_id)
            || self.buildings.contains_key(&quote.building.id)
        {
            return Err("stale or duplicate supply order".into());
        }
        // Scene occupancy and actor reach can change without altering this
        // supply topology. Recheck the same proposal against the currently
        // authenticated actor and actual geometry, before charging anything.
        let current = self.quote(
            current_player_ground, quote.building.ground, quote.building.kind,
            verified_placement,
        )?;
        if current.building.ground != quote.building.ground
            || current.gas_root != quote.gas_root || current.price.to_bits() != quote.price.to_bits()
        {
            return Err("supply purchase quote changed".into());
        }
        let next = self.next_id.checked_add(1).ok_or("supply id exhausted")?;
        let revision = self.revision.checked_add(1).ok_or("supply revision exhausted")?;
        debit_once(order, quote.price)?;
        let id = quote.building.id;
        if let Some(root) = quote.gas_root { self.gas_roots.insert(id, root); }
        if quote.building.kind == BuildKind::Speicher { self.stored_kwh.insert(id, 0.0); }
        self.buildings.insert(id, quote.building);
        self.orders[idx] = Some(order.seq);
        self.next_id = next;
        self.revision = revision;
        Ok(id)
    }

    /// Consume a genuine grant from this exact supply owner/frame. Old or
    /// foreign grants fail closed; the canonical consumer must install the
    /// delivered unit once during the same confirmed host tick.
    pub fn consume_grant(&self, grant: ServiceGrant) -> Result<(u64, ConsumerId, ServiceNeed), String> {
        if !Arc::ptr_eq(&self.owner, &grant.owner) || self.last_tick != Some(grant.tick) {
            return Err("foreign or stale supply grant".into());
        }
        Ok((grant.tick, grant.consumer, grant.delivered))
    }

    /// One bounded host tick: solar input and shared per-source/per-storage
    /// budgets. Rotate sorted consumers across ticks to avoid fixed ID
    /// preference; choose maximum actual transfer, then distance, then ID.
    pub fn tick(
        &mut self, tick: u64, dt_s: f64, sunlight: f64, requests: &[ServiceRequest],
    ) -> Result<SupplyFrame, String> {
        if self.last_tick.is_some_and(|last| tick <= last)
            || !dt_s.is_finite() || !(0.0..=MAX_TICK_S).contains(&dt_s)
            || !sunlight.is_finite() || !(0.0..=1.0).contains(&sunlight)
            || requests.len() > MAX_REQUESTS
        {
            return Err("invalid or replayed supply tick".into());
        }
        let mut sorted = requests.to_vec();
        sorted.sort_by_key(|r| (r.consumer, r.need.parts().0));
        if sorted.windows(2).any(|p| (p[0].consumer, p[0].need.parts().0) == (p[1].consumer, p[1].need.parts().0))
            || sorted.iter().any(|r| {
                let (_, amount) = r.need.parts();
                !valid_position(r.ground) || !amount.is_finite() || amount < 0.0
            })
        {
            return Err("invalid or duplicate service demand".into());
        }
        let power_cap = self.settings.ladeleistung_kw * dt_s / 3600.0;
        let gas_cap = self.settings.gas_l_pro_s * dt_s;
        let solar_input = self.settings.solarzelle_kw * dt_s / 3600.0 * sunlight;
        if !power_cap.is_finite() || !gas_cap.is_finite() || !solar_input.is_finite() {
            return Err("supply tick overflow".into());
        }
        self.last_tick = Some(tick);
        let mut frame = SupplyFrame {
            grants: Vec::new(), gas_flow: BTreeSet::new(),
            solar_flow: BTreeSet::new(), storage_flow: BTreeSet::new(),
        };
        for b in self.buildings.values() {
            if let BuildKind::Solarzelle { speicher } = b.kind {
                if let Some(stock) = self.stored_kwh.get_mut(&speicher) {
                    let next = (*stock + solar_input).min(self.settings.speicher_kwh);
                    if next > *stock {
                        *stock = next;
                        frame.solar_flow.insert(b.id);
                    }
                }
            }
        }
        let mut gas_used: BTreeMap<BuildingId, f64> = BTreeMap::new();
        let mut power_used: BTreeMap<BuildingId, f64> = BTreeMap::new();
        let n = sorted.len();
        let offset = if n == 0 { 0 } else { (tick % n as u64) as usize };
        for i in 0..n {
            let r = sorted[(offset + i) % n];
            let (commodity, wanted) = r.need.parts();
            if wanted <= 0.0 { continue; }
            let mut best: Option<(f64, f64, BuildingId, BuildingId)> = None;
            for b in self.buildings.values() {
                let Some(distance) = surface_distance(b.ground, r.ground, self.radius_m) else { continue; };
                if distance > self.settings.versorgungsradius_m { continue; }
                let (root, amount) = match commodity {
                    Commodity::Gas => {
                        let Some(root) = self.gas_roots.get(&b.id).copied() else { continue; };
                        let used = gas_used.get(&root).copied().unwrap_or(0.0);
                        let offered = wanted.min((gas_cap - used).max(0.0));
                        (root, ((used + offered).min(gas_cap) - used).max(0.0))
                    }
                    Commodity::Power => {
                        let Some(stock) = self.stored_kwh.get(&b.id).copied() else { continue; };
                        let used = power_used.get(&b.id).copied().unwrap_or(0.0);
                        let offered = stock.min(wanted).min((power_cap - used).max(0.0));
                        let actual = stock - (stock - offered);
                        (b.id, actual)
                    }
                };
                if amount <= 0.0 || amount > wanted { continue; }
                if commodity == Commodity::Power {
                    let used = power_used.get(&root).copied().unwrap_or(0.0);
                    if used + amount > power_cap || used + amount <= used { continue; }
                }
                let candidate = (amount, distance, b.id, root);
                if best.is_none_or(|old| {
                    amount > old.0 || (amount == old.0 && (distance, b.id) < (old.1, old.2))
                }) { best = Some(candidate); }
            }
            let Some((amount, _, tap, source)) = best else { continue; };
            let delivered = match commodity {
                Commodity::Gas => {
                    let used = gas_used.entry(source).or_default();
                    *used = (*used + amount).min(gas_cap);
                    let mut id = tap;
                    // Every link points to a previously installed building,
                    // so this walk terminates at the actual shared source.
                    for _ in 0..self.buildings.len() {
                        frame.gas_flow.insert(id);
                        match self.buildings[&id].kind {
                            BuildKind::Pipeline { from } => id = from,
                            _ => break,
                        }
                    }
                    ServiceNeed::GasLitres(amount)
                }
                Commodity::Power => {
                    *self.stored_kwh.get_mut(&source).expect("validated storage") -= amount;
                    *power_used.entry(source).or_default() += amount;
                    frame.storage_flow.insert(source);
                    ServiceNeed::PowerKwh(amount)
                }
            };
            frame.grants.push(ServiceGrant {
                owner: Arc::clone(&self.owner), tick, consumer: r.consumer, source, tap, delivered,
            });
        }
        Ok(frame)
    }
}
