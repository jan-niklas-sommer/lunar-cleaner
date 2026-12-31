//! E247 isolated ForestSurfaceV1 tool/economy authority adapter.
//!
//! The existing `assets/balancing.toml` is the only gameplay value source.
//! Heat offers are budgets, not credited progress: the frost authority returns
//! the exact newly thawed fraction, and only that receipt pays money.
use bevy::prelude::Resource;
use serde::Deserialize;
use std::{collections::BTreeMap, f64::consts::PI, fs, path::Path};
// Nested to keep every existing standalone preview/CPU fixture on one exact
// effective pulse implementation without another top-level module list.
#[path = "global_research_heat.rs"]
mod research_heat;
pub(crate) use research_heat::ResearchHeatFactors;
// Same pure compensated arithmetic as the replica. Nested because the
// standalone asset-testfield deliberately has no frost/transport module.
#[path = "compact_paid_area.rs"]
mod compact_paid_area;
use compact_paid_area::CompactPaidArea;

// Catalog identity/order mirrors the existing game. This only describes the
// current preview's known UI names, not prices, strength or range.
const CATALOG: [(&str, &str); 14] = [
    ("atem", "Atem"),
    ("feuerstock", "Feuerstein und Stahl"),
    ("feuerzeug", "Feuerzeug"),
    ("sturmfeuerzeug", "Sturmfeuerzeug"),
    ("bunsenbrenner", "Bunsenbrenner"),
    ("unkrautbrenner", "Unkrautbrenner"),
    ("doppel_unkrautbrenner", "Doppelter Unkrautbrenner"),
    ("flammenwerfer", "Flammenwerfer"),
    ("grosser_flammenwerfer", "Großer Flammenwerfer"),
    ("lava_gun", "Lava-Gun"),
    ("lavawerfer", "Lavawerfer"),
    ("plasmapistole", "Plasmapistole"),
    ("plasmagewehr", "Plasmagewehr"),
    ("plasmawerfer", "Plasmawerfer"),
];
// A numerical integration step, not a configurable heat or economy value.
// Continuous heat accumulates only valid contact time, independent of render
// FPS. A slow/stalled frame may never submit more than one second of offers.
const CONTINUOUS_STEP_S: f64 = 0.05;
const MAX_ACTIVE_DT_S: f64 = 1.0;
const MAX_PULSES_PER_TICK: usize = 128;
const TIME_EPS: f64 = 1e-10;

