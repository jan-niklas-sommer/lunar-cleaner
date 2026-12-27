//! E161: one bounded, host-only prospective rule transaction. E159 previews
//! are detached; E197 queues through this same path. No second wallet,
//! generator, achievement path, network or retrospective reconciliation.
pub use super::mode::RuleRevisionHead;
use super::{
    GameState, LocalPlayer, Role, SnapshotEpoch,
    mode::{self, ModeRecord, Rules, WorldId, WorldMode},
    types::PlayerId,
};
use crate::{
    balancing::{
        Balancing,
        campaign::ExpeditionSettings,
        freeplay::{Edit, FreeplayDraft},
        strata::WorldProfile,
    },
    menu::freeplay_rules::{HostRuleProposal, future_candidate},
    planet::ice::IceWorld,
};
use bevy::prelude::*;

pub const MAX_FUTURE_EDITS: usize = 128;
const MAX_KEY_BYTES: usize = 160;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RevisionPreview {
    pub world_id: WorldId,
    pub revision: u64,
    pub effective_tick: u64,
    pub old_profile_hash: u64,
    pub new_profile_hash: u64,
}
#[derive(Resource)]
struct Queued {
    preview: RevisionPreview,
    epoch: u64,
    role: Role,
    old_record: ModeRecord,
    new_record: ModeRecord,
    old_values: Balancing,
    new_values: Balancing,
    volume: WorldProfile,
    campaign: Option<super::FrozenCampaignProfile>,
    expedition: Option<ExpeditionSettings>,
}
#[derive(Resource, Default, Clone, Debug)]
pub struct LastRuleFailure(pub Option<String>);

