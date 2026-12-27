//! E161 transfer extension within the existing authenticated host snapshot /
//! absolute depth-delta stream. No guest request, socket, separate epoch or
//! independent clock. A verified revision is installed only with the enclosing
//! successful atomic delta. Old unmodified rounds send no extra delta bytes.
use crate::{
    balancing::{
        Balancing,
        campaign::ExpeditionSettings,
        strata::WorldProfile,
    },
    planet::ice::IceWorld,
    session::{
        FrozenCampaignProfile, GameState, LocalPlayer, Role,
        mode::{self, LockReason, ModeRecord, RuleRevisionHead, Rules, WorldMode},
        rules,
        types::{PlayerId, StateBlob},
    },
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
const PREFIX: &str = "__world_rule_revision_";
const KEY: &str = "__world_rule_revision_v1";
pub const MAX_REVISION_BYTES: usize = 128 * 1024;
#[derive(Serialize, Deserialize)]
struct Body {
    mode: Vec<u8>,
    values: Balancing,
}
#[derive(Serialize, Deserialize)]
struct Frame {
    head: RuleRevisionHead,
    body: Option<Body>,
}

/// The existing agreed HostDepth owns `last_sent`; only update it after
/// successful immutable snapshot/DeltaOffer construction. Repeat small head
/// metadata after first revision, full rules only if that head has changed.
/// Preserve exact unchanged legacy and revision-zero delta layout.
pub(crate) fn append_delta(
    world: &World,
    blobs: &mut Vec<StateBlob>,
    last_sent: Option<RuleRevisionHead>,
) -> Result<Option<RuleRevisionHead>, String> {
    if blobs.iter().any(|b| b.key.starts_with(PREFIX)) {
        return Err("Doppelte Regelrevisionsdaten.".into());
    }
    let Some(record) = world.get_resource::<ModeRecord>() else {
        return Ok(None);
    };
    let head = record.revision_head();
    if head.revision == 0 {
        return Ok(Some(head));
    }
    if world.get_resource::<Role>() != Some(&Role::Host) {
        return Err("Regelrevision nur vom aktiven Host sendbar.".into());
    }
    let tick = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("Regelrevision ohne VolumeRound.")?
        .simulation_tick;
    record.validate_revision_tick(tick)?;
    let body = if last_sent == Some(head) {
        None
    } else {
        let facts = mode::active_rules(world).ok_or("Bestätigtes Hostprofil fehlt.")?;
        Some(Body {
            mode: record.encode_for_snapshot(facts, crate::test_world::for_world(world))?,
            values: facts.balancing.clone(),
        })
    };
    let data = postcard::to_stdvec(&Frame { head, body }).map_err(|e| e.to_string())?;
    if data.len() > MAX_REVISION_BYTES {
        return Err("Regelrevision überschreitet das Delta-Budget.".into());
    }
    blobs.push(StateBlob {
        key: KEY.into(),
        data,
    });
    Ok(Some(head))
}
fn take_frame(blobs: &mut Vec<StateBlob>) -> Result<Option<Frame>, String> {
    let mut matching = blobs
        .iter()
        .enumerate()
        .filter(|(_, b)| b.key.starts_with(PREFIX));
    let Some((index, b)) = matching.next() else {
        return Ok(None);
    };
    if matching.next().is_some() || b.key != KEY || b.data.len() > MAX_REVISION_BYTES {
        return Err("Unbekannte, doppelte oder zu große Regelrevision.".into());
    }
    let (frame, tail) =
        postcard::take_from_bytes::<Frame>(&b.data).map_err(|e| format!("Regelrevision: {e}"))?;
    if !tail.is_empty() {
        return Err("Überzählige Regelrevisionsdaten.".into());
    }
    blobs.remove(index);
    Ok(Some(frame))
}
/// Detached; only private construction can create this verified installation.
pub(crate) struct PreparedRevision {
    record: ModeRecord,
    values: Balancing,
}
impl PreparedRevision {
    pub(crate) fn values(&self) -> &Balancing {
        &self.values
    }
}

/// Validate only inside the existing authenticated, ordered depth receive path.
/// `tick` comes from its checked enclosing DeltaMeta (not a local UI tick).
/// Remove this optional blob before the fixed replicated registry sees it.
pub(crate) fn prepare_delta(
    world: &World,
    blobs: &mut Vec<StateBlob>,
    tick: u64,
) -> Result<Option<PreparedRevision>, String> {
    let before = world.get_resource::<ModeRecord>();
    let Some(frame) = take_frame(blobs)? else {
        if before.is_some_and(|m| m.revision_head().revision > 0) {
            return Err("Bestätigter Regelrevisionskopf fehlt im Hostdelta.".into());
        }
        return Ok(None);
    };
    if world.get_resource::<Role>() != Some(&Role::Guest)
        || world
            .get_resource::<LocalPlayer>()
            .is_none_or(|p| p.0 != PlayerId::GUEST)
        || world
            .get_resource::<State<GameState>>()
            .is_none_or(|s| *s.get() != GameState::Playing)
    {
        return Err("Regeldelta außerhalb bestätigter Gastsitzung.".into());
    }
    let before = before.ok_or("Regeldelta ohne bestätigte Weltidentität.")?;
    let old_head = before.revision_head();
    if frame.head.world_id != before.id()
        || frame.head.revision == 0
        || frame.head.revision < old_head.revision
        || frame.head.effective_tick > tick
    {
        return Err("Fremder, unbestätigter oder veralteter Regelrevisionskopf.".into());
    }
    let facts = mode::active_rules(world).ok_or("Bestätigte Gastregeln fehlen.")?;
    let old_tick = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("Volumenrunde fehlt.")?
        .simulation_tick;
    before.validate_revision_tick(old_tick)?;
    if frame.head == old_head && frame.body.is_none() {
        return Ok(None);
    }
    let body = frame
        .body
        .ok_or("Geänderte Regelrevision ohne vollständiges bestätigtes Profil.")?;
    before.encode_for_snapshot(facts, crate::test_world::for_world(world))?;
    let incoming = before.restore_rejoin(
        &body.mode,
        Rules {
            balancing: &body.values,
            ..facts
        },
        crate::test_world::for_world(world),
    )?;
    if incoming.revision_head() != frame.head {
        return Err("Regelrevisionskopf passt nicht zum tatsächlichen Modusprofil.".into());
    }
    incoming.validate_revision_tick(tick)?;
    if old_head == frame.head {
        if incoming != *before || !rules::same_values(facts.balancing, &body.values)? {
            return Err("Gleiche Regelrevision enthält andere Werte.".into());
        }
        return Ok(None);
    }
    if frame.head.effective_tick <= old_tick {
        return Err("Regeldelta würde bereits bestätigten Simulationstick umdeuten.".into());
    }
    rules::validate_transition(
        facts,
        &body.values,
        world.get_resource::<ExpeditionSettings>(),
        frame.head.revision > old_head.revision.saturating_add(1),
    )?;
    Ok(Some(PreparedRevision {
        record: incoming,
        values: body.values,
    }))
}
/// Call *only after* the existing delta has passed every field/accounting/
/// research/expedition validator and committed successfully, before returning
/// to ordinary schedules. No errors or independent ledger writes here.
pub(crate) fn install_delta(world: &mut World, prepared: Option<PreparedRevision>) {
    if let Some(p) = prepared {
        world.insert_resource(p.values);
        world.insert_resource(p.record);
        rules::clear_pending(world);
    }
}
/// Existing verified same-transport snapshot/rejoin must retain world, origin,
/// locks and exact frozen volume/campaign. Compare actual previously accepted
/// balancing and optional frozen expedition, never local TOML. `before` must
/// be updated after every accepted rule delta; no world-mode replacement.
pub(crate) fn validate_rejoin(
    world: &World,
    before: &ModeRecord,
    after: &ModeRecord,
    values: &Balancing,
    volume: &WorldProfile,
    campaign: Option<&FrozenCampaignProfile>,
    tick: u64,
) -> Result<(), String> {
    let incoming = before.restore_rejoin(
        &after.encode_snapshot()?,
        Rules {
            seed: volume.seed,
            balancing: values,
            volume: Some(volume),
            campaign,
        },
        crate::test_world::for_world(world),
    )?;
    if incoming != *after {
        return Err("Regelrevision/Erfolgssperre entspricht nicht geprüftem Snapshot.".into());
    }
    incoming.validate_revision_tick(tick)?;
    if before.revision_head() != after.revision_head() {
        if world.get_resource::<ModeRecord>() != Some(before) {
            return Err(
                "Rejoin-Regelrevision ohne tatsächliches zuvor geprüftes Hostprofil.".into(),
            );
        }
        let facts = mode::active_rules(world).ok_or("Vorherige autoritative Regeln fehlen.")?;
        before.encode_for_snapshot(facts, crate::test_world::for_world(world))?;
        let old_tick = world
            .resource::<IceWorld>()
            .volume()
            .ok_or("Vorherige Volumenrunde fehlt.")?
            .simulation_tick;
        before.validate_revision_tick(old_tick)?;
        if tick < old_tick
            || after.revision_head().effective_tick <= old_tick
            || facts.volume != Some(volume)
            || facts.campaign != campaign
        {
            return Err("Rejoin-Regelrevision ändert den bestätigten bisherigen Weltstand.".into());
        }
        rules::validate_transition(
            facts,
            values,
            world.get_resource::<ExpeditionSettings>(),
            after.revision_head().revision > before.revision_head().revision.saturating_add(1),
        )?;
    }
    Ok(())
}
/// Replace the old exact-Balancing/mode clause in install_volume_snapshot's
/// same-round decision ONLY after detached full snapshot and same-transport
/// verification. The enclosing existing Role/State/LocalPlayer/frozen-volume
/// and seed checks remain. Same-world revision does not run RoundSetup again.
pub(crate) fn same_round_rules(
    world: &World,
    after: Option<&ModeRecord>,
    values: &Balancing,
    volume: &WorldProfile,
    campaign: Option<&FrozenCampaignProfile>,
    tick: u64,
) -> bool {
    match (world.get_resource::<ModeRecord>(), after) {
        (None, None) => world
            .get_resource::<Balancing>()
            .is_some_and(|old| rules::same_values(old, values) == Ok(true)),
        (Some(old), Some(new)) => {
            validate_rejoin(world, old, new, values, volume, campaign, tick).is_ok()
        }
        _ => false,
    }
}

/// Read-only guest join review from the detached, verified *host* offer before
/// installation. No guessed profile name or achievement grant. Local TOML is
/// comparison only; never supplied to guest gameplay. This UI-facing DTO is
/// not a confirmation or a peer message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinRuleDifference {
    pub key: String,
    pub local: String,
    pub host: String,
}
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct JoinRuleReview {
    pub mode: Option<WorldMode>,
    pub head: Option<RuleRevisionHead>,
    pub profile_version: Option<u32>,
    pub eligible: bool,
    pub locks: Vec<LockReason>,
    pub differences: Vec<JoinRuleDifference>,
}
fn flatten(prefix: &str, value: &toml::Value, out: &mut BTreeMap<String, String>) {
    match value {
        toml::Value::Table(t) => {
            for (k, v) in t {
                flatten(
                    &if prefix.is_empty() {
                        k.clone()
                    } else {
                        format!("{prefix}.{k}")
                    },
                    v,
                    out,
                );
            }
        }
        toml::Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                flatten(&format!("{prefix}[{i}]"), v, out);
            }
        }
        v => {
            out.insert(prefix.into(), v.to_string());
        }
    }
}
impl JoinRuleReview {
    pub fn from_verified(
        local: &Balancing,
        host: &Balancing,
        mode: Option<&ModeRecord>,
    ) -> Result<Self, String> {
        let (mut a, mut b) = (BTreeMap::new(), BTreeMap::new());
        flatten(
            "",
            &toml::Value::try_from(local).map_err(|e| e.to_string())?,
            &mut a,
        );
        flatten(
            "",
            &toml::Value::try_from(host).map_err(|e| e.to_string())?,
            &mut b,
        );
        let keys = a
            .keys()
            .chain(b.keys())
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        let differences = keys
            .into_iter()
            .filter_map(|key| {
                let local = a.remove(&key);
                let host = b.remove(&key);
                (local != host).then(|| JoinRuleDifference {
                    key,
                    local: local.unwrap_or_else(|| "—".into()),
                    host: host.unwrap_or_else(|| "—".into()),
                })
            })
            .collect();
        Ok(Self {
            mode: mode.map(ModeRecord::mode),
            head: mode.map(ModeRecord::revision_head),
            profile_version: mode.map(|m| m.rules().profile_version()),
            eligible: mode.is_some_and(ModeRecord::prospectively_eligible),
            locks: mode
                .map(|m| m.locks().reasons().collect())
                .unwrap_or_default(),
            differences,
        })
    }
}