#[derive(Debug, Deserialize)]
struct PreviewBalance {
    wirtschaft: EconomySettings,
    werkzeuge: BTreeMap<String, ToolSettings>,
    #[serde(default)]
    projektile: BTreeMap<String, HeatEffectSettings>,
}
#[derive(Debug, Deserialize)]
struct EconomySettings {
    startgeld: f64,
    geld_pro_m2: f64,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolSettings {
    preis: f64,
    reichweite_m: f64,
    m2_pro_s: Option<f64>,
    breite_m: Option<f64>,
    intervall_s: Option<f64>,
    projektil: Option<String>,
}

/// Existing fictional heat-effect catalog data. This only describes the
/// configured area restoration visual; it neither grants heat nor purchases.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HeatEffectSettings {
    flaeche_m2: f64,
    tempo_m_pro_s: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ConfiguredHeatEffect {
    pub profile_id: String,
    /// Exact configured maximum newly restored surface area per accepted action.
    pub area_per_activation_m2: f64,
    /// Existing fictional effect travel presentation rate in game units.
    pub visual_travel_m_per_s: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub enum ForestHeatEffect {
    Direct,
    Configured(ConfiguredHeatEffect),
}

#[derive(Clone, Debug)]
pub struct ForestTool {
    pub id: String,
    pub name: String,
    pub price: f64,
    pub area_per_s: f64,
    pub reach_m: f32,
    /// Effective cadence: configured interval, or numerical continuous step.
    pub pulse_s: f32,
    pub width_m: Option<f32>,
    /// Explicit action class; configured effect data is never synthesized
    /// into a direct per-second heat rate.
    pub effect: ForestHeatEffect,
    /// Only the direct route is currently installed on all authoritative
    /// normal-world entry paths. A valid configured effect remains locked
    /// until its canonical delayed receipt path exists.
    pub supported: bool,
    interval: Option<f64>,
}

impl ForestTool {
    /// Immutable configured effect terms, NOT an action/cooldown authorization.
    /// The future canonical event owner requires a supported, owned tool and
    /// accepted cadence; both the owner and queue validate these exact terms.
    pub(crate) fn configured_heat_terms(&self) -> Option<(HeatPulse, f64)> {
        let ForestHeatEffect::Configured(effect) = &self.effect else { return None; };
        let interval = self.interval?;
        Some((HeatPulse {
            budget_m2: effect.area_per_activation_m2,
            reach_m: self.reach_m,
            radius_m: (effect.area_per_activation_m2 / PI).sqrt() as f32,
        }, interval))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeatPulse {
    pub budget_m2: f64,
    pub reach_m: f32,
    pub radius_m: f32,
}

// Object coverage uses the same fixed-area representation as E248 progress:
// one square millimetre = 10^-6 m². This is a unit, not a balance parameter.
const OBJECT_AREA_UNITS_PER_M2: f64 = 1_000_000.;
/// Implement only for a receipt minted by the canonical host marking path.
/// No blanket implementation for numeric tuples, snapshots, UI or offers.
pub(crate) trait MeasuredObjectPayment {
    fn measured_parts(&self) -> ([u64; 3], u64, u64, u64);
}
#[derive(Clone, Copy, Debug)]
struct ObjectPaidFrontier {
    key: [u64; 3],
    ground_total: u64,
    object_total: u64,
    revision: u64,
    paid_units: u64,
}
/// Same-cut read model, not input to the wallet or a serialization format.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CombinedArea {
    pub(crate) ground_paid: u64,
    pub(crate) ground_total: u64,
    pub(crate) object_paid: u64,
    pub(crate) object_total: u64,
}
impl CombinedArea {
    // Constructor bounds the domain; component subtotals cannot exceed it.
    pub(crate) fn paid_units(self) -> u64 {
        self.ground_paid + self.object_paid
    }
    pub(crate) fn total_units(self) -> u64 {
        self.ground_total + self.object_total
    }
    pub(crate) fn remaining_units(self) -> u64 {
        self.total_units() - self.paid_units()
    }
    pub(crate) fn meets_threshold_ppm(self, target: u32) -> bool {
        target <= 1_000_000
            && u128::from(self.paid_units()) * 1_000_000
                >= u128::from(self.total_units()) * u128::from(target)
    }
    pub(crate) fn fraction_ppm(self) -> u32 {
        (u128::from(self.paid_units()) * 1_000_000 / u128::from(self.total_units())) as u32
    }
}
#[derive(Resource, Debug)]
pub struct ForestEconomy {
    tools: Vec<ForestTool>,
    owned: Vec<bool>,
    selected: usize,
    sandbox: bool,
    startgeld: f64,
    money_per_m2: f64,
    spent: f64,
    area: f64,
    // None is the original exact f64 ledger. Some stores only the compact
    // rounding remainder beside this same canonical earning area.
    compact_area_correction: Option<f64>,
    // Optional only for a newly selected object-accounting product. The
    // original area/correction pair ALWAYS remains the ground-authority mirror.
    object_paid: Option<ObjectPaidFrontier>,
    // Mutable derived paid-rank effects ONLY. The actual ForestTool terms,
    // pricing, immutable world hash, clock and cooldowns never change.
    research_heat: ResearchHeatFactors,
    clock_s: f64,
    // Explicit tool cooldowns persist across mouse release, missed reach and
    // selection changes. Clicking faster cannot create extra heat budgets.
    next_ready: Vec<f64>,
    continuous_carry_s: f64,
}

fn positive(path: &str, value: f64) -> Result<f64, String> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(format!(
            "{path}: muss endlich und positiv sein, ist {value}"
        ))
    }
}
fn positive_f32(path: &str, value: f64) -> Result<f32, String> {
    positive(path, value)?;
    let v = value as f32;
    if v.is_finite() && v > 0.0 {
        Ok(v)
    } else {
        Err(format!(
            "{path}: außerhalb des darstellbaren f32-Bereichs ({value})"
        ))
    }
}

impl ForestEconomy {
    /// `asset_root` is the runtime asset directory used by this isolated
    /// native playtest. Staging copies the tracked TOML byte-for-byte from Git.
    pub fn load(asset_root: &Path, sandbox: bool) -> Result<Self, String> {
        Self::load_inner(asset_root, sandbox, None)
    }
    /// The caller selects this invocation explicitly; pre-world or unrelated
    /// wallet reads cannot consume the native startup trace marker IDs.
    pub(crate) fn load_with_start_trace(
        asset_root: &Path, sandbox: bool, trace: fn(u32,&'static str)->bool,
    ) -> Result<Self,String> {
        Self::load_inner(asset_root,sandbox,Some(trace))
    }
    fn load_inner(
        asset_root:&Path,sandbox:bool,trace:Option<fn(u32,&'static str)->bool>,
    )->Result<Self,String>{
        if let Some(t)=trace{t(44,"compact economy load entered; before balance file read");}
        let path = asset_root.join("balancing.toml");
        let source = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some(t)=trace{t(45,"compact economy balance file read complete");}
        Self::from_toml_inner(&source, sandbox,trace).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Explicit new normal schema-3 catalog capability. Existing load/toml
    /// defaults remain direct-only and cannot silently migrate a legacy save.
    /// Call ONLY from extended new/restore/negotiated guest configuration.
    pub(crate) fn load_for_extended(asset_root:&Path,configured_heat:bool)->Result<Self,String>{
        let mut economy=Self::load(asset_root,false)?;
        if configured_heat {
            let mut configured=0usize;
            for (index,tool) in economy.tools.iter_mut().enumerate() {
                let expected=match index {10=>Some("lava"),11|12=>Some("plasma"),13=>Some("plasmaball"),_=>None};
                match (&tool.effect,expected) {
                    (ForestHeatEffect::Direct,None)=>{},
                    (ForestHeatEffect::Configured(effect),Some(id)) if effect.profile_id==id && tool.configured_heat_terms().is_some()=>{
                        tool.supported=true;configured+=1;
                    },
                    _=>return Err("explicit configured capability does not match the reviewed catalog identities".into()),
                }
            }
            if configured!=4||economy.tools.len()!=14||!economy.configured_heat_enabled(){return Err("unexpected explicit configured catalog shape".into());}
        }
        Ok(economy)
    }
    pub(crate) fn configured_heat_enabled(&self)->bool {
        let mut configured=0;
        for tool in &self.tools {
            if matches!(&tool.effect,ForestHeatEffect::Configured(_)) {
                if !tool.supported{return false;} configured+=1;
            }
        }
        configured==4
    }

    #[cfg(test)]
    fn from_toml(source:&str,sandbox:bool)->Result<Self,String>{
        Self::from_toml_inner(source,sandbox,None)
    }
    fn from_toml_inner(
        source:&str,sandbox:bool,trace:Option<fn(u32,&'static str)->bool>,
    )->Result<Self,String>{
        if let Some(t)=trace{t(46,"compact economy typed TOML parse entering");}
        let mut cfg: PreviewBalance = toml::from_str(source).map_err(|e| e.to_string())?;
        if let Some(t)=trace{t(47,"compact economy typed TOML parse returned");}
        let startgeld = positive("wirtschaft.startgeld", cfg.wirtschaft.startgeld)?;
        let money_per_m2 = positive("wirtschaft.geld_pro_m2", cfg.wirtschaft.geld_pro_m2)?;
        let mut tools = Vec::with_capacity(CATALOG.len());
        for (id, name) in CATALOG {
            let key = |field: &str| format!("werkzeuge.{id}.{field}");
            let raw = cfg
                .werkzeuge
                .remove(id)
                .ok_or_else(|| format!("werkzeuge.{id}: fehlt"))?;
            let price = positive(&key("preis"), raw.preis)?;
            let reach_m = positive_f32(&key("reichweite_m"), raw.reichweite_m)?;
            let interval = raw
                .intervall_s
                .map(|v| positive(&key("intervall_s"), v))
                .transpose()?;
            let width_m = raw
                .breite_m
                .map(|v| positive_f32(&key("breite_m"), v))
                .transpose()?;
            let effect = match (&raw.projektil, raw.m2_pro_s) {
                (Some(_), Some(_)) | (None, None) => {
                    return Err(format!(
                        "{}: genau eines von Projektil oder m2_pro_s erforderlich",
                        key("m2_pro_s")
                    ));
                }
                (None, Some(_)) => ForestHeatEffect::Direct,
                (Some(projectile), None) => {
                    if projectile.trim().is_empty() || interval.is_none() || width_m.is_some() {
                        return Err(format!(
                            "{}: Projektil braucht Namen und Intervall, aber keine Breite",
                            key("projektil")
                        ));
                    }
                    let profile = cfg.projektile.get(projectile)
                        .ok_or_else(|| format!("{}: Profil {projectile} fehlt", key("projektil")))?;
                    let area = positive(&format!("projektile.{projectile}.flaeche_m2"), profile.flaeche_m2)?;
                    positive_f32(&key("Impulsradius"), (area / PI).sqrt())?;
                    ForestHeatEffect::Configured(ConfiguredHeatEffect {
                        profile_id: projectile.clone(),
                        area_per_activation_m2: area,
                        visual_travel_m_per_s: positive_f32(
                            &format!("projektile.{projectile}.tempo_m_pro_s"),
                            profile.tempo_m_pro_s,
                        )?,
                    })
                }
            };
            let supported = matches!(&effect, ForestHeatEffect::Direct);
            if id == "atem" && (!supported || interval.is_none() || width_m.is_some()) {
                return Err(format!(
                    "werkzeuge.{id}: Atem muss direktes Intervallwerkzeug ohne Breite sein"
                ));
            }
            if supported && id != "atem" && width_m.is_none() {
                return Err(format!(
                    "{}: bei direktem Flächenwerkzeug erforderlich",
                    key("breite_m")
                ));
            }
            let area_per_s = match raw.m2_pro_s {
                Some(v) => positive(&key("m2_pro_s"), v)?,
                None => 0.0,
            };
            let effective_interval = interval.unwrap_or(CONTINUOUS_STEP_S);
            let pulse_s = positive_f32(&key("intervall_s"), effective_interval)?;
            if supported {
                let area = positive(
                    &key("m2_pro_s × intervall_s"),
                    area_per_s * effective_interval,
                )?;
                positive_f32(&key("Impulsradius"), (area / PI).sqrt())?;
            }
            // Validate configured effect cadence too, even before its route
            // is available. The safety bound may not truncate a legal interval.
            if MAX_ACTIVE_DT_S / effective_interval > MAX_PULSES_PER_TICK as f64 {
                return Err(format!(
                    "{}: zu klein für den begrenzten Preview-Takt",
                    key("intervall_s")
                ));
            }
            tools.push(ForestTool {
                id: id.into(),
                name: name.into(),
                price,
                area_per_s,
                reach_m,
                pulse_s,
                width_m,
                effect,
                supported,
                interval,
            });
        }
        if !cfg.werkzeuge.is_empty() {
            return Err(format!(
                "Unbekannte Werkzeug-IDs für ForestSurfaceV1: {:?}",
                cfg.werkzeuge.keys().collect::<Vec<_>>()
            ));
        }
        if startgeld < tools[0].price {
            return Err(format!(
                "wirtschaft.startgeld: reicht nicht für werkzeuge.atem.preis ({})",
                tools[0].price
            ));
        }
        if let Some(t)=trace{t(48,"compact economy tool catalogue validated");}
        let count = tools.len();
        let mut economy = Self {
            tools,
            owned: vec![false; count],
            selected: 0,
            sandbox,
            startgeld,
            money_per_m2,
            spent: 0.0,
            area: 0.0,
            compact_area_correction:None,
            object_paid:None,
            research_heat:ResearchHeatFactors::default(),
            clock_s: 0.0,
            next_ready: vec![0.0; count],
            continuous_carry_s: 0.0,
        };
        if let Some(t)=trace{t(49,"compact economy before actual starter purchase");}
        economy.purchase(0)?; // actual start purchase, not an unexplained gift
        if let Some(t)=trace{t(50,"compact economy actual starter purchase returned");}
        Ok(economy)
    }

    pub fn tools(&self) -> &[ForestTool] {
        &self.tools
    }
    pub fn selected(&self) -> &ForestTool {
        &self.tools[self.selected]
    }
    pub fn selected_index(&self) -> usize {
        self.selected
    }
    pub fn balance(&self) -> f64 {
        // Area is the single earning ledger. Recompute from it rather than
        // summing potentially differently rounded per-frame monetary amounts.
        (self.startgeld + self.earning_area_m2() * self.money_per_m2 - self.spent).max(0.0)
    }
    /// The fleet caller checks ownership, station access and tariff. Debit
    /// the same spend ledger used by hand tools. No income or tool cooldown
    /// is generated by a garage transaction.
    pub(crate) fn pay_vehicle(&mut self, amount: f64) -> Result<(), String> {
        if !amount.is_finite() || amount < 0. {
            return Err("Ungültige Fahrzeugkosten".into());
        }
        if self.sandbox {
            return Ok(());
        }
        let available = self.balance();
        let rounding = 64. * f64::EPSILON * available.max(amount).max(1.);
        if available + rounding < amount {
            return Err(format!("Es fehlen {:.2} €", amount - available));
        }
        let spent = self.spent + amount;
        if !spent.is_finite() {
            return Err("Fahrzeugkosten außerhalb des Zahlenbereichs".into());
        }
        self.spent = spent;
        Ok(())
    }
    /// Physical ground receipt frontier. Existing ground story/checkpoint and
    /// compact replica arithmetic must never be fed the combined area here.
    pub fn area(&self) -> f64 {
        self.area
    }
    /// Earning surface of the single existing wallet. No per-event currency
    /// summation and no separate balance for object frost.
    pub(crate) fn earning_area_m2(&self) -> f64 {
        self.earning_area_for_ground(self.area)
    }
    fn earning_area_for_ground(&self, ground: f64) -> f64 {
        match self.object_paid {
            None => ground, // historical exact float, no added arithmetic
            Some(f) => ground + (f.paid_units as f64 / OBJECT_AREA_UNITS_PER_M2),
        }
    }
    pub(crate) fn compact_area_matches_physical(&self, bits: (u64, u64), measured: f64) -> bool {
        !self.sandbox
            && CompactPaidArea::from_bits(bits).is_ok_and(|state| state.matches_physical(measured))
    }
    pub(crate) fn has_object_area_profile(&self) -> bool {
        self.object_paid.is_some()
    }

    // Only the typed product adapter in global_object_area_economy calls
    // these seams. Never call with input, decoder/UI data, or visual marks.
    pub(crate) fn begin_object_area_profile(
        &mut self,
        key: [u64; 3],
        ground_total: u64,
        object_total: u64,
    ) -> Result<(), &'static str> {
        if self.sandbox
            || self.has_object_area_profile()
            || self.compact_paid_area_bits() != Some((0, 0))
            || self.area != 0.
            || self.selected != 0
            || self.clock_s != 0.
            || self.continuous_carry_s != 0.
            || self.owned.first() != Some(&true)
            || self.owned.iter().skip(1).any(|&v| v)
            || self
                .tools
                .first()
                .is_none_or(|t| t.price.to_bits() != self.spent.to_bits())
        {
            return Err("object economy requires the pristine selected compact host wallet");
        }
        let total = ground_total
            .checked_add(object_total)
            .ok_or("combined area out of range")?;
        // Every integer square-millimetre unit must remain representable at the
        // currency boundary. Never round a huge world into false completion.
        if key[0] == 0
            || key[1] == 0
            || key[2] == 0
            || ground_total == 0
            || total > (1u64 << 53)
            || !(self.startgeld + (total as f64 / OBJECT_AREA_UNITS_PER_M2) * self.money_per_m2)
                .is_finite()
        {
            return Err("invalid or unrepresentable bound object domain");
        }
        self.object_paid = Some(ObjectPaidFrontier {
            key,
            ground_total,
            object_total,
            revision: 0,
            paid_units: 0,
        });
        Ok(())
    }
    pub(crate) fn book_measured_object(
        &mut self,
        receipt: &impl MeasuredObjectPayment,
    ) -> Result<(), &'static str> {
        let (key, before, after, delta) = receipt.measured_parts();
        self.commit_object_area_receipt(key, before, after, delta)
    }
    fn commit_object_area_receipt(
        &mut self,
        key: [u64; 3],
        before: u64,
        after: u64,
        new_units: u64,
    ) -> Result<(), &'static str> {
        let current = self.object_paid.ok_or("no selected object economy")?;
        if current.key != key || current.revision != before || before.checked_add(1) != Some(after)
        {
            return Err("foreign, stale or nonconsecutive object receipt");
        }
        let next = current
            .paid_units
            .checked_add(new_units)
            .filter(|v| *v <= current.object_total)
            .ok_or("object receipt exceeds eligible domain")?;
        if !(self.startgeld
            + (self.area + next as f64 / OBJECT_AREA_UNITS_PER_M2) * self.money_per_m2)
            .is_finite()
        {
            return Err("object income is not representable");
        }
        self.object_paid = Some(ObjectPaidFrontier {
            revision: after,
            paid_units: next,
            ..current
        });
        Ok(())
    }
    pub(crate) fn object_frontier(&self, key: [u64; 3]) -> Option<(u64, u64, u64, u64)> {
        let f = self.object_paid?;
        (f.key == key).then_some((f.revision, f.paid_units, f.object_total, f.ground_total))
    }

    /// The caller has physically reconciled the exact cold domain, ground
    /// mask, compact receipt corrections and sparse object marks with one
    /// versioned envelope. Validate tool debits against *both* income
    /// sources in a detached wallet; do not replay heat, money or purchases.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn detached_combined_tools(
        &self,
        key: [u64; 3],
        ground_total: u64,
        object_total: u64,
        ground_bits: (u64, u64),
        rev: u64,
        object_paid: u64,
        tool_spent: f64,
        owned: &[usize],
        selected: usize,
    ) -> Result<Self, String> {
        let mut detached = self.detached_tools(
            0.,
            self.tools.first().ok_or("missing breath")?.price,
            &[0],
            0,
        )?;
        if self.sandbox {
            return Err("no object accounting in sandbox".into());
        }
        detached.enable_compact_paid_area()?;
        detached.begin_object_area_profile(key, ground_total, object_total)?;
        let ground = CompactPaidArea::from_bits(ground_bits)?;
        if object_paid > object_total || (rev == 0 && object_paid != 0) {
            return Err("invalid restored object frontier".into());
        }
        let combined = ground.value() + object_paid as f64 / OBJECT_AREA_UNITS_PER_M2;
        // detached_tools reuses the actual historical purchase/terms validator
        // using the whole confirmed income. Split only the measured sources
        // back out before this value is returned to any caller.
        let mut actual = self.detached_tools(combined, tool_spent, owned, selected)?;
        actual.area = ground.value();
        actual.compact_area_correction = Some(ground.correction());
        actual.object_paid = Some(ObjectPaidFrontier {
            key,
            ground_total,
            object_total,
            revision: rev,
            paid_units: object_paid,
        });
        Ok(actual)
    }

