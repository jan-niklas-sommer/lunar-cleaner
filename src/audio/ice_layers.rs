//! E110: confirmed volume-layer contact sound. A bounded transient describes
//! actual removed cells, never new mass. Guests accept only the matching new
//! authoritative receipt. No saved audio state, no replay after SnapshotEpoch.
use super::{
    events::AudioSet,
    mixer::{AudioRequests, Bus},
};
use crate::{
    balancing::strata::MaterialId,
    economy::volume::VolumeReceipt,
    game::home_base::HomeBase,
    planet::{
        biomes::Biome,
        excavation::MAX_VOLUME_CONTACT_SAMPLES,
        grid::PlanetGrid,
        ice::IceWorld,
        nature_view::NatureTints,
        regrowth::{GrowthKind, GrowthStage},
    },
    session::{
        GameState, LocalPlayer, Players, ReplicateAppExt, RoundSetup, SimSet, SnapshotEpoch,
        TICK_HZ, TickVolume, types::Cause,
    },
    vehicles::fleet::{Fleet, VehicleKind},
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// These are audiovisual presentation budgets, not heat, depth or economy
/// settings. Wind and per-cause crack cooldown are local ears only.
const HOLD_S: f64 = 0.24;
const MAX_CONTACT_LOOPS: usize = 5;
const MAX_CRACKS_PER_TICK: usize = 3;
pub const CONTACTS: usize = MAX_VOLUME_CONTACT_SAMPLES;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerContact {
    pub cause: Cause,
    pub material: MaterialId,
    pub position: DVec3,
    /// Real direct material removed by this cause/material in receipt tick.
    pub direct_m3: f64,
    /// Real direct amount in the strongest representative patch selection.
    pub patch_m3: f64,
}
/// Fixed maximum on wire. This is a transient replication resource, never
/// persisted. It accompanies the latest receipt when transport coalesces.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerContactFrame {
    pub seq: Option<u64>,
    pub contacts: [Option<LayerContact>; CONTACTS],
}
impl Default for LayerContactFrame {
    fn default() -> Self {
        Self {
            seq: None,
            contacts: [None; CONTACTS],
        }
    }
}

#[derive(Resource, Default, Debug)]
pub struct ConfirmedLayerEvents {
    pub seq: Option<u64>,
    pub contacts: Vec<LayerContact>,
}
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayerSet {
    Confirm,
    Feedback,
}

#[derive(Resource, Default)]
struct Cursor {
    epoch: Option<u64>,
    last: Option<u64>,
}
impl Cursor {
    fn baseline(&mut self, epoch: u64, seq: Option<u64>) {
        self.epoch = Some(epoch);
        self.last = seq;
    }
    fn accept(
        &mut self,
        epoch: u64,
        receipt: Option<&VolumeReceipt>,
        frame: &LayerContactFrame,
    ) -> Option<Vec<LayerContact>> {
        if self.epoch != Some(epoch) {
            // Snapshot includes transient frame; never play historical audio.
            self.baseline(epoch, frame.seq);
            return None;
        }
        let receipt = receipt?;
        if self.last.is_some_and(|seq| receipt.seq <= seq) {
            return None;
        }
        self.last = Some(receipt.seq);
        if frame.seq != Some(receipt.seq) {
            return None;
        }
        validated_contacts(receipt, frame)
    }
}

