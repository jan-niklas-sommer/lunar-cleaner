//! Explicit local demo adapter, not production weather/thermodynamics or game clock.
use super::super::{CameraFeed, StudioInputs, VisorFeed, display, heat_fx, sky, visor, weather_fx};
use super::{DemoBuild, DemoCamera, DemoPanel, DemoScene, DemoState, DemoSun, DemoWorldFeed};
use bevy::{
    camera::{Projection, visibility::RenderLayers},
    light::{DirectionalLightShadowMap, VolumetricFog},
    math::DVec3,
    prelude::*,
};

#[derive(Default)]
pub(crate) struct LastReceipt {
    generation: Option<u64>,
    world_serial: Option<u64>,
    breath_serial: u64,
    sequence: u64,
}
pub(crate) fn feed_visual(
    state: Res<DemoState>,
    world: Res<DemoWorldFeed>,
    build: Res<DemoBuild>,
    time: Res<Time<Real>>,
    cameras: Query<(Entity, &Transform), With<DemoCamera>>,
    mut inputs: ResMut<StudioInputs>,
    mut last: Local<LastReceipt>,
) {
    // All coordinates are the actual fixture's local render frame. The
    // authoritative pose is the one written by WorldDemoPlugin before this set.
    let camera = cameras
        .single()
        .ok()
        .filter(|_| world.ready && state.camera_available)
        .map(|(entity, t)| CameraFeed {
            entity,
            authoritative: *t,
            absolute_position: t.translation.as_dvec3(),
            render_origin: DVec3::ZERO,
        });
    inputs.camera = camera;
    inputs.language = state.texts_available.then_some(state.language);
    inputs.build_id = if state.build_id_available {
        build.0.clone()
    } else {
        None
    };
    let graphic = state.settings.graphics;
    let access = state.settings.access;
    // Explicit demonstration settings: stable chosen daylight, a manual night
    // toggle, and local display-time phase. No in-game evolution is inferred.
    let t = time.elapsed_secs_f64();
    let exterior = world.exterior && state.scene != DemoScene::Hangar;
    let sky_input = sky::SkyInput {
        radial_up: world.radial_up_world,
        east_hint: world.east_hint_world,
        latitude_deg: if state.scene == DemoScene::Ice {
            72.
        } else {
            46.
        },
        sun_elevation_deg: if state.night_preview {
            -17.
        } else if state.scene == DemoScene::Ice {
            21.
        } else {
            36.
        },
        sun_azimuth_deg: -52.,
        day_phase: if state.night_preview { 0.02 } else { 0.38 },
        motion_phase: (t / 90.).rem_euclid(1.) as f32,
        intensity: 1.,
        clarity: 1.,
        aurora_intensity: if state.night_preview && state.scene == DemoScene::Ice {
            0.95
        } else {
            0.
        },
    };
    inputs.sky = world.ready.then_some(sky::SkyPresentation {
        enabled: exterior,
        input: sky_input,
        reduced_motion: access.reduce_motion,
        layer: sky::SKY_LAYER,
    });
    let storm = state.storm_strength();
    let wind = state.wind_strength();
    let fog = if graphic.fog == display::Level::Off {
        0.
    } else if state.storm_preview {
        0.8
    } else if state.scene == DemoScene::Ice {
        0.075
    } else {
        0.035
    };
    let flash = state
        .lightning_at
        .map(|began| {
            let p = ((t - began) / 0.88) as f32;
            if (0. ..=1.).contains(&p) {
                (p * std::f32::consts::PI).sin().powi(2)
            } else {
                0.
            }
        })
        .unwrap_or(0.);
    let extent = (world.planet_radius_m * 0.23).clamp(12., 56.);
    inputs.weather = if state.weather_available && world.ready {
        camera.map(|c| weather_fx::WeatherPresentation {
            enabled: exterior,
            quality: if graphic.fog == display::Level::High {
                weather_fx::WeatherQuality::VolumeHigh
            } else {
                weather_fx::WeatherQuality::GroundLow
            },
            precipitation: graphic.particles != display::Level::Off,
            reduced_motion: access.reduce_motion || !state.motion_enabled,
            reduce_flashes: access.reduce_flash,
            layer: weather_fx::WEATHER_LAYER,
            geometry: weather_fx::WeatherGeometry {
                half_east_m: extent,
                half_south_m: extent,
                planet_radius_m: world.planet_radius_m,
            },
            input: weather_fx::WeatherInput {
                origin_world: world.origin_world,
                radial_up_world: world.radial_up_world,
                east_hint_world: world.east_hint_world,
                camera_world: c.authoritative.translation,
                camera_right_world: *c.authoritative.right(),
                camera_up_world: *c.authoritative.up(),
                wind_world_mps: world.east_hint_world * (0.6 + wind * 5.2),
                visual_time_s: t,
                fog,
                storm,
                snow: if state.scene == DemoScene::Ice {
                    0.12 + 0.80 * storm
                } else {
                    0.025 + 0.36 * storm
                },
                ice_rain: if state.storm_preview { 0.28 } else { 0. },
                thunder_flash: flash,
                exterior,
                shelters: world.shelters.clone(),
            },
        })
    } else {
        None
    };
    // Retain original contact serials in the explicit feed, even when a view
    // is absent. Existing E179 owner/state logic drops old generations itself.
    inputs.heat = if world.ready && state.contacts_available {
        let mut h = heat_fx::HeatPresentation {
            mode: match graphic.particles {
                display::Level::Off => heat_fx::HeatMode::Off,
                display::Level::Low => heat_fx::HeatMode::Reduced,
                display::Level::High => heat_fx::HeatMode::Full,
            },
            reduce_flashes: access.reduce_flash,
            epoch: world.generation,
            visual_dt_s: time.delta_secs().min(0.2),
            render_origin: DVec3::ZERO,
            render_layers: RenderLayers::layer(7),
            sources: world.heat_sources.clone(),
            ..default()
        };
        if let Some(c) = camera {
            h.camera_absolute = c.absolute_position;
            h.camera_right_world = *c.authoritative.right();
        }
        if access.reduce_motion || !state.motion_enabled {
            h.mode = if h.mode == heat_fx::HeatMode::Off {
                h.mode
            } else {
                heat_fx::HeatMode::Reduced
            };
        }
        Some(h)
    } else {
        None
    };
    // The demonstration has two independent explicit receipt sources: the
    // world fixture's actual burner contact and the local U-key breath fixture.
    // Merge once per generation without reusing sequence numbers or replaying
    // a receipt when a view/feed was previously absent. This is demo-only;
    // production supplies its own authoritative contact receipts.
    let e = world.visor_contact;
    if last.generation != Some(world.generation) {
        last.generation = Some(world.generation);
        last.world_serial = e.map(|v| v.sequence);
        last.breath_serial = state.breath_sequence;
        last.sequence = 0;
    }
    let floor = Some(last.sequence);
    let fresh_world = e.filter(|v| last.world_serial.is_none_or(|n| v.sequence > n));
    if let Some(e) = fresh_world {
        last.world_serial = Some(e.sequence);
    }
    let fresh_breath = state.breath_sequence > last.breath_serial;
    last.breath_serial = state.breath_sequence;
    // The local demo explicitly shows the E177 on-foot view in its ice fixture.
    // Modal and Hangar views are not first-person controllers.
    let foot = state.scene == DemoScene::Ice && state.panel == DemoPanel::None && state.hud_visible;
    let e = if world.ready && state.contacts_available && foot {
        // Project the deliberately chosen demonstration contact to the actual
        // displayed ice surface. The local fixture is not a gameplay raycast.
        let breath = camera.filter(|_| fresh_breath).map(|c| {
            let start = c.authoritative.translation;
            let axis = *c.authoritative.forward();
            // Locate the near visible surface on the view line, not arbitrary
            // mid-air coordinates. Ground geometry is the real fixture mesh.
            let mut end = start + axis * 26.;
            for i in 1..=104 {
                let p = start + axis * (i as f32 * 0.25);
                if p.y <= super::world::ground_height(state.scene, p.x, p.z) {
                    end = p;
                    break;
                }
            }
            end.y = super::world::ground_height(state.scene, end.x, end.z);
            visor::ConfirmedPresentation {
                epoch: world.generation,
                sequence: 0,
                kind: visor::ConfirmedKind::Breath,
                contact: end,
                radial_up: world.radial_up_world,
                strength: 1.,
                viewer_distance_m: start.distance(end),
            }
        });
        breath.or(fresh_world).map(|mut receipt| {
            last.sequence += 1;
            receipt.sequence = last.sequence;
            receipt
        })
    } else {
        None
    };
    inputs.visor = if world.ready {
        Some(VisorFeed {
            epoch: world.generation,
            receipt_floor: floor,
            context: if foot && state.contacts_available {
                visor::ViewContext::OnFoot
            } else {
                visor::ViewContext::Menu
            },
            event: e,
            settings: visor::VisorSettings {
                frost: foot && state.contacts_available,
                camera_reaction: foot && state.contacts_available && !access.reduce_motion,
                residue: foot
                    && state.contacts_available
                    && graphic.particles != display::Level::Off,
                reduced_motion: access.reduce_motion || !state.motion_enabled,
                frost_corner: !state.metrics_visible,
            },
        })
    } else {
        None
    };
}
/// Explicit owner of the demo's already-existing directional rig and primary
/// camera fog. Production StudioPlugin never performs these camera/light writes.
pub(crate) fn apply_rig(
    state: Res<DemoState>,
    world: Res<DemoWorldFeed>,
    inputs: Res<StudioInputs>,
    weather: Res<weather_fx::WeatherPresentation>,
    mut sun: Query<(&mut DirectionalLight, &mut Transform), With<DemoSun>>,
    mut cam: Query<(Entity, &mut Projection, Option<&VolumetricFog>), With<DemoCamera>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    shadow_map: Option<ResMut<DirectionalLightShadowMap>>,
    mut commands: Commands,
) {
    let graphic = state.settings.graphics;
    if let Some(mut map) = shadow_map {
        let v = graphic.shadow_map_px() as usize;
        if map.size != v {
            map.size = v;
        }
    }
    let optical = weather.optics();
    let sample = inputs.sky.as_ref().and_then(|v| v.input.lights().ok());
    if let Ok((mut light, mut transform)) = sun.single_mut() {
        if state.scene == DemoScene::Hangar {
            light.color = Color::srgb(0.95, 0.83, 0.66);
            light.illuminance = 2700.;
            ambient.color = Color::srgb(0.84, 0.88, 0.92);
            ambient.brightness = 260.;
        } else if let Some(s) = sample {
            light.color = Color::LinearRgba(s.sun_color);
            light.illuminance = 11500. * s.sun_multiplier * optical.sun_key_multiplier;
            ambient.color = Color::LinearRgba(s.ambient_color);
            ambient.brightness = (410. * s.ambient_multiplier * optical.ambient_multiplier)
                .max(if state.night_preview { 210. } else { 0. });
            let up = if s.direction_to_sun.dot(world.radial_up_world).abs() > 0.98 {
                world.east_hint_world
            } else {
                world.radial_up_world
            };
            transform.rotation = Transform::IDENTITY
                .looking_to(-s.direction_to_sun, up)
                .rotation;
        } else {
            light.color = Color::srgb(0.84, 0.91, 1.);
            light.illuminance = 7500.;
            ambient.color = Color::srgb(0.58, 0.72, 0.90);
            ambient.brightness = 260.;
        }
        light.shadow_maps_enabled = graphic.shadows_enabled();
    }
    if let Ok((entity, mut projection, fog)) = cam.single_mut() {
        if state.panel != DemoPanel::Photo {
            if let Projection::Perspective(lens) = &mut *projection {
                lens.far = graphic.sight_m as f32;
            }
        }
        // The demo owns its only camera's fog. E183's isolated capture excludes
        // private UI and is not a second primary/world camera.
        let wanted = weather.fog_view();
        match (fog, wanted) {
            (None, Some(next)) => {
                commands.entity(entity).insert(next);
            }
            (Some(current), Some(next)) if current.step_count != next.step_count => {
                commands.entity(entity).insert(next);
            }
            (Some(_), None) => {
                commands.entity(entity).remove::<VolumetricFog>();
            }
            _ => {}
        }
    }
}
pub(crate) fn apply_visor_camera(
    state: Res<DemoState>,
    inputs: Res<StudioInputs>,
    frame: Res<visor::VisorFrame>,
    mut cameras: Query<&mut Transform, With<DemoCamera>>,
) {
    if state.panel == DemoPanel::Photo {
        return;
    }
    if let Some(c) = inputs.camera {
        if let Ok(mut actual) = cameras.get_mut(c.entity) {
            *actual = frame.render_copy(c.authoritative);
        }
    }
}
