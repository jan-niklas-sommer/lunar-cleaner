//! E197: explicitly isolated development-world rule tuning. This module owns
//! the preview, scheduled transaction and bounded journal, not a second world,
//! ledger, network connection or persistent rules authority.
use crate::{
    balancing::{
        Balancing,
        campaign::ExpeditionSettings,
        freeplay::{Edit, FreeplayDraft, FrozenFreeplayProfile, ParameterValue, Range},
    },
    menu::freeplay_rules::{self, HostRuleProposal, RuleReview},
    net::sync::{NetRequests, NetStatus},
    planet::ice::IceWorld,
    preferences::LocalLanguage,
    session::{
        GameState, LocalPlayer, Role, SnapshotEpoch,
        mode::{ModeRecord, WorldId, WorldMode},
        types::PlayerId,
    },
    test_world::{self, Mode as TestMode},
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
};

const ENABLE: &str = "EISPLANET_DEV_LIVE_BALANCE";
const JOURNAL_LIMIT: usize = 64;

/// This is a deliberately narrower subset of E159's future-action allowlist.
/// These are read directly from the actual current Balancing by the movement,
/// interaction and E101 next-completion accounting systems. Startup money,
/// all material/generator/geometry controls, cached prices, progression,
/// achievement thresholds and unspecified options are restart-only here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LiveKey {
    Walk,
    Sprint,
    GroundAcceleration,
    GroundBrake,
    AirAcceleration,
    Reach,
    BonusBase,
    BonusStep,
}