    pub(crate) fn combined_area(
        &self,
        key: [u64; 3],
        ground_paid_units: u64,
        ground_total_units: u64,
    ) -> Option<CombinedArea> {
        let f = self.object_paid?;
        if f.key != key
            || f.ground_total != ground_total_units
            || ground_paid_units > f.ground_total
        {
            return None;
        }
        Some(CombinedArea {
            ground_paid: ground_paid_units,
            ground_total: f.ground_total,
            object_paid: f.paid_units,
            object_total: f.object_total,
        })
    }
    /// Explicit new Normal compact selection, before any authority work.
    /// No switch of an already progressed/direct save; that requires the
    /// separate detached compact checkpoint restore and wallet proof.
    pub(crate) fn enable_compact_paid_area(&mut self)->Result<(),String>{
        if self.sandbox||self.compact_area_correction.is_some()||self.area.to_bits()!=0
            ||self.clock_s!=0.||self.continuous_carry_s!=0.||self.selected!=0
            ||self.owned.first()!=Some(&true)||self.owned.iter().skip(1).any(|&v|v)
            ||self.tools.first().is_none_or(|t|t.price.to_bits()!=self.spent.to_bits()){
            return Err("compact paid area requires pristine selected Normal wallet".into());
        }
        self.compact_area_correction=Some(0.);
        Ok(())
    }
    /// Exact selected compact value/correction bits; no second income ledger.
    pub(crate) fn compact_paid_area_bits(&self)->Option<(u64,u64)>{
        self.compact_area_correction.map(|c|(self.area.to_bits(),c.to_bits()))
    }
    /// True positive accepted compact Host receipt only. Its actual replica
    /// exposes the exact before/after bits; the one wallet verifies its own
    /// current frontier and the shared arithmetic before writing once.
    /// Never call with a pending/duplicate/ACK or untrusted UI offer.
    pub(crate) fn record_compact_confirmed_receipt(
        &mut self,area:f64,before:(u64,u64),after:(u64,u64),
    )->Result<(),String>{
        if !area.is_finite()||area<=0.||self.compact_paid_area_bits()!=Some(before){
            return Err("stale or invalid actual compact wallet receipt".into());
        }
        let current=CompactPaidArea::from_bits(before)?;
        let expected=current.after_receipt(area)?;
        let supplied=CompactPaidArea::from_bits(after)?;
        if !expected.same_bits(supplied){
            return Err("actual compact wallet/replica receipt frontier mismatch".into());
        }
        self.install_compact_area(expected)
    }
    fn install_compact_area(&mut self,area:CompactPaidArea)->Result<(),String>{
        if self.compact_area_correction.is_none()||area.value()<self.area
            ||!(self.startgeld+self.earning_area_for_ground(area.value())*self.money_per_m2).is_finite(){
            return Err("invalid actual compact wallet area".into());
        }
        self.area=area.value();self.compact_area_correction=Some(area.correction());
        Ok(())
    }
    pub fn sandbox(&self) -> bool {
        self.sandbox
    }
    pub fn is_owned(&self, index: usize) -> bool {
        self.owned.get(index).copied().unwrap_or(false)
    }

