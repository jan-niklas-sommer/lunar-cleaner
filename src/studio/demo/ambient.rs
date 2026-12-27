//! E189 standalone demo adapter; game/E118 owns productive audio allocation.
//! One actual camera listener, six preloaded native reference loops, confirmed
//! local warning/call events. No second decoder/engine or hidden playback in StudioPlugin.
#[path = "../../audio/pcm.rs"]
mod pcm;
use self::pcm::PcmClip;
use super::super::{
    DiagnosticsRequest, StudioInputs,
    ambience::{self, AmbienceInput, AmbiencePlanner, LAYERS, Layer},
    metrics::MetricsSnapshot,
};
use super::{DemoCamera, DemoPanel, DemoScene, DemoSet, DemoState, DemoWorldFeed};
use bevy::{
    audio::{
        AddAudioSource, AudioPlayer, AudioSink, AudioSinkPlayback, PlaybackSettings,
        SpatialAudioSink, SpatialListener, SpatialScale, Volume,
    },
    prelude::*,
};
use std::path::Path;
const LOOP_N: usize = 6;
const ROUTE_EPOCH: u64 = 1;
#[derive(Component)]
struct DemoAudioLoop(usize);
#[derive(Component)]
struct DemoAudioShot;
#[derive(Resource, Default, Debug)]
pub struct DemoAmbienceStatus {
    pub input_available: bool,
    pub listener_count: usize,
    pub listener_on_world_camera: bool,
    pub loaded_clips: usize,
    pub loop_entities: usize,
    pub native_sinks: usize,
    pub missing_assets: Vec<&'static str>,
    pub started: bool,
    pub clock_s: f64,
    pub gain_prebus: [f32; 4],
    pub engine_gain_prebus: [f32; 2],
    pub resume_frames: [u32; 4],
    pub native_cursors_s: [Option<f64>; LOOP_N],
    pub warning_count: u64,
    pub forest_call_count: u64,
    pub last_warning_sequence: u64,
    pub metrics_visible: bool,
    pub measured_network: bool,
}
#[derive(Resource, Default)]
struct DemoAudioState {
    planner: AmbiencePlanner,
    clips: [Option<Handle<PcmClip>>; LOOP_N],
    warning: Option<Handle<PcmClip>>,
    calls: [Option<Handle<PcmClip>>; 3],
    started_at: Option<f64>,
    consumed_warning: u64,
    warning_until: f64,
    machine_gain: [f32; 2],
    next_call: Option<f64>,
    call_serial: u64,
    last_summary: Option<(u8, bool, usize, usize, bool, bool)>,
}
pub struct DemoAmbiencePlugin;
impl Plugin for DemoAmbiencePlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<PcmClip>()
            .init_resource::<DemoAudioState>()
            .init_resource::<DemoAmbienceStatus>()
            .add_systems(Startup, prepare)
            .add_systems(Update, drive.in_set(DemoSet::Feeds));
    }
}
fn load(
    assets: &mut Assets<PcmClip>,
    status: &mut DemoAmbienceStatus,
    relative: &'static str,
) -> Option<Handle<PcmClip>> {
    match std::fs::read(Path::new("assets").join(relative))
        .map_err(|e| e.to_string())
        .and_then(|b| PcmClip::from_wav(&b).map_err(str::to_owned))
    {
        Ok(clip) => {
            status.loaded_clips += 1;
            Some(assets.add(clip))
        }
        Err(e) => {
            status.missing_assets.push(relative);
            warn!("E189 audio fixture asset unavailable: {relative}: {e}");
            None
        }
    }
}
fn prepare(
    mut c: Commands,
    mut clips: ResMut<Assets<PcmClip>>,
    mut state: ResMut<DemoAudioState>,
    mut status: ResMut<DemoAmbienceStatus>,
) {
    let paths = LAYERS.map(|l| l.def().asset);
    for (i, p) in paths
        .into_iter()
        .chain([
            ambience::audition::ENGINE_OUT,
            ambience::audition::ENGINE_IN,
        ])
        .enumerate()
    {
        if let Some(h) = load(&mut clips, &mut status, p) {
            state.clips[i] = Some(h.clone());
            c.spawn((
                Name::new(format!("Studio E189 / {p}")),
                DemoAudioLoop(i),
                AudioPlayer(h),
                PlaybackSettings::LOOP
                    .paused()
                    .with_volume(Volume::Linear(0.0))
                    .with_spatial(i == Layer::Forest.index() || i == Layer::Hangar.index())
                    .with_spatial_scale(SpatialScale::new(0.08)),
                Transform::default(),
            ));
        }
    }
    state.warning = load(&mut clips, &mut status, ambience::WARNING_PATH);
    state.calls = ambience::CALL_PATHS.map(|p| load(&mut clips, &mut status, p));
    println!(
        "E189_AUDIO_SETUP clips={} missing={}",
        status.loaded_clips,
        status.missing_assets.len()
    );
}
fn safe_unit(f: f32) -> f32 {
    if f.is_finite() {
        f.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
fn finite_anchor(p: Option<[f64; 3]>) -> Option<[f64; 3]> {
    p.filter(|v| v.iter().all(|q| q.is_finite()))
}
fn render_position(p: [f64; 3], origin: Vec3) -> Vec3 {
    // Demo anchors and camera use the same local, meter-denominated stage
    // coordinates. The shared origin is intentionally not an extra camera shift.
    let _ = origin;
    Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}
fn drive(
    mut commands: Commands,
    time: Res<Time<Real>>,
    state: Res<DemoState>,
    world: Res<DemoWorldFeed>,
    mut inputs: ResMut<StudioInputs>,
    mut audio: ResMut<DemoAudioState>,
    mut status: ResMut<DemoAmbienceStatus>,
    cameras: Query<(Entity, &GlobalTransform, Option<&SpatialListener>), With<DemoCamera>>,
    listeners: Query<Entity, With<SpatialListener>>,
    mut loops: Query<(
        &DemoAudioLoop,
        &mut Transform,
        Option<&mut AudioSink>,
        Option<&mut SpatialAudioSink>,
    )>,
    shots: Query<Entity, With<DemoAudioShot>>,
    snapshot: Option<Res<MetricsSnapshot>>,
) {
    let now = time.elapsed_secs_f64();
    let mut camera_pos = None;
    let count = listeners.iter().count();
    let mut listener_attached = false;
    if let Ok((entity, transform, listener)) = cameras.single() {
        if listener.is_some() && count == 1 {
            listener_attached = true;
            camera_pos = Some(transform.translation());
        } else if count == 0 {
            commands.entity(entity).insert(SpatialListener::new(0.3));
        }
    }
    status.listener_count = count;
    status.listener_on_world_camera = listener_attached;
    status.metrics_visible =
        state.metrics_visible && state.hud_visible && matches!(state.panel, DemoPanel::None);
    inputs.diagnostics = Some(DiagnosticsRequest {
        visible: status.metrics_visible,
        scale: 1.0,
    });
    // No net demo sample by default: unavailable remains explicitly None.
    status.measured_network = snapshot.as_deref().is_some_and(|s| {
        s.net
            .is_some_and(|n| n.source == super::super::metrics::NetworkSource::Measured)
    });
    let native_count = loops
        .iter()
        .filter(|(_, _, s, z)| s.is_some() || z.is_some())
        .count();
    let entity_count = loops.iter().count();
    status.native_sinks = native_count;
    status.loop_entities = entity_count;
    let input_available = state.audio_available
        && state.camera_available
        && world.ready
        && listener_attached
        && camera_pos.is_some_and(|p| p.is_finite());
    status.input_available = input_available;
    if audio.started_at.is_none()
        && input_available
        && native_count > 0
        && native_count == entity_count
    {
        audio.started_at = Some(now);
        // Preloaded, paused native loop cursors begin at one common time.
        for (_, _, sink, spatial) in &mut loops {
            if let Some(s) = sink {
                s.play();
            }
            if let Some(s) = spatial {
                s.play();
            }
        }
    }
    // A disabled input doesn't create new voices. Already running loops stay
    // virtual at volume zero so scene changes do not restart samples.
    status.started = audio.started_at.is_some();
    let elapsed = audio.started_at.map_or(0.0, |t| (now - t).max(0.0));
    status.clock_s = elapsed;
    if state.warning_sequence > audio.consumed_warning {
        audio.consumed_warning = state.warning_sequence;
        status.last_warning_sequence = state.warning_sequence;
        if input_available && status.started {
            if let Some(h) = audio.warning.clone() {
                audio.warning_until = now + 0.24;
                commands.spawn((
                    DemoAudioShot,
                    Name::new("Studio demo confirmed reserve alert"),
                    AudioPlayer(h),
                    PlaybackSettings::DESPAWN
                        .with_volume(Volume::Linear(0.93 * ambience::UI_BUS_BUDGET)),
                ));
                status.warning_count = status.warning_count.saturating_add(1);
                println!(
                    "E189_AUDIO_WARNING sequence={} at={elapsed:.3}",
                    state.warning_sequence
                );
            }
        }
        // Never replay a warning missed while disabled or world unavailable.
    }
    if !input_available {
        for entity in &shots {
            commands.entity(entity).try_despawn();
        }
        audio.warning_until = 0.0;
        audio.next_call = None;
    }
    let forest_anchor = finite_anchor(world.forest_anchor_abs_m);
    let hangar_anchor = finite_anchor(world.hangar_anchor_abs_m);
    let forest_distance = match (camera_pos, forest_anchor) {
        (Some(c), Some(p)) => c.distance(render_position(p, world.origin_world)),
        _ => f32::INFINITY,
    };
    let shelter = if world.exterior { 0.0 } else { 1.0 };
    let wind = if state.weather_available {
        safe_unit(state.wind_strength())
    } else {
        0.0
    };
    let storm = if state.weather_available {
        safe_unit(state.storm_strength())
    } else {
        0.0
    };
    let warning_active = input_available && now < audio.warning_until;
    let environment = input_available.then_some(AmbienceInput {
        epoch: ROUTE_EPOCH,
        since_epoch_s: elapsed,
        enabled: true,
        shelter,
        wind,
        storm,
        released_forest: safe_unit(world.released_forest),
        forest_distance_m: forest_distance,
        forest_anchor_abs_m: forest_anchor,
        hangar_anchor_abs_m: hangar_anchor,
        warning_active,
    });
    inputs.ambience = environment;
    let fallback = AmbienceInput {
        epoch: ROUTE_EPOCH,
        since_epoch_s: elapsed,
        enabled: false,
        ..default()
    };
    let cues = audio
        .planner
        .update(environment.unwrap_or(fallback), time.delta_secs());
    let load = if input_available && status.started {
        safe_unit(state.machine_load)
    } else {
        0.0
    };
    let machine_duck = if warning_active { 0.70 } else { 1.0 };
    let machine_target = [
        load * (1.0 - shelter) * machine_duck,
        load * shelter * machine_duck,
    ];
    // Existing operating-point loops are native reference recordings. Smooth
    // level/handover instead of retriggering or imposing a second engine model.
    let dt = time.delta_secs().clamp(0.0, 0.25);
    for (i, target) in machine_target.into_iter().enumerate() {
        let tau = if warning_active && target < audio.machine_gain[i] {
            0.055_f32
        } else {
            0.16_f32
        };
        let previous = audio.machine_gain[i];
        audio.machine_gain[i] = previous + (target - previous) * (1.0 - (-dt / tau).exp());
    }
    let norm = audio.machine_gain.iter().sum::<f32>().max(1.0);
    let machine_gains = if input_available {
        [audio.machine_gain[0] / norm, audio.machine_gain[1] / norm]
    } else {
        [0.0; 2]
    };
    status.engine_gain_prebus = machine_gains;
    status.gain_prebus = std::array::from_fn(|i| {
        if input_available && status.started {
            cues[i].gain
        } else {
            0.0
        }
    });
    status.resume_frames = std::array::from_fn(|i| cues[i].resume_frame);
    status.native_cursors_s = [None; LOOP_N];
    for (idx, mut transform, sink, spatial) in &mut loops {
        let i = idx.0;
        let mut gain = 0.0;
        if input_available && status.started {
            if i < 4 {
                gain = cues[i].gain * ambience::AMBIENCE_BUS_BUDGET;
                // The native sink remains allocated; if the spatial anchor
                // is not available, mute only that spatial cue, not the room.
                if i == Layer::Hangar.index() || i == Layer::Forest.index() {
                    if let Some(p) = cues[i].absolute_position_m {
                        transform.translation = render_position(p, world.origin_world);
                    } else {
                        gain = 0.0;
                        status.gain_prebus[i] = 0.0;
                    }
                }
            } else {
                gain = machine_gains[i - 4] * ambience::MACHINE_BUS_BUDGET
            }
        }
        if let Some(mut s) = sink {
            s.set_volume(Volume::Linear(gain));
            status.native_cursors_s[i] = Some(s.position().as_secs_f64());
        }
        if let Some(mut s) = spatial {
            s.set_volume(Volume::Linear(gain));
            status.native_cursors_s[i] = Some(s.position().as_secs_f64());
        }
    }
    // E110's existing three local forest call samples, sparse and only in
    // actual released fixture tree groups. This scheduler is demonstration
    // only: E118/E110 own actual game events, never run two schedulers.
    if input_available
        && status.started
        && matches!(state.scene, DemoScene::Forest)
        && world.released_forest > 0.0
        && forest_distance < 90.0
        && forest_anchor.is_some()
    {
        let next = *audio.next_call.get_or_insert(now + 4.0);
        if now >= next {
            let i = (audio.call_serial % 3) as usize;
            audio.call_serial = audio.call_serial.wrapping_add(1);
            audio.next_call = Some(now + 8.0 + (audio.call_serial % 4) as f64);
            if let (Some(h), Some(p)) = (audio.calls[i].clone(), forest_anchor) {
                commands.spawn((
                    DemoAudioShot,
                    Name::new("Studio released forest call"),
                    AudioPlayer(h),
                    PlaybackSettings::DESPAWN
                        .with_volume(Volume::Linear(0.38 * ambience::AMBIENCE_BUS_BUDGET))
                        .with_spatial(true)
                        .with_spatial_scale(SpatialScale::new(0.08)),
                    Transform::from_translation(render_position(p, world.origin_world)),
                ));
                status.forest_call_count = status.forest_call_count.saturating_add(1);
                println!("E189_AUDIO_FOREST_CALL variant={i} at={elapsed:.3}");
            }
        }
    } else {
        audio.next_call = None;
    }
    let scene_id = match state.scene {
        DemoScene::Ice => 0,
        DemoScene::Forest => 1,
        DemoScene::Hangar => 2,
    };
    let key = (
        scene_id,
        input_available,
        count,
        native_count,
        status.started,
        status.metrics_visible,
    );
    if audio.last_summary != Some(key) {
        println!(
            "E189_AUDIO scene={scene_id} input={input_available} listener_count={count} native_sinks={native_count}/{entity_count} started={} metrics={} net_measured={} missing={}",
            status.started,
            status.metrics_visible,
            status.measured_network,
            status.missing_assets.len()
        );
        audio.last_summary = Some(key);
    }
}