/// Strictly a subset of the direct receipt. Other participants can have a
/// larger total than the bounded presentation samples. Invalid or repeated
/// metadata is muted instead of causing phantom cracks.
fn validated_contacts(
    receipt: &VolumeReceipt,
    frame: &LayerContactFrame,
) -> Option<Vec<LayerContact>> {
    let mut total = [0.; 8];
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for c in frame.contacts.iter().flatten().copied() {
        if !c.position.is_finite()
            || c.position.length_squared() <= 0.
            || !c.direct_m3.is_finite()
            || c.direct_m3 <= 0.
            || !c.patch_m3.is_finite()
            || c.patch_m3 <= 0.
            || c.patch_m3 > c.direct_m3 * (1. + 1e-8)
            || !seen.insert((c.cause, c.material))
        {
            return None;
        }
        total[c.material.index()] += c.direct_m3;
        result.push(c);
    }
    for (i, t) in total.into_iter().enumerate() {
        let authorized = receipt.materials[i].direct_m3;
        if !authorized.is_finite() || authorized < 0. || t > authorized + 1e-10 + authorized * 1e-8
        {
            return None;
        }
    }
    Some(result)
}

fn publish(
    tick: Res<TickVolume>,
    ice: Res<IceWorld>,
    grid: Res<PlanetGrid>,
    mut frame: ResMut<LayerContactFrame>,
) {
    // SimSet::AfterThaw is host/solo only, after atomic volume/ledger commit.
    let (Some(receipt), Some(volume)) = (tick.receipt.as_ref(), ice.volume()) else {
        return;
    };
    let mut amounts = BTreeMap::<(Cause, MaterialId), f64>::new();
    for d in &tick.deltas {
        if d.cause == Cause::Dev {
            continue;
        }
        for m in MaterialId::ALL {
            let v = d.direct_m3(m);
            if v > 0. {
                *amounts.entry((d.cause, m)).or_default() += v;
            }
        }
    }
    let mut next = LayerContactFrame {
        seq: Some(receipt.seq),
        ..default()
    };
    for (i, s) in tick
        .contacts
        .iter()
        .filter(|s| s.cause != Cause::Dev)
        .take(CONTACTS)
        .enumerate()
    {
        let Some(&v) = amounts.get(&(s.cause, s.material)) else {
            continue;
        };
        let Some(radius) = volume.outer_radius(&grid, s.direction) else {
            continue;
        };
        next.contacts[i] = Some(LayerContact {
            cause: s.cause,
            material: s.material,
            position: s.direction * radius,
            direct_m3: v,
            patch_m3: s.patch_direct_m3,
        });
    }
    if validated_contacts(receipt, &next).is_none() {
        warn!("E110 Kontaktprobe stimmt nicht mit echter Materialquittung überein");
        next.contacts = [None; CONTACTS];
    }
    // Keep latest frame across ticks without receipts, so the existing
    // coalesced volume transfer carries the same seq as the latest receipt.
    if *frame != next {
        *frame = next;
    }
}

fn confirm(
    tick: Res<TickVolume>,
    ice: Res<IceWorld>,
    grid: Res<PlanetGrid>,
    epoch: Res<SnapshotEpoch>,
    frame: Res<LayerContactFrame>,
    mut cursor: ResMut<Cursor>,
    mut events: ResMut<ConfirmedLayerEvents>,
) {
    events.seq = None;
    events.contacts.clear();
    let Some(volume) = ice.volume() else {
        return;
    };
    let Some(contacts) = cursor.accept(epoch.0, tick.receipt.as_ref(), &frame) else {
        return;
    };
    // Verify the exact body-space support height after accepted state. One
    // missing/bad surface sample never falls back to the old reference radius.
    for c in contacts {
        let dir = c.position.normalize_or_zero();
        if let Some(radius) = volume.outer_radius(&grid, dir) {
            if (radius - c.position.length()).abs() < 0.05 {
                events.contacts.push(c);
            }
        }
    }
    events.seq = frame.seq;
    if std::env::var("EISPLANET_ICE_REVIEW").is_ok_and(|v| v == "1") && !events.contacts.is_empty()
    {
        println!(
            "ICE_LAYER_CONFIRM seq={} direct_contacts={}",
            frame.seq.unwrap_or(0),
            events.contacts.len()
        );
    }
}

