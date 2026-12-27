//! Begrenzte lokale Stimmen, überblendete Schleifen und Live-Regler.
//! Rendererkoordinaten folgen dem Floating Origin, Spielquellen bleiben f64.
use super::{
    events::{AudioEvents, AudioSet},
    pcm::PcmClip,
    virtualization::{Importance, VirtualVoices, horizon, resume_frame},
};
use crate::{
    preferences::Preferences,
    session::{GameState, RoundSetup, SnapshotEpoch},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    audio::{
        AddAudioSource, AudioPlayer, AudioSink, AudioSinkPlayback, PlaybackSettings,
        SpatialAudioSink, SpatialListener, SpatialScale, Volume,
    },
    math::DVec3,
    prelude::*,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bus {
    Ui,
    Tools,
    Machines,
    Ambience,
}
impl Bus {
    fn index(self) -> usize {
        match self {
            Self::Ui => 0,
            Self::Tools => 1,
            Self::Machines => 2,
            Self::Ambience => 3,
        }
    }
    // Summe maximal 0.94 linearer Pegel, unabhängig von Maschinenzahl.
    fn budget(self) -> f32 {
        [0.29, 0.28, 0.25, 0.12][self.index()]
    }
    fn capacity(self) -> usize {
        [6, 12, 16, 6][self.index()]
    }
    fn range(self) -> f64 {
        match self {
            Self::Ui => f64::INFINITY,
            Self::Tools => 70.,
            Self::Machines => 220.,
            Self::Ambience => 120.,
        }
    }
    fn spatial_scale(self) -> f32 {
        match self {
            Self::Ui => 0.12,
            Self::Tools => 0.14,
            Self::Machines => 0.045,
            Self::Ambience => 0.08,
        }
    }
}
/// Only the six actual local settings controls can request an audition.
/// Master and World are parent sliders, not extra mixer buses: their
/// representative UI/Ambience sample uses the same real gain hierarchy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewTarget {
    Master,
    Ui,
    World,
    Tools,
    Machines,
    Ambience,
}
impl PreviewTarget {
    pub const ALL: [Self; 6] = [
        Self::Master,
        Self::Ui,
        Self::World,
        Self::Tools,
        Self::Machines,
        Self::Ambience,
    ];
    pub fn sample(self) -> (&'static str, Bus) {
        match self {
            Self::Master | Self::Ui => ("audio/menu/activate.wav", Bus::Ui),
            Self::World | Self::Ambience => ("audio/world/wind.wav", Bus::Ambience),
            Self::Tools => ("audio/tools/feuerstock.wav", Bus::Tools),
            Self::Machines => ("audio/world/robot_small.wav", Bus::Machines),
        }
    }
    fn spec(self) -> Spec {
        let (path, bus) = self.sample();
        let mut spec = Spec::new(path.into(), bus, None, 0.7, 1.);
        spec.preview = Some(self);
        spec
    }
}
fn unit(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0., 1.) } else { 0. }
}
fn pitch(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.35, 3.8)
    } else {
        1.
    }
}
fn level(bus: Bus, p: Option<&Preferences>) -> f32 {
    let Some(p) = p else { return 1. };
    unit(p.master)
        * match bus {
            Bus::Ui => unit(p.ui),
            Bus::Tools => unit(p.world) * unit(p.tools),
            Bus::Machines => unit(p.world) * unit(p.machines),
            Bus::Ambience => unit(p.world) * unit(p.ambience),
        }
}
#[derive(Clone, Debug)]
struct Spec {
    path: String,
    bus: Bus,
    pos: Option<DVec3>,
    gain: f32,
    pitch: f32,
    drivetrain: bool,
    confirmed: bool,
    // Optional phase used only when a planned E180 loop is allocated or
    // returns after virtualization. Existing running voices never seek.
    resume_frame: Option<u32>,
    priority: u8,
    preview: Option<PreviewTarget>,
    importance: Importance,
    virtualized: bool,
    phase_seconds: f64,
    range_limit: Option<f64>,
}
impl Spec {
    fn new(path: String, bus: Bus, pos: Option<DVec3>, gain: f32, rate: f32) -> Self {
        Self {
            path,
            bus,
            pos: pos.filter(|p| p.is_finite()),
            gain: unit(gain),
            pitch: pitch(rate),
            drivetrain: false,
            confirmed: false,
            resume_frame: None,
            priority: 0,
            preview: None,
            importance: Importance::Ordinary,
            virtualized: false,
            phase_seconds: 0.,
            range_limit: None,
        }
    }
    fn ranking(&self, eye: DVec3) -> f32 {
        // Relative E180 ambience preference in the existing bus allocation;
        // zero for every existing source, never changes volume or budget.
        self.score(eye) * (1. + f32::from(self.priority) * 0.015)
    }
    fn score(&self, eye: DVec3) -> f32 {
        // Lokale, nicht räumliche Quellen sind vorrangig; entfernte Quellen
        // kosten außerhalb des Hörbereichs keine Stimme.
        let Some(pos) = self.pos else {
            return self.gain + 2. + if self.confirmed { 1.0 } else { 0. };
        };
        let distance = pos.distance(eye);
        if distance >= self.bus.range() {
            return 0.;
        }
        (self.gain + if self.confirmed { 0.75 } else { 0. })
            / (1. + (distance / 15.).powi(2) as f32)
    }
}
enum Request {
    Shot(Spec),
    Loop(String, Spec),
    Stop(String),
    Preview(PreviewTarget),
    CancelPreview,
    SettingsPreviewActive(bool),
}
/// Lokale Mixerbefehle. Pfade relativ zu assets/, Schlüssel pro Objekt/Schicht.
/// Loops in jedem Update auffrischen; fehlende Aktualisierung verblasst auch
/// ohne explizites Stop (z.B. nach Verbindungsabbruch).
#[derive(Resource, Default)]
pub struct AudioRequests(Vec<Request>, VirtualVoices);
impl AudioRequests {
    #[cfg(test)]
    pub(crate) fn queued(&self) -> usize {
        self.0.len()
    }
    #[cfg(test)]
    pub(crate) fn queued_preview_gate(&self) -> Option<bool> {
        self.0.iter().rev().find_map(|r| match r {
            Request::SettingsPreviewActive(active) => Some(*active),
            _ => None,
        })
    }
    pub fn one_shot(
        &mut self,
        path: impl Into<String>,
        bus: Bus,
        pos: Option<DVec3>,
        gain: f32,
        rate: f32,
    ) {
        self.0
            .push(Request::Shot(Spec::new(path.into(), bus, pos, gain, rate)));
    }
    /// E87: confirmed material impact / reserve warning. Such a short
    /// signal receives priority before ordinary clicks/long-running layers.
    pub fn critical_shot(
        &mut self,
        path: impl Into<String>,
        bus: Bus,
        pos: Option<DVec3>,
        gain: f32,
        rate: f32,
    ) {
        let mut spec = Spec::new(path.into(), bus, pos, gain, rate);
        spec.confirmed = true;
        self.0.push(Request::Shot(spec));
    }
    /// Confirmed melt texture is preferred over generic running burners.
    pub fn confirmed_loop(
        &mut self,
        key: impl Into<String>,
        path: impl Into<String>,
        bus: Bus,
        pos: Option<DVec3>,
        gain: f32,
        rate: f32,
    ) {
        let mut spec = Spec::new(path.into(), bus, pos, gain, rate);
        spec.confirmed = true;
        self.0.push(Request::Loop(key.into(), spec));
    }
    pub fn looping(
        &mut self,
        key: impl Into<String>,
        path: impl Into<String>,
        bus: Bus,
        pos: Option<DVec3>,
        gain: f32,
        rate: f32,
    ) {
        self.0.push(Request::Loop(
            key.into(),
            Spec::new(path.into(), bus, pos, gain, rate),
        ));
    }
    /// Machines keep a logical loop even at zero audible weight or beyond
    /// the mixer horizon. The real mixer alone owns playback allocation.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn virtual_loop(
        &mut self,
        key: impl Into<String>,
        path: impl Into<String>,
        bus: Bus,
        pos: Option<DVec3>,
        gain: f32,
        rate: f32,
        importance: Importance,
        drivetrain: bool,
        range_limit: Option<f64>,
    ) {
        let mut s = Spec::new(path.into(), bus, pos, gain, rate);
        s.importance = importance;
        if pos.is_some_and(|p| !p.is_finite()) {
            s.gain = 0.;
        }
        s.virtualized = true;
        s.drivetrain = drivetrain;
        s.range_limit = range_limit;
        self.0.push(Request::Loop(key.into(), s));
    }
    /// E86: E85 already interpolates physical RPM. A second long
    /// mixer lag would mask a 0.20 s shift pause. Still fade continuous
    /// RPM-band changes; only choose a shorter smooth response.
    pub fn drivetrain_loop(
        &mut self,
        key: impl Into<String>,
        path: impl Into<String>,
        pos: Option<DVec3>,
        gain: f32,
        rate: f32,
    ) {
        let mut spec = Spec::new(path.into(), Bus::Machines, pos, gain, rate);
        spec.drivetrain = true;
        self.0.push(Request::Loop(key.into(), spec));
    }
    pub(super) fn studio_ambience(&mut self, cue: crate::studio::ambience::AmbienceCue) {
        let canonical = cue.layer.def();
        if cue.clip.asset != canonical.asset
            || cue.clip.key != canonical.key
            || cue.clip.frames != canonical.frames
        {
            return;
        }
        let mut spec = Spec::new(
            canonical.asset.into(),
            Bus::Ambience,
            cue.absolute_position_m.map(DVec3::from_array),
            cue.gain,
            1.,
        );
        spec.resume_frame = Some(cue.resume_frame.min(canonical.frames - 1));
        spec.priority = canonical.priority;
        self.0.push(Request::Loop(canonical.key.into(), spec));
    }
    /// Only actual confirmed reserve-check requests trigger E180 ducking;
    /// no low-tank guess, duplicated warning clip or other bus changes.
    pub(super) fn reserve_warning_seconds(&self) -> f64 {
        self.0
            .iter()
            .filter_map(|r| match r {
                Request::Shot(s) if s.confirmed && s.bus == Bus::Ui => match s.path.as_str() {
                    "audio/world/motion_reserve.wav" => Some(0.20_f64),
                    "audio/world/motion_empty.wav" => Some(0.29_f64),
                    _ => None,
                },
                _ => None,
            })
            .fold(0., f64::max)
    }
    pub fn stop(&mut self, key: impl Into<String>) {
        self.0.push(Request::Stop(key.into()));
    }
    /// Explicit audition, never a generic world-shot bypass. Latest click
    /// replaces any prior audition even when its actual bus is muted.
    pub fn preview(&mut self, target: PreviewTarget) {
        self.0.push(Request::Preview(target));
    }
    pub fn cancel_preview(&mut self) {
        self.0.push(Request::CancelPreview);
    }
    /// Published once per Update by the actual local Settings modal owner,
    /// after all commands. Missing/closed heartbeat means fail closed.
    pub fn settings_preview_active(&mut self, active: bool) {
        self.0.push(Request::SettingsPreviewActive(active));
    }
}
#[derive(Resource, Default)]
struct ClipBank(HashMap<String, Option<Handle<PcmClip>>>);
impl ClipBank {
    fn get(&mut self, name: &str, assets: &mut Assets<PcmClip>) -> Option<Handle<PcmClip>> {
        if let Some(h) = self.0.get(name) {
            return h.clone();
        }
        let h = (|| {
            let studio_clip = crate::studio::ambience::LAYERS
                .into_iter()
                .map(|layer| layer.def())
                .find(|def| def.asset == name);
            if (!name.starts_with("audio/") && studio_clip.is_none())
                || name.contains("..")
                || !name.ends_with(".wav")
            {
                return None;
            }
            let b = std::fs::read(Path::new("assets").join(name)).ok()?;
            let clip = PcmClip::from_wav(&b)
                .map_err(|e| warn!("Audio {name}: {e}"))
                .ok()?;
            if let Some(def) = studio_clip
                && (clip.frames() != def.frames as usize
                    || clip.sample_rate_hz() != crate::studio::ambience::RATE_HZ)
            {
                warn!(
                    "Studio-Audio {}: PCM-Dauer/Samplerate stimmt nicht mit Manifest überein.",
                    name
                );
                return None;
            }
            Some(assets.add(clip))
        })();
        if h.is_none() {
            warn!("Klang fehlt oder ist unlesbar: {name}");
        }
        self.0.insert(name.into(), h.clone());
        h
    }
}
#[derive(Component)]
struct Voice {
    key: Option<String>,
    spec: Spec,
    looped: bool,
    gain: f32,
    rate: f32,
    last: f64,
    expires: f64,
    retire: bool,
}
#[derive(Resource, Default, Debug)]
pub struct AudioMeters {
    pub voices: [usize; 4],
    pub peak_budget: [f32; 4],
    /// Logical virtualizable machine layers (including selected real voices).
    pub logical_loops: usize,
    /// CPU time of the mixer planner itself, not the audio device callback.
    pub planner_us: u64,
}
const TTL: f64 = 0.28;
fn listener(
    mut commands: Commands,
    cams: Query<Entity, (With<MainCamera>, Without<SpatialListener>)>,
) {
    for e in &cams {
        commands.entity(e).insert(SpatialListener::new(0.3));
    }
}
fn warm(
    mut bank: ResMut<ClipBank>,
    mut assets: ResMut<Assets<PcmClip>>,
    studio: Option<Res<super::studio_ambience::StudioAmbienceOwnership>>,
) {
    if studio.is_some() {
        for layer in crate::studio::ambience::LAYERS {
            bank.get(layer.def().asset, &mut assets);
        }
    }
    for dir in ["menu", "tools", "world", "rewards", "engines/road"] {
        let path = Path::new("assets/audio").join(dir);
        if let Ok(files) = std::fs::read_dir(path) {
            for file in files.flatten() {
                if let Some(name) = file.file_name().to_str().filter(|n| n.ends_with(".wav")) {
                    bank.get(&format!("audio/{dir}/{name}"), &mut assets);
                }
            }
        }
    }
}