    /// Immutable balance terms and already booked spending for the isolated
    /// versioned preview save. No action or receipt is generated here.
    pub fn persistence_terms(&self) -> (f64, f64, f64) {
        (self.startgeld, self.money_per_m2, self.spent)
    }

    /// Derive the already-booked tool-only subtotal with exactly the same
    /// ownership checks and summation order as the legacy restore.
    pub(crate) fn persisted_tool_subtotal(
        &self,
        owned_indices: &[usize],
        selected_index: usize,
    ) -> Result<f64, String> {
        let (_, total) = self.validate_persisted_tools(owned_indices, selected_index)?;
        if !total.is_finite() {
            return Err("Gespeicherte Kaufbilanz stimmt nicht".into());
        }
        Ok(total)
    }

    fn validate_persisted_tools(
        &self,
        owned_indices: &[usize],
        selected_index: usize,
    ) -> Result<(Vec<bool>, f64), String> {
        let mut owned = vec![false; self.tools.len()];
        let mut expected_spent = 0.;
        for &idx in owned_indices {
            let tool = self
                .tools
                .get(idx)
                .ok_or("Unbekanntes gespeichertes Werkzeug")?;
            if !tool.supported || owned[idx] {
                return Err("Ungültiges gespeichertes Werkzeug".into());
            }
            owned[idx] = true;
            if !self.sandbox {
                expected_spent += tool.price;
            }
        }
        if !owned[0] || !owned.get(selected_index).copied().unwrap_or(false) {
            return Err("Gespeicherte Ausrüstung nicht vorhanden".into());
        }
        Ok((owned, expected_spent))
    }

    /// Apply a fully validated isolated save ledger. Validate again locally
    /// before changing the real economy, and do not replay money or purchases.
    pub(crate) fn restore_persisted_state(
        &mut self,
        paid_area_m2: f64,
        spent: f64,
        owned_indices: &[usize],
        selected_index: usize,
    ) -> Result<(), String> {
        if self.compact_area_correction.is_some() || self.has_object_area_profile(){
            return Err("legacy wallet restore cannot reset compact rounding frontier".into());
        }
        if !paid_area_m2.is_finite() || paid_area_m2 < 0. || !spent.is_finite() || spent < 0. {
            return Err("Ungültiger gespeicherter Wirtschaftsstand".into());
        }
        let (owned, expected_spent) =
            self.validate_persisted_tools(owned_indices, selected_index)?;
        let income = self.startgeld + paid_area_m2 * self.money_per_m2;
        let tolerance = 64. * f64::EPSILON * spent.abs().max(expected_spent.abs()).max(1.);
        if !expected_spent.is_finite()
            || !income.is_finite()
            || (expected_spent - spent).abs() > tolerance
            || spent > income + tolerance
        {
            return Err("Gespeicherte Kaufbilanz stimmt nicht".into());
        }
        self.owned = owned;
        self.selected = selected_index;
        self.spent = spent;
        self.area = paid_area_m2;
        self.clock_s = 0.;
        self.continuous_carry_s = 0.;
        // Restart conservatively at a full interval: loading cannot reset
        // a running cooldown to ready or mint a banked continuous pulse.
        self.next_ready = self
            .tools
            .iter()
            .map(|t| t.interval.unwrap_or(0.))
            .collect();
        Ok(())
    }

