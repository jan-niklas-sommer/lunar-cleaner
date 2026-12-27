//! E191 integration of the pure Studio E180 planner using existing core
//! mixer and actual local scene. No weather/clock/door/forest simulation.
use super::{
    events::AudioSet,
    ice_layers::{ForestCollect, ForestPresence},
    mixer::AudioRequests,
    motion::MotionAudioCollect,
};
use crate::{
    e226_sky_preview::CampaignWeatherFeed,
    game::home_base::HomeBase,
    input::{CameraMode, InputMode},
    local_presentation::LocalPresentationSet,
    session::{GameState, LocalPlayer, Players, SnapshotEpoch},
    studio::{
        StudioInputs, StudioSet,
        ambience::{AmbienceInput, AmbiencePlanner, Layer},
    },
    studio_weather_adapter::{CampaignWeather, station_shelter},
    vehicles::fleet::{Fleet, VehicleKind},
};
#[cfg(test)]
use bevy::math::DVec3;
use bevy::prelude::*;

/// Root explicitly installs this ownership marker with the real adapter.
/// E110 retains existing call events but no second forest wind bed.
#[derive(Resource)]
pub(super) struct StudioAmbienceOwnership;

#[derive(Resource, Default)]
struct AmbienceState {
    epoch: Option<u64>,
    started_at: f64,
    warning_until: f64,
    planner: AmbiencePlanner,
    storm_anchor: Option<[f64; 3]>,
}

fn collect(
    game: Res<State<GameState>>,
    now: Res<Time<Real>>,
    epoch: Res<SnapshotEpoch>,
    mode: Res<InputMode>,
    camera_mode: Res<CameraMode>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    fleet: Res<Fleet>,
    home: Option<Res<HomeBase>>,
    forest: Option<Res<ForestPresence>>,
    weather: Option<Res<CampaignWeather>>,
    mut state: ResMut<AmbienceState>,
    mut inputs: ResMut<StudioInputs>,
    mut req: ResMut<AudioRequests>,
) {
    let t = now.elapsed_secs_f64();
    if state.epoch != Some(epoch.0) {
        *state = AmbienceState {
            epoch: Some(epoch.0),
            started_at: t,
            ..default()
        };
    }
    let warning = req.reserve_warning_seconds();
    if warning > 0. {
        state.warning_until = state.warning_until.max(t + warning);
    }
    let actual_camera = inputs.camera.filter(|c| c.valid());
    let eye = actual_camera.map(|c| c.absolute_position);
    let weather = weather
        .as_deref()
        .copied()
        .filter(|w| actual_camera.is_some_and(|c| w.matches(c)));
    let p = players.get(local.0).filter(|p| p.connected);
    // Closed vehicle cabins have their own established real mixer; don't
    // layer a fictitious hangar fan inside them. Hovercraft is open.
    let legacy_cabin = p.and_then(|p| p.vehicle).is_some_and(|id| {
        fleet
            .all
            .get(&id)
            .is_none_or(|v| v.kind != VehicleKind::Hovercraft)
    });
    // Explicit campaign: actual cockpit/chase camera, consistent with visual
    // shelter. Legacy retains the already accepted occupied-vehicle mixer.
    let cabin = weather.map_or(legacy_cabin, |w| !w.exterior);
    let enabled = *game.get() == GameState::Playing
        && *mode == InputMode::Play
        && *camera_mode != CameraMode::Fly
        && p.is_some()
        && eye.is_some()
        && !cabin;
    let shelter = weather.map_or_else(
        || {
            eye.zip(home.as_deref())
                .map_or(0., |(eye, home)| station_shelter(home, eye))
        },
        |w| w.shelter,
    );
    let forest = forest.as_deref().filter(|f| f.epoch == Some(epoch.0));
    // E127 is a shared confirmed camera sample; no additional wind/clock.
    // Missing or historic profile retains the proven neutral ambience.
    let mut input = AmbienceInput {
        epoch: epoch.0,
        since_epoch_s: (t - state.started_at).max(0.),
        enabled,
        shelter,
        wind: 0.,
        storm: 0.,
        released_forest: forest.map_or(0., |f| f.density),
        forest_distance_m: forest.map_or(1000., |f| f.distance_m),
        forest_anchor_abs_m: forest.and_then(|f| f.anchor).map(|p| p.to_array()),
        hangar_anchor_abs_m: None,
        warning_active: t < state.warning_until,
    };
    if let Some(w) = weather {
        w.sample.apply_ambience(&mut input);
    }
    inputs.ambience = enabled.then_some(input);
    let cues = state.planner.update(input, now.delta_secs());
    for mut cue in cues {
        if cue.layer == Layer::Storm {
            if let Some(w) = weather {
                w.sample.anchor_storm_cue(&mut cue);
            }
            // Fade a departing front at its previous real position, rather
            // than teleport its still audible tail onto the listener.
            if let Some(anchor) = cue.absolute_position_m {
                state.storm_anchor = Some(anchor);
            } else if cue.gain >= 0.005 {
                cue.absolute_position_m = state.storm_anchor;
            } else {
                state.storm_anchor = None;
            }
        }
        if cue.gain >= 0.005 {
            req.studio_ambience(cue);
        } else {
            // The planner continues local epoch phase while the mixer
            // retires or virtualizes a silent loop.
            req.stop(cue.clip.key);
        }
    }
}

pub struct StudioAmbiencePlugin;
impl Plugin for StudioAmbiencePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(StudioAmbienceOwnership)
            .init_resource::<AmbienceState>()
            .add_systems(
                Update,
                collect
                    .in_set(AudioSet::Collect)
                    .after(LocalPresentationSet::Feed)
                    .after(CampaignWeatherFeed)
                    .after(ForestCollect)
                    .after(MotionAudioCollect)
                    .before(StudioSet::ApplyInputs),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{balancing::Balancing, planet::grid::PlanetGrid};
    #[test]
    fn only_actual_covered_open_hangar_is_partially_sheltered() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let deck = home.spec.deck_height_m;
        let inside = home.point(DVec3::new(0., deck + 1.7, 0.));
        assert!(station_shelter(&home, inside) > 0.5);
        assert!(station_shelter(&home, inside) < 1.);
        let edge = home.point(DVec3::new(0., deck + 1.7, -home.deck_half_length() + 0.1));
        assert!(station_shelter(&home, edge) < 0.1);
        assert_eq!(
            station_shelter(
                &home,
                home.point(DVec3::new(0., deck + 1.7, home.ramp_front_z()))
            ),
            0.
        );
        assert_eq!(
            station_shelter(
                &home,
                home.point(DVec3::new(0., home.roof_top_y() + 1., 0.))
            ),
            0.
        );
    }
}