/// Interactive menu capability. CPU/headless transport clients explicitly
/// run without that UI and retain their existing automated acceptance path.
#[derive(Resource, Default)]
pub(crate) struct InteractiveJoinReview;
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub(crate) struct JoinOffer {
    pub token:u64,
    pub review:JoinRuleReview,
    pub seed:u64,
    pub generator:String,
    pub radius:String,
    pub comparison_available:bool,
}
#[derive(Resource)]
pub(crate) struct JoinAccepted(pub u64);
pub(crate) fn clear_join_offer(world:&mut World){world.remove_resource::<JoinOffer>();world.remove_resource::<JoinAccepted>();}
fn optional_diff<T:Serialize>(label:&str,local:Option<&T>,host:Option<&T>)->Result<Vec<JoinRuleDifference>,String>{
    let (mut a,mut b)=(BTreeMap::new(),BTreeMap::new());
    if let Some(v)=local{flatten(label,&toml::Value::try_from(v).map_err(|e|e.to_string())?,&mut a);}
    if let Some(v)=host{flatten(label,&toml::Value::try_from(v).map_err(|e|e.to_string())?,&mut b);}
    let keys=a.keys().chain(b.keys()).cloned().collect::<std::collections::BTreeSet<_>>();
    Ok(keys.into_iter().filter_map(|key|{
        let local=a.remove(&key);let host=b.remove(&key);
        (local!=host).then(||JoinRuleDifference{key,local:local.unwrap_or_else(||"—".into()),host:host.unwrap_or_else(||"—".into())})
    }).collect())
}
impl JoinOffer {
    pub(crate) fn new(token:u64,host:&Balancing,mode:&ModeRecord,volume:&WorldProfile,campaign:Option<&FrozenCampaignProfile>,expedition:Option<&ExpeditionSettings>)->Result<Self,String>{
        // Actual local disk profile is a *comparison* only. The already
        // validated remote offer stays the only gameplay source. An invalid
        // local comparison never makes a valid host profile inadmissible.
        let comparison=(||->Result<JoinRuleReview,String>{
            let local=Balancing::load_campaign_bundle(crate::balancing::PATH)?;
            let mut r=JoinRuleReview::from_verified(&local.values,host,Some(mode))?;
            r.differences.extend(optional_diff("eisschichten",local.strata.as_ref(),Some(&volume.strata))?);
            r.differences.extend(optional_diff("kampagne",local.campaign.as_ref(),campaign.map(|c|c.settings()))?);
            r.differences.extend(optional_diff("expedition",local.expedition.as_ref(),expedition)?);
            Ok(r)
        })();
        let available=comparison.is_ok();
        let review=match comparison {Ok(r)=>r,Err(_)=>JoinRuleReview::from_verified(host,host,Some(mode))?};
        Ok(Self{token,review,seed:volume.seed.0,generator:format!("{:?}",volume.strata.generator_version),radius:format!("{:.1} m",volume.radius_m),comparison_available:available})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{
            freeplay::{Edit, FreeplayDraft},
            strata::{ToolFamily, WorldSeed},
        },
        economy::ledger::Ledger,
        game::home_base::HomeBase,
        planet::{excavation::VolumeHit, grid::PlanetGrid},
        session::{
            LocalRoundPlan, ReplicateAppExt, SessionPlugin, SnapshotEpoch,
            mode::{ModePreview, WorldMode},
            types::{Cause, HitShape, SurfaceHit},
        },
        shop::Inventory,
        tools::thermal::ThermalHit,
        vehicles::fleet::Fleet,
    };
    fn draft() -> FreeplayDraft {
        let bundle=Balancing::parse_campaign_bundle(include_str!("../../assets/balancing.toml")).unwrap();
        let campaign=FrozenCampaignProfile::freeze(bundle.require_campaign().unwrap().clone()).unwrap();
        let mut values=bundle.values;values.welt.radius_m=100.;values.welt.hex_ziel_m2=50.;
        let profile=bundle.strata.as_ref().unwrap().freeze(WorldSeed(42),&values.welt).unwrap();
        FreeplayDraft::from_frozen_copy(&values,&profile,Some(&campaign)).unwrap()
    }
    fn app(d: &FreeplayDraft) -> App {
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
        .install(a.world_mut(), Role::Host)
        .unwrap();
        a.world_mut().run_schedule(StateTransition);
        a
    }
    fn tick(w: &mut World, hits: &[VolumeHit]) {
        w.resource_scope(|w, mut i: Mut<IceWorld>| {
            w.resource_scope(|w, mut l: Mut<Ledger>| {
                i.volume_mut()
                    .unwrap()
                    .process(
                        w.resource::<PlanetGrid>(),
                        w.resource::<Balancing>(),
                        &mut l,
                        hits,
                    )
                    .unwrap();
            })
        });
    }
    fn heat(w: &mut World) {
        let base = w.resource::<HomeBase>();
        let radius = w.resource::<PlanetGrid>().radius();
        let dir = crate::tools::use_tool::travel(base.anchor, base.forward, 24., radius);
        let thermal = ThermalHit {
            family: ToolFamily::Flame,
            energy_uj: 100_000,
        };
        tick(
            w,
            &[VolumeHit {
                surface: SurfaceHit {
                    cause: Cause::Player(PlayerId::HOST),
                    shape: HitShape::Disc {
                        center: dir,
                        radius_m: 0.2,
                    },
                    thermal: Some(thermal),
                    max_area_m2: None,
                },
                thermal,
            }],
        );
        assert!(w.resource::<IceWorld>().volume().unwrap().removed_m3() > 0.);
    }
    fn proposal(w: &World, price: f64) -> crate::menu::freeplay_rules::HostRuleProposal {
        crate::menu::freeplay_rules::prepare_future(
            w,
            &[Edit::number("werkzeuge.feuerzeug.preis", price)],
        )
        .unwrap()
        .confirm(w)
        .unwrap()
    }
    fn commit(w: &mut World, price: f64) -> RuleRevisionHead {
        let p = proposal(w, price);
        let rev = rules::queue_confirmed(w, &p).unwrap();
        rules::apply_confirmed(w);
        tick(w, &[]);
        let head = rules::revision_head(w).unwrap();
        assert_eq!(
            (head.revision, head.effective_tick, head.profile_hash),
            (rev.revision, rev.effective_tick, rev.new_profile_hash)
        );
        head
    }
    #[test]
    fn e161_real_volume_revision_stages_host_values_and_preserves_receipts_and_rejoin() {
        let d = draft();
        let mut h = app(&d);
        let mut g = app(&d);
        heat(h.world_mut());
        heat(g.world_mut());
        let old = h.world().resource::<ModeRecord>().clone();
        let old_head = old.revision_head();
        let original = d.freeze();
        let old_bytes = old.encode_snapshot().unwrap();
        let host_initial = h.world().resource::<Balancing>().clone();
        let ledger = postcard::to_stdvec(h.world().resource::<Ledger>()).unwrap();
        let removed = h
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .removed_m3();
        let vol = h
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .profile
            .clone();
        // Same frozen seed, independent local mode ID. Establish only the
        // previously validated host baseline as the actual receive path does.
        assert_ne!(g.world().resource::<ModeRecord>().id(), old.id());
        let restored = ModeRecord::restore_snapshot(
            &old_bytes,
            mode::active_rules(g.world()).unwrap(),
            crate::test_world::for_world(g.world()),
        )
        .unwrap();
        g.world_mut().insert_resource(restored);
        g.world_mut().insert_resource(Role::Guest);
        g.world_mut().insert_resource(LocalPlayer(PlayerId::GUEST));
        let mut b = Vec::new();
        assert_eq!(
            append_delta(h.world(), &mut b, None).unwrap(),
            Some(old_head)
        );
        assert!(b.is_empty());
        let p = proposal(h.world(), 2.);
        assert!(rules::queue_confirmed(g.world_mut(), &p).is_err());
        let rev = rules::queue_confirmed(h.world_mut(), &p).unwrap();
        assert_eq!(
            h.world().resource::<Balancing>().werkzeuge["feuerzeug"].preis,
            host_initial.werkzeuge["feuerzeug"].preis
        );
        assert!(rules::queue_confirmed(h.world_mut(), &p).is_err());
        rules::apply_confirmed(h.world_mut());
        assert!(
            append_delta(h.world(), &mut Vec::new(), Some(old_head)).is_err(),
            "not published before effective tick"
        );
        tick(h.world_mut(), &[]);
        let head = rules::revision_head(h.world()).unwrap();
        assert_eq!(head.revision, 1);
        assert_eq!(head.effective_tick, rev.effective_tick);
        assert_eq!(
            postcard::to_stdvec(h.world().resource::<Ledger>()).unwrap(),
            ledger
        );
        assert_eq!(
            h.world()
                .resource::<IceWorld>()
                .volume()
                .unwrap()
                .removed_m3(),
            removed
        );
        assert_eq!(
            h.world().resource::<IceWorld>().volume().unwrap().profile,
            vol
        );
        assert_eq!(h.world().resource::<ModeRecord>().id(), old.id());
        assert!(!h.world().resource::<ModeRecord>().prospectively_eligible());
        assert!(
            h.world()
                .resource::<ModeRecord>()
                .locks()
                .contains(LockReason::CustomRules)
        );
        let mode_bytes = h
            .world()
            .resource::<ModeRecord>()
            .encode_snapshot()
            .unwrap();
        let loaded = ModeRecord::restore_snapshot(
            &mode_bytes,
            mode::active_rules(h.world()).unwrap(),
            crate::test_world::for_world(h.world()),
        )
        .unwrap();
        assert_eq!(loaded, *h.world().resource::<ModeRecord>());
        assert_ne!(mode_bytes, old_bytes);
        assert!(
            loaded
                .restore_rejoin(
                    &old_bytes,
                    Rules {
                        seed: vol.seed,
                        balancing: &host_initial,
                        volume: Some(&vol),
                        campaign: original.campaign()
                    },
                    crate::test_world::for_world(h.world())
                )
                .is_err()
        );
        let mut blocks = Vec::new();
        assert_eq!(
            append_delta(h.world(), &mut blocks, Some(old_head)).unwrap(),
            Some(head)
        );
        assert_eq!(blocks.len(), 1);
        let mut bad = blocks.clone();
        bad[0].data.push(0);
        assert!(prepare_delta(g.world(), &mut bad, head.effective_tick).is_err());
        let mut dup = blocks.clone();
        dup.push(blocks[0].clone());
        assert!(prepare_delta(g.world(), &mut dup, head.effective_tick).is_err());
        assert!(prepare_delta(g.world(), &mut blocks.clone(), head.effective_tick - 1).is_err());
        let staged = prepare_delta(g.world(), &mut blocks, head.effective_tick)
            .unwrap()
            .unwrap();
        assert!(blocks.is_empty());
        assert_eq!(rules::revision_head(g.world()), Some(old_head));
        assert_eq!(staged.values().werkzeuge["feuerzeug"].preis, 2.);
        // Existing depth integrator installs the confirmed volume tick first;
        // this adapter test uses the real local empty process instead of wire.
        tick(g.world_mut(), &[]);
        install_delta(g.world_mut(), Some(staged));
        assert_eq!(rules::revision_head(g.world()), Some(head));
        assert!(
            rules::same_values(
                g.world().resource::<Balancing>(),
                h.world().resource::<Balancing>()
            )
            .unwrap()
        );
        let mut repeated = Vec::new();
        append_delta(h.world(), &mut repeated, Some(head)).unwrap();
        assert!(repeated[0].data.len() < 96);
        assert!(
            prepare_delta(g.world(), &mut repeated, head.effective_tick)
                .unwrap()
                .is_none()
        );
        assert!(prepare_delta(g.world(), &mut vec![], head.effective_tick).is_err());
        let old_at_guest = g.world().resource::<ModeRecord>().clone();
        commit(h.world_mut(), 3.);
        let end = commit(h.world_mut(), 2.); // missed edit+rollback: same actual balance, newer authority
        let new_mode = h.world().resource::<ModeRecord>();
        assert!(
            validate_rejoin(
                g.world(),
                &old_at_guest,
                new_mode,
                h.world().resource::<Balancing>(),
                &vol,
                original.campaign(),
                end.effective_tick
            )
            .is_ok()
        );
        assert!(same_round_rules(
            g.world(),
            Some(new_mode),
            h.world().resource::<Balancing>(),
            &vol,
            original.campaign(),
            end.effective_tick
        ));
        let preview = JoinRuleReview::from_verified(
            &host_initial,
            h.world().resource::<Balancing>(),
            Some(new_mode),
        )
        .unwrap();
        assert!(!preview.eligible);
        assert_eq!(preview.head, Some(end));
        assert!(
            preview
                .differences
                .iter()
                .any(|d| d.key == "werkzeuge.feuerzeug.preis")
        );
        // No rollback of persisted head to prior revision or foreign identity.
        assert!(
            validate_rejoin(
                h.world(),
                new_mode,
                &old_at_guest,
                g.world().resource::<Balancing>(),
                &vol,
                original.campaign(),
                end.effective_tick
            )
            .is_err()
        );
    }
    #[test]
    fn e161_confirmations_atomic_stale_cancel_and_immutable_rules() {
        let mut h = app(&draft());
        let old = h.world().resource::<ModeRecord>().clone();
        let values = postcard::to_stdvec(h.world().resource::<Balancing>()).unwrap();
        let mut forged = proposal(h.world(), 2.);
        forged.edits.push(Edit::number("welt.radius_m", 150.));
        assert!(rules::queue_confirmed(h.world_mut(), &forged).is_err());
        let p = proposal(h.world(), 2.);
        let preview = rules::queue_confirmed(h.world_mut(), &p).unwrap();
        let mut wrong = preview;
        wrong.revision += 1;
        assert!(!rules::cancel_queued(h.world_mut(), &wrong));
        assert!(rules::cancel_queued(h.world_mut(), &preview));
        rules::apply_confirmed(h.world_mut());
        assert_eq!(*h.world().resource::<ModeRecord>(), old);
        rules::queue_confirmed(h.world_mut(), &p).unwrap();
        h.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        rules::apply_confirmed(h.world_mut());
        assert_eq!(*h.world().resource::<ModeRecord>(), old);
        assert_eq!(
            postcard::to_stdvec(h.world().resource::<Balancing>()).unwrap(),
            values
        );
        assert!(rules::queue_confirmed(h.world_mut(), &p).is_err());
        // Official campaign at the same seed cannot acquire this revision or
        // its lock state. Build the actual compiled rules, not a local name.
        let official = FreeplayDraft::standard(WorldSeed(42)).unwrap().freeze();
        let f = Rules {
            seed: official.seed(),
            balancing: official.balancing(),
            volume: Some(official.volume()),
            campaign: official.campaign(),
        };
        let ctx = crate::test_world::for_world(h.world());
        let preview = ModePreview::inspect(WorldMode::Campaign, f, ctx).unwrap();
        let campaign = ModeRecord::create(&preview, f, ctx).unwrap();
        assert!(campaign.prospectively_eligible());
        assert_ne!(campaign.id(), old.id());
        assert!(
            campaign
                .restore_rejoin(
                    &old.encode_snapshot().unwrap(),
                    mode::active_rules(h.world()).unwrap(),
                    ctx
                )
                .is_err()
        );
    }
}
