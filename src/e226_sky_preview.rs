//! E235 static clear atmosphere for genuine ordinary/sandbox Volume rounds
//! and the explicit E226 art candidate. Existing one E169 pass over the unchanged
//! native starfield cubemap. Explicit campaign uses E126/E127; no second
//! clock, weather simulation, sky pass or light rig.
use crate::{
    balancing::strata::WorldProfile,
    game::{home_base::HomeBase,sandbox::{Gate as SandboxGate,WeatherRecord,DayRecord}},
    input::{CameraMode, InputMode},
    local_presentation::LocalPresentationSet,
    palette::{self, SunKey, e226_preview_enabled},
    planet::{
        daylight::{CampaignDaylight, DaylightCycle, ExposureAdaptation, terrain_forest_cover,sandbox_day_settings},
        grid::PlanetGrid,
        ice::IceWorld,
        regrowth::GrowthKind,
        surface_query::outer_radius_world,
        weather::{WeatherField, WeatherSample},
    },
    preferences::Preferences,
    session::{FrozenCampaignProfile, GameState, Role, SnapshotEpoch},
    studio::{
        CameraFeed, StudioInputs, StudioSet,
        sky::{self, PaintedSky, RadialFrame, SkyInput, SkyMood, SkyPresentation},
        weather_fx::{WEATHER_LAYER, WeatherPresentation},
    },
    studio_weather_adapter::{self, CampaignWeather, station_precip_shelter, station_shelter},
    test_world::{self, Mode},
    vehicles::{
        drive::CockpitView,
        fleet::{Fleet, VehicleKind},
    },
    world_origin::MainCamera,
};
use bevy::{
    camera::{Exposure, visibility::RenderLayers},
    ecs::system::SystemParam,
    light::{Skybox, VolumetricFog, VolumetricLight},
    math::DVec3,
    prelude::*,
};

// Artistic presentation distances on the existing small game planet, not
// atmospheric physics or vehicle limits. E226's low 14 m flight stays fully
// atmospheric, the configured 60 m ship flight can reach the original stars.
const FULL_ATMOSPHERE_M: f64 = 18.;
const FULL_ORBIT_M: f64 = 60.;

fn orbit_at(camera: DVec3, surface_radius_m: f64) -> Result<f32, &'static str> {
    let radius = camera.length();
    if !radius.is_finite()
        || radius <= 0.
        || !surface_radius_m.is_finite()
        || surface_radius_m <= 0.
    {
        return Err("E235 invalid real radial camera/surface radius");
    }
    let height = radius - surface_radius_m;
    // The E235 shader applies its own continuous smoothstep to this normalized
    // parameter. Do not quantize altitude or apply a second optical easing.
    Ok(((height - FULL_ATMOSPHERE_M) / (FULL_ORBIT_M - FULL_ATMOSPHERE_M)).clamp(0., 1.) as f32)
}

fn static_sky(
    camera: DVec3,
    surface_radius_m: f64,
    sun: Vec3,
) -> Result<(SkyInput, PaintedSky), &'static str> {
    let orbit = orbit_at(camera, surface_radius_m)?;
    let up = camera
        .try_normalize()
        .ok_or("E235 invalid real radial up")?
        .as_vec3();
    let sun = sun
        .try_normalize()
        .ok_or("E235 invalid real light direction")?;
    // Canonical world axes provide a view-independent tangent; exact poles
    // fall back to another orthogonal world axis without singularity.
    let east = Vec3::Y.cross(up).try_normalize().unwrap_or(Vec3::X);
    let frame = RadialFrame::from_up_east(up, east)?;
    // The approved clear reference supplies optical/decorative values only.
    // Reconstruct the genuine existing E69 direction in this radial frame.
    // Neither reference_rig nor weather-derived time is applied here.
    let (mut input, mut art) = SkyMood::ClearIceDay.reference();
    input.radial_up = frame.up;
    input.east_hint = frame.east;
    input.latitude_deg = frame.up.y.clamp(-1., 1.).asin().to_degrees();
    input.sun_elevation_deg = frame.up.dot(sun).clamp(-1., 1.).asin().to_degrees();
    input.sun_azimuth_deg = sun.dot(frame.east).atan2(sun.dot(frame.north)).to_degrees();
    art.orbit = orbit;
    input.frame()?;
    art.validate()?;
    Ok((input, art))
}

fn camera_sky(
    grid: &PlanetGrid,
    ice: &IceWorld,
    camera: DVec3,
    sun: Vec3,
) -> Result<(SkyInput, PaintedSky), &'static str> {
    // One exact gameplay column sample, not the current render LOD, nominal
    // planet radius, camera-relative origin or a visual depth approximation.
    // Legacy has no static atmosphere. A failed real volume lookup must not
    // silently become the nominal sphere (including during load/rejoin).
    if ice.volume().is_none() {
        return Err("E235 no genuine Volume round");
    }
    let surface =
        outer_radius_world(grid, Some(ice), camera).ok_or("E235 missing real radial surface")?;
    static_sky(camera, surface, sun)
}

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
enum StaticSkyMode {
    OrdinaryVolume,
    ArtReview,
}
impl StaticSkyMode {
    /// E234 bootstrap already validates all explicit review flags and refuses
    /// them without a matching isolated context. Use that single authority;
    /// do not infer real round mode from CLI flags, setup request or save name.
    fn select(mode: Mode, art_candidate: bool) -> Option<Self> {
        match (mode, art_candidate) {
            (Mode::Normal | Mode::Sandbox, false) => Some(Self::OrdinaryVolume),
            (Mode::Review, true) => Some(Self::ArtReview),
            _ => None,
        }
    }
}

/// The exact one camera layer owned by our adapter. Never restore an entire
/// stale RenderLayers mask over unrelated effects, map, or photo changes.
#[derive(Component, Clone, Copy)]
struct StaticSkyCamera {
    added_layer: bool,
    originally_implicit: bool,
}
fn detach_layer(
    commands: &mut Commands,
    entity: Entity,
    layers: Option<&RenderLayers>,
    owner: &StaticSkyCamera,
) {
    let mut camera = commands.entity(entity);
    if owner.added_layer {
        if let Some(layers) = layers.filter(|l| l.iter().any(|i| i == sky::SKY_LAYER)) {
            let remaining = layers.clone().without(sky::SKY_LAYER);
            if owner.originally_implicit && remaining == RenderLayers::default() {
                camera.try_remove::<RenderLayers>();
            } else {
                camera.try_insert(remaining);
            }
        }
    }
    camera.try_remove::<StaticSkyCamera>();
}

#[derive(SystemParam)]
struct CampaignContext<'w> {
    frozen: Option<Res<'w, FrozenCampaignProfile>>,
    home: Option<Res<'w, HomeBase>>,
    role: Option<Res<'w, Role>>,
    prefs: Option<Res<'w, Preferences>>,
    mode: Option<Res<'w, InputMode>>,
    camera_mode: Option<Res<'w, CameraMode>>,
    cockpit: Option<Res<'w, CockpitView>>,
    fleet: Option<Res<'w, Fleet>>,
    ambient: Option<ResMut<'w, GlobalAmbientLight>>,
    sandbox:SandboxGate<'w>,
    #[cfg(any(test, all(debug_assertions, feature = "dev-tools")))]
    developer_weather: crate::planet::weather::developer::Gate<'w>,
}
fn campaign_frame(
    frozen: &FrozenCampaignProfile,
    home: &HomeBase,
    grid: &PlanetGrid,
    ice: &IceWorld,
    camera: DVec3,
    weather: WeatherSample,
    day_override:Option<DayRecord>,
) -> Result<CampaignDaylight, String> {
    let volume = ice.volume().ok_or("E126 needs actual volume round")?;
    if !home.initialized
        || home.radius_m != grid.radius()
        || home.anchor.distance(volume.relief.start_direction()) > 1e-8
    {
        return Err("E126 needs the actual matching HomeBase anchor".into());
    }
    let full = volume.sample_full(grid, camera)?;
    let orbit = orbit_at(camera, full.surface.outer_radius_m)?;
    let habitat = volume.biome.habitat(&full.biome);
    // Confirmed underlying habitat and actual remaining ice, not dormant
    // models, frame-dependent foliage LOD or a guessed camera biome.
    let expected_canopy =
        (habitat.density * habitat.kinds[GrowthKind::Tree.index()]).clamp(0., 1.) as f32;
    let canopy = terrain_forest_cover(expected_canopy, full.surface.remaining_m)?;
    let settings=&frozen.settings().tag_nacht;
    let effective=if let Some(r)=day_override{
        sandbox_day_settings(settings,home.anchor,r.tick,r.phase.phase())?
    }else{settings.clone()};
    let instant = DaylightCycle::from_settings(&effective, home.anchor)?
        .instant(volume.simulation_tick);
    if weather.tick != instant.tick {
        return Err("E127 mismatched confirmed tick".into());
    }
    let clarity = physical_clarity(weather);
    let mut observer = instant.observer(camera, clarity, weather.cloud_cover, orbit, canopy)?;
    // Same physical storm shade even when local fog or particles are off.
    // E176 applies the sky optical multiplier separately at ApplyInputs;
    // no additional directional light or ambient source is created.
    observer.light.sun_multiplier *= 1. - 0.65 * weather.storm;
    observer.light.ambient_multiplier *= 1. + 0.13 * weather.storm;
    let station_factor = instant.station_light_factor(home.anchor)?;
    Ok(CampaignDaylight {
        instant,
        observer,
        station_factor,
    })
}