impl LiveKey {
    pub const ALL: [Self; 8] = [
        Self::Walk,
        Self::Sprint,
        Self::GroundAcceleration,
        Self::GroundBrake,
        Self::AirAcceleration,
        Self::Reach,
        Self::BonusBase,
        Self::BonusStep,
    ];
    pub const fn key(self) -> &'static str {
        match self {
            Self::Walk => "bewegung.gehtempo_m_pro_s",
            Self::Sprint => "bewegung.sprinttempo_m_pro_s",
            Self::GroundAcceleration => "bewegung.boden_beschleunigung_m_pro_s2",
            Self::GroundBrake => "bewegung.boden_bremse_m_pro_s2",
            Self::AirAcceleration => "bewegung.luft_beschleunigung_m_pro_s2",
            Self::Reach => "bewegung.interaktion_m",
            Self::BonusBase => "wirtschaft.bonus_grundwert",
            Self::BonusStep => "wirtschaft.bonus_anstieg",
        }
    }
    pub fn label(self, l: LocalLanguage) -> &'static str {
        match self {
            Self::Walk => l.text("Gehtempo", "Walking speed"),
            Self::Sprint => l.text("Sprinttempo", "Sprint speed"),
            Self::GroundAcceleration => l.text("Bodenbeschleunigung", "Ground acceleration"),
            Self::GroundBrake => l.text("Bodenbremse", "Ground braking"),
            Self::AirAcceleration => l.text("Luftbeschleunigung", "Air acceleration"),
            Self::Reach => l.text("Interaktionsreichweite", "Interaction range"),
            Self::BonusBase => l.text("Künftiger Feldbonus", "Future field bonus"),
            Self::BonusStep => l.text("Künftiger Bonusanstieg", "Future bonus increment"),
        }
    }
    fn value(self, b: &Balancing) -> f64 {
        match self {
            Self::Walk => b.bewegung.gehtempo_m_pro_s,
            Self::Sprint => b.bewegung.sprinttempo_m_pro_s,
            Self::GroundAcceleration => b.bewegung.boden_beschleunigung_m_pro_s2,
            Self::GroundBrake => b.bewegung.boden_bremse_m_pro_s2,
            Self::AirAcceleration => b.bewegung.luft_beschleunigung_m_pro_s2,
            Self::Reach => b.bewegung.interaktion_m,
            Self::BonusBase => b.wirtschaft.bonus_grundwert,
            Self::BonusStep => b.wirtschaft.bonus_anstieg,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditableValue {
    pub key: LiveKey,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub unit: &'static str,
}

fn editable(draft: &FreeplayDraft) -> Result<Vec<EditableValue>, String> {
    let cat = draft.catalog();
    LiveKey::ALL
        .into_iter()
        .map(|key| {
            let p = cat
                .get(key.key())
                .ok_or_else(|| format!("{}: missing typed catalog key", key.key()))?;
            if !freeplay_rules::future_candidate(p) {
                return Err(format!("{}: not an admitted future host rule", key.key()));
            }
            let (Range::Number { min, max }, ParameterValue::Number(value)) = (p.range, &p.value)
            else {
                return Err(format!("{}: numeric schema changed", key.key()));
            };
            Ok(EditableValue {
                key,
                value: *value,
                min,
                max,
                unit: p.unit,
            })
        })
        .collect()
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub key: LiveKey,
    pub before: f64,
    pub after: f64,
}

fn exact_balancing(b: &Balancing) -> Result<Vec<u8>, String> {
    postcard::to_stdvec(b).map_err(|e| e.to_string())
}
fn profile_hash(b: &Balancing) -> Result<u64, String> {
    Ok(crate::save::depth::checksum(&exact_balancing(b)?))
}
fn same_profile(a: &FrozenFreeplayProfile, b: &FrozenFreeplayProfile) -> Result<bool, String> {
    Ok(a.seed() == b.seed()
        && a.volume() == b.volume()
        && a.campaign() == b.campaign()
        && a.expedition() == b.expedition()
        && exact_balancing(a.balancing())? == exact_balancing(b.balancing())?)
}
#[derive(Clone, Copy, Debug)]
struct Access {
    explicit: bool,
    leased: bool,
}
impl Access {
    fn production(world: &World) -> Self {
        let c = test_world::for_world(world);
        let active = test_world::active();
        Self {
            explicit: cfg!(all(feature = "dev-tools", debug_assertions))
                && std::env::var(ENABLE).is_ok_and(|s| s == "1"),
            leased: active.mode() == TestMode::Sandbox
                && active.root().is_some()
                && c.root() == active.root()
                && c.data_root() == active.data_root(),
        }
    }
}
struct Actual {
    mode: ModeRecord,
    epoch: u64,
    tick: u64,
    draft: FreeplayDraft,
}
fn admitted(world: &World, access: Access, guest: bool) -> Result<Actual, String> {
    let ctx = test_world::for_world(world);
    if !access.explicit
        || !access.leased
        || ctx.mode() != TestMode::Sandbox
        || ctx.root().is_none()
        || ctx.data_root().is_none()
        || test_world::official_progress_allowed(world)
    {
        return Err("E197 requires the explicitly leased isolated dev sandbox".into());
    }
    if world
        .get_resource::<State<GameState>>()
        .is_none_or(|s| *s.get() != GameState::Playing)
    {
        return Err("E197 requires an active volume round".into());
    }
    let role = world
        .get_resource::<Role>()
        .copied()
        .ok_or("missing session role")?;
    let local = world
        .get_resource::<LocalPlayer>()
        .ok_or("missing local player")?
        .0;
    let status = world
        .get_resource::<NetStatus>()
        .ok_or("missing network status")?;
    if world
        .get_resource::<NetRequests>()
        .is_none_or(|r| !r.0.is_empty())
    {
        return Err("finish the current network request first".into());
    }
    let correct_role = if guest {
        role == Role::Guest && local != PlayerId::HOST && *status == NetStatus::Connected
    } else {
        local == PlayerId::HOST
            && match role {
                Role::Solo => *status == NetStatus::Offline,
                Role::Host => matches!(status, NetStatus::Connected | NetStatus::Waiting),
                Role::Guest => false,
            }
    };
    if !correct_role {
        return Err("only authenticated isolated host/solo authority can change live rules".into());
    }
    let mode = world
        .get_resource::<ModeRecord>()
        .ok_or("no validated explicit sandbox mode record")?;
    if mode.mode() != WorldMode::Sandbox
        || mode.prospectively_eligible()
        || !mode.locks().is_locked()
    {
        return Err("official, unconfirmed or unlocked world refused".into());
    }
    let facts =
        crate::session::mode::active_rules(world).ok_or("missing authenticated frozen profile")?;
    mode.encode_for_snapshot(facts, ctx)?;
    let round = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("volume round required")?;
    let draft = FreeplayDraft::from_frozen_copy_with_expedition(
        facts.balancing,
        &round.profile,
        facts.campaign,
        world.get_resource::<ExpeditionSettings>(),
    )?;
    Ok(Actual {
        mode: mode.clone(),
        epoch: world.resource::<SnapshotEpoch>().0,
        tick: round.simulation_tick,
        draft,
    })
}
fn candidate(
    a: &Actual,
    edits: &BTreeMap<LiveKey, f64>,
) -> Result<(HostRuleProposal, Vec<Change>, RuleReview), String> {
    if edits.is_empty() || edits.len() > LiveKey::ALL.len() {
        return Err("no live parameter changes".into());
    }
    let old = a.draft.freeze();
    let allowed = editable(&a.draft)?;
    let mut list = Vec::new();
    let mut changed = Vec::new();
    for (&k, &value) in edits {
        let p = allowed
            .iter()
            .find(|p| p.key == k)
            .ok_or("parameter not presently admissible")?;
        if !value.is_finite() || !(p.min..=p.max).contains(&value) {
            return Err(format!(
                "{}: expected finite value in [{},{}]",
                k.key(),
                p.min,
                p.max
            ));
        }
        if value == p.value {
            continue;
        }
        list.push(Edit::number(k.key(), value));
        changed.push(Change {
            key: k,
            before: p.value,
            after: value,
        });
    }
    if list.is_empty() {
        return Err("no effective live parameter changes".into());
    }
    // E159 checks the shared authoritative allowlist and actual typed whole
    // profile validation; then independently keep the exact live frozen
    // expedition settings (legacy absence is not a default substitution).
    let plan = freeplay_rules::prepare_checked(&a.mode, a.epoch, a.tick, &a.draft, &list)?;
    let mut next = a.draft.clone();
    next.edit_batch(next.revision(), &list)?;
    let target = next.freeze();
    if target.seed() != old.seed()
        || target.volume() != old.volume()
        || target.campaign() != old.campaign()
        || target.expedition() != old.expedition()
    {
        return Err("live change would alter frozen seed/geometry/campaign/expedition".into());
    }
    Ok((
        HostRuleProposal {
            world_id: a.mode.id(),
            epoch: a.epoch,
            reviewed_tick: a.tick,
            earliest_tick: a.tick.checked_add(1).ok_or("simulation tick exhausted")?,
            base: a.mode.clone(),
            edits: list,
            target,
        },
        changed,
        plan.review,
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token(u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operation {
    Apply,
    Rollback,
}
#[derive(Clone, Debug)]
pub struct Preview {
    pub token: Token,
    pub operation: Operation,
    pub changes: Vec<Change>,
    pub review: RuleReview,
    pub reviewed_tick: u64,
    pub base_revision: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JournalEntry {
    pub revision: u64,
    pub tick: u64,
    pub operation: Operation,
    pub changes: Vec<Change>,
}
#[derive(Clone, Debug)]
struct Pending {
    preview: Preview,
    proposal: HostRuleProposal,
    old: FrozenFreeplayProfile,
    requested: BTreeMap<LiveKey, f64>,
}
#[derive(Clone, Debug)]
pub struct CommitIntent {
    pending: Pending,
    pub effective_tick: u64,
    pub revision: u64,
}
impl CommitIntent {
    pub fn proposal(&self) -> &HostRuleProposal {
        &self.pending.proposal
    }
    pub fn changes(&self) -> &[Change] {
        &self.pending.preview.changes
    }
    pub fn operation(&self) -> Operation {
        self.pending.preview.operation
    }
    pub fn old(&self) -> &FrozenFreeplayProfile {
        &self.pending.old
    }
}

#[derive(Resource, Default)]
pub struct LiveBalance {
    scope: Option<(WorldId, u64)>,
    revision: u64,
    next_token: u64,
    preview: Option<Pending>,
    scheduled: Option<CommitIntent>,
    journal: VecDeque<JournalEntry>,
    last_error: Option<String>,
}
impl LiveBalance {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn scope_matches(&self, world: &World) -> bool {
        self.scope
            == world
                .get_resource::<ModeRecord>()
                .zip(world.get_resource::<SnapshotEpoch>())
                .map(|(r, e)| (r.id(), e.0))
            && self.scope.is_some()
    }
    pub fn preview(&self) -> Option<&Preview> {
        self.preview.as_ref().map(|p| &p.preview)
    }
    pub fn scheduled(&self) -> Option<&CommitIntent> {
        self.scheduled.as_ref()
    }
    pub fn journal(&self) -> impl DoubleEndedIterator<Item = &JournalEntry> {
        self.journal.iter()
    }
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }
    pub fn clear_error(&mut self) {
        self.last_error = None;
    }
    pub fn cancel_preview(&mut self) {
        self.preview = None;
        self.last_error = None;
    }
    fn discard_local_pending(&mut self) {
        self.preview = None;
        self.scheduled = None;
    }
    /// Called only with revision from the *established* authoritative E161
    /// control adapter after validated session install. A local UI cannot
    /// establish a new revision or carry a pending transaction into a rejoin.
    pub fn bind(&mut self, world: &World, revision: u64) -> Result<(), String> {
        self.bind_checked(world, revision, Access::production(world))
    }
    fn bind_checked(&mut self, world: &World, revision: u64, access: Access) -> Result<(), String> {
        let a = admitted(world, access, false)?;
        let scope = (a.mode.id(), a.epoch);
        if self.scope == Some(scope) {
            if self.revision == revision {
                return Ok(());
            }
            if revision < self.revision || self.scheduled.is_some() {
                return Err("live-rule revision mismatch; require controlled rebind".into());
            }
            // Another explicitly confirmed E161 editor revision was installed.
            // Old E197 previews/undo are stale, history remains diagnostic.
            self.revision = revision;
            self.preview = None;
            self.last_error = None;
            return Ok(());
        }
        self.scope = Some(scope);
        self.revision = revision;
        self.preview = None;
        self.scheduled = None;
        self.journal.clear();
        self.last_error = None;
        Ok(())
    }
    fn scoped(&self, a: &Actual) -> Result<(), String> {
        if self.scope != Some((a.mode.id(), a.epoch)) {
            return Err("stale live-rule session; establish authoritative binding".into());
        }
        Ok(())
    }
    pub fn values(&self, world: &World) -> Result<Vec<EditableValue>, String> {
        let a = admitted(world, Access::production(world), false)?;
        self.scoped(&a)?;
        editable(&a.draft)
    }
    pub fn stage(&mut self, world: &World, edits: BTreeMap<LiveKey, f64>) -> Result<Token, String> {
        self.stage_checked(world, edits, Operation::Apply, Access::production(world))
    }
    pub fn stage_rollback(&mut self, world: &World) -> Result<Token, String> {
        self.rollback_checked(world, Access::production(world))
    }
    fn rollback_checked(&mut self, world: &World, access: Access) -> Result<Token, String> {
        let latest = self
            .journal
            .back()
            .ok_or("no local confirmed revision to roll back")?;
        let a = admitted(world, access, false)?;
        self.scoped(&a)?;
        if latest.revision != self.revision
            || latest
                .changes
                .iter()
                .any(|c| c.key.value(a.draft.freeze().balancing()) != c.after)
        {
            return Err("actual rule values no longer match reversible revision".into());
        }
        let reversed = latest.changes.iter().map(|c| (c.key, c.before)).collect();
        self.stage_checked(world, reversed, Operation::Rollback, access)
    }
    fn stage_checked(
        &mut self,
        world: &World,
        requested: BTreeMap<LiveKey, f64>,
        operation: Operation,
        access: Access,
    ) -> Result<Token, String> {
        if self.scheduled.is_some() {
            return Err("a confirmed revision is waiting for its tick".into());
        }
        // Invalid new input invalidates any formerly previewed confirmation,
        // but never mutates the active rules. A stale UI token cannot commit.
        self.preview = None;
        let a = admitted(world, access, false)?;
        self.scoped(&a)?;
        let (proposal, changes, review) = candidate(&a, &requested)?;
        self.next_token = self
            .next_token
            .checked_add(1)
            .ok_or("preview token exhausted")?;
        let token = Token(self.next_token);
        self.preview = Some(Pending {
            preview: Preview {
                token,
                operation,
                changes,
                review,
                reviewed_tick: a.tick,
                base_revision: self.revision,
            },
            proposal,
            old: a.draft.freeze(),
            requested,
        });
        self.last_error = None;
        Ok(token)
    }
    pub fn confirm(&mut self, world: &World, token: Token) -> Result<u64, String> {
        self.confirm_checked(world, token, Access::production(world))
    }
    fn confirm_checked(
        &mut self,
        world: &World,
        token: Token,
        access: Access,
    ) -> Result<u64, String> {
        if self.scheduled.is_some() {
            return Err("revision already scheduled".into());
        }
        let p = self.preview.as_ref().ok_or("preview required")?;
        if p.preview.token != token {
            return Err("stale preview token".into());
        }
        let a = admitted(world, access, false)?;
        self.scoped(&a)?;
        if p.preview.base_revision != self.revision
            || p.proposal.base != a.mode
            || a.tick < p.preview.reviewed_tick
            || !same_profile(&p.old, &a.draft.freeze())?
        {
            return Err("authoritative profile changed since preview".into());
        }
        let (proposal, changes, _) = candidate(&a, &p.requested)?;
        if !same_profile(&p.proposal.target, &proposal.target)? || changes != p.preview.changes {
            return Err("effective rule preview no longer matches".into());
        }
        let effective_tick = a.tick.checked_add(1).ok_or("simulation tick exhausted")?;
        let revision = self
            .revision
            .checked_add(1)
            .ok_or("rule revision exhausted")?;
        let mut pending = self.preview.take().unwrap();
        pending.proposal = proposal;
        self.scheduled = Some(CommitIntent {
            pending,
            effective_tick,
            revision,
        });
        self.last_error = None;
        Ok(effective_tick)
    }

    /// Confirmed by the one E161 runtime adapter, not by the UI. A receipt
    /// without its actual new frozen Balancing/ModeRecord is rejected. If
    /// another producer changed the world, no local success/log is minted.
    /// Call after the shared atomic E161 commit and before presenting new
    /// status. Tick is the authoritative effective simulation tick.
    pub fn observe_committed(
        &mut self,
        world: &World,
        revision: u64,
        tick: u64,
    ) -> Result<(), String> {
        self.observe_checked(world, revision, tick, Access::production(world))
    }
    fn observe_checked(
        &mut self,
        world: &World,
        revision: u64,
        tick: u64,
        access: Access,
    ) -> Result<(), String> {
        let a = admitted(world, access, false)?;
        self.scoped(&a)?;
        let p = self
            .scheduled
            .as_ref()
            .ok_or("no outstanding local revision")?;
        if revision != p.revision
            || tick != p.effective_tick
            || a.tick.saturating_add(1) < tick
            || a.mode.id() != p.pending.proposal.base.id()
            || a.mode.lineage_root() != p.pending.proposal.base.lineage_root()
            || a.mode.parent() != p.pending.proposal.base.parent()
            || a.mode.origin() != p.pending.proposal.base.origin()
            || a.mode.transition() != p.pending.proposal.base.transition()
            || p.pending
                .proposal
                .base
                .locks()
                .reasons()
                .any(|r| !a.mode.locks().contains(r))
            || !same_profile(&a.draft.freeze(), &p.pending.proposal.target)?
        {
            return Err("E161 receipt does not match the confirmed effective profile".into());
        }
        let p = self.scheduled.take().unwrap();
        self.revision = revision;
        let entry = JournalEntry {
            revision,
            tick,
            operation: p.operation(),
            changes: p.changes().to_vec(),
        };
        // Only actual confirmed changes, no filenames, IDs, player info,
        // balances/saves or addresses. Bounded by the eight known keys.
        info!(
            "E197_RULE_REVISION revision={} tick={} operation={:?} changes={:?}",
            revision, tick, entry.operation, entry.changes
        );
        self.journal.push_back(entry);
        while self.journal.len() > JOURNAL_LIMIT {
            self.journal.pop_front();
        }
        self.last_error = None;
        Ok(())
    }
    /// Called only on an explicit E161 failure/invalidated session, never
    /// interpreted as cancelling a successfully committed host revision.
    pub fn authority_rejected(&mut self, error: impl Into<String>) {
        self.discard_local_pending();
        self.last_error = Some(error.into());
    }
    /// Confirmed E197 safe rules only. No private save/account, transaction
    /// history, rule revisions or mode permissions included in profile bytes.
    pub fn export_current(&self, world: &World) -> Result<PathBuf, String> {
        self.export_checked(world, Access::production(world))
    }
    fn export_checked(&self, world: &World, access: Access) -> Result<PathBuf, String> {
        let a = admitted(world, access, false)?;
        self.scoped(&a)?;
        if self.scheduled.is_some() {
            return Err("wait for the acknowledged host rule revision".into());
        }
        let ctx = test_world::for_world(world);
        let root = ctx.data_root().ok_or("isolated profile directory absent")?;
        let path = root.join(format!(
            "e197-revision-{}-tick-{}.toml",
            self.revision, a.tick
        ));
        // Existing E160 export owns checked canonical containment, bounded
        // typed parameters and create-new/no-overwrite semantics.
        let encoded = crate::save::presets::export_text(&a.draft)?;
        let reopened = crate::save::presets::import_text(encoded.as_bytes())?;
        if !same_profile(&a.draft.freeze(), &reopened.freeze())? {
            return Err(
                "current historical locked schema cannot round-trip under E160; no file written"
                    .into(),
            );
        }
        crate::save::presets::write_new(&path, ctx, &a.draft)?;
        Ok(path)
    }
}

/// Read-only client display. This is intentionally not replicated separately
/// as a second source of rules: the E161 snapshot/delta adapter already
/// authenticates and installs the rule revision and frozen ModeRecord.
/// Recompute shown values from these real installed resources only.
#[derive(Clone, Debug)]
pub struct ConfirmedView {
    pub revision: u64,
    pub effective_tick: u64,
    pub values: Vec<EditableValue>,
    pub profile_checksum: u64,
}
pub fn confirmed_view(
    world: &World,
    revision: u64,
    effective_tick: u64,
) -> Result<ConfirmedView, String> {
    confirmed_view_checked(world, revision, effective_tick, Access::production(world))
}
fn confirmed_view_checked(
    world: &World,
    revision: u64,
    effective_tick: u64,
    access: Access,
) -> Result<ConfirmedView, String> {
    let guest = world.get_resource::<Role>() == Some(&Role::Guest);
    let a = admitted(world, access, guest)?;
    if effective_tick > a.tick.saturating_add(1) {
        return Err("future rule revision not installed".into());
    }
    Ok(ConfirmedView {
        revision,
        effective_tick,
        values: editable(&a.draft)?,
        profile_checksum: profile_hash(a.draft.freeze().balancing())?,
    })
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
    const TEST: Access = Access {
        explicit: true,
        leased: true,
    };
    fn sandbox() -> (crate::test_world::fixture::Fixture, App) {
        let fixture = crate::test_world::fixture::Fixture::new(TestMode::Sandbox);
        let ctx = fixture.context();
        let mut a = App::new();
        a.add_plugins((
            MinimalPlugins,
            bevy::state::app::StatesPlugin,
            SessionPlugin,
        ))
        .insert_resource(ctx.clone())
        .init_resource::<NetStatus>()
        .init_resource::<NetRequests>()
        .insert_resource(crate::input::InputMode::Play)
        .replicate::<Ledger>("konto")
        .replicate::<Inventory>("bestand")
        .replicate::<Fleet>("flotte");
        let mut d = FreeplayDraft::standard(WorldSeed(197)).unwrap();
        d.edit_batch(
            d.revision(),
            &[
                Edit::number("welt.radius_m", 100.),
                Edit::number("welt.hex_ziel_m2", 500.),
            ],
        )
        .unwrap();
        let frozen = d.freeze();
        // Keep actual optional expedition rules if the current central
        // live installer owns them; do not make test stand-in defaults.
        let expedition = frozen.expedition().cloned();
        LocalRoundPlan::prepare_mode(frozen, WorldMode::Sandbox, &ctx)
            .unwrap()
            .install(a.world_mut(), Role::Solo)
            .unwrap();
        a.world_mut().run_schedule(StateTransition);
        if let Some(expedition) = expedition {
            a.insert_resource(expedition);
        }
        (fixture, a)
    }
    #[test]
    fn e197_actual_sandbox_preview_atomic_stale_and_readonly_guest() {
        let (_f, mut a) = sandbox();
        let mut dev = LiveBalance::default();
        assert!(
            dev.bind(a.world(), 0).is_err(),
            "production needs actual process lease, not fixture"
        );
        dev.bind_checked(a.world(), 0, TEST).unwrap();
        let before = exact_balancing(a.world().resource::<Balancing>()).unwrap();
        let wallet = postcard::to_stdvec(a.world().resource::<Ledger>()).unwrap();
        let frozen = a
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .profile
            .clone();
        let v = editable(&admitted(a.world(), TEST, false).unwrap().draft).unwrap();
        let walk = v.iter().find(|r| r.key == LiveKey::Walk).unwrap();
        let edits = BTreeMap::from([(LiveKey::Walk, (walk.value + 0.1).min(walk.max))]);
        let old = dev
            .stage_checked(a.world(), edits.clone(), Operation::Apply, TEST)
            .unwrap();
        assert!(
            dev.stage_checked(
                a.world(),
                BTreeMap::from([(LiveKey::Walk, f64::NAN), (LiveKey::BonusBase, 120.)]),
                Operation::Apply,
                TEST
            )
            .is_err()
        );
        assert!(dev.confirm_checked(a.world(), old, TEST).is_err());
        let again = dev
            .stage_checked(a.world(), edits.clone(), Operation::Apply, TEST)
            .unwrap();
        assert_ne!(again, old);
        assert!(dev.confirm_checked(a.world(), old, TEST).is_err());
        assert_eq!(dev.confirm_checked(a.world(), again, TEST).unwrap(), 1);
        assert_eq!(dev.scheduled().unwrap().proposal().target.volume(), &frozen);
        assert!(
            dev.observe_checked(a.world(), 1, 1, TEST).is_err(),
            "uncommitted rules must not become a success receipt"
        );
        assert_eq!(dev.journal().count(), 0);
        assert_eq!(
            before,
            exact_balancing(a.world().resource::<Balancing>()).unwrap()
        );
        assert_eq!(
            wallet,
            postcard::to_stdvec(a.world().resource::<Ledger>()).unwrap()
        );
        assert_eq!(
            a.world().resource::<IceWorld>().volume().unwrap().profile,
            frozen
        );
        dev.authority_rejected("no authority commit");
        a.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        assert!(
            dev.stage_checked(a.world(), edits.clone(), Operation::Apply, TEST)
                .is_err()
        );
        dev.bind_checked(a.world(), 0, TEST).unwrap();
        let token = dev
            .stage_checked(a.world(), edits, Operation::Apply, TEST)
            .unwrap();
        *a.world_mut().resource_mut::<Role>() = Role::Guest;
        a.world_mut().resource_mut::<LocalPlayer>().0 = PlayerId::GUEST;
        *a.world_mut().resource_mut::<NetStatus>() = NetStatus::Connected;
        assert!(dev.confirm_checked(a.world(), token, TEST).is_err());
        let view = confirmed_view_checked(a.world(), 0, 0, TEST).unwrap();
        assert_eq!(
            view.profile_checksum,
            profile_hash(a.world().resource::<Balancing>()).unwrap()
        );
        assert!(
            view.values
                .iter()
                .any(|v| v.key == LiveKey::Walk && v.value == walk.value)
        );
        assert_eq!(dev.journal().count(), 0);
    }
    #[test]
    fn e197_real_e161_ticked_apply_and_rollback_preserve_existing_world() {
        let (_f, mut a) = sandbox();
        let initial =
            crate::session::rules::revision_head(a.world()).expect("validated world revision");
        let mut dev = LiveBalance::default();
        dev.bind_checked(a.world(), initial.revision, TEST).unwrap();
        let mode = a.world().resource::<ModeRecord>().clone();
        let orig = exact_balancing(a.world().resource::<Balancing>()).unwrap();
        let wallet = postcard::to_stdvec(a.world().resource::<Ledger>()).unwrap();
        let volume = a
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .profile
            .clone();
        let old_walk = LiveKey::Walk.value(a.world().resource::<Balancing>());
        let old_bonus = LiveKey::BonusBase.value(a.world().resource::<Balancing>());
        let changes = BTreeMap::from([
            (LiveKey::Walk, old_walk + 0.1),
            (LiveKey::BonusBase, old_bonus + 1.),
        ]);
        let token = dev
            .stage_checked(a.world(), changes, Operation::Apply, TEST)
            .unwrap();
        let step = dev.confirm_checked(a.world(), token, TEST).unwrap();
        let proposal = dev.scheduled().unwrap().proposal().clone();
        let queued = crate::session::rules::queue_confirmed(a.world_mut(), &proposal).unwrap();
        assert_eq!(queued.effective_tick, step);
        assert_eq!(
            orig,
            exact_balancing(a.world().resource::<Balancing>()).unwrap()
        );
        // The same real E161 fixed-tick owner integration and actual E97
        // VolumeRound clock advance, no second rule writer or mock receipts.
        fn advance(a: &mut App) {
            crate::session::rules::apply_confirmed(a.world_mut());
            a.world_mut().resource_scope(|w, mut ice: Mut<IceWorld>| {
                w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                    ice.volume_mut()
                        .unwrap()
                        .process(
                            w.resource::<crate::planet::grid::PlanetGrid>(),
                            w.resource::<Balancing>(),
                            &mut ledger,
                            &[],
                        )
                        .unwrap();
                });
            });
        }
        advance(&mut a);
        let head = crate::session::rules::revision_head(a.world()).unwrap();
        assert_eq!(
            (head.revision, head.effective_tick),
            (queued.revision, step)
        );
        dev.observe_checked(a.world(), head.revision, head.effective_tick, TEST)
            .unwrap();
        assert_eq!(dev.journal().count(), 1);
        assert_eq!(
            LiveKey::Walk.value(a.world().resource::<Balancing>()),
            old_walk + 0.1
        );
        assert_eq!(
            LiveKey::BonusBase.value(a.world().resource::<Balancing>()),
            old_bonus + 1.
        );
        assert_eq!(a.world().resource::<ModeRecord>().id(), mode.id());
        assert!(!a.world().resource::<ModeRecord>().prospectively_eligible());
        assert_eq!(
            a.world().resource::<IceWorld>().volume().unwrap().profile,
            volume
        );
        assert_eq!(
            postcard::to_stdvec(a.world().resource::<Ledger>()).unwrap(),
            wallet
        );
        let token = dev.rollback_checked(a.world(), TEST).unwrap();
        dev.confirm_checked(a.world(), token, TEST).unwrap();
        let proposal = dev.scheduled().unwrap().proposal().clone();
        let q = crate::session::rules::queue_confirmed(a.world_mut(), &proposal).unwrap();
        advance(&mut a);
        dev.observe_checked(a.world(), q.revision, q.effective_tick, TEST)
            .unwrap();
        assert_eq!(dev.journal().count(), 2);
        assert_eq!(
            dev.journal().next_back().unwrap().operation,
            Operation::Rollback
        );
        assert_eq!(
            exact_balancing(a.world().resource::<Balancing>()).unwrap(),
            orig
        );
        assert_eq!(
            postcard::to_stdvec(a.world().resource::<Ledger>()).unwrap(),
            wallet
        );
        assert_eq!(
            a.world().resource::<IceWorld>().volume().unwrap().profile,
            volume
        );
        assert_eq!(a.world().resource::<ModeRecord>().id(), mode.id());
        assert!(a.world().resource::<ModeRecord>().locks().is_locked());
    }
    #[test]
    fn e197_marked_actual_profile_draft_export_exact_no_overwrite() {
        let (_f, a) = sandbox();
        let mut dev = LiveBalance::default();
        dev.bind_checked(a.world(), 0, TEST).unwrap();
        let original = exact_balancing(a.world().resource::<Balancing>()).unwrap();
        let p = dev.export_checked(a.world(), TEST).unwrap();
        assert!(p.starts_with(test_world::for_world(a.world()).data_root().unwrap()));
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(
            original,
            exact_balancing(
                crate::save::presets::import_text(&bytes)
                    .unwrap()
                    .freeze()
                    .balancing()
            )
            .unwrap()
        );
        assert!(dev.export_checked(a.world(), TEST).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), bytes);
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(
            !text.contains("world_id")
                && !text.contains("eligibility")
                && !text.contains("account_id")
        );
        assert!(!test_world::official_progress_allowed(a.world()));
    }
}