    /// Reconstruct tools in a detached economy with the existing frozen
    /// catalog and balance terms. The caller may validate other already
    /// booked state before publishing it; no live wallet can be changed
    /// by a failed second validation. Never re-read balancing.toml here.
    pub(crate) fn detached_tool_restore(
        &self,
        paid_area_m2: f64,
        tool_spent: f64,
        owned_indices: &[usize],
        selected_index: usize,
    ) -> Result<Self, String> {
        if self.compact_area_correction.is_some() || self.has_object_area_profile(){
            return Err("compact wallet requires explicit detached compact restore".into());
        }
        self.detached_tools(paid_area_m2,tool_spent,owned_indices,selected_index)
    }
    /// Separate detached wallet construction from a physically validated
    /// compact save's exact compensation frontier. Existing tool subtotal
    /// proof is unchanged; future extended typed external-spend proof still
    /// runs before publishing any loaded wallet. No raw external debit here.
    pub(crate) fn detached_compact_tool_restore(
        &self,paid_area_bits:(u64,u64),tool_spent:f64,owned_indices:&[usize],selected_index:usize,
    )->Result<Self,String>{
        if self.sandbox || self.has_object_area_profile(){return Err("compact-only restore requires a ground-only Normal authority".into());}
        let paid=CompactPaidArea::from_bits(paid_area_bits)?;
        let mut detached=self.detached_tools(paid.value(),tool_spent,owned_indices,selected_index)?;
        detached.compact_area_correction=Some(paid.correction());
        Ok(detached)
    }
    fn detached_tools(
        &self,paid_area_m2:f64,tool_spent:f64,owned_indices:&[usize],selected_index:usize,
    )->Result<Self,String>{
        let count = self.tools.len();
        let mut detached = Self {
            tools: self.tools.clone(),
            owned: vec![false; count],
            selected: 0,
            sandbox: self.sandbox,
            startgeld: self.startgeld,
            money_per_m2: self.money_per_m2,
            spent: 0.0,
            area: 0.0,
            compact_area_correction:None,
            object_paid:None,
            research_heat:self.research_heat,
            clock_s: 0.0,
            next_ready: vec![0.0; count],
            continuous_carry_s: 0.0,
        };
        detached.restore_persisted_state(
            paid_area_m2,
            tool_spent,
            owned_indices,
            selected_index,
        )?;
        Ok(detached)
    }

    /// Shop purchase is idempotent and only direct thermal tools may be
    /// acquired. `Ok(false)` is an already completed purchase; no rebooking.
    pub fn purchase(&mut self, index: usize) -> Result<bool, String> {
        let tool = self
            .tools
            .get(index)
            .ok_or_else(|| format!("Unbekannter Werkzeugindex {index}"))?;
        if !tool.supported {
            return Err(format!(
                "{}: Projektilmechanik in dieser Waldplanet-Probe noch nicht verfügbar",
                tool.name
            ));
        }
        if self.owned[index] {
            return Ok(false);
        }
        if !self.sandbox {
            let available = self.balance();
            // Avoid losing a purchase to one representational ULP while
            // never offering genuinely unearned cents.
            let rounding = 16.0 * f64::EPSILON * available.abs().max(tool.price.abs());
            if available + rounding < tool.price {
                return Err(format!(
                    "Nicht genug Geld für {} ({:.2})",
                    tool.name, tool.price
                ));
            }
            let spent = self.spent + tool.price;
            if !spent.is_finite() {
                return Err("Kaufsumme außerhalb des Zahlenbereichs".into());
            }
            self.spent = spent;
        }
        self.owned[index] = true;
        Ok(true)
    }

    pub fn select(&mut self, index: usize) -> bool {
        if !self.is_owned(index) || !self.tools[index].supported {
            return false;
        }
        if self.selected != index {
            self.selected = index;
            // Fractional continuous work belongs to the old contact/tool;
            // never bank it on switching or restarting at a different target.
            self.continuous_carry_s = 0.0;
        }
        true
    }

    /// Call exclusively with the actual authoritative newly thawed receipt.
    /// Zero, negative and non-finite invalid deltas never pay. The frost state
    /// is responsible for subtracting prior/overlapping coverage before this
    /// adapter sees the receipt; no offer, click or visual state yields money.
    pub fn record_area(&mut self, new_m2: f64) {
        if new_m2 <= 0.0 || !new_m2.is_finite() {
            return;
        }
        if let Some(bits)=self.compact_paid_area_bits(){
            // Solo/existing actual canonical receipt callers use the same
            // compensated arithmetic. Host uses the checked exact receipt
            // seam above. No second area sum or separately accumulated money.
            if let Ok(next)=CompactPaidArea::from_bits(bits).and_then(|p|p.after_receipt(new_m2)){
                let _=self.install_compact_area(next);
            }
            return;
        }
        // Original legacy arithmetic and conditions unchanged.
        let area = self.area + new_m2;
        if area.is_finite() && (self.startgeld + area * self.money_per_m2).is_finite() {
            self.area = area;
        }
    }

    /// Host-side read-only heat profile for its validated equipped tool.
    /// A guest request cannot specify a budget, cadence or reach.
    pub fn server_pulse_profile(&self, index: usize) -> Option<(HeatPulse, f64)> {
        let tool = self.tools.get(index)?;
        if !self.is_owned(index) || !tool.supported || !matches!(&tool.effect, ForestHeatEffect::Direct) {
            return None;
        }
        self.effective_tool_profile(tool)
    }

    /// Separate terms for an installed configured event route. Never
    /// return this from the legacy direct host grant selector.
    pub(crate) fn server_configured_profile(&self, index: usize) -> Option<(HeatPulse, f64)> {
        let tool = self.tools.get(index)?;
        if !self.is_owned(index) || !tool.supported||!matches!(&tool.effect,ForestHeatEffect::Configured(_)) { return None; }
        self.effective_tool_profile(tool)
    }
    pub(crate) fn research_heat_factors(&self)->ResearchHeatFactors{self.research_heat}
    /// Check all actually installed catalog terms BEFORE any rank debit. A
    /// caller may install only through the actual extended authority or a
    /// fully typed detached restore; this does not own/authorize purchases.
    pub(crate) fn validate_research_heat_factors(&self,factors:ResearchHeatFactors)->Result<(),String>{
        if self.sandbox&&factors!=ResearchHeatFactors::default(){return Err("sandbox research heat not allowed".into());}
        for tool in self.tools.iter().filter(|t|t.supported){
            let (base,_)=Self::base_tool_profile(tool).ok_or("invalid actual heat tool terms")?;
            let effective=factors.effective(&tool.id,base).ok_or("effective research heat not representable")?;
            if !effective.budget_m2.is_finite()||effective.budget_m2<=0.0
                ||!effective.radius_m.is_finite()||effective.radius_m<=0.0{return Err("invalid effective heat budget/radius".into());}
        }
        Ok(())
    }
    pub(crate) fn install_research_heat_factors(&mut self,factors:ResearchHeatFactors)->Result<(),String>{
        self.validate_research_heat_factors(factors)?;self.research_heat=factors;Ok(())
    }
    fn base_tool_profile(tool:&ForestTool)->Option<(HeatPulse,f64)>{
        match &tool.effect{
            ForestHeatEffect::Direct=>{let step=tool.interval.unwrap_or(CONTINUOUS_STEP_S);Some((Self::pulse(tool,step),step))},
            ForestHeatEffect::Configured(_)=>tool.configured_heat_terms(),
        }
    }
    fn effective_tool_profile(&self,tool:&ForestTool)->Option<(HeatPulse,f64)>{
        let (base,step)=Self::base_tool_profile(tool)?;
        Some((self.research_heat.effective(&tool.id,base)?,step))
    }
    /// Read-only current catalog offer terms, including already-paid
    /// research. Supported unowned tools may be compared without granting
    /// ownership, cadence, a real pulse or a measured production rate.
    pub(crate) fn catalog_heat_terms(&self,index:usize)->Option<(HeatPulse,f64,bool)>{
        let tool=self.tools.get(index)?;
        if !tool.supported{return None;}
        let (offer,step)=self.effective_tool_profile(tool)?;
        if !offer.budget_m2.is_finite()||offer.budget_m2<=0.||!step.is_finite()||step<=0.{return None;}
        let configured=matches!(&tool.effect,ForestHeatEffect::Configured(_));
        if !configured&&!(offer.budget_m2/step).is_finite(){return None;}
        Some((offer,step,configured))
    }
    pub(crate) fn authority_time_s(&self) -> f64 { self.clock_s }

