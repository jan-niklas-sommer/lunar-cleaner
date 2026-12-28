//! Three bounded seat voices. Engine load follows actual motion and the
//! device follows confirmed snow contacts, never a button or a visual cue.
use super::*;
use crate::pcm::PcmClip;
use bevy::audio::{AudioSink, AudioSinkPlayback, Volume};
use std::path::Path;

// The UFO reuses the approved plasma engine recording. No extra vehicle ID.
const CUES: [(&str, &str); 5] = [
    ("road/g_klasse", "doppel_unkrautbrenner"),
    ("air/cessna", "plasmapistole"),
    ("road/unimog", "ice_hiss"),
    ("air/hovercraft", "plasmagewehr"),
    ("plasma/raumschiff", "plasmawerfer"),
];

type Bank = [Option<Handle<PcmClip>>; 3];

fn load(root: &Path, index: usize, clips: &mut Assets<PcmClip>) -> Bank {
    let (motor, device) = CUES[index];
    [
        format!("audio/engines/{motor}_idle_outside.wav"),
        format!("audio/engines/{motor}_load_outside.wav"),
        format!("audio/tools/{device}.wav"),
    ]
    .map(|relative| {
        let path = root.join(relative);
        let result = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| PcmClip::from_wav(&bytes).map_err(str::to_string));
        match result {
            Ok(clip) => Some(clips.add(clip)),
            Err(e) => {
                warn!(
                    "Fahrzeugton {} fehlt oder ist unlesbar: {e}",
                    path.display()
                );
                None
            }
        }
    })
}

#[derive(Default)]
struct Voice {
    entity: Option<Entity>,
    gain: f32,
}

#[derive(Default)]
pub(super) struct SeatMix {
    index: Option<usize>,
    bank: [Option<Bank>; 5],
    voices: [Voice; 3],
    load: f32,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sound(
    mut commands: Commands,
    f: Res<Fleet>,
    play: Res<GlobePlay>,
    pilot: Res<Pilot>,
    time: Res<Time<Real>>,
    mut clips: ResMut<Assets<PcmClip>>,
    mut sinks: Query<&mut AudioSink>,
    mut mix: Local<SeatMix>,
) {
    let requested = f.index.filter(|&i| {
        f.driven
            && pilot.captured
            && !f.menu
            && !f.charging
            && f.recall == 0.
            && !play.shop
            && !play.fatal_visual
            && f.garage.battery[i] > 0.
    });
    let mix = &mut *mix;
    if mix.index.is_none() {
        mix.index = requested;
    }
    let Some(i) = mix.index else { return };
    let bank = mix.bank[i].get_or_insert_with(|| load(&play.root, i, &mut clips));
    let dt = time.delta_secs();
    // Equal-power idle/load blend. Keep both engine phases running during
    // transitions. Release old voices before allocating the next vehicle.
    let enabled = requested == Some(i);
    let load = (f.speed.abs() / f.profiles.tiers[i].travel_speed_m_s).clamp(0., 1.) as f32;
    mix.load += (load - mix.load) * (1. - (-dt / 0.12).exp());
    let contact = f.work.active && !f.work.contacts.is_empty();
    let gains = [
        0.085 * (1. - mix.load).sqrt(),
        0.115 * mix.load.sqrt(),
        if contact { 0.085 } else { 0. },
    ];
    let pitch = [0.96 + 0.11 * mix.load, 0.85 + 0.26 * mix.load, 0.82];
    for (channel, voice) in mix.voices.iter_mut().enumerate() {
        let Some(handle) = &bank[channel] else {
            continue;
        };
        let target = if enabled { gains[channel] } else { 0. };
        let step = dt * 1.4;
        voice.gain += (target - voice.gain).clamp(-step, step);
        if (!enabled || channel == 2 && !contact) && voice.gain <= f32::EPSILON {
            if let Some(entity) = voice.entity.take() {
                if let Ok(sink) = sinks.get(entity) {
                    sink.stop();
                }
                commands.entity(entity).try_despawn();
            }
            continue;
        }
        let volume = Volume::Linear(voice.gain);
        if let Some(entity) = voice.entity {
            if let Ok(mut sink) = sinks.get_mut(entity) {
                sink.set_volume(volume);
                sink.set_speed(pitch[channel]);
            }
        } else {
            voice.entity = Some(
                commands
                    .spawn((
                        AudioPlayer(handle.clone()),
                        PlaybackSettings::LOOP
                            .with_volume(volume)
                            .with_speed(pitch[channel]),
                    ))
                    .id(),
            );
        }
    }
    if !enabled && mix.voices.iter().all(|voice| voice.entity.is_none()) {
        mix.index = None;
        mix.load = 0.;
    }
}