fn mix(
    mut commands: Commands,
    time: Res<Time<Real>>,
    origin: Res<WorldOrigin>,
    state: Res<State<GameState>>,
    prefix: Option<Res<Preferences>>,
    epoch: Option<Res<SnapshotEpoch>>,
    camera: Query<&Transform, With<MainCamera>>,
    mut requests: ResMut<AudioRequests>,
    mut bank: ResMut<ClipBank>,
    mut assets: ResMut<Assets<PcmClip>>,
    mut meter: ResMut<AudioMeters>,
    mut voices: Query<
        (
            Entity,
            &mut Voice,
            Option<&mut AbsolutePosition>,
            Option<&mut Transform>,
            Option<&mut AudioSink>,
            Option<&mut SpatialAudioSink>,
        ),
        Without<MainCamera>,
    >,
) {
    let planner_start = std::time::Instant::now();
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs().clamp(0., 0.1);
    let eye = camera
        .single()
        .map(|t| origin.absolute(t.translation))
        .unwrap_or(origin.0);
    let playing = *state.get() == GameState::Playing;
    let preferences = prefix.as_deref();
    let epoch = epoch.as_ref().map(|e| e.0);
    let epoch_changed = requests.1.epoch != epoch;
    if epoch_changed || !playing {
        requests.1.reset(epoch);
    }
    requests.1.begin();
    let mut desired = BTreeMap::<String, Spec>::new();
    let mut shots = Vec::new();
    let mut stops = BTreeSet::new();
    let mut logical = BTreeMap::<String, Spec>::new();
    let mut preview_open = false;
    let mut replace_preview = false;
    let mut audition = None;
    for req in requests.0.drain(..) {
        match req {
            Request::Shot(s) => {
                if (playing || s.bus == Bus::Ui)
                    && s.gain > 0.
                    && s.score(eye) > 0.
                    && level(s.bus, preferences) > 0.
                {
                    shots.push(s)
                }
            }
            Request::Loop(k, s) => {
                if playing && s.virtualized {
                    logical.insert(k, s);
                } else if (playing || s.bus == Bus::Ui)
                    && s.gain > 0.
                    && s.score(eye) > 0.
                    && (s.resume_frame.is_none() || level(s.bus, preferences) > 0.)
                {
                    desired.insert(k, s);
                }
            }
            Request::Stop(k) => {
                desired.remove(&k);
                logical.remove(&k);
                stops.insert(k);
            }
            Request::Preview(target) => {
                audition = Some(target);
                replace_preview = true;
            }
            Request::CancelPreview => {
                audition = None;
                replace_preview = true;
            }
            Request::SettingsPreviewActive(active) => {
                preview_open = active;
            }
        }
    }
    // A Stop queued before this frame's same-ID replacement does not erase
    // the replacement (notably a rejoin / snapshot-epoch handover).
    for k in &stops {
        if !logical.contains_key(k) {
            requests.1.forget(k);
        }
    }
    for (k, s) in logical.iter_mut() {
        let (phase, rate) = requests.1.observe(k, &s.path, now, s.pitch, s.drivetrain);
        s.phase_seconds = phase;
        s.pitch = rate;
        if let Some(pos) = s.pos {
            s.gain *= horizon(pos.distance(eye), s.range_limit.unwrap_or(s.bus.range()));
        }
        if s.gain > 0.005 && s.score(eye) > 0. && level(s.bus, preferences) > 0. {
            desired.insert(k.clone(), s.clone());
        }
    }
    requests.1.finish();
    let preview = audition
        .filter(|_| preview_open)
        .map(PreviewTarget::spec)
        .filter(|s| level(s.bus, preferences) > 0.);
    // Nur die lautesten angeforderten Schleifen pro Gruppe. Die anderen
    // werden gezielt ausgemischt und landen nicht im Audiothread.
    let incumbents: BTreeSet<_> = voices
        .iter()
        .filter_map(|(_, v, _, _, _, _)| {
            (!epoch_changed && !v.retire)
                .then(|| v.key.clone())
                .flatten()
        })
        .collect();
    let mut ranked: Vec<_> = desired
        .iter()
        .map(|(k, s)| {
            (
                s.confirmed,
                if s.bus == Bus::Tools && s.pos.is_none() && s.preview.is_none() {
                    Importance::Own
                } else {
                    s.importance
                },
                s.ranking(eye)
                    * if s.virtualized && incumbents.contains(k) {
                        1.15
                    } else {
                        1.
                    },
                k.clone(),
                s.bus,
            )
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.cmp(&a.1))
            .then(b.2.total_cmp(&a.2))
            .then(a.3.cmp(&b.3))
    });
    let mut allowed = [0usize; 4];
    for (_, _, _, k, bus) in ranked {
        let n = &mut allowed[bus.index()];
        // Zwei Plätze je Bus bleiben für kurze bestätigte Ereignisse reserviert.
        if *n >= bus.capacity().saturating_sub(2) {
            desired.remove(&k);
            stops.insert(k);
        } else {
            *n += 1;
        }
    }
    // Keep each bus independent. A fresh confirmed contact has space in its
    // own bus and momentarily softens ordinary voices, not the user's volume
    // or other buses. Continuous confirmed hiss gently outranks burners.
    let mut urgent = [false; 4];
    let mut confirmed_texture = [false; 4];
    for shot in shots.iter().filter(|s| s.confirmed) {
        urgent[shot.bus.index()] = true;
    }
    for spec in desired.values().filter(|s| s.confirmed) {
        confirmed_texture[spec.bus.index()] = true;
    }
    for (_, v, _, _, _, _) in &mut voices {
        if !(epoch_changed && v.spec.bus != Bus::Ui)
            && v.spec.confirmed
            && !v.looped
            && !v.retire
            && now < v.expires - 0.5
        {
            urgent[v.spec.bus.index()] = true;
        }
    }
    let mut sum = [0.0f32; 4];
    let mut count = [0usize; 4];
    for (entity, mut v, absolute, transform, sink, spatial) in &mut voices {
        let is_preview = v.spec.preview.is_some();
        let cancel_audition = is_preview
            && (!preview_open || replace_preview || level(v.spec.bus, preferences) <= 0.);
        if cancel_audition
            || (epoch_changed && v.spec.bus != Bus::Ui && !is_preview)
            || (!playing && v.spec.bus != Bus::Ui && !is_preview)
            || (!v.looped && now > v.expires)
        {
            if is_preview {
                if std::env::var_os("EISPLANET_E233_PREVIEW_REVIEW").is_some() {
                    info!(
                        "E233 preview retired target={:?} bus={:?} active={preview_open} replaced={replace_preview} level={:.6}",
                        v.spec.preview,
                        v.spec.bus,
                        level(v.spec.bus, preferences)
                    );
                }
                // No tail/overlap if replaced, muted, or modal lost. The
                // audio source is a regular nonspatial sink on that bus.
                if let Some(s) = sink {
                    s.stop();
                }
                if let Some(s) = spatial {
                    s.stop();
                }
            }
            commands.entity(entity).try_despawn();
            v.retire = true;
            v.gain = 0.;
            continue;
        }
        if let Some(key) = v.key.clone() {
            if let Some(s) = desired.get(&key) {
                if s.path == v.spec.path && s.pos.is_some() == v.spec.pos.is_some() {
                    let s = desired.remove(&key).unwrap();
                    v.spec = s;
                    v.last = now;
                    v.retire = false;
                } else {
                    v.key = None;
                    v.retire = true;
                }
            } else if let Some(s) = logical.get(&key)
                && v.spec.virtualized
                && s.path == v.spec.path
                && s.pos.is_some() == v.spec.pos.is_some()
            {
                // Out of the allocation but still this same machine. Its
                // phase and position continue while it fades. Allow a
                // quick return to un-retire this same sink before expiry.
                v.spec = s.clone();
                v.retire = true;
            } else if v.spec.virtualized || now - v.last > TTL || stops.contains(&key) {
                v.key = None;
                v.retire = true;
            }
        }
        let duck = if v.spec.confirmed {
            1.
        } else if urgent[v.spec.bus.index()] {
            0.54
        } else if v.looped && confirmed_texture[v.spec.bus.index()] {
            0.75
        } else {
            1.
        };
        let target = if v.retire { 0. } else { v.spec.gain * duck };
        let blend = 1.
            - (-dt
                * if v.spec.drivetrain {
                    if v.retire { 32. } else { 26. }
                } else if v.retire {
                    23.
                } else {
                    14.
                })
            .exp();
        v.gain += (target - v.gain) * blend;
        let rate = v.spec.pitch;
        if v.spec.virtualized {
            v.rate = rate; // logical clock already integrated/smoothed rate
        } else {
            v.rate +=
                (rate - v.rate) * (1. - (-dt * if v.spec.drivetrain { 34. } else { 11. }).exp());
        }
        if let (Some(pos), Some(mut abs), Some(mut tr)) = (v.spec.pos, absolute, transform) {
            abs.0 = pos;
            tr.translation = render_translation(pos, origin.0);
        }
        if v.retire && v.gain < 0.003 {
            commands.entity(entity).try_despawn();
            v.gain = 0.;
            continue;
        }
        sum[v.spec.bus.index()] += v.gain;
        count[v.spec.bus.index()] += 1;
    }
    if let Some(s) = preview {
        let i = s.bus.index();
        // An explicitly requested preview may replace the quietest ordinary
        // existing voice in its own saturated bus. Never evict a confirmed
        // signal or exceed the established per-bus hard capacity.
        if count[i] >= s.bus.capacity() {
            let victim = voices
                .iter()
                .filter(|(_, v, _, _, _, _)| {
                    v.spec.bus == s.bus
                        && v.spec.preview.is_none()
                        && !v.spec.confirmed
                        && v.spec.importance == Importance::Ordinary
                        && !v.retire
                })
                .min_by(|a, b| {
                    a.1.gain
                        .total_cmp(&b.1.gain)
                        .then(a.1.spec.score(eye).total_cmp(&b.1.spec.score(eye)))
                        .then(a.0.cmp(&b.0))
                })
                .map(|(e, _, _, _, _, _)| e);
            if let Some(victim) = victim
                && let Ok((_, mut v, _, _, sink, spatial)) = voices.get_mut(victim)
            {
                if let Some(sink) = sink {
                    sink.stop();
                }
                if let Some(spatial) = spatial {
                    spatial.stop();
                }
                count[i] = count[i].saturating_sub(1);
                sum[i] = (sum[i] - v.gain).max(0.);
                v.retire = true;
                v.key = None;
                v.gain = 0.;
                commands.entity(victim).try_despawn();
            }
        }
        // Confirmed cues still rank first. The local audition precedes
        // ordinary new shots but receives no alternate gain/budget.
        shots.push(s);
    }
    shots.sort_by(|a, b| {
        b.confirmed
            .cmp(&a.confirmed)
            .then(b.preview.is_some().cmp(&a.preview.is_some()))
            .then(b.score(eye).total_cmp(&a.score(eye)))
    });
    let mut new = Vec::new();
    for s in shots {
        let i = s.bus.index();
        if count[i] >= s.bus.capacity() {
            continue;
        }
        count[i] += 1;
        sum[i] += s.gain;
        new.push((None, s, false));
    }
    // Gealterte Quellen belegen bis zur kurzen Ausblendung weiterhin
    // ihren Platz. Danach kann der nächstgelegene Kandidat übernehmen.
    let mut fresh: Vec<_> = desired.into_iter().collect();
    fresh.sort_by(|a, b| {
        b.1.confirmed
            .cmp(&a.1.confirmed)
            .then(b.1.importance.cmp(&a.1.importance))
            .then(b.1.ranking(eye).total_cmp(&a.1.ranking(eye)))
    });
    for (key, s) in fresh {
        let i = s.bus.index();
        // A newly confirmed short hysteresis texture may take a remaining
        // reserved voice while a generic loop retires. Never exceed the
        // hard bus capacity; ordinary loops keep the two-shot reserve.
        let limit = if s.confirmed {
            s.bus.capacity()
        } else {
            s.bus.capacity().saturating_sub(2)
        };
        if count[i] >= limit {
            continue;
        }
        count[i] += 1;
        new.push((Some(key), s, true));
    }
    let gain =
        |bus: Bus, g: f32| bus.budget() * level(bus, preferences) * g / sum[bus.index()].max(1.);
    for (_, v, _, _, sink, spatial) in &mut voices {
        let volume = Volume::Linear(gain(v.spec.bus, v.gain));
        if let Some(mut sink) = sink {
            sink.set_volume(volume);
            sink.set_speed(v.rate)
        }
        if let Some(mut sink) = spatial {
            sink.set_volume(volume);
            sink.set_speed(v.rate)
        }
    }
    for (key, s, looped) in new {
        let Some(handle) = bank.get(&s.path, &mut assets) else {
            count[s.bus.index()] -= 1;
            continue;
        };
        let duration = assets.get(&handle).map_or(1., PcmClip::seconds).max(0.01);
        let handle = if looped {
            let frame = if s.virtualized {
                assets
                    .get(&handle)
                    .map(|clip| resume_frame(s.phase_seconds, clip.sample_rate_hz(), clip.frames()))
            } else {
                s.resume_frame
            };
            frame
                .filter(|frame| *frame > 0)
                .and_then(|frame| assets.get(&handle).map(|clip| clip.at_phase(frame)))
                .map_or(handle, |rotated| assets.add(rotated))
        } else {
            handle
        };
        let initial = if looped {
            0.
        } else {
            s.gain
                * if !s.confirmed && urgent[s.bus.index()] {
                    0.54
                } else {
                    1.
                }
        };
        let settings = (if looped {
            PlaybackSettings::LOOP
        } else {
            PlaybackSettings::DESPAWN
        })
        .with_volume(Volume::Linear(gain(s.bus, initial)))
        .with_speed(s.pitch)
        .with_spatial(s.pos.is_some())
        .with_spatial_scale(SpatialScale::new(s.bus.spatial_scale()));
        if let Some(target) = s.preview
            && std::env::var_os("EISPLANET_E233_PREVIEW_REVIEW").is_some()
        {
            info!(
                "E233 preview allocated target={target:?} bus={:?} path={} gain={:.6} duration_s={duration:.4} spatial=false playing={playing}",
                s.bus,
                s.path,
                gain(s.bus, initial)
            );
        }
        let mut entity = commands.spawn((
            Name::new(if let Some(target) = s.preview {
                format!("Settings Preview {target:?}")
            } else {
                format!("Audio {}", s.path)
            }),
            AudioPlayer(handle),
            settings,
            Voice {
                key,
                spec: s.clone(),
                looped,
                gain: initial,
                rate: s.pitch,
                last: now,
                expires: now + (duration / s.pitch) as f64 + 0.5,
                retire: false,
            },
        ));
        if let Some(pos) = s.pos {
            entity.insert((
                AbsolutePosition(pos),
                Transform::from_translation(render_translation(pos, origin.0)),
            ));
        }
    }
    meter.logical_loops = requests.1.len();
    meter.planner_us = planner_start
        .elapsed()
        .as_micros()
        .min(u128::from(u64::MAX)) as u64;
    meter.voices = count;
    meter.peak_budget = std::array::from_fn(|i| sum[i].min(1.) * [0.29, 0.28, 0.25, 0.12][i]);
}
fn clear_world(
    mut commands: Commands,
    voices: Query<(Entity, &Voice)>,
    mut requests: ResMut<AudioRequests>,
    mut events: ResMut<AudioEvents>,
) {
    for (e, v) in &voices {
        if v.spec.bus != Bus::Ui || v.spec.preview.is_some() {
            commands.entity(e).try_despawn();
        }
    }
    requests.1.reset(None);
    requests
        .0
        .retain(|r| matches!(r,Request::Shot(s) if s.bus==Bus::Ui));
    events
        .0
        .retain(|e| matches!(e, super::events::AudioEvent::Ui(_)));
}
pub struct MixerPlugin;
impl Plugin for MixerPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<PcmClip>()
            .init_resource::<AudioRequests>()
            .init_resource::<ClipBank>()
            .init_resource::<AudioMeters>()
            .add_systems(Startup, warm)
            .add_systems(Update, (listener, mix).chain().in_set(AudioSet::Mix))
            .add_systems(OnExit(GameState::Playing), clear_world)
            .add_systems(RoundSetup, clear_world);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn studio_ambience_uses_exact_four_allowlisted_full_phase_assets() {
        let mut assets = Assets::<PcmClip>::default();
        let mut bank = ClipBank::default();
        for layer in crate::studio::ambience::LAYERS {
            let def = layer.def();
            let handle = bank
                .get(def.asset, &mut assets)
                .expect("bundled studio PCM");
            let clip = assets.get(&handle).unwrap();
            assert_eq!(clip.frames(), def.frames as usize);
            assert_eq!(clip.at_phase(def.frames - 1).seconds(), clip.seconds());
        }
        assert!(
            bank.get("studio/ambience/../ambience/ice_wind.wav", &mut assets)
                .is_none()
        );
        assert!(
            bank.get("studio/ambience/not_allowed.wav", &mut assets)
                .is_none()
        );
        let mut req = AudioRequests::default();
        let layer = crate::studio::ambience::Layer::Forest;
        let def = layer.def();
        req.studio_ambience(crate::studio::ambience::AmbienceCue {
            layer,
            clip: def,
            gain: 0.6,
            absolute_position_m: Some([1., 2., 3.]),
            resume_frame: 900,
        });
        let Request::Loop(key, spec) = &req.0[0] else {
            panic!("planned loop")
        };
        assert_eq!(key, def.key);
        assert_eq!(spec.resume_frame, Some(900));
        assert_eq!(spec.bus, Bus::Ambience);
        assert_eq!(spec.priority, def.priority);
        req.critical_shot("audio/world/motion_reserve.wav", Bus::Ui, None, 1., 1.);
        assert_eq!(req.reserve_warning_seconds(), 0.20);
    }

    #[test]
    fn getrennte_busse_und_harte_pegelreserve() {
        let peak: f32 = [Bus::Ui, Bus::Tools, Bus::Machines, Bus::Ambience]
            .into_iter()
            .map(Bus::budget)
            .sum();
        assert!(peak < 1.0);
        let local = Spec::new("audio/a.wav".into(), Bus::Machines, None, 0.6, 1.);
        let near = Spec::new(
            "audio/a.wav".into(),
            Bus::Machines,
            Some(DVec3::new(10., 0., 0.)),
            0.6,
            1.,
        );
        let far = Spec::new(
            "audio/a.wav".into(),
            Bus::Machines,
            Some(DVec3::new(250., 0., 0.)),
            0.9,
            1.,
        );
        assert!(local.score(DVec3::ZERO) > near.score(DVec3::ZERO));
        assert_eq!(far.score(DVec3::ZERO), 0.);
        assert_eq!(pitch(f32::NAN), 1.);
        let mut p = Preferences::default();
        p.master = 1.;
        p.world = 1.;
        p.tools = 1.;
        p.ui = 0.;
        assert_eq!(level(Bus::Ui, Some(&p)), 0.);
        assert_eq!(level(Bus::Tools, Some(&p)), 1.);
        p.machines = 0.;
        assert_eq!(level(Bus::Machines, Some(&p)), 0.);
        assert_eq!(level(Bus::Tools, Some(&p)), 1.);
    }
}