    fn pulse(tool: &ForestTool, dt: f64) -> HeatPulse {
        let budget = tool.area_per_s * dt;
        let equivalent = (budget / PI).sqrt() as f32;
        HeatPulse {
            budget_m2: budget,
            reach_m: tool.reach_m,
            // A wide tool can distribute a limited budget over its footprint;
            // a narrow high-throughput tool still offers at least the ideal
            // equivalent disk, so the precise frost sampler can spend it.
            radius_m: tool
                .width_m
                .map(|w| (w * 0.5).max(equivalent))
                .unwrap_or(equivalent),
        }
    }

    /// Produce offers for the half-open interval [start,end). Explicit tools
    /// can act immediately if ready and have a persistent real-time cooldown.
    /// Continuous tools only offer completed fixed steps of valid contact;
    /// missed reach, release and selection changes cannot accumulate a burst.
    pub fn tick_heat(&mut self, dt: f64, holding: bool, in_reach: bool) -> Vec<HeatPulse> {
        self.tick_heat_mode(dt, holding, in_reach, false)
    }

    /// The one canonical solo cadence with an explicit configured-event owner.
    /// Legacy direct-only tick paths cannot consume configured offers.
    pub(crate) fn tick_routed_heat(&mut self, dt: f64, holding: bool, in_reach: bool) -> Vec<HeatPulse> {
        self.tick_heat_mode(dt, holding, in_reach, true)
    }
    fn tick_heat_mode(&mut self, dt: f64, holding: bool, in_reach: bool, allow_configured: bool) -> Vec<HeatPulse> {
        if !dt.is_finite() || dt <= 0.0 || !(self.clock_s + dt).is_finite() {
            return Vec::new();
        }
        let start = self.clock_s;
        self.clock_s += dt;
        let active_dt = dt.min(MAX_ACTIVE_DT_S);
        let end = start + active_dt;
        let tool = &self.tools[self.selected];
        // Explicit new configured game tools consume their original cadence
        // on an accepted activation even with no eligible snow contact. The
        // scene owner then emits an activation-only cue, never a heat grant.
        // Legacy direct cadence and contact accounting are unchanged.
        let configured_activation=allow_configured&&matches!(&tool.effect,ForestHeatEffect::Configured(_));
        if !holding || (!in_reach&&!configured_activation) {
            self.continuous_carry_s = 0.0;
            return Vec::new();
        }
        if !tool.supported || !self.owned[self.selected]
            || (!allow_configured && !matches!(&tool.effect, ForestHeatEffect::Direct))
        {
            return Vec::new();
        }
        // The one actual consumed offer for this equipped tool and rank.
        // Both local cadence and host trusted server profile use the same
        // effective calculation; downstream validators never scale again.
        let Some((offer,_))=self.effective_tool_profile(tool) else{return Vec::new();};
        if let Some(interval) = tool.interval {
            let next = &mut self.next_ready[self.selected];
            let mut due = next.max(start);
            let mut out = Vec::new();
            while due < end - TIME_EPS && out.len() < MAX_PULSES_PER_TICK {
                out.push(offer);
                due += interval;
                *next = due;
            }
            out
        } else {
            self.continuous_carry_s += active_dt;
            let count = ((self.continuous_carry_s + TIME_EPS) / CONTINUOUS_STEP_S).floor() as usize;
            self.continuous_carry_s =
                (self.continuous_carry_s - count as f64 * CONTINUOUS_STEP_S).max(0.0);
            vec![offer; count.min(MAX_PULSES_PER_TICK)]
        }
    }
}

/// Presentation clock for a locally accepted button hold. This serial is
/// independent of the planet revision and cannot offer or credit any heat.
/// Misses, exposed ground and solid surfaces all keep the same activation.
#[derive(Default)]
pub struct ToolUse {
    selected: Option<usize>,
    remaining: f64,
    pub serial: u64,
    pub trigger: bool,
}

impl ToolUse {
    pub fn active(&self) -> bool {
        self.selected.is_some()
    }

