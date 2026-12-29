//! One seat plays at a time. The emitter follows the vehicle even on bare ground.
//! Fresh ground and confirmed building hits place one contact voice at the impact.
use super::*;
use bevy::audio::{AddAudioSource, AudioSink, AudioSinkPlayback, GlobalVolume, Volume};
use std::sync::{Arc, Mutex};

#[path = "ufo_audio.rs"]
mod renderer;
use renderer::{Capture, Layer, SeatSource, Target};

pub(super) fn install(app: &mut App) {
    app.add_audio_source::<SeatSource>();
}

/// The one owned streaming seat sink, never other game or UI audio.
#[derive(Component)]
pub(super) struct OwnedSeatSink;

#[derive(Default)]
pub(super) struct SeatMix {
    target: Option<Arc<Mutex<Target>>>,
    capture: Option<Capture>,
    load: f32,
    seat: Option<usize>,
}

#[derive(Clone, Copy)]
struct Perspective {
    pan: f32,
    level: f32,
    filter: f32,
}

impl Perspective {
    fn new(camera: &Transform, point: Vec3, distance: f32, cockpit: bool) -> Self {
        let offset = point - camera.translation;
        let sideways = offset.normalize_or_zero().dot(camera.rotation * Vec3::X);
        let range = offset.length() / distance;
        let (width, gain, cutoff) = if cockpit {
            (0.32, 0.72, 1250.)
        } else {
            (0.86, 1.12, 12500. / range.max(1.))
        };
        Self {
            pan: sideways * width,
            level: gain / (1. + 0.3 * range * range).sqrt(),
            filter: 1. - (-std::f32::consts::TAU * cutoff / renderer::RATE as f32).exp(),
        }
    }

    fn layer(self, gain: f32, speed: f32) -> Layer {
        let level = self.level * gain;
        Layer {
            left: level * (1. - self.pan).sqrt(),
            right: level * (1. + self.pan).sqrt(),
            speed,
            filter: self.filter,
        }
    }
}

fn device_gain(index: usize, active: bool) -> f32 {
    if !active {
        return 0.;
    }
    // Transport never has a heat source, even with stale work state on a seat change.
    match index {
        2 => 0.050,
        HOVER => 0.043,
        UFO => 0.068,
        _ => 0.,
    }
}

// Building impacts do not depend on credited ground area.
fn confirmed_contact(area: f64, body: Option<DVec3>) -> bool {
    area > 0. || body.is_some()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sound(
    mut commands: Commands,
    f: Res<Fleet>,
    play: PlayRead,
    pilot: Res<Pilot>,
    time: Res<Time<Real>>,
    world: Res<WorldView>,
    camera: Single<&Transform, With<GlobalCamera>>,
    mut clips: ResMut<Assets<SeatSource>>,
    mut mix: Local<SeatMix>,
    master: Option<Res<GlobalVolume>>,
    mut sinks: Query<&mut AudioSink, With<OwnedSeatSink>>,
) {
    // Bevy applies GlobalVolume to *new* sinks at creation. The streaming
    // seat source lives through seat changes, so set its actual sink to the
    // current absolute master gain (PlaybackSettings::ONCE is unity). Never
    // multiply its decoder target gains by master as well.
    let gain = master.as_deref().map_or(1., |volume| volume.volume.to_linear());
    let gain = if gain.is_finite() && gain >= 0. { gain } else { 0. };
    for mut sink in &mut sinks {
        if sink.volume().to_linear() != gain { sink.set_volume(Volume::Linear(gain)); }
    }
    let Some(play) = play.view() else {
        if let Some(control) = &mix.target { *control.lock().unwrap() = Target::default(); }
        mix.seat = None;
        return;
    };
    let seat = f.index.filter(|&i| {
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
    if mix.target.is_none() {
        if seat.is_none() {
            return;
        }
        let source = SeatSource::load(play.root);
        mix.target = Some(source.target.clone());
        mix.capture = source.capture();
        // One streaming source for the lifetime of the local seat. The decoder
        // handles crossfades internally, including mute, resume and re-entry.
        commands.spawn((OwnedSeatSink, AudioPlayer(clips.add(source)), PlaybackSettings::ONCE));
    }
    if mix.seat != seat {
        mix.seat = seat;
        mix.load = 0.;
    }
    let mut target = Target::default();
    if let Some(i) = seat {
        let p = &f.profiles.tiers[i];
        let speed = (f.speed.abs() / p.travel_speed_m_s).clamp(0., 1.) as f32;
        mix.load += (speed - mix.load) * (1. - (-time.delta_secs() / 0.12).exp());
        let load = mix.load;
        let perspective = |at: DVec3| {
            Perspective::new(
                &camera,
                pilot.frame.body_to_local(at).as_vec3(),
                p.camera_m as f32,
                f.cockpit,
            )
        };
        let seat = perspective(drive::surface(&world, play.frost, f.dir) + f.dir * f.altitude);
        let layers = &mut target[i];
        layers[0] = seat.layer(0.085 * (1. - load).sqrt(), 0.96 + 0.11 * load);
        layers[1] = seat.layer(0.115 * load.sqrt(), 0.85 + 0.26 * load);
        let gain = device_gain(i, p.can_heat() && f.work.active);
        if gain > 0. {
            layers[2] = seat.layer(gain, if i == UFO { 1. } else { 0.82 });
            // A pair of nozzles still shares a single bounded contact voice.
            if let Some(hit) = f
                .work
                .contacts
                .iter()
                .filter(|h| confirmed_contact(h.area, h.body))
                .max_by(|a, b| a.area.total_cmp(&b.area))
            {
                let impact = hit
                    .body
                    .unwrap_or_else(|| drive::surface(&world, play.frost, hit.dir));
                layers[3] = perspective(impact).layer(0.12, 0.95);
            }
        }
    }
    if let Some(control) = &mix.target {
        *control.lock().unwrap() = target;
    }
    if let Some(capture) = &mut mix.capture {
        if let Err(e) = capture.flush() {
            warn!("Sitzmix-Beleg abgebrochen: {e}");
            mix.capture = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmed_building_impacts_need_no_ground_credit() {
        assert!(confirmed_contact(0., Some(DVec3::Y)));
        assert!(confirmed_contact(1., None));
        assert!(!confirmed_contact(0., None));
    }

    #[test]
    fn only_working_devices_are_audible_over_dry_ground() {
        assert_eq!(device_gain(0, true), 0.);
        assert_eq!(device_gain(PLANE, true), 0.);
        for i in [2, HOVER, UFO] {
            assert!(device_gain(i, true) > 0.);
            assert_eq!(device_gain(i, false), 0.);
        }
    }

    #[test]
    fn camera_controls_position_level_and_cabin_filter() {
        let camera = Transform::IDENTITY;
        let near = Perspective::new(&camera, Vec3::X, 10., false);
        let far = Perspective::new(&camera, 20. * Vec3::X, 10., false);
        let inside = Perspective::new(&camera, Vec3::X, 10., true);
        let right = near.layer(1., 1.);
        assert!(right.right > right.left);
        assert!(near.level > far.level && near.filter > far.filter);
        assert!(inside.filter < near.filter && inside.level < near.level);
    }
}