#[cfg(test)]
mod planner_tests {
    use super::*;
    use std::time::{Duration, Instant};
    fn tick(app: &mut App) {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs_f64(1. / 30.));
        app.world_mut().run_schedule(Update);
    }
    fn preview_fixture(game: GameState) -> App {
        let mut app = App::new();
        app.insert_resource(State::new(game))
            .init_resource::<WorldOrigin>()
            .init_resource::<Time<Real>>()
            .init_resource::<Preferences>()
            .init_resource::<Assets<PcmClip>>()
            .init_resource::<ClipBank>()
            .init_resource::<AudioRequests>()
            .init_resource::<AudioMeters>()
            .init_resource::<AudioEvents>()
            .add_systems(Update, mix.in_set(AudioSet::Mix));
        app
    }
    fn request_preview(app: &mut App, target: PreviewTarget) {
        let mut r = app.world_mut().resource_mut::<AudioRequests>();
        r.preview(target);
        r.settings_preview_active(true);
    }
    fn previews(app: &mut App) -> Vec<(Entity, PreviewTarget, Bus)> {
        let mut q = app.world_mut().query::<(Entity, &Voice)>();
        q.iter(app.world())
            .filter_map(|(e, v)| v.spec.preview.map(|t| (e, t, v.spec.bus)))
            .collect()
    }
    fn voice_count(app: &mut App) -> usize {
        let mut q = app.world_mut().query::<&Voice>();
        q.iter(app.world()).count()
    }
    #[test]
    fn e233_all_six_actual_previews_use_real_bus_pcm_gain_in_main_and_pause() {
        for game in [GameState::Menu, GameState::Playing] {
            let mut app = preview_fixture(game);
            {
                let mut p = app.world_mut().resource_mut::<Preferences>();
                p.master = 0.65;
                p.ui = 0.46;
                p.world = 0.56;
                p.tools = 0.37;
                p.machines = 0.58;
                p.ambience = 0.77;
            }
            for target in PreviewTarget::ALL {
                request_preview(&mut app, target);
                if game == GameState::Menu {
                    let mut r = app.world_mut().resource_mut::<AudioRequests>();
                    // Explicit preview does not legalize ordinary non-UI
                    // one-shots OR loops in the main menu.
                    r.one_shot("audio/tools/feuerstock.wav", Bus::Tools, None, 1., 1.);
                    r.critical_shot("audio/world/robot_small.wav", Bus::Machines, None, 1., 1.);
                    r.looping(
                        "world-wind",
                        "audio/world/wind.wav",
                        Bus::Ambience,
                        None,
                        1.,
                        1.,
                    );
                }
                tick(&mut app);
                let found = previews(&mut app);
                let (path, bus) = target.sample();
                assert_eq!(found.len(), 1);
                assert_eq!((found[0].1, found[0].2), (target, bus));
                assert_eq!(voice_count(&mut app), 1);
                let e = found[0].0;
                let world = app.world();
                let voice = world.get::<Voice>(e).unwrap();
                assert_eq!(voice.spec.path, path);
                assert!(!voice.looped && !voice.spec.confirmed && voice.spec.pos.is_none());
                let settings = world.get::<PlaybackSettings>(e).unwrap();
                assert!(!settings.spatial);
                assert!(matches!(settings.mode, bevy::audio::PlaybackMode::Despawn));
                let expected =
                    0.7 * bus.budget() * level(bus, Some(world.resource::<Preferences>()));
                assert!(expected > 0.);
                assert!((settings.volume.to_linear() - expected).abs() < 1e-6);
                let player = world.get::<AudioPlayer<PcmClip>>(e).unwrap();
                assert!(
                    world
                        .resource::<Assets<PcmClip>>()
                        .get(&player.0)
                        .unwrap()
                        .seconds()
                        > 0.
                );
            }
            // Only the requested existing settings sample was allocated
            // in each iteration, and normal UI clicks still work separately.
            app.world_mut().resource_mut::<AudioRequests>().one_shot(
                "audio/menu/activate.wav",
                Bus::Ui,
                None,
                0.6,
                1.,
            );
            tick(&mut app); // no Settings heartbeat: old audition retires
            assert!(previews(&mut app).is_empty());
            assert_eq!(voice_count(&mut app), 1);
            assert_eq!(app.world().resource::<AudioMeters>().voices, [1, 0, 0, 0]);
        }
    }

    fn mute_target(p: &mut Preferences, target: PreviewTarget) {
        match target {
            PreviewTarget::Master => p.master = 0.,
            PreviewTarget::Ui => p.ui = 0.,
            PreviewTarget::World => p.world = 0.,
            PreviewTarget::Tools => p.tools = 0.,
            PreviewTarget::Machines => p.machines = 0.,
            PreviewTarget::Ambience => p.ambience = 0.,
        }
    }
    #[test]
    fn e233_every_selected_muted_slider_is_silent_and_does_not_replay() {
        for game in [GameState::Menu, GameState::Playing] {
            for target in PreviewTarget::ALL {
                let mut app = preview_fixture(game);
                mute_target(&mut app.world_mut().resource_mut::<Preferences>(), target);
                request_preview(&mut app, target);
                tick(&mut app);
                assert_eq!(voice_count(&mut app), 0);
                assert_eq!(app.world().resource::<AudioMeters>().voices, [0; 4]);
                *app.world_mut().resource_mut::<Preferences>() = Preferences::default();
                app.world_mut()
                    .resource_mut::<AudioRequests>()
                    .settings_preview_active(true);
                tick(&mut app);
                assert_eq!(voice_count(&mut app), 0); // no muted request replay
            }
        }
        // Real parent bus mute also applies to the child's selected sample.
        let mut app = preview_fixture(GameState::Menu);
        app.world_mut().resource_mut::<Preferences>().world = 0.;
        request_preview(&mut app, PreviewTarget::Tools);
        tick(&mut app);
        assert!(previews(&mut app).is_empty());
    }
    #[test]
    fn e233_preview_replacement_modal_cancel_and_live_mute_are_exclusive() {
        let mut app = preview_fixture(GameState::Menu);
        app.world_mut()
            .resource_mut::<AudioRequests>()
            .preview(PreviewTarget::Tools);
        tick(&mut app); // no real modal heartbeat
        assert!(previews(&mut app).is_empty());
        {
            let mut r = app.world_mut().resource_mut::<AudioRequests>();
            r.preview(PreviewTarget::Tools);
            r.preview(PreviewTarget::Machines); // latest only
            r.settings_preview_active(true);
        }
        tick(&mut app);
        let first = previews(&mut app);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].1, PreviewTarget::Machines);
        app.world_mut()
            .resource_mut::<AudioRequests>()
            .settings_preview_active(true);
        tick(&mut app);
        assert_eq!(previews(&mut app), first); // no per-frame restart
        request_preview(&mut app, PreviewTarget::Tools);
        tick(&mut app);
        let second = previews(&mut app);
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].1, PreviewTarget::Tools);
        assert_ne!(second[0].0, first[0].0);
        assert!(app.world().get_entity(first[0].0).is_err());
        app.world_mut().resource_mut::<Preferences>().tools = 0.;
        app.world_mut()
            .resource_mut::<AudioRequests>()
            .settings_preview_active(true);
        tick(&mut app); // live mute stops, not silent running/replayed
        assert_eq!(voice_count(&mut app), 0);
        app.world_mut().resource_mut::<Preferences>().tools = 1.;
        app.world_mut()
            .resource_mut::<AudioRequests>()
            .settings_preview_active(true);
        tick(&mut app);
        assert_eq!(voice_count(&mut app), 0);
        request_preview(&mut app, PreviewTarget::Ui);
        tick(&mut app);
        assert_eq!(previews(&mut app).len(), 1);
        {
            let mut r = app.world_mut().resource_mut::<AudioRequests>();
            r.preview(PreviewTarget::Machines);
            r.cancel_preview(); // close/reopen before mixer saw click
            r.settings_preview_active(true);
        }
        tick(&mut app);
        assert_eq!(voice_count(&mut app), 0);
        {
            let mut r = app.world_mut().resource_mut::<AudioRequests>();
            r.preview(PreviewTarget::Machines);
            r.settings_preview_active(false); // leave same frame
        }
        tick(&mut app);
        assert_eq!(voice_count(&mut app), 0);
        request_preview(&mut app, PreviewTarget::Machines);
        tick(&mut app);
        assert_eq!(previews(&mut app).len(), 1);
        tick(&mut app); // gate publisher lost
        assert_eq!(voice_count(&mut app), 0);
    }
    #[test]
    fn e233_saturated_pause_preview_keeps_bus_capacity_and_confirmed_warning() {
        let mut app = preview_fixture(GameState::Playing);
        {
            let mut r = app.world_mut().resource_mut::<AudioRequests>();
            for _ in 0..Bus::Tools.capacity() - 1 {
                r.one_shot("audio/tools/feuerstock.wav", Bus::Tools, None, 0.6, 1.);
            }
            r.critical_shot("audio/tools/impact_lava.wav", Bus::Tools, None, 0.9, 1.);
        }
        tick(&mut app);
        assert_eq!(
            app.world().resource::<AudioMeters>().voices[Bus::Tools.index()],
            Bus::Tools.capacity()
        );
        request_preview(&mut app, PreviewTarget::Tools);
        tick(&mut app);
        assert_eq!(previews(&mut app).len(), 1);
        assert_eq!(
            app.world().resource::<AudioMeters>().voices[Bus::Tools.index()],
            Bus::Tools.capacity()
        );
        let mut q = app.world_mut().query::<&Voice>();
        assert!(
            q.iter(app.world())
                .any(|v| v.spec.confirmed && v.spec.bus == Bus::Tools)
        );
        assert!(
            app.world()
                .resource::<AudioMeters>()
                .peak_budget
                .iter()
                .sum::<f32>()
                < 1.
        );
    }

    #[test]
    fn e87_bestaetigter_treffer_und_warnung_bleiben_im_vollen_mix() {
        let mut app = App::new();
        app.insert_resource(State::new(GameState::Playing))
            .init_resource::<WorldOrigin>()
            .init_resource::<Time<Real>>()
            .init_resource::<Preferences>()
            .init_resource::<Assets<PcmClip>>()
            .init_resource::<ClipBank>()
            .init_resource::<AudioRequests>()
            .init_resource::<AudioMeters>()
            .add_systems(Update, mix.in_set(AudioSet::Mix));
        let fill = |a: &mut App| {
            let mut r = a.world_mut().resource_mut::<AudioRequests>();
            for i in 0..16 {
                r.looping(
                    format!("burner/{i}"),
                    "audio/world/burner.wav",
                    Bus::Tools,
                    Some(DVec3::new(i as f64, 0., 0.)),
                    0.85,
                    1.,
                );
            }
            r.looping(
                "motor",
                "audio/engines/road/g_klasse_idle_cabin.wav",
                Bus::Machines,
                None,
                0.8,
                1.,
            );
            r.looping(
                "wind",
                "audio/world/motion_wind.wav",
                Bus::Ambience,
                None,
                0.4,
                1.,
            );
        };
        for _ in 0..20 {
            fill(&mut app);
            tick(&mut app);
        }
        let before = app
            .world_mut()
            .query::<&Voice>()
            .iter(app.world())
            .filter(|v| v.looped && v.spec.bus == Bus::Tools)
            .map(|v| v.gain)
            .sum::<f32>();
        fill(&mut app);
        {
            let mut r = app.world_mut().resource_mut::<AudioRequests>();
            r.confirmed_loop(
                "confirmed/ice",
                "audio/tools/ice_hiss.wav",
                Bus::Tools,
                Some(DVec3::ZERO),
                0.7,
                1.,
            );
            r.critical_shot(
                "audio/tools/impact_lava.wav",
                Bus::Tools,
                Some(DVec3::ZERO),
                0.85,
                1.,
            );
            r.critical_shot("audio/world/motion_empty.wav", Bus::Ui, None, 0.93, 1.);
        }
        tick(&mut app);
        let after = app
            .world_mut()
            .query::<&Voice>()
            .iter(app.world())
            .filter(|v| v.looped && v.spec.bus == Bus::Tools && !v.spec.confirmed)
            .map(|v| v.gain)
            .sum::<f32>();
        assert!(after < before * 0.9);
        let mut q = app.world_mut().query::<&Voice>();
        assert!(
            q.iter(app.world())
                .any(|v| v.spec.confirmed && !v.looped && v.spec.bus == Bus::Tools)
        );
        assert!(
            q.iter(app.world())
                .any(|v| v.spec.confirmed && !v.looped && v.spec.bus == Bus::Ui)
        );
        assert!(
            q.iter(app.world())
                .any(|v| v.spec.confirmed && v.looped && v.spec.bus == Bus::Tools)
        );
        let m = app.world().resource::<AudioMeters>();
        assert_eq!(m.voices[Bus::Machines.index()], 1);
        assert!(m.peak_budget.iter().sum::<f32>() < 1.);
    }
    #[test]
    fn e118_virtual_fleet_pcm_phase_and_protected_slots() {
        use bevy::audio::Decodable;
        let mut app = preview_fixture(GameState::Playing);
        app.world_mut().insert_resource(SnapshotEpoch(1));
        let path = "audio/world/robot_small.wav";
        let emit = |app: &mut App, moved: bool| {
            let mut r = app.world_mut().resource_mut::<AudioRequests>();
            for i in 0..192 {
                r.virtual_loop(
                    format!("robot/{i}"),
                    path,
                    Bus::Machines,
                    Some(DVec3::new(i as f64 * 1.1, 0., 0.)),
                    0.80,
                    1.25,
                    Importance::Ordinary,
                    false,
                    None,
                );
            }
            r.virtual_loop(
                "own",
                path,
                Bus::Machines,
                None,
                0.10,
                1.,
                Importance::Own,
                false,
                None,
            );
            r.virtual_loop(
                "partner",
                path,
                Bus::Machines,
                Some(DVec3::new(72., 0., 0.)),
                0.12,
                1.,
                Importance::Partner,
                false,
                None,
            );
            if moved {
                r.critical_shot("audio/world/motion_reserve.wav", Bus::Ui, None, 0.93, 1.);
            }
        };
        let mut cpu = Vec::new();
        for n in 0..40 {
            emit(&mut app, n == 12);
            tick(&mut app);
            let m = app.world().resource::<AudioMeters>();
            assert_eq!(m.logical_loops, 194);
            assert!(m.voices[Bus::Machines.index()] <= Bus::Machines.capacity());
            assert!(m.peak_budget.iter().sum::<f32>() < 1.);
            if n == 12 {
                assert!(m.voices[Bus::Ui.index()] > 0);
            }
            cpu.push(m.planner_us);
        }
        let mut q = app.world_mut().query::<(Entity, &Voice)>();
        let at_start = q
            .iter(app.world())
            .find(|(_, v)| v.key.as_deref() == Some("robot/0"))
            .unwrap()
            .0;
        assert!(
            q.iter(app.world())
                .any(|(_, v)| v.key.as_deref() == Some("own"))
        );
        assert!(
            q.iter(app.world())
                .any(|(_, v)| v.key.as_deref() == Some("partner"))
        );
        let before = q
            .iter(app.world())
            .find(|(e, _)| *e == at_start)
            .unwrap()
            .1
            .gain;
        assert!(before > 0.1);
        // Brief virtual trip: the old sink retires softly, and can be
        // reinstated while it still exists (no duplicate emitter).
        app.world_mut().resource_mut::<WorldOrigin>().0 = DVec3::X * 1000.;
        emit(&mut app, false);
        tick(&mut app);
        let fade = app.world().get::<Voice>(at_start).unwrap();
        assert!(fade.gain > 0. && fade.gain < before && fade.retire);
        let fade_gain = fade.gain;
        app.world_mut().resource_mut::<WorldOrigin>().0 = DVec3::ZERO;
        emit(&mut app, false);
        tick(&mut app);
        assert!(!app.world().get::<Voice>(at_start).unwrap().retire);
        app.world_mut().resource_mut::<WorldOrigin>().0 = DVec3::X * 1000.;
        for _ in 0..51 {
            emit(&mut app, false);
            tick(&mut app);
        }
        assert!(app.world().get_entity(at_start).is_err());
        assert_eq!(
            app.world().resource::<AudioMeters>().voices[Bus::Machines.index()],
            1
        );
        assert!(
            app.world()
                .resource::<AudioRequests>()
                .1
                .contains("robot/0")
        );
        app.world_mut().resource_mut::<WorldOrigin>().0 = DVec3::ZERO;
        emit(&mut app, false);
        tick(&mut app);
        let re = q
            .iter(app.world())
            .find(|(_, v)| v.key.as_deref() == Some("robot/0"))
            .unwrap();
        let eid = re.0;
        assert_ne!(eid, at_start);
        let expected_time = app.world().resource::<Time<Real>>().elapsed_secs_f64() - 1. / 30.;
        assert!((re.1.spec.phase_seconds - expected_time * 1.25).abs() < 2e-6);
        assert_eq!(re.1.gain, 0.);
        let world = app.world();
        let base_handle = world
            .resource::<ClipBank>()
            .0
            .get(path)
            .unwrap()
            .as_ref()
            .unwrap();
        let bank = world.resource::<Assets<PcmClip>>();
        let base = bank.get(base_handle).unwrap();
        let frame = resume_frame(
            re.1.spec.phase_seconds,
            base.sample_rate_hz(),
            base.frames(),
        );
        assert!(frame > 0);
        let playing = bank
            .get(&world.get::<AudioPlayer<PcmClip>>(eid).unwrap().0)
            .unwrap();
        assert_eq!(
            playing.decoder().take(64).collect::<Vec<_>>(),
            base.at_phase(frame).decoder().take(64).collect::<Vec<_>>()
        );
        assert_eq!(
            world
                .get::<PlaybackSettings>(eid)
                .unwrap()
                .volume
                .to_linear(),
            0.
        );
        emit(&mut app, false);
        tick(&mut app);
        let current = app.world().get::<Voice>(eid).unwrap().gain;
        assert!(current > 0. && current < 0.8);
        cpu.sort_unstable();
        println!(
            "E118 194 logical layers; machine max {}, returned PCM frame {}, fade {:.6}->{:.6}; planner headless warmup p50/p95 {} / {} us",
            Bus::Machines.capacity(),
            frame,
            before,
            fade_gain,
            cpu[cpu.len() / 2],
            cpu[37]
        );
        // A replaced snapshot produces new clocks/voices once, not an
        // assembly of stale assets from a previous round.
        app.world_mut().insert_resource(SnapshotEpoch(2));
        emit(&mut app, false);
        tick(&mut app);
        assert!(app.world().get_entity(eid).is_err());
        assert_eq!(app.world().resource::<AudioMeters>().logical_loops, 194);
        assert!(
            q.iter(app.world())
                .filter(|(_, v)| v.spec.virtualized)
                .all(|(_, v)| v.spec.phase_seconds == 0.)
        );
        for _ in 0..40 {
            tick(&mut app);
        }
        assert_eq!(app.world().resource::<AudioMeters>().logical_loops, 0);
        assert_eq!(app.world().resource::<AudioMeters>().voices, [0; 4]);
    }

    #[test]
    fn e118_production_vehicle_collector_keeps_the_whole_fleet_logical() {
        use crate::{
            balancing::Balancing,
            session::{
                LocalPlayer, Players,
                types::{PlayerId, PlayerPose, VehicleId},
            },
            vehicles::fleet::{Driver, Fleet, Vehicle, VehicleKind},
        };
        let mut app = preview_fixture(GameState::Playing);
        app.configure_sets(Update, (AudioSet::Collect, AudioSet::Mix).chain())
            .add_plugins(crate::audio::vehicle_mix::VehicleAudioPlugin);
        app.insert_resource(Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap());
        app.insert_resource(SnapshotEpoch(1));
        app.insert_resource(LocalPlayer(PlayerId::HOST));
        let mut players = Players::default();
        for (player, id) in [(PlayerId::HOST, 0), (PlayerId::GUEST, 95)] {
            players.join(
                player,
                PlayerPose {
                    pos: DVec3::Y * 2000.,
                    look: DVec3::X,
                },
            );
            players.get_mut(player).unwrap().vehicle = Some(VehicleId(id));
        }
        app.insert_resource(players);
        let mut fleet = Fleet::default();
        for i in 0..96 {
            let pos = DVec3::Y * 2000. + DVec3::X * i as f64;
            fleet.all.insert(
                VehicleId(i),
                Vehicle {
                    id: VehicleId(i),
                    kind: VehicleKind::GKlasse,
                    pos,
                    last_pos: pos,
                    forward: DVec3::Z,
                    speed: 0.,
                    breite_stufe: 0,
                    tempo_stufe: 0,
                    driver: Some(match i {
                        0 => Driver::Player(PlayerId::HOST),
                        95 => Driver::Player(PlayerId::GUEST),
                        _ => Driver::Helper,
                    }),
                    intent: Default::default(),
                    energy: 20.,
                    working: false,
                    flying: false,
                },
            );
        }
        app.insert_resource(fleet);
        app.world_mut().resource_mut::<WorldOrigin>().0 = DVec3::Y * 2000.;
        for _ in 0..30 {
            tick(&mut app);
        }
        let now = app.world().resource::<AudioMeters>();
        assert_eq!(now.logical_loops, 96 * 8);
        assert!(now.voices[Bus::Machines.index()] <= 14);
        let mut q = app.world_mut().query::<&Voice>();
        assert!(
            q.iter(app.world())
                .any(|v| v.spec.importance == Importance::Own)
        );
        assert!(
            q.iter(app.world())
                .any(|v| v.spec.importance == Importance::Partner)
        );
        // Player exits own machine and both players are far from all
        // machines. The real collector must keep their RPM/phase alive.
        app.world_mut()
            .resource_mut::<Players>()
            .get_mut(PlayerId::HOST)
            .unwrap()
            .vehicle = None;
        app.world_mut().resource_mut::<WorldOrigin>().0 = DVec3::Y * 3000.;
        for _ in 0..25 {
            tick(&mut app);
        }
        let far = app.world().resource::<AudioMeters>();
        assert_eq!(far.logical_loops, 96 * 8);
        assert_eq!(far.voices[Bus::Machines.index()], 0);
        app.world_mut().resource_mut::<WorldOrigin>().0 = DVec3::Y * 2000. + DVec3::X * 95.;
        tick(&mut app);
        let near = app.world().resource::<AudioMeters>();
        assert!(near.voices[Bus::Machines.index()] > 0);
        assert!(
            q.iter(app.world())
                .any(|v| v.spec.importance == Importance::Partner)
        );
        assert!(
            q.iter(app.world())
                .filter(|v| v.spec.virtualized)
                .all(|v| v.spec.phase_seconds > 1.0)
        );
        println!(
            "E118 actual 96-vehicle collector: 768 logical clocks, distant machines 0, return {} allocated voices",
            near.voices[Bus::Machines.index()]
        );
        app.world_mut().resource_mut::<Fleet>().all.clear();
        for _ in 0..40 {
            tick(&mut app);
        }
        assert_eq!(app.world().resource::<AudioMeters>().logical_loops, 0);
        assert_eq!(app.world().resource::<AudioMeters>().voices, [0; 4]);
    }
    #[test]
    fn volle_szene_reserviert_menu_und_werkzeuge_raeumt_ab() {
        // Reales Mixer-System und Assets, bewusst ohne Audioausgabegerät.
        // Sink-Start erfolgt im Spiel in Bevys PostUpdate; hier prüfen wir
        // Stimmenanlage, harte Grenzen, lokale Regler und Abbau.
        let mut app = App::new();
        app.insert_resource(State::new(GameState::Playing))
            .init_resource::<WorldOrigin>()
            .init_resource::<Time<Real>>()
            .init_resource::<Preferences>()
            .init_resource::<Assets<PcmClip>>()
            .init_resource::<ClipBank>()
            .init_resource::<AudioRequests>()
            .init_resource::<AudioMeters>()
            .add_systems(Update, mix.in_set(AudioSet::Mix));
        let start = Instant::now();
        for frame in 0..90 {
            {
                let mut req = app.world_mut().resource_mut::<AudioRequests>();
                for i in 0..48 {
                    req.looping(
                        format!("machine/{i}"),
                        "audio/world/robot_small.wav",
                        Bus::Machines,
                        Some(DVec3::new(i as f64, 0., 0.)),
                        0.9,
                        1.,
                    );
                }
                req.looping(
                    "own-tool",
                    "audio/tools/flammenwerfer.wav",
                    Bus::Tools,
                    None,
                    0.8,
                    1.,
                );
                if frame % 15 == 0 {
                    req.one_shot("audio/menu/activate.wav", Bus::Ui, None, 0.8, 1.);
                }
            }
            tick(&mut app);
            let m = app.world().resource::<AudioMeters>();
            assert!(m.voices[Bus::Machines.index()] <= Bus::Machines.capacity());
            assert_eq!(m.voices[Bus::Tools.index()], 1);
            assert!(m.peak_budget.iter().sum::<f32>() < 1.);
            if frame % 15 == 0 {
                assert!(m.voices[Bus::Ui.index()] > 0);
            }
        }
        let m = app.world().resource::<AudioMeters>();
        println!(
            "48 Quellen × 90 Mixerupdates ohne Audiogerät: {:?}, Stimmen UI/Werkzeug/Maschine/Umgebung {:?}",
            start.elapsed(),
            m.voices
        );
        assert!(m.voices[Bus::Machines.index()] <= 14);
        // Ohne Producer keine bleibenden Weltquellen.
        for _ in 0..40 {
            tick(&mut app);
        }
        assert_eq!(app.world().resource::<AudioMeters>().voices, [0; 4]);
        // UI-Stummschalten berührt Maschinen nicht.
        app.world_mut().resource_mut::<Preferences>().ui = 0.0;
        {
            let mut r = app.world_mut().resource_mut::<AudioRequests>();
            r.one_shot("audio/menu/activate.wav", Bus::Ui, None, 1., 1.);
            r.looping(
                "machine/new",
                "audio/world/robot_small.wav",
                Bus::Machines,
                None,
                1.,
                1.,
            );
        }
        tick(&mut app);
        let m = app.world().resource::<AudioMeters>();
        assert_eq!(m.voices[Bus::Ui.index()], 0);
        assert_eq!(m.voices[Bus::Machines.index()], 1);
        app.world_mut().insert_resource(State::new(GameState::Menu));
        tick(&mut app);
        assert_eq!(app.world().resource::<AudioMeters>().voices, [0; 4]);
    }
}