fn cause_number(c: Cause) -> u64 {
    match c {
        Cause::Player(p) => p.0 as u64,
        Cause::Vehicle(v) => 0x10000_0000 | v.0 as u64,
        Cause::Robot(r) => 0x20000_0000 | r.0 as u64,
        Cause::Natural(id) => (1_u64 << 48) | (u64::from(id.region.0) << 8) | u64::from(id.slot),
        Cause::Dev => u64::MAX,
    }
}
fn key(c: Cause, m: MaterialId) -> String {
    format!("ice_layer/{}/{}", cause_number(c), m.key())
}
fn file(prefix: &str, m: MaterialId) -> String {
    format!("audio/ice_layers/{prefix}_{}.wav", m.key())
}
fn variant(c: Cause, m: MaterialId, seq: u64) -> usize {
    let mut z = seq ^ cause_number(c).rotate_left(21) ^ ((m.index() as u64) << 48);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) % 3) as usize
}
fn intensity(volume_per_s: f64) -> f32 {
    let v = volume_per_s.max(0.);
    (v / (v + 0.20)).sqrt().clamp(0., 1.) as f32
}
#[derive(Clone, Copy)]
struct Track {
    contact: LayerContact,
    at: f64,
}
#[derive(Clone, Copy, Debug)]
struct Crack {
    material: MaterialId,
    last_at: f64,
    accumulated: f64,
    seen_at: f64,
}
impl Crack {
    fn gate(previous: Option<Self>, material: MaterialId, amount: f64, now: f64) -> (Self, bool) {
        let threshold = match material {
            MaterialId::Snow => 0.012,
            MaterialId::Glacier => 0.026,
            MaterialId::Crystal => 0.007,
            _ => 0.018,
        };
        let prior = previous.filter(|p| now - p.seen_at <= 0.75);
        let mut state = prior.unwrap_or(Self {
            material,
            last_at: now - 1.,
            accumulated: 0.,
            seen_at: now,
        });
        let changed = state.material != material;
        if changed {
            state.accumulated = 0.;
        }
        state.material = material;
        state.seen_at = now;
        state.accumulated = (state.accumulated + amount).min(threshold * 3.);
        let delay = now - state.last_at;
        let due = delay >= 0.26
            && (changed || prior.is_none() || delay >= 0.58 && state.accumulated >= threshold);
        if due {
            state.last_at = now;
            state.accumulated = 0.;
        }
        (state, due)
    }
}
#[derive(Resource, Default)]
struct IceAudio {
    epoch: Option<u64>,
    tracks: BTreeMap<(Cause, MaterialId), Track>,
    cracks: BTreeMap<Cause, Crack>,
    loops: BTreeSet<String>,
    crack_window: f64,
    crack_window_count: usize,
}
fn reset_audio(state: &mut IceAudio, epoch: u64, req: &mut AudioRequests) {
    for k in &state.loops {
        req.stop(k.clone());
    }
    *state = IceAudio {
        epoch: Some(epoch),
        ..default()
    };
}
fn reactions(
    time: Res<Time<Real>>,
    events: Res<ConfirmedLayerEvents>,
    epoch: Res<SnapshotEpoch>,
    local: Res<LocalPlayer>,
    camera: Query<&Transform, With<MainCamera>>,
    origin: Res<WorldOrigin>,
    mut state: ResMut<IceAudio>,
    mut req: ResMut<AudioRequests>,
) {
    if state.epoch != Some(epoch.0) {
        reset_audio(&mut state, epoch.0, &mut req);
    }
    let Some(seq) = events.seq else {
        return;
    };
    let now = time.elapsed_secs_f64();
    let eye = camera
        .iter()
        .next()
        .map_or(origin.0, |t| origin.absolute(t.translation));
    let mut dominant = BTreeMap::<Cause, LayerContact>::new();
    for c in &events.contacts {
        state.tracks.insert(
            (c.cause, c.material),
            Track {
                contact: *c,
                at: now,
            },
        );
        dominant
            .entry(c.cause)
            .and_modify(|old| {
                if c.direct_m3 > old.direct_m3 {
                    *old = *c;
                }
            })
            .or_insert(*c);
    }
    let mut candidates = dominant.into_values().collect::<Vec<_>>();
    candidates.sort_by(|a, b| {
        let own = |c: &LayerContact| c.cause == Cause::Player(local.0);
        own(b)
            .cmp(&own(a))
            .then(
                a.position
                    .distance_squared(eye)
                    .total_cmp(&b.position.distance_squared(eye)),
            )
            .then(a.cause.cmp(&b.cause))
    });
    if now - state.crack_window >= 0.32 {
        state.crack_window = now;
        state.crack_window_count = 0;
    }
    let mut shots = 0;
    for c in candidates {
        let previous = state.cracks.get(&c.cause).copied();
        let (next, due) = Crack::gate(previous, c.material, c.direct_m3, now);
        state.cracks.insert(c.cause, next);
        if !due
            || shots >= MAX_CRACKS_PER_TICK
            || state.crack_window_count >= 2
            || c.position.distance(eye) > 65.
        {
            continue;
        }
        let v = variant(c.cause, c.material, seq);
        let gain = 0.32 + 0.43 * intensity(c.direct_m3 * TICK_HZ);
        req.critical_shot(
            format!("audio/ice_layers/break_{}_{v}.wav", c.material.key()),
            Bus::Tools,
            Some(c.position),
            gain,
            [0.96, 1.0, 1.045][v],
        );
        shots += 1;
        state.crack_window_count += 1;
        if std::env::var("EISPLANET_ICE_REVIEW").is_ok_and(|v| v == "1") {
            println!(
                "ICE_LAYER_BREAK seq={seq} material={} cause={:?}",
                c.material.key(),
                c.cause
            );
        }
    }
}
fn contact_loops(
    time: Res<Time<Real>>,
    epoch: Res<SnapshotEpoch>,
    ice: Res<IceWorld>,
    camera: Query<&Transform, With<MainCamera>>,
    origin: Res<WorldOrigin>,
    local: Res<LocalPlayer>,
    mut state: ResMut<IceAudio>,
    mut req: ResMut<AudioRequests>,
) {
    if state.epoch != Some(epoch.0) {
        reset_audio(&mut state, epoch.0, &mut req);
    }
    if ice.volume().is_none() {
        reset_audio(&mut state, epoch.0, &mut req);
        return;
    }
    let now = time.elapsed_secs_f64();
    state.tracks.retain(|_, t| now - t.at <= HOLD_S);
    state.cracks.retain(|_, t| now - t.seen_at <= 1.5);
    let eye = camera
        .iter()
        .next()
        .map_or(origin.0, |t| origin.absolute(t.translation));
    let mut tracks = state
        .tracks
        .values()
        .copied()
        .filter(|t| t.contact.position.distance(eye) < 70.)
        .collect::<Vec<_>>();
    tracks.sort_by(|a, b| {
        let own = |t: &Track| t.contact.cause == Cause::Player(local.0);
        own(b)
            .cmp(&own(a))
            .then(
                a.contact
                    .position
                    .distance_squared(eye)
                    .total_cmp(&b.contact.position.distance_squared(eye)),
            )
            .then(a.contact.material.cmp(&b.contact.material))
    });
    let mut live = BTreeSet::new();
    for t in tracks.into_iter().take(MAX_CONTACT_LOOPS) {
        let c = t.contact;
        let k = key(c.cause, c.material);
        let level = intensity(c.direct_m3 * TICK_HZ);
        let age = ((now - t.at) / HOLD_S).clamp(0., 1.) as f32;
        // A faint reported material texture beneath the existing tool/engine
        // sound; silence follows actual inactivity, not requested work.
        let gain = (0.12 + 0.32 * level) * (1. - age * age);
        req.confirmed_loop(
            k.clone(),
            file("contact", c.material),
            Bus::Tools,
            Some(c.position),
            gain,
            0.93 + 0.17 * level,
        );
        live.insert(k);
    }
    for old in state.loops.difference(&live) {
        req.stop(old.clone());
    }
    state.loops = live;
}