/// Weather sample and optical caps all use the same local absolute observer.
/// Cache only immutable field parameters; sample the real tick/surface every
/// feed. A different frozen profile invalidates the cache immediately.
fn campaign_weather(
    cache: &mut Option<(WorldProfile, Option<WeatherRecord>, WeatherField)>,
    camera: CameraFeed,
    ctx: &CampaignContext,
    grid: &PlanetGrid,
    ice: &IceWorld,
) -> Result<(CampaignWeather, WeatherPresentation), String> {
    let volume = ice.volume().ok_or("E127 needs actual volume round")?;
    let selected=ctx.sandbox.weather(volume);
    if cache
        .as_ref()
        .is_none_or(|(profile, previous, _)| profile != &volume.profile || *previous!=selected)
    {
        let field=if let Some(r)=selected{
            WeatherField::sandbox_override(&volume.profile,r.anchor,r.start_tick,r.preset)?
        }else{WeatherField::from_profile(&volume.profile)?};
        *cache=Some((volume.profile.clone(),selected,field));
    }
    let Some((_,_, field)) = cache.as_ref() else {
        return Err("E127 missing weather field".into());
    };
    #[cfg(any(test, all(debug_assertions, feature = "dev-tools")))]
    let field = if selected.is_none(){ctx.developer_weather.field(volume).unwrap_or(field)}else{field};
    let sample = field.sample_at(volume, grid, camera.absolute_position)?;
    let home = ctx.home.as_deref().ok_or("E127 missing actual home")?;
    // A chase camera is outdoors even when its driver is seated. Only the
    // real active cockpit (asset/seat resolved) is sheltered for closed kinds.
    // Photo mode owns its independently movable camera, not the seat pose.
    let closed_cockpit = ctx.mode.as_deref() != Some(&InputMode::Photo)
        && ctx.cockpit.as_deref().is_some_and(|c| c.active)
        && ctx.camera_mode.as_deref().is_some_and(|m| match m {
            CameraMode::Vehicle(id) => ctx
                .fleet
                .as_deref()
                .and_then(|f| f.all.get(id))
                .is_some_and(|v| v.kind != VehicleKind::Hovercraft),
            _ => false,
        });
    let shelter = if closed_cockpit {
        1.
    } else {
        station_shelter(home, camera.absolute_position)
    };
    let weather = CampaignWeather {
        sample,
        camera: camera.entity,
        observer: camera.absolute_position,
        shelter,
        exterior: !closed_cockpit,
    };
    let fallback = Preferences::default();
    let prefs = ctx.prefs.as_deref().unwrap_or(&fallback);
    let source = sample.presentation(
        weather.exterior,
        station_precip_shelter(home, sample),
        prefs.reduce_flash,
    );
    let mut view = studio_weather_adapter::presentation(
        Some(&source),
        Some(camera),
        prefs.graphics,
        prefs.reduced_motion,
        prefs.reduce_flash,
    )
    .ok_or("E127 invalid real view")?;
    // E176 density textures are reused until geometry changes. Its spherical
    // tangent patch is a visual approximation: keep curvature at the frozen
    // nominal radius, anchor it exactly to the real current ice surface.
    // This avoids rebuilding 3D textures for every sub-metre relief change.
    view.geometry.planet_radius_m = grid.radius() as f32;
    view.validate()?;
    Ok((weather, view))
}
fn physical_clarity(weather: WeatherSample) -> f32 {
    1. - (0.52 * weather.storm + 0.20 * weather.fog).min(0.76)
}
fn sky_for_weather(
    mut input: SkyInput,
    weather: WeatherSample,
    view: &WeatherPresentation,
) -> SkyInput {
    // StudioSet::ApplyInputs owns one multiply of E176's sky optics. Feed
    // the residual instead of dimming twice. The physical storm sky remains
    // visible even if local particle/fog effects are entirely disabled.
    let optics = view.optics();
    input.clarity = (physical_clarity(weather) / optics.sky_clarity).min(1.);
    if !view.active() {
        input.intensity *= 1. - 0.42 * weather.storm;
    }
    input
}

/// The existing audio collector must consume the exact resource published
/// this frame, before the one Studio apply-inputs pass. No second feed.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct CampaignWeatherFeed;

#[derive(Clone, Copy)]
struct ExposureOwner {
    entity: Entity,
    epoch: u64,
    base: Option<Exposure>,
    last: f32,
    adaptation: ExposureAdaptation,
}
fn restore_owned_exposure(
    commands: &mut Commands,
    query: &mut Query<Option<&mut Exposure>>,
    owner: ExposureOwner,
) {
    // A replacement/camera controller may already own the current value.
    // Restore only the value that is still exactly our last written offset.
    let Ok(current) = query.get_mut(owner.entity) else {
        return;
    };
    if current
        .as_ref()
        .is_none_or(|e| e.ev100.to_bits() != owner.last.to_bits())
    {
        return;
    }
    let mut entity = commands.entity(owner.entity);
    if let Some(base) = owner.base {
        entity.try_insert(base);
    } else {
        entity.try_remove::<Exposure>();
    }
}
fn adapt_campaign_exposure(
    mut commands: Commands,
    inputs: Res<StudioInputs>,
    daylight: Option<Res<CampaignDaylight>>,
    epoch: Option<Res<SnapshotEpoch>>,
    mode: Option<Res<InputMode>>,
    time: Option<Res<Time<Real>>>,
    mut query: Query<Option<&mut Exposure>>,
    mut owner: Local<Option<ExposureOwner>>,
) {
    // Photo owns the same camera's manually selected EV100. Its existing
    // enter/exit saves/restores exposure itself. Keep our suspended base
    // and last local adjustment intact; never touch its manual setting.
    if mode.as_deref() == Some(&InputMode::Photo) {
        return;
    }
    let selected = daylight
        .as_deref()
        .zip(epoch.as_deref())
        .and_then(|(d, e)| {
            inputs
                .camera
                .filter(|c| c.valid())
                .map(|c| (c.entity, e.0, d.observer.target_ev100_offset))
        });
    let entity = selected.map(|(e, ..)| e);
    if owner.as_ref().is_some_and(|o| Some(o.entity) != entity) {
        restore_owned_exposure(&mut commands, &mut query, owner.take().unwrap());
    }
    let Some((entity, epoch, target)) = selected else {
        return;
    };
    let Ok(mut current) = query.get_mut(entity) else {
        return;
    };
    let current_value = current.as_deref().copied();
    let previously_owned = owner.is_some();
    let mut state = owner.take().unwrap_or_else(|| ExposureOwner {
        entity,
        epoch,
        base: current_value,
        last: current_value.unwrap_or_default().ev100,
        adaptation: ExposureAdaptation::default(),
    });
    if previously_owned && current_value.map(|e| e.ev100.to_bits()) != Some(state.last.to_bits()) {
        // External authored exposure replaces our earlier value. Rebase;
        // never accumulate into the previous adapted setting.
        state.base = current_value;
        state.adaptation.reset();
    }
    if state.epoch != epoch {
        state.epoch = epoch;
        state.adaptation.reset();
    }
    let base = state.base.unwrap_or_default().ev100;
    let dt = time.as_deref().map_or(0., |t| t.delta_secs());
    let Ok(offset) = state.adaptation.sample(target, dt) else {
        return;
    };
    if !base.is_finite() {
        return;
    }
    let next = base + offset;
    if !next.is_finite() {
        return;
    }
    if let Some(ref mut exposure) = current {
        if exposure.ev100.to_bits() != next.to_bits() {
            exposure.ev100 = next;
        }
    } else {
        commands.entity(entity).try_insert(Exposure { ev100: next });
    }
    state.last = next;
    *owner = Some(state);
}

