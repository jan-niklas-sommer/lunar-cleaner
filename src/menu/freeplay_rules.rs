//! E159: typed, detached preview for rule changes. This module never writes
//! Ledger, field completion, ResearchState, world geometry, or host rules.
//! E161 must consume a checked proposal at one authoritative tick.
use crate::{
    balancing::{
        freeplay::{Edit, FreeplayDraft, FrozenFreeplayProfile, Parameter, ParameterValue, Timing},
        strata::{MaterialId, ToolFamily},
    },
    planet::ice::IceWorld,
    preferences::LocalLanguage,
    session::{
        GameState, Role, SnapshotEpoch,
        mode::{ModeRecord, WorldId, WorldMode},
    },
};
use bevy::prelude::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Impact {
    StartingWallet,
    FuturePayment,
    LegacySurfaceRate,
    PurchaseQuote,
    HeatAndGeometry,
    Movement,
    Research,
    Automation,
    Climate,
    Other,
}
impl Impact {
    pub fn label(self, l: LocalLanguage) -> &'static str {
        match self {
            Self::StartingWallet => l.text(
                "Nur Startkonto einer neuen Welt",
                "New-world starting wallet only",
            ),
            Self::FuturePayment => l.text(
                "Nur künftig bestätigte Erlöse",
                "Only future confirmed earnings",
            ),
            Self::LegacySurfaceRate => l.text(
                "Alter Flächenmodus; kein Volumen-Materialtarif",
                "Legacy area mode; not the volume material rate",
            ),
            Self::PurchaseQuote => l.text(
                "Preis künftiger Käufe; kein rückwirkender Kauf",
                "Price of future purchases; no retroactive purchase",
            ),
            Self::HeatAndGeometry => l.text(
                "Erzeugung und echte Abtragsleistung; vor Erstellung",
                "Generation and actual thaw performance; before creation",
            ),
            Self::Movement => l.text(
                "Bewegung / Verbrauch / Reichweite",
                "Movement / consumption / reach",
            ),
            Self::Research => l.text(
                "Forschungs- und Ausbaustufen im neuen Regelprofil",
                "Research and upgrade stages in the new profile",
            ),
            Self::Automation => l.text(
                "Nominale Arbeitsbreite, Tempo oder Anschaffung",
                "Nominal work width, speed or acquisition",
            ),
            Self::Climate => l.text(
                "Echte Region/Tag-Nacht-Parameter; Wetterdarstellung davon abhängig",
                "Actual regional/day-night parameters; visual weather derives from them",
            ),
            Self::Other => l.text(
                "Echter validierter Regelparameter",
                "Actual validated rule parameter",
            ),
        }
    }
}
pub fn impact(p: &Parameter) -> Impact {
    let key = &p.key;
    if key == "wirtschaft.startgeld" {
        Impact::StartingWallet
    } else if key == "wirtschaft.geld_pro_m2" || key == "wirtschaft.restflaeche_bezahlen" {
        Impact::LegacySurfaceRate
    } else if key.starts_with("wirtschaft.bonus_")
        || key.ends_with("erloes_pro_m3")
        || key == "eisschichten.rest_bezahlen"
    {
        Impact::FuturePayment
    } else if p.category == "research"
        || p.category == "campaign_vehicles"
        || p.category == "station"
        || p.category == "orbit"
    {
        Impact::Research
    } else if key.ends_with("preis")
        || key.contains("preisanteil")
        || key.contains("preisfaktoren")
        || key.contains(".scanner_preise")
        || key.contains("preis_pro_m")
    {
        Impact::PurchaseQuote
    } else if p.category == "automation" {
        Impact::Automation
    } else if matches!(p.category, "ice" | "planet" | "tools" | "contacts") {
        Impact::HeatAndGeometry
    } else if matches!(p.category, "climate" | "daynight" | "nature") {
        Impact::Climate
    } else if matches!(p.category, "movement" | "vehicles" | "jetpack" | "supply") {
        Impact::Movement
    } else {
        Impact::Other
    }
}
#[derive(Clone, Debug)]
pub struct RuleDiff {
    pub key: String,
    pub category: &'static str,
    pub unit: &'static str,
    pub before: ParameterValue,
    pub after: ParameterValue,
    pub impact: Impact,
    pub timing: Timing,
}
#[derive(Clone, Debug)]
pub struct Metrics {
    pub radius_m: f64,
    pub area_m2: f64,
    pub field_count: usize,
    pub initial_wallet: f64,
    pub next_bonus_at_start: f64,
    pub bonus_increment: f64,
    pub material_rates: BTreeMap<&'static str, f64>,
    pub max_ice_m: f64,
    pub breath_only: bool,
    pub expedition_enabled: bool,
}
impl Metrics {
    fn from(p: &FrozenFreeplayProfile) -> Self {
        let d = p.derived();
        let b = p.balancing();
        let start = b.wirtschaft.startgeld - b.werkzeuge["atem"].preis;
        let breath_only = MaterialId::ALL.into_iter().all(|id| {
            ToolFamily::ALL.into_iter().all(|family| {
                let e = p.volume().material(id).efficiency(family);
                if family == ToolFamily::Breath {
                    e > 0.
                } else {
                    e == 0.
                }
            })
        });
        Self {
            radius_m: d.radius_m,
            area_m2: d.area_m2,
            field_count: d.actual_field_count,
            initial_wallet: start.max(0.),
            next_bonus_at_start: b.wirtschaft.bonus_grundwert,
            bonus_increment: b.wirtschaft.bonus_anstieg,
            material_rates: MaterialId::ALL
                .into_iter()
                .map(|id| (id.key(), p.volume().material(id).erloes_pro_m3))
                .collect(),
            max_ice_m: d.max_column_mm as f64 / 1000.,
            breath_only,
            expedition_enabled:p.expedition().is_some(),
        }
    }
}
#[derive(Clone, Debug)]
pub struct RuleReview {
    pub changes: Vec<RuleDiff>,
    pub before: Metrics,
    pub after: Metrics,
}
pub fn review(old: &FreeplayDraft, new: &FreeplayDraft) -> RuleReview {
    let old_cat = old.catalog();
    let mut changes = Vec::new();
    for p in new.catalog().into_values() {
        if let Some(q) = old_cat.get(&p.key)
            && q.value != p.value
        {
            changes.push(RuleDiff {
                key: p.key.clone(),
                category: p.category,
                unit: p.unit,
                before: q.value.clone(),
                after: p.value.clone(),
                impact: impact(&p),
                timing: p.timing,
            });
        }
    }
    RuleReview {
        changes,
        before: Metrics::from(&old.freeze()),
        after: Metrics::from(&new.freeze()),
    }
}
/// Separate, honest comfort choices. No sentinel price, f64::INFINITY,
/// local-only profile or "all unlocked" label can stand in for host authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComfortOption {
    UnlimitedWallet,
    AllUnlocks,
    FleetLimit,
    StormStrength,
    Lighting,
}
impl ComfortOption {
    pub const ALL: [Self; 5] = [
        Self::UnlimitedWallet,
        Self::AllUnlocks,
        Self::FleetLimit,
        Self::StormStrength,
        Self::Lighting,
    ];
    pub fn label(self, l: LocalLanguage) -> &'static str {
        match self {
            Self::UnlimitedWallet => l.text("Unbegrenztes Geld", "Unlimited money"),
            Self::AllUnlocks => l.text("Alle Freischaltungen", "All unlocks"),
            Self::FleetLimit => l.text("Roboter-Anzahlgrenze", "Robot count limit"),
            Self::StormStrength => l.text("Wetter / Sturmstärke", "Weather / storm strength"),
            Self::Lighting => l.text("Spielwelt-Beleuchtung", "World lighting"),
        }
    }
    pub fn locked_reason(self, l: LocalLanguage) -> &'static str {
        match self{
        Self::UnlimitedWallet=>l.text("Nicht aktiv: braucht einen bestätigten Wallet-/Kaufmodus ohne unendliche Zahl. Millionaire hat echte endliche Credits.","Unavailable: needs an authoritative wallet/purchase policy without infinity. Millionaire has finite credits."),
        Self::AllUnlocks=>l.text("Nicht aktiv: braucht atomare echte Forschungs-/Inventar-Freischaltung.","Unavailable: requires real atomic research/inventory unlocks."),
        Self::FleetLimit=>l.text("Nicht aktiv: aktuell kein eingefrorener Host-Flottenlimit-Parameter.","Unavailable: no frozen authoritative fleet-limit parameter."),
        Self::StormStrength=>l.text("Wetter folgt dem eingefrorenen Klima-/Regionsgenerator; kein separater bestätigter Sturmregler.","Weather follows the frozen climate/region generator; no separate confirmed storm control."),
        Self::Lighting=>l.text("Taglänge und Achsenneigung sind echte Weltregeln; kein neuer globaler Lichtregler.","Day length and axial tilt are actual world rules; no new global lighting override."),
    }
    }
}
/// Conservative *proposal* allowlist. Timing::FutureHostActionCandidate alone
/// is insufficient: modifying a frozen WorldProfile or CampaignSettings
/// would invalidate saves, peers and research receipts.
pub fn future_candidate(p: &Parameter) -> bool {
    if !p.editable() || p.timing != Timing::FutureHostActionCandidate {
        return false;
    }
    let k = p.key.as_str();
    if k.starts_with("kampagne.") || k == "wirtschaft.geld_pro_m2" || k == "werkzeuge.atem.preis" {
        return false;
    }
    matches!(
        k,
        "wirtschaft.bonus_grundwert"
            | "wirtschaft.bonus_anstieg"
            | "bewegung.gehtempo_m_pro_s"
            | "bewegung.sprinttempo_m_pro_s"
            | "bewegung.boden_beschleunigung_m_pro_s2"
            | "bewegung.boden_bremse_m_pro_s2"
            | "bewegung.luft_beschleunigung_m_pro_s2"
            | "bewegung.interaktion_m"
    ) || (matches!(
        p.category,
        "tools" | "vehicles" | "jetpack" | "supply" | "automation"
    ) && k.ends_with(".preis"))
        || k == "versorgung.gasanschluss_preis"
        || k == "versorgung.solarzelle_preis"
        || k == "versorgung.speicher_preis"
        || k == "versorgung.pipeline_preis_pro_m"
        || k.starts_with("upgrades.breite_preisanteil[")
        || k.starts_with("upgrades.tempo_preisanteil[")
}
#[derive(Clone, Debug)]
pub struct FutureRulePlan {
    record: ModeRecord,
    epoch: u64,
    reviewed_tick: u64,
    edits: Vec<Edit>,
    target: FrozenFreeplayProfile,
    pub review: RuleReview,
}
/// Pending typed authority request only. Its creation, display or confirmation
/// does not make it effective. The owner of E161 must revalidate exact world
/// identity/epoch/old rules and commit the future profile at a shared tick.
#[derive(Clone, Debug)]
pub struct HostRuleProposal {
    pub world_id: WorldId,
    pub epoch: u64,
    pub reviewed_tick: u64,
    pub earliest_tick: u64,
    pub base: ModeRecord,
    pub edits: Vec<Edit>,
    pub target: FrozenFreeplayProfile,
}
fn active(world: &World) -> Result<(&ModeRecord, u64, u64, FreeplayDraft), String> {
    if world
        .get_resource::<State<GameState>>()
        .is_none_or(|s| *s.get() != GameState::Playing)
        || !matches!(world.get_resource::<Role>(), Some(Role::Host | Role::Solo))
    {
        return Err("only active solo/host may prepare future rule changes".into());
    }
    let record = world
        .get_resource::<ModeRecord>()
        .ok_or("world mode not confirmed")?;
    if !matches!(record.mode(), WorldMode::Freeplay | WorldMode::Sandbox)
        || record.prospectively_eligible()
    {
        return Err("official campaign cannot be modified in place".into());
    }
    let facts =
        crate::session::mode::active_rules(world).ok_or("actual frozen rules unavailable")?;
    record.encode_for_snapshot(facts, crate::test_world::for_world(world))?;
    let round = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("actual volume required")?;
    let draft = FreeplayDraft::from_frozen_copy_with_expedition(facts.balancing, &round.profile, facts.campaign, world.get_resource::<crate::balancing::campaign::ExpeditionSettings>())?;
    Ok((
        record,
        world.resource::<SnapshotEpoch>().0,
        round.simulation_tick,
        draft,
    ))
}
pub fn prepare_future(world: &World, edits: &[Edit]) -> Result<FutureRulePlan, String> {
    let (record, epoch, tick, old) = active(world)?;
    prepare_checked(record, epoch, tick, &old, edits)
}
/// Read-only construction used in native settings UI. The host command
/// consumer must still validate with the actual world using prepare_future.
pub fn prepare_checked(
    record: &ModeRecord,
    epoch: u64,
    tick: u64,
    old: &FreeplayDraft,
    edits: &[Edit],
) -> Result<FutureRulePlan, String> {
    if record.prospectively_eligible()
        || !matches!(record.mode(), WorldMode::Freeplay | WorldMode::Sandbox)
    {
        return Err("official or unknown mode locked".into());
    }
    if edits.is_empty() {
        return Err("no changed future parameters".into());
    }
    let c = old.catalog();
    for edit in edits {
        let p = c
            .get(&edit.key)
            .ok_or_else(|| format!("{}: unknown rule", edit.key))?;
        if !future_candidate(p) {
            return Err(format!(
                "{}: immutable or no future-action authority",
                edit.key
            ));
        }
    }
    let mut next = old.clone();
    next.edit_batch(next.revision(), edits)?;
    let frozen = next.freeze();
    let before = old.freeze();
    if frozen.seed() != before.seed()
        || frozen.volume() != before.volume()
        || frozen.campaign() != before.campaign()
        || frozen.expedition() != before.expedition()
    {
        return Err(
            "future plan cannot change seed, geometry, material rates or frozen campaign / expedition settings"
                .into(),
        );
    }
    Ok(FutureRulePlan {
        record: record.clone(),
        epoch,
        reviewed_tick: tick,
        edits: edits.to_vec(),
        target: frozen,
        review: review(old, &next),
    })
}
impl FutureRulePlan {
    pub fn confirm(self, world: &World) -> Result<HostRuleProposal, String> {
        let (record, epoch, tick, old) = active(world)?;
        if record != &self.record || epoch != self.epoch || tick < self.reviewed_tick {
            return Err("stale or different world rule preview".into());
        }
        let current = prepare_checked(record, epoch, tick, &old, &self.edits)?;
        if postcard::to_stdvec(current.target.balancing()).map_err(|e| e.to_string())?
            != postcard::to_stdvec(self.target.balancing()).map_err(|e| e.to_string())?
        {
            return Err("rules changed since preview".into());
        }
        Ok(HostRuleProposal {
            world_id: record.id(),
            epoch,
            reviewed_tick: self.reviewed_tick,
            earliest_tick: tick.checked_add(1).ok_or("tick exhausted")?,
            base: record.clone(),
            edits: self.edits,
            target: self.target,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::WorldSeed,
        economy::ledger::Ledger,
        session::{LocalRoundPlan, ReplicateAppExt, SessionPlugin},
        shop::Inventory,
        vehicles::fleet::Fleet,
    };
    #[test]
    fn e159_actual_readonly_future_rule_proposal_keeps_ledger_and_depth() {
        let d = crate::save::presets::build(
            crate::save::presets::PresetKind::TinyWorld,
            WorldSeed(123),
        )
        .unwrap();
        let mut a = App::new();
        a.add_plugins((
            MinimalPlugins,
            bevy::state::app::StatesPlugin,
            SessionPlugin,
        ))
        .insert_resource(crate::test_world::Context::default())
        .replicate::<Ledger>("konto")
        .replicate::<Inventory>("bestand")
        .replicate::<Fleet>("flotte");
        LocalRoundPlan::prepare_mode(
            d.freeze(),
            WorldMode::Freeplay,
            crate::test_world::for_world(a.world()),
        )
        .unwrap()
        .install(a.world_mut(), Role::Solo)
        .unwrap();
        a.world_mut().run_schedule(StateTransition);
        let prior_balance = postcard::to_stdvec(a.world().resource::<Ledger>()).unwrap();
        let prior_depth = a
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .excavation
            .statistics();
        let immutable = a
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .profile
            .clone();
        let prior_values =
            postcard::to_stdvec(a.world().resource::<crate::balancing::Balancing>()).unwrap();
        let edits = [
            Edit::number("werkzeuge.feuerzeug.preis", 2.0),
            Edit::number("bewegung.gehtempo_m_pro_s", 5.0),
            Edit::number("wirtschaft.bonus_grundwert", 120.),
        ];
        let plan = prepare_future(a.world(), &edits).unwrap();
        assert_eq!(plan.review.changes.len(), 3);
        let proposal = plan.clone().confirm(a.world()).unwrap();
        assert_eq!(proposal.target.volume(), &immutable);
        assert_eq!(proposal.target.balancing().werkzeuge["feuerzeug"].preis, 2.);
        assert_eq!(proposal.world_id, a.world().resource::<ModeRecord>().id());
        assert_eq!(
            postcard::to_stdvec(a.world().resource::<Ledger>()).unwrap(),
            prior_balance
        );
        assert_eq!(
            a.world()
                .resource::<IceWorld>()
                .volume()
                .unwrap()
                .excavation
                .statistics()
                .completed_count,
            prior_depth.completed_count
        );
        assert_eq!(
            postcard::to_stdvec(a.world().resource::<crate::balancing::Balancing>()).unwrap(),
            prior_values
        );
        for key in [
            "welt.radius_m",
            "wirtschaft.startgeld",
            "eisschichten.materialien.eis.erloes_pro_m3",
            "welt.abschluss_prozent",
            "kampagne.forschung.robotik.basis_preis",
        ] {
            assert!(
                prepare_future(a.world(), &[Edit::number(key, 100.)]).is_err(),
                "{key}"
            );
        }
        a.world_mut().insert_resource(Role::Guest);
        assert!(prepare_future(a.world(), &edits).is_err());
        assert!(plan.clone().confirm(a.world()).is_err());
        a.world_mut().insert_resource(Role::Solo);
        a.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        assert!(plan.confirm(a.world()).is_err());
    }
}