#[derive(Resource, Default)]
struct ForestAudio {
    epoch: Option<u64>,
    live: bool,
    next_call: f64,
    serial: u64,
    legacy_wind: bool,
}
/// E191 consumes exactly the existing E110 sampled released forest, not
/// generated candidates or a second per-frame terrain scan.
#[derive(Resource, Clone, Copy, Default)]
pub(super) struct ForestPresence {
    pub epoch: Option<u64>,
    pub anchor: Option<DVec3>,
    pub density: f32,
    pub distance_m: f32,
}
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ForestCollect;
fn forest(
    time: Res<Time<Real>>,
    epoch: Res<SnapshotEpoch>,
    ice: Res<IceWorld>,
    tints: Option<Res<NatureTints>>,
    camera: Query<&Transform, With<MainCamera>>,
    origin: Res<WorldOrigin>,
    players: Res<Players>,
    fleet: Res<Fleet>,
    local: Res<LocalPlayer>,
    mut state: ResMut<ForestAudio>,
    mut presence: ResMut<ForestPresence>,
    replacement: Option<Res<super::studio_ambience::StudioAmbienceOwnership>>,
    mut req: ResMut<AudioRequests>,
) {
    const WIND: &str = "ice_layer/forest_wind";
    if state.epoch != Some(epoch.0) {
        req.stop(WIND);
        *state = ForestAudio {
            epoch: Some(epoch.0),
            ..default()
        };
    }
    *presence = ForestPresence {
        epoch: Some(epoch.0),
        ..default()
    };
    let now = time.elapsed_secs_f64();
    let eye = camera
        .iter()
        .next()
        .map_or(origin.0, |t| origin.absolute(t.translation));
    // Forest audio exists only near *actually released* trees, never under
    // unopened ice or based solely on a climate guess.
    let mut trees = tints
        .as_deref()
        .filter(|_| ice.volume().is_some())
        .into_iter()
        .flat_map(|t| t.fields.values().flatten())
        .filter(|t| {
            t.kind == GrowthKind::Tree
                && t.stage == GrowthStage::Released
                && matches!(t.biome, Biome::Conifer | Biome::Fungal)
                && t.ground_pos.distance_squared(eye) < 90. * 90.
        })
        .collect::<Vec<_>>();
    trees.sort_by(|a, b| {
        a.ground_pos
            .distance_squared(eye)
            .total_cmp(&b.ground_pos.distance_squared(eye))
    });
    trees.truncate(12);
    if trees.len() < 3 {
        if state.legacy_wind {
            req.stop(WIND);
        }
        state.legacy_wind = false;
        state.live = false;
        state.next_call = 0.;
        return;
    }
    let p = players.get(local.0).filter(|p| p.connected);
    let enclosed = p
        .and_then(|p| p.vehicle)
        .and_then(|id| fleet.all.get(&id))
        .is_some_and(|v| v.kind != VehicleKind::Hovercraft);
    let position = trees.iter().map(|t| t.ground_pos).sum::<DVec3>() / trees.len() as f64;
    let density = (trees.len() as f32 / 12.).clamp(0., 1.);
    *presence = ForestPresence {
        epoch: Some(epoch.0),
        anchor: Some(position),
        density,
        distance_m: position.distance(eye) as f32,
    };
    if replacement.is_none() {
        let gain = (0.14 + 0.34 * density) * if enclosed { 0.25 } else { 1. };
        req.looping(
            WIND,
            "audio/ice_layers/forest_wind.wav",
            Bus::Ambience,
            Some(position),
            gain,
            1.,
        );
        state.legacy_wind = true;
    } else if state.legacy_wind {
        // Exactly one forest bed owner; E110's individual real woodland
        // calls below remain unchanged and retain their existing key/path.
        req.stop(WIND);
        state.legacy_wind = false;
    }
    if !state.live {
        state.live = true;
        state.next_call = now + 4. + density as f64 * 2.;
        if std::env::var("EISPLANET_ICE_REVIEW").is_ok_and(|v| v == "1") {
            println!("ICE_LAYER_FOREST released_trees={}", trees.len());
        }
    }
    // Irregular sparse calls on confirmed local woodland; no continuous
    // chorus, no acoustic event from an unopened or airborne forest.
    if now >= state.next_call
        && !enclosed
        && p.is_some_and(|p| p.motion.grounded && p.vehicle.is_none())
    {
        state.serial = state.serial.wrapping_add(1);
        let i = (state.serial.wrapping_mul(7) as usize) % trees.len();
        let n = (state.serial % 3) as usize;
        req.one_shot(
            format!("audio/ice_layers/forest_call_{n}.wav"),
            Bus::Ambience,
            Some(trees[i].ground_pos),
            0.38,
            1.,
        );
        state.next_call = now + 7. + (state.serial.wrapping_mul(13) % 9) as f64;
    }
}