fn feed(
    mut commands: Commands,
    mode: Res<StaticSkyMode>,
    state: Res<State<GameState>>,
    mut inputs: ResMut<StudioInputs>,
    mut painted: Option<ResMut<PaintedSky>>,
    mut owns_painting: Local<bool>,
    grid: Option<Res<PlanetGrid>>,
    ice: Option<Res<IceWorld>>,
    mut suns: Query<(&mut Transform, &mut DirectionalLight, Has<SunKey>)>,
    mut campaign: CampaignContext,
    mut was_campaign: Local<bool>,
    mut weather_cache: Local<Option<(WorldProfile, Option<WeatherRecord>, WeatherField)>>,
    cameras: Query<
        (
            Entity,
            Option<&RenderLayers>,
            Option<&Skybox>,
            Option<&StaticSkyCamera>,
        ),
        With<MainCamera>,
    >,
    owners: Query<(Entity, Option<&RenderLayers>, &StaticSkyCamera)>,
) {
    // The current core owns this optional resource. Do not silently override
    // a separately supplied painting if a future adapter has installed one.
    if painted.is_some() && !*owns_painting {
        return;
    }
    // Static E235 stays exactly the original path in ordinary volume (no
    // campaign), legacy and every explicit art review. A real campaign
    // guest reads only the installed host-frozen profile and volume tick.
    let active_campaign = *mode == StaticSkyMode::OrdinaryVolume
        && *state.get() == GameState::Playing
        && campaign.frozen.is_some()
        && campaign.role.is_some()
        && campaign.home.is_some();
    if !active_campaign && *was_campaign {
        if let (Ok((mut transform, mut light, true)), Some(ambient)) =
            (suns.single_mut(), campaign.ambient.as_deref_mut())
        {
            palette::restore_campaign_light(grid.as_deref(), &mut light, &mut transform, ambient);
        }
        commands.remove_resource::<CampaignDaylight>();
        commands.remove_resource::<CampaignWeather>();
        inputs.weather = None;
        *weather_cache = None;
        *was_campaign = false;
    }
    let current = (|| {
        if *state.get() != GameState::Playing {
            return None;
        }
        let c = inputs.camera.filter(|c| c.valid())?;
        let (entity, layers, cubemap, owner) = cameras.get(c.entity).ok()?;
        // Wait for the real existing native cubemap. Never remove/replace it;
        // at full orbit the E235 pass hides, exposing precisely this skybox.
        if cubemap.is_none_or(|sky| sky.image.is_none()) {
            return None;
        }
        // Single real directional world light, not a local preview light.
        let ((sun, _, canonical), grid, ice) =
            (suns.single().ok()?, grid.as_deref()?, ice.as_deref()?);
        let frame = if active_campaign {
            if !canonical || campaign.ambient.is_none() {
                return None;
            }
            let (weather, view) =
                campaign_weather(&mut weather_cache, c, &campaign, grid, ice).ok()?;
            let day = campaign_frame(
                campaign.frozen.as_deref()?,
                campaign.home.as_deref()?,
                grid,
                ice,
                c.absolute_position,
                weather.sample,
                campaign.sandbox.day(ice.volume()?),
            )
            .ok()?;
            Some((day, weather, view))
        } else {
            None
        };
        let (input, art) = if let Some((d, weather, view)) = frame.as_ref() {
            (
                sky_for_weather(d.observer.sky, weather.sample, view),
                d.observer.painted,
            )
        } else {
            camera_sky(grid, ice, c.absolute_position, sun.rotation * Vec3::Z).ok()?
        };
        Some((entity, layers, owner, input, art, frame))
    })();
    let selected = current.as_ref().map(|(entity, ..)| *entity);
    for (entity, layers, owner) in &owners {
        if Some(entity) != selected {
            detach_layer(&mut commands, entity, layers, owner);
        }
    }
    let Some((entity, layers, owner, input, art, frame)) = current else {
        if *was_campaign {
            if let (Ok((mut transform, mut light, true)), Some(ambient)) =
                (suns.single_mut(), campaign.ambient.as_deref_mut())
            {
                palette::restore_campaign_light(
                    grid.as_deref(),
                    &mut light,
                    &mut transform,
                    ambient,
                );
            }
            commands.remove_resource::<CampaignDaylight>();
            commands.remove_resource::<CampaignWeather>();
            inputs.weather = None;
            *was_campaign = false;
        }
        // Actual main menu, legacy/load or missing/invalid camera/surface:
        // the Studio integration disables its one pass and leaves native sky.
        inputs.sky = None;
        if *owns_painting {
            commands.remove_resource::<PaintedSky>();
            *owns_painting = false;
        }
        return;
    };
    let dynamic = frame.is_some();
    if let Some((daylight, weather, view)) = frame {
        if let (Ok((mut transform, mut light, true)), Some(ambient)) =
            (suns.single_mut(), campaign.ambient.as_deref_mut())
        {
            palette::apply_campaign_light(
                &daylight.observer.light,
                &mut light,
                &mut transform,
                ambient,
            );
        }
        if !*was_campaign {
            info!(
                "E126 CORE frozen campaign volume tick={} actual authoritative daylight",
                daylight.instant.tick
            );
        }
        *was_campaign = true;
        commands.insert_resource(daylight);
        commands.insert_resource(weather);
        inputs.weather = Some(view);
    }
    if layers.is_none_or(|mask| !mask.iter().any(|i| i == sky::SKY_LAYER)) {
        let mask = layers.cloned().unwrap_or_default().with(sky::SKY_LAYER);
        commands.entity(entity).try_insert((
            mask,
            StaticSkyCamera {
                added_layer: true,
                originally_implicit: layers.is_none(),
            },
        ));
    } else if owner.is_none() {
        commands.entity(entity).try_insert(StaticSkyCamera {
            added_layer: false,
            originally_implicit: false,
        });
    }
    if owner.is_none() && !dynamic {
        // Preserve the established native review log contract; ordinary play
        // has its own one-per-activation line, never a fake review marker.
        match *mode {
            StaticSkyMode::ArtReview => info!(
                "REVIEW E226 existing Studio E235 clear reference over original Skybox: actual sun elevation_deg={:.3} azimuth_deg={:.3} radial orbit={:.4} fixed decorative phase; no weather/clock",
                input.sun_elevation_deg, input.sun_azimuth_deg, art.orbit
            ),
            StaticSkyMode::OrdinaryVolume => info!(
                "E235 CORE Volume static clear over original Skybox: actual sun elevation_deg={:.3} azimuth_deg={:.3} radial orbit={:.4} fixed decorative phase; no weather/clock",
                input.sun_elevation_deg, input.sun_azimuth_deg, art.orbit
            ),
        }
    }
    if let Some(ref mut painting) = painted {
        painting.set_if_neq(art);
    } else {
        commands.insert_resource(art);
    }
    *owns_painting = true;
    // One writer to the already registered Studio integration. Photo and
    // pause remain the same playing view; local photo capture copies this
    // existing layer, and StarfieldPlugin owns the same native cubemap.
    // No additional camera, material registry, solar rig, or local clock.
    inputs.sky = Some(SkyPresentation {
        enabled: true,
        input,
        // Decorative movement respects accessibility. Day/solar phase is
        // still the actual frozen volume tick, even with reduced motion.
        reduced_motion: !dynamic || campaign.prefs.as_deref().is_some_and(|p| p.reduced_motion),
        layer: sky::SKY_LAYER,
    });
}
/// Add only the E176 camera layer and the opt-in native fog component. Keep
/// all pre-existing masks/camera state; photo capture already copies these.
#[derive(Component, Clone, Copy)]
struct WeatherCamera {
    added_layer: bool,
    originally_implicit: bool,
    previous_fog: Option<VolumetricFog>,
    last_fog: Option<VolumetricFog>,
}
#[derive(Component)]
struct WeatherSun;
fn same_fog(a: VolumetricFog, b: VolumetricFog) -> bool {
    a.ambient_color == b.ambient_color
        && a.ambient_intensity == b.ambient_intensity
        && a.step_count == b.step_count
        && a.jitter == b.jitter
}
fn detach_weather_camera(
    commands: &mut Commands,
    entity: Entity,
    layers: Option<&RenderLayers>,
    fog: Option<&VolumetricFog>,
    owner: WeatherCamera,
) {
    let mut e = commands.entity(entity);
    if owner.added_layer {
        if let Some(layers) = layers.filter(|m| m.iter().any(|i| i == WEATHER_LAYER)) {
            let mask = layers.clone().without(WEATHER_LAYER);
            if owner.originally_implicit && mask == RenderLayers::default() {
                e.try_remove::<RenderLayers>();
            } else {
                e.try_insert(mask);
            }
        }
    }
    if fog
        .copied()
        .zip(owner.last_fog)
        .is_some_and(|(a, b)| same_fog(a, b))
    {
        if let Some(previous) = owner.previous_fog {
            e.try_insert(previous);
        } else {
            e.try_remove::<VolumetricFog>();
        }
    }
    e.try_remove::<WeatherCamera>();
}
fn weather_view(
    mut commands: Commands,
    inputs: Res<StudioInputs>,
    weather: Option<Res<CampaignWeather>>,
    cameras: Query<
        (
            Entity,
            Option<&RenderLayers>,
            Option<&VolumetricFog>,
            Option<&StaticSkyCamera>,
            Option<&WeatherCamera>,
        ),
        With<MainCamera>,
    >,
    owners: Query<(
        Entity,
        Option<&RenderLayers>,
        Option<&VolumetricFog>,
        &WeatherCamera,
    )>,
    suns: Query<(Entity, Has<VolumetricLight>, Has<WeatherSun>), With<SunKey>>,
) {
    let selected = weather.as_deref().zip(inputs.camera).and_then(|(w, c)| {
        let view = inputs.weather.as_ref().filter(|v| v.active())?;
        if !w.matches(c) {
            return None;
        }
        let (entity, mask, fog, sky, owner) = cameras.get(c.entity).ok()?;
        Some((entity, mask, fog, sky, owner, view.fog_view()))
    });
    for (entity, mask, fog, owner) in &owners {
        if selected.as_ref().is_none_or(|(e, ..)| *e != entity) {
            detach_weather_camera(&mut commands, entity, mask, fog, *owner);
        }
    }
    let fog_active = selected
        .as_ref()
        .is_some_and(|(_, _, _, _, _, f)| f.is_some());
    for (entity, existing, own) in &suns {
        let mut e = commands.entity(entity);
        if fog_active && !existing {
            e.try_insert((VolumetricLight, WeatherSun));
        } else if !fog_active && own {
            e.try_remove::<(VolumetricLight, WeatherSun)>();
        }
    }
    let Some((entity, mask, fog, sky, owner, desired_fog)) = selected else {
        return;
    };
    let added = mask.is_none_or(|m| !m.iter().any(|i| i == WEATHER_LAYER));
    let mut ownership = owner.copied().unwrap_or(WeatherCamera {
        added_layer: added,
        originally_implicit: mask.is_none() || sky.is_some_and(|s| s.originally_implicit),
        previous_fog: fog.copied(),
        last_fog: None,
    });
    let mut e = commands.entity(entity);
    if added {
        e.try_insert(mask.cloned().unwrap_or_default().with(WEATHER_LAYER));
        ownership.added_layer = true;
    }
    if let Some(desired) = desired_fog {
        // If another camera owner has deliberately changed native fog, don't
        // replace it and later restore an obsolete value over that owner.
        if ownership
            .last_fog
            .is_some_and(|last| fog.is_none_or(|actual| !same_fog(*actual, last)))
        {
            ownership.previous_fog = fog.copied();
        }
        if fog.is_none_or(|current| !same_fog(*current, desired)) {
            e.try_insert(desired);
        }
        ownership.last_fog = Some(desired);
    } else if let Some(last) = ownership.last_fog.take() {
        if fog.is_some_and(|actual| same_fog(*actual, last)) {
            if let Some(previous) = ownership.previous_fog {
                e.try_insert(previous);
            } else {
                e.try_remove::<VolumetricFog>();
            }
        }
        ownership.previous_fog = None;
    }
    e.try_insert(ownership);
}

