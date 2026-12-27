//! Begrenzte lokale Stimmen, überblendete Schleifen und Live-Regler.
//! Rendererkoordinaten folgen dem Floating Origin, Spielquellen bleiben f64.
use super::{
    events::{AudioEvents, AudioSet},
    pcm::PcmClip,
};
use crate::{
    preferences::Preferences,
    session::{GameState, RoundSetup},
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
use std::collections::{BTreeMap, HashMap};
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
}
/// Lokale Mixerbefehle. Pfade relativ zu assets/, Schlüssel pro Objekt/Schicht.
/// Loops in jedem Update auffrischen; fehlende Aktualisierung verblasst auch
/// ohne explizites Stop (z.B. nach Verbindungsabbruch).
#[derive(Resource, Default)]
pub struct AudioRequests(Vec<Request>);
impl AudioRequests {
    #[cfg(test)]
    pub(crate) fn queued(&self) -> usize {
        self.0.len()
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
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs().clamp(0., 0.1);
    let eye = camera
        .single()
        .map(|t| origin.absolute(t.translation))
        .unwrap_or(origin.0);
    let playing = *state.get() == GameState::Playing;
    let preferences = prefix.as_deref();
    let mut desired = BTreeMap::<String, Spec>::new();
    let mut shots = Vec::new();
    let mut stops = Vec::new();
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
                if (playing || s.bus == Bus::Ui)
                    && s.gain > 0.
                    && s.score(eye) > 0.
                    && (s.resume_frame.is_none() || level(s.bus, preferences) > 0.)
                {
                    desired.insert(k, s);
                }
            }
            Request::Stop(k) => {
                desired.remove(&k);
                stops.push(k)
            }
        }
    }
    // Nur die lautesten angeforderten Schleifen pro Gruppe. Die anderen
    // werden gezielt ausgemischt und landen nicht im Audiothread.
    let mut ranked: Vec<_> = desired
        .iter()
        .map(|(k, s)| (s.ranking(eye), k.clone(), s.bus))
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut allowed = [0usize; 4];
    for (_, k, bus) in ranked {
        let n = &mut allowed[bus.index()];
        // Zwei Plätze je Bus bleiben für kurze bestätigte Ereignisse reserviert.
        if *n >= bus.capacity().saturating_sub(2) {
            desired.remove(&k);
            stops.push(k);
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
        if v.spec.confirmed && !v.looped && !v.retire && now < v.expires - 0.5 {
            urgent[v.spec.bus.index()] = true;
        }
    }
    let mut sum = [0.0f32; 4];
    let mut count = [0usize; 4];
    for (entity, mut v, absolute, transform, _, _) in &mut voices {
        if (!playing && v.spec.bus != Bus::Ui) || (!v.looped && now > v.expires) {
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
            } else if now - v.last > TTL || stops.contains(&key) {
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
        v.rate += (rate - v.rate) * (1. - (-dt * if v.spec.drivetrain { 34. } else { 11. }).exp());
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
    shots.sort_by(|a, b| {
        b.confirmed
            .cmp(&a.confirmed)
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
            s.resume_frame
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
        let mut entity = commands.spawn((
            Name::new(format!("Audio {}", s.path)),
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
        if v.spec.bus != Bus::Ui {
            commands.entity(e).try_despawn();
        }
    }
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
            .add_systems(Update, mix);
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
            .add_systems(Update, mix);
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