/// Existing confirmed step event chooses the actual supporting material in
/// volume mode. A station slab or other higher support is not the ice under
/// it. None means old area mode: keep the previous step path.
pub(super) fn support_step(
    ice: &IceWorld,
    grid: &PlanetGrid,
    home: Option<&HomeBase>,
    position: DVec3,
) -> Option<String> {
    let volume = ice.volume()?;
    let dir = position.normalize_or_zero();
    let ground = || Some("audio/world/step_ground.wav".to_owned());
    let Ok(s) = volume.sample(grid, dir) else {
        return ground();
    };
    let foot = position.length() - grid.radius();
    let terrain = s.outer_radius_m - grid.radius();
    if let Some(platform) = home.and_then(|h| h.eligible_platform_floor(dir, dir, foot, terrain)) {
        if platform >= terrain && (foot - platform).abs() < 0.12 {
            return ground();
        }
    }
    if (foot - terrain).abs() > 0.12 {
        return ground();
    }
    s.material.map(|m| file("step", m)).or_else(ground)
}
pub struct IceLayerAudioPlugin;
impl Plugin for IceLayerAudioPlugin {
    fn build(&self, app: &mut App) {
        app.replicate_transient::<LayerContactFrame>("e110_kontakt")
            .init_resource::<Cursor>()
            .init_resource::<ConfirmedLayerEvents>()
            .init_resource::<IceAudio>()
            .init_resource::<ForestAudio>()
            .init_resource::<ForestPresence>()
            .configure_sets(
                FixedUpdate,
                (LayerSet::Confirm, LayerSet::Feedback)
                    .chain()
                    .in_set(SimSet::Output),
            )
            .add_systems(
                RoundSetup,
                |mut c: ResMut<Cursor>,
                 epoch: Res<SnapshotEpoch>,
                 mut e: ResMut<ConfirmedLayerEvents>| {
                    c.baseline(epoch.0, None);
                    *e = default();
                },
            )
            .add_systems(
                FixedUpdate,
                publish
                    .in_set(SimSet::AfterThaw)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                FixedUpdate,
                confirm
                    .in_set(LayerSet::Confirm)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                FixedUpdate,
                reactions
                    .in_set(LayerSet::Feedback)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                (contact_loops, forest.in_set(ForestCollect))
                    .in_set(AudioSet::Collect)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn contact(material: MaterialId, amount: f64) -> LayerContact {
        LayerContact {
            cause: Cause::Player(crate::session::types::PlayerId::HOST),
            material,
            position: DVec3::new(2000., 0., 0.),
            direct_m3: amount,
            patch_m3: amount,
        }
    }
    fn receipt(seq: u64, material: MaterialId, amount: f64) -> VolumeReceipt {
        let mut r = VolumeReceipt { seq, ..default() };
        r.materials[material.index()].direct_m3 = amount;
        r
    }
    #[test]
    fn exact_receipt_sequence_dedup_and_snapshot_silence() {
        let c = contact(MaterialId::Glacier, 0.012);
        let mut frame = LayerContactFrame {
            seq: Some(9),
            ..default()
        };
        frame.contacts[0] = Some(c);
        let r = receipt(9, c.material, 0.012);
        let mut cursor = Cursor::default();
        cursor.baseline(2, None);
        assert_eq!(cursor.accept(2, Some(&r), &frame), Some(vec![c]));
        assert!(cursor.accept(2, Some(&r), &frame).is_none());
        assert!(cursor.accept(3, None, &frame).is_none());
        assert!(cursor.accept(3, Some(&r), &frame).is_none());
        frame.seq = Some(10);
        assert!(cursor.accept(3, Some(&r), &frame).is_none());
        assert!(
            cursor
                .accept(3, Some(&receipt(10, c.material, 0.001)), &frame)
                .is_none()
        );
        frame.seq = Some(11);
        assert_eq!(
            cursor.accept(3, Some(&receipt(11, c.material, 0.012)), &frame),
            Some(vec![c])
        );
    }
    #[test]
    fn auto_only_or_inflated_metadata_cannot_crack() {
        let c = contact(MaterialId::Crystal, 0.01);
        let mut frame = LayerContactFrame {
            seq: Some(1),
            ..default()
        };
        frame.contacts[0] = Some(c);
        let mut r = receipt(1, c.material, 0.);
        r.materials[c.material.index()].auto_m3 = 0.01;
        assert!(validated_contacts(&r, &frame).is_none());
        let r = receipt(1, c.material, 0.02);
        frame.contacts[1] = Some(c);
        assert!(validated_contacts(&r, &frame).is_none());
    }
    #[test]
    fn continuous_thirty_hz_cannot_machinegun_cracks_and_transition_is_gated() {
        let mut track = None;
        let mut crack_count = 0;
        let mut first_crystal = None;
        for i in 0..180 {
            let now = i as f64 / TICK_HZ;
            let material = if i < 90 {
                MaterialId::Glacier
            } else {
                MaterialId::Crystal
            };
            let (next, due) = Crack::gate(track, material, 0.08, now);
            if due {
                crack_count += 1;
                if material == MaterialId::Crystal && first_crystal.is_none() {
                    first_crystal = Some(now);
                }
            }
            track = Some(next);
        }
        assert!(crack_count <= 12 && crack_count >= 8, "{crack_count}");
        assert!(first_crystal.unwrap() < 3.65);
    }
    #[test]
    fn actual_breath_volume_receipt_requests_one_material_cue_and_never_replays() {
        use crate::balancing::{Balancing, strata::WorldSeed};
        use crate::economy::ledger::Ledger;
        use crate::planet::{excavation::VolumeHit, patch::CELL_M, volume_round::VolumeRound};
        use crate::session::types::{HitShape, PlayerId, SurfaceHit};
        use crate::tools::{
            breath,
            thermal::{self, ToolEmission},
        };
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut settings = strata.unwrap();
        // Existing small volume-world test fixture: no station at this
        // physical radius, exact same production terrain/thermal/ledger API.
        values.welt.radius_m = 12.;
        values.welt.hex_ziel_m2 = 100.;
        settings.relief.start_korridor_radius_m = 1.;
        settings.relief.start_uebergang_m = 2.;
        let profile = settings.freeze(WorldSeed(44), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let ToolEmission::Pulse { hit: thermal, .. } =
            thermal::tool_emission(&values, &volume.profile, "atem").unwrap()
        else {
            panic!("production breath pulse")
        };
        let center = volume.relief.start_direction();
        let radius = breath::pulse_radius_m(&values.werkzeuge["atem"])
            + CELL_M * std::f64::consts::FRAC_1_SQRT_2;
        let hit = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center,
                    radius_m: radius,
                },
                max_area_m2: Some(breath::pulse_area_m2(&values.werkzeuge["atem"])),
                thermal: Some(thermal),
            },
            thermal,
        };
        let mut ledger = Ledger::default();
        let (report, receipt) = (0..12)
            .find_map(|_| {
                let (r, paid) = volume.process(&grid, &values, &mut ledger, &[hit]).unwrap();
                paid.map(|p| (r, p))
            })
            .expect("actual positive breath receipt");
        assert!(receipt.materials[MaterialId::Snow.index()].direct_m3 > 0.);
        assert!(!report.contacts.is_empty());
        for v in &report.contacts {
            assert!(
                v.patch_direct_m3 > 0.
                    && v.direction.distance(center) * grid.radius() <= radius + CELL_M
            );
        }
        let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        ice.install_volume(volume);
        let mut app = App::new();
        app.insert_resource(grid)
            .insert_resource(ice)
            .insert_resource(TickVolume {
                deltas: report.deltas,
                receipt: Some(receipt),
                contacts: report.contacts,
            })
            .insert_resource(Cursor {
                epoch: Some(0),
                last: None,
            })
            .init_resource::<SnapshotEpoch>()
            .init_resource::<LayerContactFrame>()
            .init_resource::<ConfirmedLayerEvents>()
            .init_resource::<IceAudio>()
            .init_resource::<Time<Real>>()
            .init_resource::<LocalPlayer>()
            .init_resource::<WorldOrigin>()
            .init_resource::<AudioRequests>()
            .add_systems(Update, (publish, confirm, reactions).chain());
        app.update();
        assert!(
            !app.world()
                .resource::<ConfirmedLayerEvents>()
                .contacts
                .is_empty()
        );
        let queued = app.world().resource::<AudioRequests>().queued();
        assert_eq!(queued, 1, "one actual confirmed player/cause cue");
        app.update();
        assert_eq!(app.world().resource::<AudioRequests>().queued(), queued);
        app.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        app.update();
        assert_eq!(app.world().resource::<AudioRequests>().queued(), queued);
    }
    #[test]
    fn supported_volume_step_is_actual_layer_and_platform_not_ice() {
        use crate::balancing::{Balancing, strata::WorldSeed};
        use crate::planet::volume_round::VolumeRound;
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut world = IceWorld::new(&grid, values.welt.abschluss_prozent);
        assert!(support_step(&world, &grid, Some(&home), home.anchor).is_none());
        let profile = strata.unwrap().freeze(WorldSeed(44), &values.welt).unwrap();
        world.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
        let dir = home.anchor.normalize();
        let actual = world.volume().unwrap().sample(&grid, dir).unwrap();
        assert_eq!(
            support_step(&world, &grid, None, dir * actual.outer_radius_m),
            actual.material.map(|m| file("step", m))
        );
        let deck = home.point(DVec3::new(0., home.spec.deck_height_m, 0.));
        assert_eq!(
            support_step(&world, &grid, Some(&home), deck),
            Some("audio/world/step_ground.wav".into())
        );
    }
    #[test]
    fn every_material_has_distinct_local_files() {
        for m in MaterialId::ALL {
            assert!(
                std::path::Path::new("assets")
                    .join(file("contact", m))
                    .is_file()
            );
            assert!(
                std::path::Path::new("assets")
                    .join(file("step", m))
                    .is_file()
            );
            for n in 0..3 {
                assert!(
                    std::path::Path::new("assets/audio/ice_layers")
                        .join(format!("break_{}_{n}.wav", m.key()))
                        .is_file()
                );
            }
        }
    }
}