    pub fn advance(&mut self, selected: usize, held: bool, dt: f64, interval: f32, receipt: bool) {
        self.trigger = false;
        if !held || !dt.is_finite() || dt < 0. || !interval.is_finite() || interval <= 0. {
            self.selected = None;
            self.remaining = 0.;
            return;
        }
        let interval = interval as f64;
        let new_hold = self.selected.replace(selected) != Some(selected);
        self.remaining -= dt;
        // A newly accepted impulse can land a frame before the visual clock
        // at fractional cadences. Realign once, never play a missed backlog.
        if new_hold || self.remaining <= TIME_EPS || (receipt && self.remaining <= dt + TIME_EPS) {
            self.trigger = true;
            self.serial = self.serial.saturating_add(1);
            self.remaining = if new_hold || self.remaining > 0. || self.remaining < -interval {
                interval
            } else {
                interval + self.remaining
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_keep_their_own_clock_in_air_and_stop_immediately_in_menus() {
        let mut action = ToolUse::default();
        for n in 0..30 {
            action.advance(1, true, 1. / 30., 0.25, false);
            assert_eq!(action.trigger, matches!(n, 0 | 8 | 15 | 23));
            assert!(action.active());
        }
        assert_eq!(action.serial, 4);
        action.advance(1, false, 1. / 30., 0.25, true);
        assert!(!action.trigger && !action.active());
        action.advance(2, true, 1. / 30., 0.05, false);
        assert!(action.trigger && action.active());
        action.advance(3, true, 1. / 30., 0.05, false);
        assert!(action.trigger && action.active());
        action.advance(3, true, 4., 0.05, false);
        assert_eq!(action.serial, 7);
    }

    // Test fixture only. Production reads the real tracked TOML, never these
    // literal numbers; the first-tool reference mirrors E247's acceptance.
    fn fixture() -> String {
        let mut text = String::from("[wirtschaft]\nstartgeld=0.01\ngeld_pro_m2=1.0\n[werkzeuge]\n");
        for (i, (id, _)) in CATALOG.iter().enumerate() {
            let values = match i {
                0 => "preis=0.01, m2_pro_s=0.01, reichweite_m=0.5, intervall_s=1.0".into(),
                1 => "preis=0.30, m2_pro_s=0.06, reichweite_m=0.7, intervall_s=0.25, breite_m=0.15"
                    .into(),
                2 => "preis=2.40, m2_pro_s=0.18, reichweite_m=0.8, breite_m=0.20".into(),
                3..=9 => format!(
                    "preis={}.0, m2_pro_s=1.0, reichweite_m=2.0, breite_m=0.4",
                    i * 10
                ),
                _ => format!(
                    "preis={}.0, projektil=\"plasma\", reichweite_m=60.0, intervall_s=0.5",
                    i * 100
                ),
            };
            text.push_str(&format!("{id}={{ {values} }}\n"));
        }
        text.push_str("[projektile]
plasma={flaeche_m2=3.0, tempo_m_pro_s=1.0}
");
        text
    }
    fn new(sandbox: bool) -> ForestEconomy {
        ForestEconomy::from_toml(&fixture(), sandbox).unwrap()
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }
    fn offered(e: &mut ForestEconomy, steps: &[f64]) -> f64 {
        steps
            .iter()
            .flat_map(|&dt| e.tick_heat(dt, true, true))
            .map(|p| p.budget_m2)
            .sum()
    }

    #[test]
    fn object_area_shares_wallet_without_stealing_ground_frontier() {
        let mut wallet = new(false);
        let k = [21, 7, 3];
        assert!(
            wallet
                .begin_object_area_profile(k, 2_000_000, 1_000_000)
                .is_err()
        );
        wallet.enable_compact_paid_area().unwrap();
        wallet
            .begin_object_area_profile(k, 2_000_000, 1_000_000)
            .unwrap();
        wallet.record_area(1.0);
        let ground = wallet.compact_paid_area_bits();
        wallet.commit_object_area_receipt(k, 0, 1, 125_000).unwrap();
        assert_eq!(wallet.compact_paid_area_bits(), ground);
        assert_eq!(wallet.area(), 1.);
        near(wallet.balance(), 1.125);
        for rejected in [
            ([22, 7, 3], 1, 2, 10),
            (k, 0, 1, 125_000),
            (k, 1, 3, 1),
            (k, 1, 2, 1_000_000),
        ] {
            assert!(
                wallet
                    .commit_object_area_receipt(rejected.0, rejected.1, rejected.2, rejected.3)
                    .is_err()
            );
        }
        near(wallet.balance(), 1.125);
        assert!(wallet.combined_area(k, 1_000_000, 3_000_000).is_none());
        let tally = wallet.combined_area(k, 1_000_000, 2_000_000).unwrap();
        assert_eq!(
            (tally.remaining_units(), tally.fraction_ppm()),
            (1_875_000, 375_000)
        );
        wallet.commit_object_area_receipt(k, 1, 2, 0).unwrap();
        wallet.commit_object_area_receipt(k, 2, 3, 875_000).unwrap();
        near(wallet.balance(), 2.);
        wallet.record_area(1.);
        near(wallet.balance(), 3.);
        let tally = wallet.combined_area(k, 2_000_000, 2_000_000).unwrap();
        assert_eq!(
            (tally.remaining_units(), tally.fraction_ppm()),
            (0, 1_000_000)
        );
        assert!(
            wallet
                .detached_compact_tool_restore((0, 0), 0.01, &[0], 0)
                .is_err()
        );
    }
    #[test]
    fn object_progress_cannot_complete_by_finishing_ground_alone() {
        let mut wallet = new(false);
        let key = [21, 7, 3];
        wallet.enable_compact_paid_area().unwrap();
        wallet
            .begin_object_area_profile(key, 97_999_999, 2_000_001)
            .unwrap();
        let before = wallet.combined_area(key, 97_999_999, 97_999_999).unwrap();
        assert!(!before.meets_threshold_ppm(980_000));
        wallet.commit_object_area_receipt(key, 0, 1, 1).unwrap();
        let now = wallet.combined_area(key, 97_999_999, 97_999_999).unwrap();
        assert!(now.meets_threshold_ppm(980_000));
        assert!(!now.meets_threshold_ppm(1_000_000));
        wallet
            .commit_object_area_receipt(key, 1, 2, 2_000_000)
            .unwrap();
        let done = wallet.combined_area(key, 97_999_999, 97_999_999).unwrap();
        assert!(done.meets_threshold_ppm(1_000_000));
        assert_eq!(done.remaining_units(), 0);
    }
    #[test]
    fn object_only_purchase_survives_detached_restore_without_repaying() {
        let key = [9, 2, 3];
        let mut wallet = new(false);
        wallet.enable_compact_paid_area().unwrap();
        wallet
            .begin_object_area_profile(key, 2_000_000, 1_000_000)
            .unwrap();
        wallet
            .commit_object_area_receipt(key, 0, 1, 400_000)
            .unwrap();
        wallet.purchase(1).unwrap();
        let tool_spent = wallet.persistence_terms().2;
        let bits = wallet.compact_paid_area_bits().unwrap();
        let restored = new(false)
            .detached_combined_tools(
                key,
                2_000_000,
                1_000_000,
                bits,
                1,
                400_000,
                tool_spent,
                &[0, 1],
                1,
            )
            .unwrap();
        assert_eq!(restored.compact_paid_area_bits(), Some(bits));
        assert_eq!(restored.area().to_bits(), 0);
        assert!(restored.is_owned(1));
        assert_eq!(wallet.balance().to_bits(), restored.balance().to_bits());
        assert_eq!(wallet.object_frontier(key), restored.object_frontier(key));
        assert!(
            new(false)
                .detached_combined_tools(
                    key,
                    2_000_000,
                    1_000_000,
                    bits,
                    1,
                    10_000,
                    tool_spent,
                    &[0, 1],
                    1
                )
                .is_err()
        );
    }
    #[test]
    fn breath_reference_first_impulse_and_cooldown() {
        let mut e = new(false);
        assert_eq!(e.selected().id, "atem");
        assert!(e.is_owned(0));
        near(e.balance(), 0.0);
        let p = e.tick_heat(0.001, true, true);
        assert_eq!(p.len(), 1);
        near(p[0].budget_m2, 0.01);
        near(p[0].reach_m as f64, 0.5);
        assert!((p[0].radius_m as f64 - (0.01 / PI).sqrt()).abs() < 1e-8);
        assert!(e.tick_heat(0.4, false, true).is_empty());
        assert!(e.tick_heat(0.4, true, true).is_empty()); // rapid click can't reset cooldown
        assert!(e.tick_heat(0.19, false, true).is_empty());
        assert_eq!(e.tick_heat(0.02, true, true).len(), 1);
        near(e.area(), 0.0);
        near(e.balance(), 0.0); // merely offering pulses pays nothing
    }
    #[test]
    fn explicit_and_continuous_cadence_match_frame_partitions() {
        let mut e = new(true);
        let mut f = new(true);
        near(offered(&mut e, &[0.01; 300]), 0.03);
        near(offered(&mut f, &[0.75; 4]), 0.03);
        e = new(true);
        f = new(true);
        e.purchase(1).unwrap();
        e.select(1);
        f.purchase(1).unwrap();
        f.select(1);
        near(offered(&mut e, &[0.02; 100]), 0.12);
        near(offered(&mut f, &[0.5; 4]), 0.12);
        e = new(true);
        f = new(true);
        e.purchase(2).unwrap();
        e.select(2);
        f.purchase(2).unwrap();
        f.select(2);
        near(offered(&mut e, &[0.01; 200]), 0.36);
        near(offered(&mut f, &[0.4; 5]), 0.36);
    }
    #[test]
    fn missed_reach_no_bank_and_catchup_bounded() {
        let mut e = new(true);
        assert!(e.tick_heat(100.0, true, false).is_empty());
        assert_eq!(e.tick_heat(0.02, true, true).len(), 1);
        assert!(e.tick_heat(0.3, false, true).is_empty());
        assert!(e.tick_heat(0.2, true, true).is_empty());
        e.purchase(2).unwrap();
        e.select(2);
        assert!(e.tick_heat(0.04, true, true).is_empty());
        assert!(e.tick_heat(0.04, true, false).is_empty());
        assert!(e.tick_heat(0.02, true, true).is_empty());
        assert_eq!(e.tick_heat(0.03, true, true).len(), 1);
        assert_eq!(e.tick_heat(100.0, true, true).len(), 20);
    }
    #[test]
    fn configured_effect_profiles_are_exact_but_not_an_installed_route() {
        let mut economy = new(true);
        assert!(economy.tools()[..10].iter().all(|t|
            t.supported && matches!(&t.effect, ForestHeatEffect::Direct)));
        for i in 10..14 {
            let t = &economy.tools()[i];
            let ForestHeatEffect::Configured(profile) = &t.effect else {
                panic!("missing configured effect");
            };
            assert_eq!(profile.profile_id, "plasma");
            near(profile.area_per_activation_m2, 3.);
            assert_eq!(profile.visual_travel_m_per_s, 1.);
            assert!(!t.supported);
            near(t.area_per_s, 0.);
            assert!(economy.purchase(i).is_err());
            assert!(!economy.select(i));
            assert!(economy.server_pulse_profile(i).is_none());
        }
        let missing = fixture().replace("[projektile]", "[unrelated]");
        assert!(ForestEconomy::from_toml(&missing, true).is_err());
        let invalid = fixture().replace("flaeche_m2=3.0", "flaeche_m2=0.0");
        assert!(ForestEconomy::from_toml(&invalid, true).is_err());
    }
    #[test]
    fn receipts_purchases_and_projectile_rejection() {
        let mut e = new(false);
        assert!(e.purchase(1).is_err());
        assert!(!e.select(1));
        e.record_area(0.12);
        e.record_area(0.18);
        near(e.area(), 0.3);
        near(e.balance(), 0.3);
        assert_eq!(e.purchase(1), Ok(true));
        near(e.balance(), 0.0);
        assert_eq!(e.purchase(1), Ok(false));
        near(e.balance(), 0.0);
        assert!(e.select(1));
        assert_eq!(e.selected_index(), 1);
        e.record_area(0.0);
        e.record_area(-1.0);
        e.record_area(f64::NAN);
        near(e.area(), 0.3);
        e.record_area(0.02);
        near(e.balance(), 0.02);
        let mut sandbox = new(true);
        assert!(sandbox.sandbox());
        assert_eq!(sandbox.purchase(9), Ok(true));
        assert!(sandbox.select(9));
        assert!(!sandbox.tools()[10].supported);
        assert!(sandbox.purchase(10).is_err());
        assert!(!sandbox.select(10));
        assert!(sandbox.purchase(999).is_err());
        assert!(!sandbox.is_owned(999));
        near(sandbox.balance(), 0.01);
    }
    #[test]
    fn compact_wallet_exact_receipt_and_detached_restore_no_legacy_reset(){
        let mut wallet=new(false);
        let mut solo=new(false);
        assert!(new(true).enable_compact_paid_area().is_err());
        let mut active=new(false);
        active.record_area(0.01);
        assert!(active.enable_compact_paid_area().is_err());
        wallet.enable_compact_paid_area().unwrap();
        solo.enable_compact_paid_area().unwrap();
        assert!(wallet.enable_compact_paid_area().is_err());
        let mut agreed=CompactPaidArea::zero();
        for area in [0.35,0.12,0.01,0.00000000001]{
            let before=agreed;agreed=agreed.after_receipt(area).unwrap();
            let balance=wallet.balance();
            assert!(wallet.record_compact_confirmed_receipt(area,before.bits(),before.bits()).is_err());
            assert_eq!(wallet.balance().to_bits(),balance.to_bits());
            wallet.record_compact_confirmed_receipt(area,before.bits(),agreed.bits()).unwrap();
            solo.record_area(area);
            assert_eq!(wallet.compact_paid_area_bits(),Some(agreed.bits()));
            assert_eq!(wallet.compact_paid_area_bits(),solo.compact_paid_area_bits());
            assert_eq!(wallet.balance().to_bits(),solo.balance().to_bits());
            assert!(wallet.record_compact_confirmed_receipt(area,before.bits(),agreed.bits()).is_err());
        }
        let before=wallet.compact_paid_area_bits();let balance=wallet.balance();
        wallet.record_area(0.);wallet.record_area(f64::NAN);wallet.record_area(-1.);
        assert_eq!(wallet.compact_paid_area_bits(),before);
        assert_eq!(wallet.balance().to_bits(),balance.to_bits());
        let price=wallet.persistence_terms().2;
        assert!(wallet.restore_persisted_state(wallet.area(),price,&[0],0).is_err());
        assert!(wallet.detached_tool_restore(wallet.area(),price,&[0],0).is_err());
        assert!(wallet.detached_compact_tool_restore((agreed.bits().0,1f64.to_bits()),price,&[0],0).is_err());
        let mut restored=wallet.detached_compact_tool_restore(agreed.bits(),price,&[0],0).unwrap();
        assert_eq!(restored.compact_paid_area_bits(),before);
        assert_eq!(restored.balance().to_bits(),balance.to_bits());
        restored.record_area(0.07);wallet.record_area(0.07);
        assert_eq!(restored.compact_paid_area_bits(),wallet.compact_paid_area_bits());
        assert_eq!(restored.balance().to_bits(),wallet.balance().to_bits());
        let mut legacy=new(false);legacy.record_area(0.35);
        assert_eq!(legacy.compact_paid_area_bits(),None);
        assert_eq!(legacy.area().to_bits(),0.35f64.to_bits());
    }

    #[test]
    fn persisted_economy_restores_only_valid_booked_state_and_no_free_pulse() {
        let mut e = new(false);
        e.record_area(0.35);
        e.purchase(1).unwrap();
        e.select(1);
        let old = e.persistence_terms();
        let mut loaded = new(false);
        assert!(
            loaded
                .restore_persisted_state(0.35, 0., &[0, 1], 1)
                .is_err()
        );
        assert!(
            loaded
                .restore_persisted_state(0.35, old.2, &[0, 1, 1], 1)
                .is_err()
        );
        assert!(
            loaded
                .restore_persisted_state(0.35, old.2, &[1], 1)
                .is_err()
        );
        assert!(
            loaded
                .restore_persisted_state(0.35, old.2, &[0, 1], 9)
                .is_err()
        );
        near(loaded.balance(), 0.);
        loaded
            .restore_persisted_state(0.35, old.2, &[0, 1], 1)
            .unwrap();
        near(loaded.balance(), e.balance());
        near(loaded.area(), e.area());
        assert!(loaded.is_owned(1));
        assert_eq!(loaded.purchase(1), Ok(false));
        assert!(loaded.tick_heat(0.24, true, true).is_empty());
        assert_eq!(loaded.tick_heat(0.02, true, true).len(), 1);
    }

    #[test]
    fn server_profile_is_owned_supported_and_exact_cadence() {
        let mut e = new(true);
        assert_eq!(e.server_pulse_profile(0).unwrap().1, 1.0);
        assert!(e.server_pulse_profile(1).is_none());
        e.purchase(2).unwrap();
        let (p, step) = e.server_pulse_profile(2).unwrap();
        assert_eq!(step.to_bits(), CONTINUOUS_STEP_S.to_bits());
        near(p.budget_m2, 0.18 * CONTINUOUS_STEP_S);
        assert!(e.server_pulse_profile(10).is_none());
        assert!(e.server_pulse_profile(999).is_none());
    }

    #[test]
    fn invalid_config_reports_named_value() {
        for (s, key) in [
            (
                fixture().replace("startgeld=0.01", "startgeld=0.001"),
                "wirtschaft.startgeld",
            ),
            (
                fixture().replace("reichweite_m=0.5", "reichweite_m=0.0"),
                "werkzeuge.atem.reichweite_m",
            ),
            (
                fixture().replace("m2_pro_s=0.01", "m2_pro_s=-0.01"),
                "werkzeuge.atem.m2_pro_s",
            ),
            (
                fixture().replace("intervall_s=1.0", "intervall_s=0.0"),
                "werkzeuge.atem.intervall_s",
            ),
        ] {
            assert!(
                ForestEconomy::from_toml(&s, false)
                    .unwrap_err()
                    .contains(key)
            );
        }
        let missing = fixture().replace(", breite_m=0.20", "");
        assert!(
            ForestEconomy::from_toml(&missing, false)
                .unwrap_err()
                .contains("werkzeuge.feuerzeug.breite_m")
        );
    }
}