pub struct ArtSkyPreviewPlugin;
impl ArtSkyPreviewPlugin {
    fn install(app: &mut App, mode: Option<StaticSkyMode>) {
        let Some(mode) = mode else { return };
        // The resource selects the painted variant only during a genuine
        // valid Volume view. No painted resource/layer left in menu/legacy.
        app.insert_resource(mode).add_systems(
            Update,
            (
                feed.in_set(CampaignWeatherFeed),
                weather_view,
                adapt_campaign_exposure,
            )
                .chain()
                .after(LocalPresentationSet::Feed)
                .before(StudioSet::ApplyInputs),
        );
    }
}
impl Plugin for ArtSkyPreviewPlugin {
    fn build(&self, app: &mut App) {
        let mode = app
            .world()
            .get_resource::<test_world::Context>()
            .map_or_else(|| test_world::active().mode(), |ctx| ctx.mode());
        Self::install(app, StaticSkyMode::select(mode, e226_preview_enabled()));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, strata::WorldSeed},
        game::home_base::HomeBase,
        planet::volume_round::VolumeRound,
        studio::CameraFeed,
    };

    #[test]
    fn actual_sun_reconstructed_at_poles_and_ordinary_radial_directions() {
        let (reference, reference_art) = SkyMood::ClearIceDay.reference();
        for up in [
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::X,
            Vec3::new(0.3, 0.8, -0.5).normalize(),
        ] {
            let sun = (up * 0.68 + up.any_orthonormal_vector() * 0.72).normalize();
            let (input, art) = static_sky(up.as_dvec3() * 2002., 2000., sun).unwrap();
            let recovered = input.sun_direction(input.frame().unwrap());
            assert!(recovered.distance(sun) < 1e-5);
            assert_eq!(input.motion_phase, reference.motion_phase);
            assert_eq!(input.day_phase, reference.day_phase);
            assert_eq!(input.intensity, reference.intensity);
            assert_eq!(input.clarity, reference.clarity);
            assert_eq!(input.aurora_intensity, reference.aurora_intensity);
            assert_eq!(art, reference_art);
        }
        assert!(static_sky(DVec3::ZERO, 2000., Vec3::Y).is_err());
        assert!(static_sky(DVec3::Y * 2000., f64::NAN, Vec3::Y).is_err());
        assert!(static_sky(DVec3::Y * 2000., 2000., Vec3::ZERO).is_err());
    }

    fn volume_world() -> (PlanetGrid, IceWorld) {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut ice = IceWorld::new(&grid, profile.abschluss_prozent);
        ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
        (grid, ice)
    }

    fn real_campaign_fixture(
        role: Role,
        tick: u64,
    ) -> (App, Entity, Entity, Handle<Image>, CameraFeed) {
        use crate::balancing::campaign::CampaignSettings;
        let (grid, mut ice) = volume_world();
        let (values, _) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut settings = CampaignSettings::parse_fragment(include_str!(
            "../assets/campaign-profiles/standard.toml"
        ))
        .unwrap();
        settings.tag_nacht.startphase = 0.;
        ice.volume_mut().unwrap().simulation_tick = tick;
        let dir = DVec3::new(home.anchor.x, 0., home.anchor.z).normalize_or(DVec3::Z);
        let ground = outer_radius_world(&grid, Some(&ice), dir).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(State::new(GameState::Playing))
            .insert_resource(grid)
            .insert_resource(ice)
            .insert_resource(home)
            .insert_resource(FrozenCampaignProfile::freeze(settings).unwrap())
            .insert_resource(role)
            .insert_resource(SnapshotEpoch(1))
            .insert_resource(InputMode::Play)
            .insert_resource(palette::ambient_light())
            .init_resource::<StudioInputs>()
            .init_resource::<Assets<Image>>();
        let w = app.world_mut();
        let original = w.resource_mut::<Assets<Image>>().add(Image::default());
        let camera = w
            .spawn((
                MainCamera,
                Exposure { ev100: 12. },
                Skybox {
                    image: Some(original.clone()),
                    brightness: crate::starfield::SKY_BRIGHTNESS,
                    ..default()
                },
                RenderLayers::from_layers(&[0, 28]),
            ))
            .id();
        let sun = w
            .spawn((
                SunKey,
                DirectionalLight {
                    shadow_maps_enabled: true,
                    ..default()
                },
                Transform::IDENTITY,
            ))
            .id();
        let feed = CameraFeed {
            entity: camera,
            authoritative: Transform::IDENTITY,
            absolute_position: dir * (ground + 2.),
            render_origin: dir * (ground + 2.),
        };
        w.resource_mut::<StudioInputs>().camera = Some(feed);
        ArtSkyPreviewPlugin::install(&mut app, Some(StaticSkyMode::OrdinaryVolume));
        (app, sun, camera, original, feed)
    }

    #[test]
    fn e115_weather_unauthorized_resource_never_changes_real_campaign_feed() {
        use crate::{
            net::sync::{NetRequests, NetStatus},
            planet::weather::{
                adapter_front_witness,
                developer::{Override, Preset},
            },
            session::{LocalPlayer, types::PlayerId},
        };
        let (grid, mut ice) = volume_world();
        let (tick, a, _) = adapter_front_witness(ice.volume_mut().unwrap(), &grid);
        let (mut app, _, _, _, mut camera) = real_campaign_fixture(Role::Solo, tick);
        camera.absolute_position = a;
        camera.render_origin = a;
        app.world_mut().resource_mut::<StudioInputs>().camera = Some(camera);
        app.insert_resource(LocalPlayer(PlayerId::HOST))
            .insert_resource(NetStatus::Offline)
            .init_resource::<NetRequests>()
            .insert_resource(test_world::Context::default());
        app.update();
        let normal = app.world().resource::<CampaignWeather>().sample;
        assert!(normal.storm > 0.3);
        let override_ = {
            let volume = app.world().resource::<IceWorld>().volume().unwrap();
            let o = Override::new(volume, a, 1, Preset::Clear, 30).unwrap();
            assert_eq!(
                o.active_field(volume, 1)
                    .unwrap()
                    .sample_at(volume, &grid, a)
                    .unwrap()
                    .storm,
                0.
            );
            o
        };
        // A forged-in-ECS object and correct epoch cannot authorize the normal
        // process. Nor can a Host/Guest consume it after a role transition.
        app.insert_resource(override_);
        for role in [Role::Solo, Role::Host, Role::Guest] {
            app.insert_resource(role);
            app.update();
            assert_eq!(app.world().resource::<CampaignWeather>().sample, normal);
        }
    }

    #[test]
    fn e127_real_campaign_weather_shared_front_audio_caps_and_landing() {
        use crate::{
            audio::{mixer::AudioRequests, studio_ambience::StudioAmbiencePlugin},
            planet::weather::adapter_front_witness,
            session::{
                LocalPlayer, Players,
                types::{PlayerId, PlayerPose},
            },
            studio::display::Level,
        };
        let (grid, mut ice) = volume_world();
        let (tick, a, b) = adapter_front_witness(ice.volume_mut().unwrap(), &grid);
        let attach_audio = |app: &mut App, player: PlayerId, pos: DVec3| {
            let mut players = Players::default();
            players.join(
                player,
                PlayerPose {
                    pos,
                    look: pos.normalize().any_orthonormal_vector(),
                },
            );
            app.insert_resource(LocalPlayer(player))
                .insert_resource(players)
                .init_resource::<Fleet>()
                .init_resource::<CameraMode>()
                .init_resource::<AudioRequests>()
                .init_resource::<Preferences>()
                .add_plugins(StudioAmbiencePlugin);
        };
        let move_camera = |app: &mut App, mut feed: CameraFeed, pos: DVec3| {
            feed.absolute_position = pos;
            feed.render_origin = pos;
            app.world_mut().resource_mut::<StudioInputs>().camera = Some(feed);
        };
        let (mut host, sun, cam, _, hf) = real_campaign_fixture(Role::Host, tick);
        let (mut guest, _, _, _, gf) = real_campaign_fixture(Role::Guest, tick);
        attach_audio(&mut host, PlayerId::HOST, a);
        attach_audio(&mut guest, PlayerId::GUEST, b);
        // Unlike the historical E126 fixture, do not start pre-registered on
        // E176's layer: prove real acquisition and release of its own bit.
        host.world_mut()
            .entity_mut(cam)
            .insert(RenderLayers::from_layers(&[0, 17]));
        move_camera(&mut host, hf, a);
        move_camera(&mut guest, gf, b);
        host.update();
        guest.update();
        let hs = host.world().resource::<CampaignWeather>().sample;
        let gs = guest.world().resource::<CampaignWeather>().sample;
        assert_eq!(hs.tick, tick);
        assert_eq!(gs.tick, tick);
        assert!(hs.storm - gs.storm > 0.30);
        assert!(hs.visibility_factor < 1.);
        let read = host.world().resource::<StudioInputs>();
        let view = read.weather.as_ref().unwrap();
        let sound = read.ambience.unwrap();
        let sky = read.sky.as_ref().unwrap();
        assert_eq!(sound.wind, hs.wind);
        assert_eq!(sound.storm, hs.storm);
        assert_eq!(
            host.world().resource::<PaintedSky>().cloud_cover,
            hs.cloud_cover
        );
        assert!(
            (sky.input.clarity * view.optics().sky_clarity - physical_clarity(hs)).abs() < 1e-6
        );
        assert!(view.optics().flash > 0.);
        assert!((view.input.origin_world + view.input.radial_up_world * 2.).length() < 1e-4);
        assert!(
            host.world()
                .get::<RenderLayers>(cam)
                .unwrap()
                .iter()
                .any(|i| i == WEATHER_LAYER)
        );
        assert!(host.world().get::<VolumetricFog>(cam).is_some());
        assert!(host.world().get::<VolumetricLight>(sun).is_some());
        // Same confirmed tick and actual same observer after rejoin, neither
        // wall clock nor independent climate state on the receiving peer.
        move_camera(&mut guest, gf, a);
        guest.update();
        assert_eq!(guest.world().resource::<CampaignWeather>().sample, hs);
        guest.world_mut().insert_resource(SnapshotEpoch(2));
        guest.update();
        assert_eq!(guest.world().resource::<CampaignWeather>().sample, hs);
        // Low fog and disabled/reduced-flash are presentation policy only.
        {
            let mut p = host.world_mut().resource_mut::<Preferences>();
            p.graphics.fog = Level::Low;
            p.graphics.particles = Level::Off;
            p.reduce_flash = true;
            p.reduced_motion = true;
        }
        host.update();
        let read = host.world().resource::<StudioInputs>();
        let view = read.weather.as_ref().unwrap();
        assert_eq!(
            view.quality,
            crate::studio::weather_fx::WeatherQuality::GroundLow
        );
        assert_eq!(view.input.snow, 0.);
        assert_eq!(view.input.ice_rain, 0.);
        assert_eq!(view.optics().flash, 0.);
        assert!(view.reduced_motion);
        assert_eq!(read.ambience.unwrap().storm, hs.storm);
        assert_eq!(host.world().resource::<CampaignWeather>().sample, hs);
        host.world_mut().resource_mut::<Preferences>().graphics.fog = Level::Off;
        host.update();
        let read = host.world().resource::<StudioInputs>();
        assert!(!read.weather.as_ref().unwrap().active());
        assert_eq!(read.ambience.unwrap().storm, hs.storm);
        assert!(host.world().get::<VolumetricFog>(cam).is_none());
        assert!(host.world().get::<VolumetricLight>(sun).is_none());
        let layers = host.world().get::<RenderLayers>(cam).unwrap();
        assert!(layers.iter().any(|i| i == 17));
        assert!(!layers.iter().any(|i| i == WEATHER_LAYER));
        // Actual landing vs high altitude: same seeded world/tick, no physics
        // command, no artificial camera-space fog or render-distance weather.
        let orbit = a.normalize() * (a.length() + grid.radius() * 0.13);
        move_camera(&mut host, hf, orbit);
        host.update();
        let high = host.world().resource::<CampaignWeather>().sample;
        assert_eq!(high.fog, 0.);
        assert_eq!(high.storm, 0.);
        assert_eq!(high.visibility_factor, 1.);
        move_camera(&mut host, hf, a);
        host.update();
        assert_eq!(host.world().resource::<CampaignWeather>().sample, hs);
        // No campaign state in historic Volume, menu or explicit art review.
        host.world_mut().remove_resource::<FrozenCampaignProfile>();
        host.update();
        assert!(!host.world().contains_resource::<CampaignWeather>());
        assert!(host.world().resource::<StudioInputs>().weather.is_none());
        assert_eq!(
            host.world()
                .resource::<StudioInputs>()
                .ambience
                .unwrap()
                .storm,
            0.
        );
        println!(
            "E127 actual App shared tick={tick} storm {:.4}/{:.4}, fog {:.4}, ground transmission {:.4}, high {:.4}",
            hs.storm, gs.storm, hs.fog, hs.visibility_factor, high.visibility_factor
        );
    }

    #[test]
    fn e127_real_home_roof_cockpit_chase_and_fog_owner_lifecycle() {
        use crate::{
            session::types::{DriveIntent, VehicleId},
            vehicles::fleet::Vehicle,
        };
        let (mut app, sun, camera, _, mut c) = real_campaign_fixture(Role::Solo, 0);
        let home = app.world().resource::<HomeBase>();
        let inside = home.point(DVec3::new(0., home.spec.deck_height_m + 1.7, 0.));
        c.absolute_position = inside;
        c.render_origin = inside;
        let id = VehicleId(3);
        let mut fleet = Fleet::default();
        fleet.all.insert(
            id,
            Vehicle {
                id,
                kind: VehicleKind::GKlasse,
                pos: inside,
                last_pos: inside,
                forward: inside.normalize().any_orthonormal_vector(),
                speed: 0.,
                breite_stufe: 0,
                tempo_stufe: 0,
                driver: None,
                intent: DriveIntent::default(),
                energy: 0.,
                working: false,
                flying: false,
            },
        );
        app.insert_resource(fleet)
            .insert_resource(CameraMode::Vehicle(id))
            .init_resource::<CockpitView>();
        app.world_mut().resource_mut::<StudioInputs>().camera = Some(c);
        app.update();
        let w = app.world().resource::<CampaignWeather>();
        assert!(w.exterior && w.shelter > 0.5 && w.shelter < 1.);
        let view = app
            .world()
            .resource::<StudioInputs>()
            .weather
            .as_ref()
            .unwrap();
        let frame =
            RadialFrame::from_up_east(view.input.radial_up_world, view.input.east_hint_world)
                .unwrap();
        let delta = (inside - w.sample.ground_absolute).as_vec3();
        let local = Vec3::new(
            delta.dot(frame.east),
            delta.dot(frame.up),
            -delta.dot(frame.north),
        );
        assert!(view.input.shelters.iter().any(|b| b.excludes(local, 0.)));
        // The real controller only sets active after a resolved model seat.
        // Drive this published flag at the actual adapter boundary; never
        // treat merely possessing a vehicle as an interior camera.
        app.world_mut().resource_mut::<CockpitView>().active = true;
        app.update();
        assert!(!app.world().resource::<CampaignWeather>().exterior);
        assert!(
            !app.world()
                .resource::<StudioInputs>()
                .weather
                .as_ref()
                .unwrap()
                .active()
        );
        assert!(app.world().get::<VolumetricFog>(camera).is_none());
        assert!(app.world().get::<VolumetricLight>(sun).is_none());
        // Existing open hovercraft does not claim to be sealed, even if a
        // model camera is activated. Photo also owns its independent eye.
        app.world_mut()
            .resource_mut::<Fleet>()
            .all
            .get_mut(&id)
            .unwrap()
            .kind = VehicleKind::Hovercraft;
        app.update();
        assert!(app.world().resource::<CampaignWeather>().exterior);
        app.world_mut()
            .resource_mut::<Fleet>()
            .all
            .get_mut(&id)
            .unwrap()
            .kind = VehicleKind::GKlasse;
        app.world_mut().insert_resource(InputMode::Photo);
        app.update();
        assert!(app.world().resource::<CampaignWeather>().exterior);
        app.world_mut().insert_resource(StaticSkyMode::ArtReview);
        app.update();
        assert!(!app.world().contains_resource::<CampaignWeather>());
        assert!(app.world().resource::<StudioInputs>().weather.is_none());
    }

    #[test]
    fn e126_real_campaign_one_sun_actual_tick_poles_and_rejoin() {
        let (mut host, sun, camera, original, mut feed) = real_campaign_fixture(Role::Host, 0);
        host.update();
        let original_instant = host.world().resource::<CampaignDaylight>().instant;
        assert_eq!(original_instant.tick, 0);
        let night_ev = host.world().get::<Exposure>(camera).unwrap().ev100;
        assert!(night_ev < 12., "dark actual campaign exposure {night_ev}");
        assert_eq!(
            host.world_mut()
                .query::<&DirectionalLight>()
                .iter(host.world())
                .count(),
            1
        );
        assert!(
            host.world()
                .get::<DirectionalLight>(sun)
                .unwrap()
                .shadow_maps_enabled
        );
        for dir in [DVec3::Y, DVec3::NEG_Y, DVec3::X] {
            let ground = outer_radius_world(
                host.world().resource::<PlanetGrid>(),
                Some(host.world().resource::<IceWorld>()),
                dir,
            )
            .unwrap();
            feed.absolute_position = dir * (ground + 2.);
            feed.render_origin = feed.absolute_position;
            host.world_mut().resource_mut::<StudioInputs>().camera = Some(feed);
            host.update();
            let d = host.world().resource::<CampaignDaylight>();
            let sky = host
                .world()
                .resource::<StudioInputs>()
                .sky
                .as_ref()
                .unwrap();
            assert_eq!(d.instant, original_instant);
            assert!(
                sky.input
                    .sun_direction(sky.input.frame().unwrap())
                    .distance(d.instant.direction_to_sun.as_vec3())
                    < 1e-5
            );
            assert!(
                (host.world().get::<Transform>(sun).unwrap().rotation * Vec3::Z)
                    .distance(d.instant.direction_to_sun.as_vec3())
                    < 1e-5
            );
            if dir == DVec3::Y {
                assert!((sky.input.sun_elevation_deg - 23.).abs() < 1e-4);
            }
            if dir == DVec3::NEG_Y {
                assert!((sky.input.sun_elevation_deg + 23.).abs() < 1e-4);
            }
            assert_eq!(
                host.world().get::<Skybox>(camera).unwrap().image.as_ref(),
                Some(&original)
            );
        }
        let tick = 10873;
        host.world_mut()
            .resource_mut::<IceWorld>()
            .volume_mut()
            .unwrap()
            .simulation_tick = tick;
        host.update();
        let expected = host.world().resource::<CampaignDaylight>().instant;
        let (mut joined, guest_sun, _, _, mut remote_feed) =
            real_campaign_fixture(Role::Guest, tick);
        remote_feed.absolute_position = feed.absolute_position;
        remote_feed.render_origin = feed.render_origin;
        joined.world_mut().resource_mut::<StudioInputs>().camera = Some(remote_feed);
        joined.update();
        let d = joined.world().resource::<CampaignDaylight>();
        assert_eq!(expected, d.instant);
        assert_eq!(
            host.world().get::<Transform>(sun).unwrap().rotation,
            joined.world().get::<Transform>(guest_sun).unwrap().rotation
        );
        // No independently advancing phase from render frame processing.
        for _ in 0..5 {
            joined.update();
        }
        assert_eq!(
            joined.world().resource::<CampaignDaylight>().instant,
            expected
        );
    }

    #[test]
    fn e126_campaign_exposure_owns_only_local_camera_and_preserves_photo_and_legacy() {
        let (mut app, sun, camera, _, _) = real_campaign_fixture(Role::Solo, 0);
        app.update();
        let adapted = app.world().get::<Exposure>(camera).unwrap().ev100;
        assert!(adapted < 12.);
        // Model the real local photo controller's existing save/manual/
        // restore lifecycle. Its explicit EV owns the same camera.
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Photo;
        app.world_mut()
            .entity_mut(camera)
            .insert(Exposure { ev100: 7.25 });
        app.update();
        assert_eq!(app.world().get::<Exposure>(camera).unwrap().ev100, 7.25);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Play;
        app.world_mut()
            .entity_mut(camera)
            .insert(Exposure { ev100: adapted });
        app.update();
        assert!((app.world().get::<Exposure>(camera).unwrap().ev100 - adapted).abs() < 1e-5);
        // Authored camera EV is restored on profile loss, existing E235
        // static sky remains active, no new light and no stale day phase.
        app.world_mut().remove_resource::<FrozenCampaignProfile>();
        app.update();
        assert!(!app.world().contains_resource::<CampaignDaylight>());
        assert_eq!(app.world().get::<Exposure>(camera).unwrap().ev100, 12.);
        assert_eq!(
            app.world()
                .get::<DirectionalLight>(sun)
                .unwrap()
                .illuminance,
            palette::art_lighting(false).lux
        );
        assert!(
            app.world()
                .resource::<StudioInputs>()
                .sky
                .as_ref()
                .unwrap()
                .reduced_motion
        );
        let (mut missing, _, cam, _, _) = real_campaign_fixture(Role::Solo, 0);
        missing.world_mut().remove_resource::<Role>();
        missing.update();
        assert!(!missing.world().contains_resource::<CampaignDaylight>());
        assert_eq!(missing.world().get::<Exposure>(cam).unwrap().ev100, 12.);
    }

    #[test]
    fn e126_campaign_profile_never_applies_in_art_review() {
        let (mut app, _, cam, _, _) = real_campaign_fixture(Role::Host, 0);
        app.world_mut().insert_resource(StaticSkyMode::ArtReview);
        app.update();
        assert!(!app.world().contains_resource::<CampaignDaylight>());
        assert_eq!(app.world().get::<Exposure>(cam).unwrap().ev100, 12.);
        assert!(
            app.world()
                .resource::<StudioInputs>()
                .sky
                .as_ref()
                .unwrap()
                .reduced_motion
        );
    }

    #[test]
    fn e235_orbit_is_continuous_relative_to_real_generated_column_not_nominal_radius() {
        let (grid, ice) = volume_world();
        let volume = ice.volume().unwrap();
        let (dir, surface) = grid
            .ids()
            .filter_map(|id| {
                let dir = grid.center(id).normalize();
                let surface = volume.outer_radius(&grid, dir)?;
                ((surface - grid.radius()).abs() > 0.5).then_some((dir, surface))
            })
            .next()
            .expect("actual non-spherical generated ice");
        let sun = Vec3::new(0.4, 0.8, -0.3).normalize();
        for (height, expected) in [
            (0., 0.),
            (14., 0.),
            (18., 0.),
            (28.5, 0.25),
            (39., 0.5),
            (49.5, 0.75),
            (60., 1.),
            (120., 1.),
        ] {
            let (input, art) = camera_sky(&grid, &ice, dir * (surface + height), sun).unwrap();
            assert!(
                (art.orbit - expected).abs() < 1e-6,
                "actual height {height}, orbit {}",
                art.orbit
            );
            assert!(input.sun_direction(input.frame().unwrap()).distance(sun) < 1e-5);
        }
        assert!((orbit_at(dir * (surface + 39.), grid.radius()).unwrap() - 0.5).abs() > 0.01);
        // Signed support/floating-origin invariance is based on the absolute
        // radial position, never a camera-local offset or planet centre.
        let before = orbit_at(dir * (surface + 38.99), surface).unwrap();
        let after = orbit_at(dir * (surface + 39.01), surface).unwrap();
        assert!(before < 0.5 && after > 0.5 && after - before < 0.001);
    }

    fn check_actual_volume_gate(launch: Mode, art_candidate: bool, enabled: bool) {
        let mode = StaticSkyMode::select(launch, art_candidate);
        assert_eq!(mode.is_some(), enabled);
        let (grid, ice) = volume_world();
        let dir = DVec3::Y;
        let ground = outer_radius_world(&grid, Some(&ice), dir).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(State::new(GameState::Playing))
            .insert_resource(grid)
            .insert_resource(ice)
            .init_resource::<StudioInputs>()
            .init_resource::<Assets<Image>>();
        let w = app.world_mut();
        let original = w.resource_mut::<Assets<Image>>().add(Image::default());
        let box_component = Skybox {
            image: Some(original.clone()),
            brightness: crate::starfield::SKY_BRIGHTNESS,
            ..default()
        };
        let base_layers = RenderLayers::from_layers(&[0, 28]);
        let camera = w
            .spawn((MainCamera, box_component.clone(), base_layers.clone()))
            .id();
        let other = w.spawn((box_component, RenderLayers::layer(0))).id();
        w.spawn((DirectionalLight::default(), Transform::IDENTITY));
        let mut c = CameraFeed {
            entity: camera,
            authoritative: Transform::IDENTITY,
            absolute_position: dir * (ground + 39.),
            render_origin: dir * (ground + 39.),
        };
        w.resource_mut::<StudioInputs>().camera = Some(c);
        ArtSkyPreviewPlugin::install(&mut app, mode);
        app.update();
        let w = app.world_mut();
        assert_eq!(w.resource::<StudioInputs>().sky.is_some(), enabled);
        assert_eq!(w.contains_resource::<PaintedSky>(), enabled);
        let expected = if enabled {
            base_layers.clone().with(sky::SKY_LAYER)
        } else {
            base_layers.clone()
        };
        assert_eq!(*w.get::<RenderLayers>(camera).unwrap(), expected);
        assert_eq!(
            *w.get::<RenderLayers>(other).unwrap(),
            RenderLayers::layer(0)
        );
        assert_eq!(
            w.get::<Skybox>(camera).unwrap().image.as_ref(),
            Some(&original)
        );
        assert_eq!(
            w.get::<Skybox>(other).unwrap().image.as_ref(),
            Some(&original)
        );
        if enabled {
            assert!((w.resource::<PaintedSky>().orbit - 0.5).abs() < 1e-6);
            c.absolute_position = dir * (ground + 120.);
            // Actual world position changes, render-relative camera remains zero.
            c.render_origin = c.absolute_position;
            w.resource_mut::<StudioInputs>().camera = Some(c);
            app.update();
            let w = app.world_mut();
            assert_eq!(w.resource::<PaintedSky>().orbit, 1.);
            assert_eq!(
                w.get::<Skybox>(camera).unwrap().image.as_ref(),
                Some(&original)
            );
            w.resource_mut::<StudioInputs>().camera = None;
            app.update();
            assert!(app.world().resource::<StudioInputs>().sky.is_none());
            assert!(!app.world().contains_resource::<PaintedSky>());
            assert!(app.world().get::<StaticSkyCamera>(camera).is_none());
            assert_eq!(app.world().get::<RenderLayers>(camera), Some(&base_layers));
            assert_eq!(
                app.world().get::<Skybox>(camera).unwrap().image.as_ref(),
                Some(&original)
            );
        }
    }

    #[test]
    fn e235_core_gate_preserves_existing_cubemap_and_default_camera_layers() {
        check_actual_volume_gate(Mode::Normal, false, true);
        check_actual_volume_gate(Mode::Review, false, false);
        check_actual_volume_gate(Mode::Review, true, true);
        check_actual_volume_gate(Mode::Demo, false, false);
    }

    #[test]
    fn e235_sandbox_real_volume_uses_same_static_look_but_not_review_override() {
        check_actual_volume_gate(Mode::Sandbox, false, true);
        check_actual_volume_gate(Mode::Sandbox, true, false);
    }

    #[test]
    fn e235_normal_and_sandbox_policy_excludes_demo_and_other_reviews() {
        use StaticSkyMode::*;
        assert_eq!(
            StaticSkyMode::select(Mode::Normal, false),
            Some(OrdinaryVolume)
        );
        // A contradictory normal context + review candidate fails closed;
        // production E234 bootstrap already refuses it before plugin setup.
        assert_eq!(StaticSkyMode::select(Mode::Normal, true), None);
        assert_eq!(StaticSkyMode::select(Mode::Review, true), Some(ArtReview));
        // E226_ART=0 and all other explicit native review cases are unchanged.
        assert_eq!(StaticSkyMode::select(Mode::Review, false), None);
        assert_eq!(
            StaticSkyMode::select(Mode::Sandbox, false),
            Some(OrdinaryVolume)
        );
        // E234 forbids review overrides in a sandbox; its normal appearance
        // is the same as ordinary Volume. No sandbox wallet/state read here.
        assert_eq!(StaticSkyMode::select(Mode::Sandbox, true), None);
        for art in [false, true] {
            assert_eq!(StaticSkyMode::select(Mode::Demo, art), None);
        }
    }

    #[test]
    fn e235_real_normal_volume_legacy_menu_and_invalid_column_lifecycle() {
        let (grid, ice) = volume_world();
        let dir = DVec3::Y;
        let ground = outer_radius_world(&grid, Some(&ice), dir).unwrap();
        let legacy = IceWorld::new(&grid, 98.);
        assert!(camera_sky(&grid, &legacy, dir * (grid.radius() + 1.7), Vec3::Z).is_err());
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(State::new(GameState::Playing))
            .insert_resource(grid)
            .insert_resource(legacy)
            .init_resource::<StudioInputs>()
            .init_resource::<Assets<Image>>()
            .insert_resource(crate::input::InputMode::Play);
        let w = app.world_mut();
        let original = w.resource_mut::<Assets<Image>>().add(Image::default());
        let camera = w
            .spawn((
                MainCamera,
                Skybox {
                    image: Some(original.clone()),
                    brightness: crate::starfield::SKY_BRIGHTNESS,
                    ..default()
                },
            ))
            .id();
        let sun = w
            .spawn((DirectionalLight::default(), Transform::IDENTITY))
            .id();
        let mut c = CameraFeed {
            entity: camera,
            authoritative: Transform::IDENTITY,
            absolute_position: dir * (ground + 1.7),
            render_origin: dir * (ground + 1.7),
        };
        w.resource_mut::<StudioInputs>().camera = Some(c);
        ArtSkyPreviewPlugin::install(&mut app, StaticSkyMode::select(Mode::Normal, false));
        let verify_legacy = |w: &World| {
            assert!(w.resource::<StudioInputs>().sky.is_none());
            assert!(!w.contains_resource::<PaintedSky>());
            assert!(w.get::<StaticSkyCamera>(camera).is_none());
            assert!(w.get::<RenderLayers>(camera).is_none());
            assert_eq!(
                w.get::<Skybox>(camera).unwrap().image.as_ref(),
                Some(&original)
            );
        };
        let verify_volume = |w: &World| {
            let sky = w.resource::<StudioInputs>().sky.as_ref().unwrap();
            assert!(sky.enabled && sky.reduced_motion);
            assert!(
                (sky.input.sun_direction(sky.input.frame().unwrap()) - Vec3::Z).length() < 1e-5
            );
            assert_eq!(w.resource::<PaintedSky>().orbit, 0.);
            assert_eq!(
                w.get::<RenderLayers>(camera),
                Some(&RenderLayers::from_layers(&[0, sky::SKY_LAYER]))
            );
            assert_eq!(
                w.get::<Skybox>(camera).unwrap().image.as_ref(),
                Some(&original)
            );
        };
        app.update();
        verify_legacy(app.world());
        let legacy = app.world_mut().remove_resource::<IceWorld>().unwrap();
        app.world_mut().insert_resource(ice);
        app.update();
        verify_volume(app.world());
        // The actual photo/pause contexts retain the same scene and main layer;
        // the existing photo system may copy that layer to its own safe target.
        app.world_mut()
            .insert_resource(crate::input::InputMode::Photo);
        app.update();
        verify_volume(app.world());
        app.world_mut()
            .insert_resource(crate::input::InputMode::Menu);
        app.update();
        verify_volume(app.world());
        app.world_mut().insert_resource(State::new(GameState::Menu));
        app.update();
        verify_legacy(app.world());
        app.world_mut()
            .insert_resource(State::new(GameState::Playing));
        app.update();
        verify_volume(app.world());
        // Invalid exact radial sample: fail closed, never use nominal sphere.
        let saved = c;
        c.absolute_position = DVec3::ZERO;
        c.render_origin = DVec3::ZERO;
        app.world_mut().resource_mut::<StudioInputs>().camera = Some(c);
        app.update();
        verify_legacy(app.world());
        app.world_mut().resource_mut::<StudioInputs>().camera = Some(saved);
        app.update();
        verify_volume(app.world());
        // A missing real light or missing volume (load/rejoin) is also closed.
        app.world_mut().despawn(sun);
        app.update();
        verify_legacy(app.world());
        app.world_mut()
            .spawn((DirectionalLight::default(), Transform::IDENTITY));
        app.update();
        verify_volume(app.world());
        let volume = app.world_mut().remove_resource::<IceWorld>().unwrap();
        app.world_mut().insert_resource(legacy);
        app.update();
        verify_legacy(app.world());
        app.world_mut().insert_resource(volume);
        app.update();
        verify_volume(app.world());
    }

    #[test]
    fn e235_camera_replacement_restores_only_owned_layer_and_never_uses_photo_target() {
        let (grid, ice) = volume_world();
        let dir = DVec3::Y;
        let ground = outer_radius_world(&grid, Some(&ice), dir).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(State::new(GameState::Playing))
            .insert_resource(grid)
            .insert_resource(ice)
            .init_resource::<StudioInputs>()
            .init_resource::<Assets<Image>>();
        let w = app.world_mut();
        let original = w.resource_mut::<Assets<Image>>().add(Image::default());
        let skybox = Skybox {
            image: Some(original.clone()),
            ..default()
        };
        let old = w
            .spawn((MainCamera, skybox.clone(), RenderLayers::layer(0)))
            .id();
        w.spawn((DirectionalLight::default(), Transform::IDENTITY));
        let mut c = CameraFeed {
            entity: old,
            authoritative: Transform::IDENTITY,
            absolute_position: dir * (ground + 39.),
            render_origin: dir * (ground + 39.),
        };
        w.resource_mut::<StudioInputs>().camera = Some(c);
        ArtSkyPreviewPlugin::install(&mut app, Some(StaticSkyMode::OrdinaryVolume));
        app.update();
        let w = app.world_mut();
        let preexisting = RenderLayers::from_layers(&[0, 28, sky::SKY_LAYER]);
        // An unrelated local effect changes existing layers while our marker
        // owns only SKY_LAYER. The old camera is no longer the main camera.
        w.entity_mut(old)
            .insert(preexisting.clone())
            .remove::<MainCamera>();
        let replacement = w
            .spawn((MainCamera, skybox.clone(), preexisting.clone()))
            .id();
        let photo_target = w.spawn((skybox, preexisting.clone())).id();
        c.entity = replacement;
        w.resource_mut::<StudioInputs>().camera = Some(c);
        app.update();
        let w = app.world_mut();
        assert!(w.get::<StaticSkyCamera>(old).is_none());
        assert_eq!(
            w.get::<RenderLayers>(old),
            Some(&preexisting.clone().without(sky::SKY_LAYER))
        );
        assert_eq!(w.get::<RenderLayers>(replacement), Some(&preexisting));
        assert_eq!(w.get::<RenderLayers>(photo_target), Some(&preexisting));
        assert!(w.get::<StaticSkyCamera>(photo_target).is_none());
        assert!((w.resource::<PaintedSky>().orbit - 0.5).abs() < 1e-6);
        // Even a well-formed secondary camera feed is not the actual MainCamera.
        c.entity = photo_target;
        w.resource_mut::<StudioInputs>().camera = Some(c);
        app.update();
        let w = app.world();
        assert!(w.resource::<StudioInputs>().sky.is_none());
        assert!(!w.contains_resource::<PaintedSky>());
        assert!(w.get::<StaticSkyCamera>(replacement).is_none());
        assert_eq!(w.get::<RenderLayers>(replacement), Some(&preexisting));
        assert_eq!(w.get::<RenderLayers>(photo_target), Some(&preexisting));
        for entity in [old, replacement, photo_target] {
            assert_eq!(
                w.get::<Skybox>(entity).unwrap().image.as_ref(),
                Some(&original)
            );
        }
    }
}
