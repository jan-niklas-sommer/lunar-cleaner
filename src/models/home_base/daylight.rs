//! E126 production brightness of the seven existing E81 HomeBase fixtures.
//! The parent mesh builder remains the single owner of their geometry,
//! transforms, colors, cones, ranges, and shadow allocation.
use super::{StationVisual, sync_station};
use crate::{
    e226_sky_preview::CampaignWeatherFeed,
    game::home_base::HomeBase,
    palette,
    planet::{
        daylight::{CampaignDaylight, station_factor_at_tick},
        grid::PlanetGrid,
        ice::IceWorld,
    },
    session::{FrozenCampaignProfile, GameState, Role},
    test_world::{self, Mode},
    world_origin::AbsolutePosition,
};
use bevy::prelude::*;

/// Only installed at the existing E81 SpotLight construction site. Do not
/// derive ownership from a name, shared material, or arbitrary PointLight.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct StationLamp {
    authored_intensity: f32,
}
impl StationLamp {
    pub(crate) fn new(authored_intensity: f32) -> Self {
        Self { authored_intensity }
    }
    pub(crate) fn authored_intensity(self) -> f32 {
        self.authored_intensity
    }
}

pub(super) struct StationDaylightPlugin;
impl Plugin for StationDaylightPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            apply_station_lighting
                .after(sync_station)
                .after(CampaignWeatherFeed),
        );
    }
}