pub fn revision_head(world: &World) -> Option<RuleRevisionHead> {
    world
        .get_resource::<ModeRecord>()
        .map(ModeRecord::revision_head)
}
fn canonical(values: &Balancing) -> Result<Vec<u8>, String> {
    postcard::to_stdvec(values).map_err(|e| e.to_string())
}
pub(crate) fn same_values(a: &Balancing, b: &Balancing) -> Result<bool, String> {
    Ok(canonical(a)? == canonical(b)?)
}
fn authority(world: &World) -> Result<Role, String> {
    let role = world
        .get_resource::<Role>()
        .copied()
        .ok_or("Keine Sitzungsrolle.")?;
    if !matches!(role, Role::Host | Role::Solo)
        || world
            .get_resource::<LocalPlayer>()
            .is_none_or(|p| p.0 != PlayerId::HOST)
        || world
            .get_resource::<State<GameState>>()
            .is_none_or(|s| *s.get() != GameState::Playing)
    {
        return Err("Regeln nur in aktiver autoritativer Solo-/Host-Welt änderbar.".into());
    }
    Ok(role)
}
struct Active<'a> {
    role: Role,
    epoch: u64,
    tick: u64,
    mode: &'a ModeRecord,
    facts: Rules<'a>,
    expedition: Option<&'a ExpeditionSettings>,
}
fn active(world: &World) -> Result<Active<'_>, String> {
    let role = authority(world)?;
    let record = world
        .get_resource::<ModeRecord>()
        .ok_or("Kein bestätigter Weltmodus.")?;
    if !matches!(record.mode(), WorldMode::Freeplay | WorldMode::Sandbox)
        || record.prospectively_eligible()
    {
        return Err("Kampagne niemals direkt umstellen.".into());
    }
    let facts = mode::active_rules(world).ok_or("Keine echten eingefrorenen Weltregeln.")?;
    let tick = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("Echte Volumenrunde erforderlich.")?
        .simulation_tick;
    record.validate_revision_tick(tick)?;
    record.encode_for_snapshot(facts, crate::test_world::for_world(world))?;
    Ok(Active {
        role,
        epoch: world
            .get_resource::<SnapshotEpoch>()
            .ok_or("Keine lokale Snapshotgeneration.")?
            .0,
        tick,
        mode: record,
        facts,
        expedition: world.get_resource::<ExpeditionSettings>(),
    })
}
fn bounded(edits: &[Edit]) -> Result<(), String> {
    if edits.is_empty()
        || edits.len() > MAX_FUTURE_EDITS
        || edits.iter().any(|e| e.key.len() > MAX_KEY_BYTES)
    {
        return Err("Regeländerung leer oder oberhalb des Stapelbudgets.".into());
    }
    Ok(())
}
fn checked_edit(old: &FreeplayDraft, edits: &[Edit]) -> Result<FreeplayDraft, String> {
    bounded(edits)?;
    let catalog = old.catalog();
    for edit in edits {
        let p = catalog
            .get(&edit.key)
            .ok_or_else(|| format!("Unbekannte Regel: {}", edit.key))?;
        if !future_candidate(p) {
            return Err(format!(
                "{} ist keine sichere zukünftige E159-Regel.",
                edit.key
            ));
        }
    }
    let mut new = old.clone();
    new.edit_batch(old.revision(), edits)?;
    let (a, b) = (old.freeze(), new.freeze());
    if a.seed() != b.seed()
        || a.volume() != b.volume()
        || a.campaign() != b.campaign()
        || a.expedition() != b.expedition()
    {
        return Err(
            "Eingefrorene Geometrie, Generator, Klima, Kampagne oder Expedition verändert.".into(),
        );
    }
    Ok(new)
}
/// Detached aggregate proof used for received revisions. Rebuild the incoming
/// values from the actual previous canonical profile using exactly the E159
/// allowlist; a hidden field not represented in the editor cannot slip in.
/// A skipped intermediate revision may have reverted to the same values.
pub(crate) fn validate_transition(
    old: Rules<'_>,
    new: &Balancing,
    expedition: Option<&ExpeditionSettings>,
    allow_identical: bool,
) -> Result<(), String> {
    if same_values(old.balancing, new)? {
        return if allow_identical {
            Ok(())
        } else {
            Err("Leere Regeländerung.".into())
        };
    }
    let volume = old.volume.ok_or("Regelrevision ohne Volumenprofil.")?;
    let before = FreeplayDraft::from_frozen_copy_with_expedition(
        old.balancing,
        volume,
        old.campaign,
        expedition,
    )?;
    let after =
        FreeplayDraft::from_frozen_copy_with_expedition(new, volume, old.campaign, expedition)?;
    let before_cat = before.catalog();
    let after_cat = after.catalog();
    if before_cat.keys().ne(after_cat.keys()) {
        return Err("Regelschema darf nicht geändert werden.".into());
    }
    let edits: Vec<_> = after_cat
        .into_values()
        .filter_map(|p| {
            (before_cat[&p.key].value != p.value).then(|| Edit {
                key: p.key,
                value: p.value,
            })
        })
        .collect();
    let rebuilt = checked_edit(&before, &edits)?.freeze();
    if !same_values(rebuilt.balancing(), new)? {
        return Err("Eingehende Regeln enthalten nicht bestätigte Änderungen.".into());
    }
    Ok(())
}
/// The trusted local host UI calls E159 confirm, then this. A received Guest
/// Action cannot reach this path. Queue has at most one exact revision; its
/// confirmation scope is one WorldId, one local epoch and one future tick.
pub fn queue_confirmed(
    world: &mut World,
    proposal: &HostRuleProposal,
) -> Result<RevisionPreview, String> {
    let a = active(world)?;
    if let Some(q) = world.get_resource::<Queued>() {
        if q.epoch == a.epoch
            && q.role == a.role
            && q.old_record == *a.mode
            && q.preview.effective_tick > a.tick
        {
            return Err(
                "Eine Regelrevision ist bereits bestätigt und wartet auf ihren Tick.".into(),
            );
        }
    }
    let expected = a.tick.checked_add(1).ok_or("Simulationstick erschöpft.")?;
    if proposal.world_id != a.mode.id()
        || proposal.epoch != a.epoch
        || proposal.reviewed_tick > a.tick
        || proposal.earliest_tick != expected
        || proposal.base != *a.mode
    {
        return Err("Bestätigter Regelentwurf gehört nicht zu diesem Welt-/Tickstand.".into());
    }
    let volume = a.facts.volume.ok_or("Volumenprofil fehlt.")?;
    let old = FreeplayDraft::from_frozen_copy_with_expedition(
        a.facts.balancing,
        volume,
        a.facts.campaign,
        a.expedition,
    )?;
    let target = checked_edit(&old, &proposal.edits)?.freeze();
    // E159's legacy proposal has no expedition component. It cannot remove
    // the live frozen resource. An explicit E197 value must match it exactly.
    if proposal.target.volume() != volume
        || proposal.target.campaign() != a.facts.campaign
        || proposal
            .target
            .expedition()
            .is_some_and(|e| Some(e) != a.expedition)
        || !same_values(proposal.target.balancing(), target.balancing())?
        || same_values(a.facts.balancing, target.balancing())?
    {
        return Err("Bestätigung behauptet andere oder keine zukünftigen Regelwerte.".into());
    }
    let next = a.mode.revise_validated(
        a.facts,
        Rules {
            balancing: target.balancing(),
            ..a.facts
        },
        expected,
        crate::test_world::for_world(world),
    )?;
    let head = next.revision_head();
    let preview = RevisionPreview {
        world_id: head.world_id,
        revision: head.revision,
        effective_tick: head.effective_tick,
        old_profile_hash: a.mode.revision_head().profile_hash,
        new_profile_hash: head.profile_hash,
    };
    let queued = Queued {
        preview,
        epoch: a.epoch,
        role: a.role,
        old_record: a.mode.clone(),
        new_record: next,
        old_values: a.facts.balancing.clone(),
        new_values: target.balancing().clone(),
        volume: volume.clone(),
        campaign: a.facts.campaign.cloned(),
        expedition: a.expedition.cloned(),
    };
    world.insert_resource(queued);
    world.insert_resource(LastRuleFailure(None));
    Ok(preview)
}
/// Local pending preview may be cancelled only while that same world/epoch
/// still has the exact token. This never undoes a committed profile.
pub fn cancel_queued(world: &mut World, preview: &RevisionPreview) -> bool {
    let Ok(a) = active(world) else {
        return false;
    };
    if world.get_resource::<Queued>().is_some_and(|q| {
        q.preview == *preview
            && q.epoch == a.epoch
            && q.role == a.role
            && q.old_record == *a.mode
            && preview.effective_tick > a.tick
    }) {
        world.remove_resource::<Queued>();
        return true;
    }
    false
}
/// Register on the real advancing FixedUpdate after Input, before Movement.
/// All actions in the upcoming tick read this one confirmed profile. A guest,
/// paused Solo menu, stale review, save/load, old epoch or replaced mode has
/// no ability to install an earlier proposal. No ledger/field/joint write.
pub fn apply_confirmed(world: &mut World) {
    // In case a caller runs this manually, mirror the actual simulation gate.
    if world.get_resource::<Role>() == Some(&Role::Solo)
        && world.get_resource::<crate::input::InputMode>() == Some(&crate::input::InputMode::Menu)
    {
        return;
    }
    let Some(q) = world.remove_resource::<Queued>() else {
        return;
    };
    let result = (|| -> Result<(), String> {
        let a = active(world)?;
        if q.role != a.role
            || q.epoch != a.epoch
            || q.old_record != *a.mode
            || a.tick.checked_add(1) != Some(q.preview.effective_tick)
            || a.facts.volume != Some(&q.volume)
            || a.facts.campaign != q.campaign.as_ref()
            || a.expedition != q.expedition.as_ref()
            || !same_values(a.facts.balancing, &q.old_values)?
        {
            return Err("Veraltete oder ersetzte Regelbestätigung verworfen.".into());
        }
        // Exclusive ECS transaction: no fallible operation between published
        // typed rules and provenance. All immutable state/receipts remain.
        world.insert_resource(q.new_values);
        world.insert_resource(q.new_record);
        Ok(())
    })();
    if let Err(e) = result {
        warn!("E161: {e}");
        world.insert_resource(LastRuleFailure(Some(e)));
    }
}
/// Never carry a queue or local error into another freshly installed round.
pub fn clear_pending(world: &mut World) {
    world.remove_resource::<Queued>();
    world.remove_resource::<LastRuleFailure>();
}
