//! E189 common local presentation entry. No gameplay, host, clock, saves,
//! input bindings, persistence, audio devices or camera-controller ownership.
pub mod ambience;
pub mod badges;
pub mod bindings;
pub mod demo;
pub mod display;
pub mod heat_fx;
pub mod locale;
pub mod metrics;
pub mod nature;
pub mod onboarding;
pub mod photo;
pub mod preview;
pub mod report;
pub mod sky;
pub mod tracks;
pub mod visor;
pub mod weather_fx;

use bevy::{math::DVec3, prelude::*};
/// Camera owner supplies its actual unmodified view. No new camera is created.
#[derive(Clone, Copy, Debug)]
pub struct CameraFeed {
    pub entity: Entity,
    pub authoritative: Transform,
    pub absolute_position: DVec3,
    pub render_origin: DVec3,
}
impl CameraFeed {
    pub fn valid(self) -> bool {
        self.authoritative.translation.is_finite()
            && self.authoritative.rotation.is_finite()
            && self.authoritative.scale.is_finite()
            && self.authoritative.rotation.length_squared() > 0.5
            && self.absolute_position.is_finite()
            && self.render_origin.is_finite()
    }
}
/// A host/round generation and receipt floor are explicitly supplied. Duplicate
/// old or out-of-order presentation samples remain rejected by E177's own API.
#[derive(Clone, Copy, Debug)]
pub struct VisorFeed {
    pub epoch: u64,
    pub receipt_floor: Option<u64>,
    pub context: visor::ViewContext,
    pub event: Option<visor::ConfirmedPresentation>,
    pub settings: visor::VisorSettings,
}
#[derive(Clone, Copy, Debug)]
pub struct DiagnosticsRequest {
    pub visible: bool,
    pub scale: f32,
}
/// Optional, independently owned inputs; None is deliberate absence, not an
/// instruction to invent simulation data. Text/audio/contacts/report consumers
/// are explicitly registered by their owners rather than starting extra views.
#[derive(Resource, Default)]
pub struct StudioInputs {
    pub camera: Option<CameraFeed>,
    pub sky: Option<sky::SkyPresentation>,
    pub weather: Option<weather_fx::WeatherPresentation>,
    pub heat: Option<heat_fx::HeatPresentation>,
    pub visor: Option<VisorFeed>,
    pub contacts: Option<Vec<tracks::Contact>>,
    pub ambience: Option<ambience::AmbienceInput>,
    pub language: Option<locale::Language>,
    pub build_id: Option<report::BuildId>,
    pub diagnostics: Option<DiagnosticsRequest>,
}
#[derive(Resource, Default)]
struct Receipt {
    visor_epoch: Option<u64>,
}
#[derive(SystemSet, Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub enum StudioSet {
    ApplyInputs,
}
/// Install once after DefaultPlugins and the caller's single UiLunexPlugins
/// registration. Native effect view plugins are each checked before adding.
/// Pure catalog/track/audio/display/photo/report/binding/guide/badge APIs are
/// exported; their app-specific consumers remain explicit, opt-in adapters.
pub struct StudioPlugin {
    pub gpu_diagnostics: bool,
}
impl Default for StudioPlugin {
    fn default() -> Self {
        Self {
            gpu_diagnostics: false,
        }
    }
}
impl Plugin for StudioPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<sky::StudioSkyPlugin>() {
            app.add_plugins(sky::StudioSkyPlugin);
        }
        if !app.is_plugin_added::<weather_fx::StudioWeatherPlugin>() {
            app.add_plugins(weather_fx::StudioWeatherPlugin);
        }
        if !app.is_plugin_added::<heat_fx::StudioHeatPlugin>() {
            app.add_plugins(heat_fx::StudioHeatPlugin);
        }
        if !app.is_plugin_added::<visor::VisorPlugin>() {
            app.add_plugins(visor::VisorPlugin);
        }
        if !app.is_plugin_added::<metrics::MetricsPlugin>() {
            app.add_plugins(metrics::MetricsPlugin);
        }
        if self.gpu_diagnostics && !app.is_plugin_added::<metrics::MetricsGpuTimer>() {
            app.add_plugins(metrics::MetricsGpuTimer);
        }
        app.init_resource::<StudioInputs>()
            .init_resource::<Receipt>()
            .add_systems(
                Update,
                apply_inputs
                    .in_set(StudioSet::ApplyInputs)
                    .before(metrics::MetricsSystems::Sample)
                    .before(visor::VisorSystems::Advance),
            );
    }
}
fn apply_inputs(
    inputs: Res<StudioInputs>,
    mut sk: ResMut<sky::SkyPresentation>,
    mut weather: ResMut<weather_fx::WeatherPresentation>,
    mut heat: ResMut<heat_fx::HeatPresentation>,
    mut face: ResMut<visor::VisorInput>,
    mut visor_settings: ResMut<visor::VisorSettings>,
    mut receipt: ResMut<Receipt>,
    mut diagnostic: ResMut<metrics::MetricsSettings>,
) {
    let camera = inputs.camera.filter(|v| v.valid());
    // Startup-owned layer indices stay stable; the renderer assets were already spawned.
    let sl = sk.layer;
    let wl = weather.layer;
    if let Some(v) = inputs.sky.as_ref().filter(|_| camera.is_some()) {
        *sk = sky::SkyPresentation {
            layer: sl,
            ..v.clone()
        };
    } else {
        sk.enabled = false;
    }
    if let Some(v) = inputs.weather.as_ref().filter(|_| camera.is_some()) {
        *weather = weather_fx::WeatherPresentation {
            layer: wl,
            ..v.clone()
        };
    } else {
        weather.enabled = false;
    }
    // Only the E169 local sky colors use E176's pure optical sample. No global
    // sun/ambient/camera mutation here. The optional world rig applies its own.
    if sk.enabled {
        let o = weather.optics();
        sk.input.clarity *= o.sky_clarity;
        sk.input.intensity *= o.sky_gain;
    }
    if let Some(v) = inputs.heat.as_ref().filter(|_| camera.is_some()) {
        *heat = v.clone();
    } else {
        // Still drain fresh seen serials when camera unavailable, so no return
        // burst can be replayed. A missing contact feed drops all active owners.
        let mut next = inputs.heat.clone().unwrap_or_default();
        next.epoch = inputs.heat.as_ref().map_or(heat.epoch, |v| v.epoch);
        next.mode = heat_fx::HeatMode::Off;
        *heat = next;
    }
    if let Some(v) = inputs.visor {
        if receipt.visor_epoch != Some(v.epoch) {
            face.reset_epoch(v.epoch, v.receipt_floor);
            receipt.visor_epoch = Some(v.epoch);
        }
        let visible = camera.is_some();
        face.context(if visible {
            v.context
        } else {
            visor::ViewContext::Menu
        });
        if let Some(c) = camera {
            face.viewer_in_frame(c.authoritative.translation, c.render_origin);
        } else {
            face.viewer(None);
        }
        if let Some(e) = v.event {
            face.submit(e);
        }
        *visor_settings = if visible {
            v.settings
        } else {
            visor::VisorSettings {
                frost: false,
                residue: false,
                camera_reaction: false,
                ..v.settings
            }
        };
    } else {
        // Drop the view, not the receipt. A stale snapshot on a same-epoch
        // reattachment must not fire an already displayed effect a second time.
        receipt.visor_epoch = None;
        face.context(visor::ViewContext::Menu);
        face.viewer(None);
        *visor_settings = visor::VisorSettings {
            frost: false,
            residue: false,
            camera_reaction: false,
            ..default()
        };
    }
    metrics::MetricsSettings::sync_diagnostics(
        &mut diagnostic,
        inputs.diagnostics.map(|v| (v.visible, v.scale)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> App {
        let mut a = App::new();
        a.init_resource::<StudioInputs>()
            .init_resource::<Receipt>()
            .init_resource::<sky::SkyPresentation>()
            .init_resource::<weather_fx::WeatherPresentation>()
            .init_resource::<heat_fx::HeatPresentation>()
            .init_resource::<visor::VisorInput>()
            .init_resource::<visor::VisorSettings>()
            .init_resource::<metrics::MetricsSettings>()
            .add_systems(Update, apply_inputs);
        let id = a.world_mut().spawn_empty().id();
        let camera = CameraFeed {
            entity: id,
            authoritative: Transform::IDENTITY,
            absolute_position: DVec3::ZERO,
            render_origin: DVec3::ZERO,
        };
        let mut input = a.world_mut().resource_mut::<StudioInputs>();
        input.camera = Some(camera);
        input.sky = Some(sky::SkyPresentation {
            enabled: true,
            ..default()
        });
        input.weather = Some(weather_fx::WeatherPresentation {
            enabled: true,
            ..default()
        });
        input.heat = Some(heat_fx::HeatPresentation {
            mode: heat_fx::HeatMode::Full,
            ..default()
        });
        input.visor = Some(VisorFeed {
            epoch: 1,
            receipt_floor: Some(0),
            context: visor::ViewContext::OnFoot,
            event: None,
            settings: default(),
        });
        input.language = Some(locale::Language::En);
        input.ambience = Some(ambience::AmbienceInput::default());
        input.diagnostics = Some(DiagnosticsRequest {
            visible: true,
            scale: 1.,
        });
        a
    }
    #[test]
    fn missing_weather_does_not_disable_sky_heat_text_audio_diagnostics() {
        let mut a = fixture();
        a.update();
        a.world_mut().resource_mut::<StudioInputs>().weather = None;
        a.update();
        let w = a.world();
        assert!(!w.resource::<weather_fx::WeatherPresentation>().enabled);
        assert!(w.resource::<sky::SkyPresentation>().enabled);
        assert_eq!(
            w.resource::<heat_fx::HeatPresentation>().mode,
            heat_fx::HeatMode::Full
        );
        assert!(w.resource::<visor::VisorSettings>().frost);
        assert!(w.resource::<metrics::MetricsSettings>().visible);
        assert_eq!(
            w.resource::<StudioInputs>().language,
            Some(locale::Language::En)
        );
        assert!(w.resource::<StudioInputs>().ambience.is_some());
    }
    #[test]
    fn unchanged_diagnostics_request_leaves_observer_tick_alone() {
        let mut a = fixture();
        a.update();
        let tick = a
            .world()
            .get_resource_ref::<metrics::MetricsSettings>()
            .unwrap()
            .last_changed();
        a.update();
        assert_eq!(
            a.world()
                .get_resource_ref::<metrics::MetricsSettings>()
                .unwrap()
                .last_changed(),
            tick
        );
    }
    #[test]
    fn same_epoch_feed_reattach_does_not_replay_receipts_or_rewind_floor() {
        let mut a = fixture();
        let saved = a.world().resource::<StudioInputs>().visor.unwrap();
        let event = visor::ConfirmedPresentation {
            epoch: saved.epoch,
            sequence: 7,
            kind: visor::ConfirmedKind::Breath,
            contact: Vec3::NEG_Z,
            radial_up: Vec3::Y,
            strength: 1.,
            viewer_distance_m: 1.,
        };
        a.world_mut()
            .resource_mut::<StudioInputs>()
            .visor
            .as_mut()
            .unwrap()
            .event = Some(event);
        a.update();
        a.world_mut().resource_mut::<StudioInputs>().visor = None;
        a.update();
        a.world_mut().resource_mut::<StudioInputs>().visor = Some(saved);
        a.update();
        let mut face = a.world_mut().resource_mut::<visor::VisorInput>();
        assert!(!face.submit(event));
        assert!(face.submit(visor::ConfirmedPresentation {
            sequence: 8,
            ..event
        }));
        face.reset_epoch(event.epoch + 1, Some(0));
        assert!(face.submit(visor::ConfirmedPresentation {
            epoch: event.epoch + 1,
            sequence: 1,
            ..event
        }));
    }
    #[test]
    fn camera_loss_disables_only_dependent_visuals_and_restores() {
        let mut a = fixture();
        a.update();
        let saved = a.world_mut().resource_mut::<StudioInputs>().camera.take();
        a.update();
        let w = a.world();
        assert!(!w.resource::<sky::SkyPresentation>().enabled);
        assert!(!w.resource::<weather_fx::WeatherPresentation>().enabled);
        assert_eq!(
            w.resource::<heat_fx::HeatPresentation>().mode,
            heat_fx::HeatMode::Off
        );
        assert!(!w.resource::<visor::VisorSettings>().frost);
        assert!(w.resource::<metrics::MetricsSettings>().visible);
        assert_eq!(
            w.resource::<StudioInputs>().language,
            Some(locale::Language::En)
        );
        a.world_mut().resource_mut::<StudioInputs>().camera = saved;
        a.update();
        assert!(a.world().resource::<sky::SkyPresentation>().enabled);
        assert_eq!(
            a.world().resource::<heat_fx::HeatPresentation>().mode,
            heat_fx::HeatMode::Full
        );
    }
}