fn apply_station_lighting(
    state: Res<State<GameState>>,
    context: Option<Res<test_world::Context>>,
    home: Option<Res<HomeBase>>,
    grid: Option<Res<PlanetGrid>>,
    profile: Option<Res<FrozenCampaignProfile>>,
    role: Option<Res<Role>>,
    ice: Option<Res<IceWorld>>,
    published: Option<Res<CampaignDaylight>>,
    sandbox:crate::game::sandbox::Gate,
    roots: Query<(&StationVisual, &AbsolutePosition, &Visibility)>,
    mut fixtures: Query<(&StationLamp, &ChildOf, &mut SpotLight)>,
) {
    // Same authority as the existing E235 campaign daylight feed. Art
    // review/menu/static/legacy and non-campaign worlds stay byte-for-byte at
    // the original authored light powers (even if a root is reused).
    let mode = context
        .as_deref()
        .map_or_else(|| test_world::active().mode(), |c| c.mode());
    let active = (|| {
        if *state.get() != GameState::Playing
            || !matches!(mode, Mode::Normal | Mode::Sandbox)
            || palette::e226_preview_enabled()
            || role.is_none()
        {
            return None;
        }
        let base = home.as_deref()?;
        let grid = grid.as_deref()?;
        let settings = &profile.as_deref()?.settings().tag_nacht;
        let volume = ice.as_deref()?.volume()?;
        if !base.initialized
            || !base.enabled
            || base.radius_m != grid.radius()
            || base.anchor.distance(volume.relief.start_direction()) > 1e-8
        {
            return None;
        }
        let effective=if let Some(r)=sandbox.day(volume){
            crate::planet::daylight::sandbox_day_settings(settings,base.anchor,r.tick,r.phase.phase()).ok()?
        }else{settings.clone()};
        let factor = station_factor_at_tick(
            &effective,
            base.anchor,
            volume.simulation_tick,
            published.as_deref(),
        )
        .ok()?;
        Some((base, factor))
    })();
    for (tag, parent, mut light) in &mut fixtures {
        let Ok((station, position, visibility)) = roots.get(parent.parent()) else {
            // Do not write to even a mistakenly tagged unrelated spot.
            continue;
        };
        let authored = tag.authored_intensity();
        if !authored.is_finite() || authored < 0. {
            continue;
        }
        let factor = active
            .filter(|(base, _)| {
                station.radius == base.radius_m
                    && station.spec == base.spec
                    && position.0.distance(base.origin()) <= 1e-7
                    && *visibility != Visibility::Hidden
            })
            .map_or(1., |(_, factor)| factor);
        // Multiply the immutable authored source, never the last frame's
        // intensity. Day transitions are exactly E126's smoothstep, warm
        // and localized. No per-light shader edit or second illumination.
        let target = authored * factor;
        if light.intensity.to_bits() != target.to_bits() {
            light.intensity = target;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ART, Art, Materials, geometry};
    use super::*;
    use crate::{
        balancing::{Balancing, campaign::CampaignSettings, strata::WorldSeed},
        planet::{daylight::DaylightCycle, volume_round::VolumeRound},
        session::SnapshotEpoch,
        world_origin::{MainCamera, WorldOrigin, WorldOriginPlugin},
    };
    use bevy::{math::DVec3, transform::TransformPlugin};

    fn fixture(role: Role) -> (App, Entity, HomeBase, DaylightCycle) {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let mut ice = IceWorld::new(&grid, volume.profile.abschluss_prozent);
        ice.install_volume(volume);
        let mut settings = CampaignSettings::parse_fragment(include_str!(
            "../../../assets/campaign-profiles/standard.toml"
        ))
        .unwrap();
        // An explicit valid frozen short equinoctial test profile makes both
        // day/midnight measurable at the actual canonical game station.
        settings.tag_nacht.tageslaenge_s = 120.;
        settings.tag_nacht.startphase = 0.;
        settings.tag_nacht.achsenneigung_grad = 0.;
        let cycle = DaylightCycle::from_settings(&settings.tag_nacht, home.anchor).unwrap();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, WorldOriginPlugin))
            .insert_resource(State::new(GameState::Playing))
            .insert_resource(test_world::Context::default())
            .insert_resource(values)
            .insert_resource(grid)
            .insert_resource(home.clone())
            .insert_resource(ice)
            .insert_resource(role)
            .insert_resource(SnapshotEpoch(1))
            .insert_resource(WorldOrigin(home.origin()))
            .insert_resource(FrozenCampaignProfile::freeze(settings).unwrap())
            .init_resource::<Assets<Mesh>>();
        // No GPU/material renderer in this test. Only material *handles*
        // are stubbed; geometry and the actual SpotLight builder are the
        // production sync_station path, including every fixture anchor.
        let mut mats = Assets::<StandardMaterial>::default();
        let material = mats.add(StandardMaterial::default());
        let handles = ART
            .into_iter()
            .map(|a: Art| (a, material.clone()))
            .collect();
        app.insert_resource(Materials(handles))
            .insert_resource(mats)
            .add_systems(Update, sync_station)
            .add_plugins(StationDaylightPlugin);
        let camera = app
            .world_mut()
            .spawn((MainCamera, Transform::IDENTITY))
            .id();
        (app, camera, home, cycle)
    }

    fn set_tick(app: &mut App, tick: u64) {
        app.world_mut()
            .resource_mut::<IceWorld>()
            .volume_mut()
            .unwrap()
            .simulation_tick = tick;
    }

    fn published(app: &mut App, home: &HomeBase, cycle: DaylightCycle, tick: u64, eye: DVec3) {
        let instant = cycle.instant(tick);
        app.world_mut().insert_resource(CampaignDaylight {
            instant,
            observer: instant.observer(eye, 0.85, 0.25, 0., 0.1).unwrap(),
            station_factor: instant.station_light_factor(home.anchor).unwrap(),
        });
    }

    #[derive(Debug, Clone)]
    struct Actual {
        entity: Entity,
        parent: Entity,
        local: Transform,
        absolute: DVec3,
        intensity: f32,
        original: f32,
        range: f32,
        radius: f32,
        cone: f32,
        inner: f32,
        shadow: bool,
        color: Color,
    }

    fn read(app: &mut App) -> Vec<Actual> {
        let world = app.world_mut();
        let origin = world.resource::<WorldOrigin>().0;
        let mut q = world.query::<(
            Entity,
            &StationLamp,
            &ChildOf,
            &Transform,
            &GlobalTransform,
            &SpotLight,
        )>();
        let mut actuals = q
            .iter(world)
            .map(|(e, tag, parent, local, global, light)| Actual {
                entity: e,
                parent: parent.parent(),
                local: *local,
                absolute: origin + global.translation().as_dvec3(),
                intensity: light.intensity,
                original: tag.authored_intensity(),
                range: light.range,
                radius: light.radius,
                cone: light.outer_angle,
                inner: light.inner_angle,
                shadow: light.shadow_maps_enabled,
                color: light.color,
            })
            .collect::<Vec<_>>();
        actuals.sort_by_key(|a| a.entity);
        actuals
    }

    fn assert_fixtures(home: &HomeBase, actual: &[Actual], factor: f32) {
        let (_, authored) = geometry(home);
        assert_eq!(actual.len(), 7);
        assert_eq!(authored.len(), actual.len());
        let parent = actual[0].parent;
        for light in actual {
            let source = authored
                .iter()
                .find(|a| a.pos.distance(light.local.translation) < 1e-5)
                .expect("existing authored source");
            assert_eq!(light.parent, parent);
            assert!((light.absolute - home.point(source.pos.as_dvec3())).length() < 0.001);
            assert!(
                light
                    .local
                    .rotation
                    .mul_vec3(Vec3::NEG_Z)
                    .distance(source.aim.normalize())
                    < 1e-5
            );
            assert_eq!(light.original.to_bits(), source.intensity.to_bits());
            assert_eq!(
                light.intensity.to_bits(),
                (source.intensity * factor).to_bits()
            );
            assert_eq!(light.range.to_bits(), source.range.to_bits());
            assert_eq!(light.cone.to_bits(), source.cone.to_bits());
            assert_eq!(light.inner.to_bits(), (source.cone * 0.52).to_bits());
            assert_eq!(light.radius.to_bits(), 0.14_f32.to_bits());
            assert_eq!(
                light.shadow,
                source.shadow && palette::review_effects_enabled()
            );
            assert_eq!(light.color, palette::WARM_LIGHT);
        }
    }

    #[test]
    fn e126_station_light_real_fixture_schedule_day_night_rebase_and_restore() {
        let (mut app, camera, home, cycle) = fixture(Role::Host);
        let other = app
            .world_mut()
            .spawn(SpotLight {
                intensity: 7654.,
                ..default()
            })
            .id();
        let day_tick = cycle.period_ticks() / 2;
        set_tick(&mut app, 0);
        published(&mut app, &home, cycle, 0, home.anchor);
        app.update();
        let night = read(&mut app);
        let night_factor = cycle.instant(0).station_light_factor(home.anchor).unwrap();
        assert_eq!(night_factor, 1.);
        assert_fixtures(&home, &night, night_factor);
        set_tick(&mut app, day_tick);
        published(&mut app, &home, cycle, day_tick, -home.anchor);
        app.update();
        let day = read(&mut app);
        let day_factor = cycle
            .instant(day_tick)
            .station_light_factor(home.anchor)
            .unwrap();
        assert!((day_factor - 0.28).abs() < 1e-6);
        assert_fixtures(&home, &day, day_factor);
        assert_eq!(
            night.iter().map(|a| a.entity).collect::<Vec<_>>(),
            day.iter().map(|a| a.entity).collect::<Vec<_>>()
        );
        // True floating-origin recenter, no new fixture or world-space drift.
        app.world_mut()
            .get_mut::<Transform>(camera)
            .unwrap()
            .translation = Vec3::new(1200., 20., 5.);
        app.update();
        let moved = read(&mut app);
        assert_fixtures(&home, &moved, day_factor);
        assert_eq!(
            moved.iter().map(|a| a.entity).collect::<Vec<_>>(),
            day.iter().map(|a| a.entity).collect::<Vec<_>>()
        );
        // Real transition from live campaign to no profile and then menu,
        // reusing current original builder. No dim menu nor compound gain.
        app.world_mut().remove_resource::<FrozenCampaignProfile>();
        app.update();
        assert_fixtures(&home, &read(&mut app), 1.);
        app.world_mut().insert_resource(State::new(GameState::Menu));
        app.update();
        assert_fixtures(&home, &read(&mut app), 1.);
        assert_eq!(
            app.world().get::<SpotLight>(other).unwrap().intensity,
            7654.
        );
    }

    #[test]
    fn e126_station_light_guest_same_tick_stale_sample_and_pause_stable() {
        let (mut host, _, home, cycle) = fixture(Role::Host);
        let (mut guest, _, guest_home, guest_cycle) = fixture(Role::Guest);
        // Pick the actual most intermediate dusk factor from the valid
        // frozen station cycle, not a local user's camera/time.
        let tick = (0..cycle.period_ticks())
            .min_by(|a, b| {
                let da =
                    (cycle.instant(*a).station_light_factor(home.anchor).unwrap() - 0.64).abs();
                let db =
                    (cycle.instant(*b).station_light_factor(home.anchor).unwrap() - 0.64).abs();
                da.total_cmp(&db)
            })
            .unwrap();
        let factor = cycle
            .instant(tick)
            .station_light_factor(home.anchor)
            .unwrap();
        assert!((0.3..0.98).contains(&factor));
        set_tick(&mut host, tick);
        set_tick(&mut guest, tick);
        published(&mut host, &home, cycle, tick, home.anchor);
        // Rejoin with a stale same-profile day publication and a different
        // local observer. The real installed tick remains authoritative.
        published(&mut guest, &guest_home, guest_cycle, 0, -guest_home.anchor);
        guest.world_mut().insert_resource(SnapshotEpoch(2));
        host.update();
        guest.update();
        assert_fixtures(&home, &read(&mut host), factor);
        let mut one = read(&mut guest);
        assert_fixtures(&guest_home, &one, factor);
        // Camera sample loss/replacement or pause must not create brightness
        // jumps: no local timer, same authoritative tick, same entities.
        guest.world_mut().remove_resource::<CampaignDaylight>();
        for _ in 0..3 {
            guest.update();
            let now = read(&mut guest);
            assert_fixtures(&guest_home, &now, factor);
            assert_eq!(
                one.iter().map(|a| a.entity).collect::<Vec<_>>(),
                now.iter().map(|a| a.entity).collect::<Vec<_>>()
            );
            one = now;
        }
    }
}
