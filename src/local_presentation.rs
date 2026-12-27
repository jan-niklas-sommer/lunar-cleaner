//! E191: core-owned actual camera feed/isolated local photo transaction.
//! No physics, replicated resources, duplicated clock, or Studio demo plugin.
use crate::{
    fly_camera::FlyCameraSet,
    game::home_base::HomeBase,
    input::{CameraMode, InputMode},
    net::sync::NetStatus,
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        surface_query::{DepthSurface, segment_cast},
    },
    player::controller::ControllerSet,
    preferences::Preferences,
    session::{GameState, LocalPlayer, Players, Role, SnapshotEpoch},
    studio::{
        CameraFeed, StudioInputs, StudioSet,
        photo::{self, CaptureGate, PhotoSession, Surface, Ticket},
    },
    vehicles::drive::DriveCameraSet,
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{
    camera::{Exposure, Hdr, RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    input::InputSystems,
    input_focus::{FocusCause, InputFocus},
    light::VolumetricFog,
    math::DVec3,
    pbr::DistanceFog,
    post_process::bloom::Bloom,
    prelude::*,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::{
            ColorGrading,
            screenshot::{Screenshot, ScreenshotCaptured},
        },
    },
    ui::{ComputedUiTargetCamera, IsDefaultUiCamera, UiSystems, UiTargetCamera},
    window::{PrimaryWindow, WindowRef},
};

#[derive(SystemSet, Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub enum LocalPresentationSet {
    Feed,
}

pub struct LocalPresentationPlugin;
impl Plugin for LocalPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocalPhoto>()
            .add_systems(
                PreUpdate,
                toggle_photo.after(InputSystems).before(UiSystems::Focus),
            )
            .add_systems(
                Update,
                (update_photo, feed)
                    .chain()
                    .after(ControllerSet)
                    .after(DriveCameraSet)
                    .after(FlyCameraSet)
                    .before(StudioSet::ApplyInputs)
                    .in_set(LocalPresentationSet::Feed),
            );
    }
}

/// Feed the same real camera (main window, not the map or temporary photo
/// render target). No local camera pose or language is ever replicated.
fn feed(
    mut inputs: Option<ResMut<StudioInputs>>,
    camera: Query<(Entity, &Camera, &Transform), With<MainCamera>>,
    state: Res<State<GameState>>,
    origin: Res<WorldOrigin>,
    prefs: Res<Preferences>,
) {
    let Some(ref mut inputs) = inputs else { return };
    inputs.language = Some(prefs.language.studio());
    inputs.camera = (*state.get() == GameState::Playing)
        .then(|| {
            let (entity, camera, transform) = camera.single().ok()?;
            camera.is_active.then_some(CameraFeed {
                entity,
                authoritative: *transform,
                absolute_position: origin.absolute(transform.translation),
                render_origin: origin.0,
            })
        })
        .flatten()
        .filter(|v| v.valid());
}

#[derive(Resource, Default)]
struct LocalPhoto {
    active: Option<ActivePhoto>,
    gate: CaptureGate,
    job: Option<CaptureJob>,
    serial: u64,
    notice: String,
    finished: bool,
}
struct ActivePhoto {
    session: PhotoSession,
    owner: Entity,
    epoch: u64,
    origin: DVec3,
    old_exposure: Option<Exposure>,
    had_default_ui: bool,
    overlay: Entity,
}
struct CaptureJob {
    camera: Entity,
    image: Handle<Image>,
    ticket: Ticket,
    epoch: u64,
    owner: Entity,
    origin: DVec3,
    layer: RenderLayers,
    dimensions: (u32, u32),
    created: f64,
    requested: bool,
}
#[derive(Component)]
struct PhotoRenderCamera;

fn primary_window(world: &mut World) -> Option<(Entity, (u32, u32), bool)> {
    let mut q = world.query_filtered::<(Entity, &Window), With<PrimaryWindow>>();
    q.single(world)
        .ok()
        .map(|(e, w)| (e, (w.physical_width(), w.physical_height()), w.focused))
}
fn currently_eligible(world: &World) -> bool {
    *world.resource::<State<GameState>>().get() == GameState::Playing
        && *world.resource::<CameraMode>() == CameraMode::Walk
        && world
            .resource::<Players>()
            .get(world.resource::<LocalPlayer>().0)
            .is_some_and(|p| p.connected && p.vehicle.is_none() && p.motion.grounded)
        && (*world.resource::<Role>() != Role::Guest
            || world
                .get_resource::<NetStatus>()
                .is_some_and(|s| matches!(*s, NetStatus::Connected)))
}
fn allowed_layers(layers: &RenderLayers) -> bool {
    layers.iter().any(|i| i == 0) && layers.iter().all(|i| matches!(i, 0 | 28 | 29))
}
fn revoke(world: &mut World, photo: &mut LocalPhoto) {
    photo.gate.revoke();
    photo.finished = false;
    if let Some(job) = photo.job.take() {
        let _ = world.despawn(job.camera);
        if let Some(mut images) = world.get_resource_mut::<Assets<Image>>() {
            images.remove(job.image.id());
        }
    }
}
fn end(world: &mut World, photo: &mut LocalPhoto) {
    revoke(world, photo);
    let Some(active) = photo.active.take() else {
        return;
    };
    let snapshot = active.session.exit();
    let current_epoch = world.resource::<SnapshotEpoch>().0;
    let origin = world.resource::<WorldOrigin>().0;
    if let Ok(mut camera) = world.get_entity_mut(active.owner) {
        if current_epoch == active.epoch {
            let mut transform = snapshot.transform;
            transform.translation =
                (active.origin + transform.translation.as_dvec3() - origin).as_vec3();
            camera.insert((transform, snapshot.projection));
        }
        if let Some(exposure) = active.old_exposure {
            camera.insert(exposure);
        } else {
            camera.remove::<Exposure>();
        }
        if !active.had_default_ui {
            camera.remove::<IsDefaultUiCamera>();
        }
    }
    let _ = world.despawn(active.overlay);
    // Never close the disconnect/menu owner that replaced our input mode.
    if *world.resource::<InputMode>() == InputMode::Photo {
        *world.resource_mut::<InputMode>() = InputMode::Play;
    }
    let focus = snapshot.focus.filter(|e| world.get_entity(*e).is_ok());
    if let Some(mut input) = world.get_resource_mut::<InputFocus>() {
        if let Some(e) = focus {
            input.set(e, FocusCause::Navigated)
        } else {
            input.clear()
        }
    }
    info!("PHOTO local transaction ended; no gameplay state changed");
}

fn toggle_photo(world: &mut World) {
    // Normal gameplay does not query/replace photo state, terrain or camera
    // repeatedly. Only a fresh request or an active transaction needs work.
    if world
        .get_resource::<LocalPhoto>()
        .is_none_or(|r| r.active.is_none())
        && !world
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::F10)
    {
        return;
    }
    let Some(mut run) = world.remove_resource::<LocalPhoto>() else {
        return;
    };
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let toggle = keys.just_pressed(KeyCode::F10);
    let escape = keys.just_pressed(KeyCode::Escape);
    let window = primary_window(world);
    let valid = currently_eligible(world) && window.is_some_and(|(_, _, f)| f);
    if let Some(active) = run.active.as_ref() {
        if toggle
            || escape
            || !valid
            || *world.resource::<InputMode>() != InputMode::Photo
            || active.epoch != world.resource::<SnapshotEpoch>().0
            || world.get_entity(active.owner).is_err()
        {
            end(world, &mut run);
            // Escape returns to play, not to the unrelated pause menu.
            if escape {
                world
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .clear_just_pressed(KeyCode::Escape);
            }
        }
    } else if toggle && valid && *world.resource::<InputMode>() == InputMode::Play {
        let focus = world.get_resource::<InputFocus>().and_then(InputFocus::get);
        let origin = world.resource::<WorldOrigin>().0;
        let epoch = world.resource::<SnapshotEpoch>().0;
        let mut query = world.query_filtered::<(
            Entity,
            &Camera,
            &Transform,
            &Projection,
            Option<&Exposure>,
            Option<&RenderLayers>,
            Has<IsDefaultUiCamera>,
        ), With<MainCamera>>();
        let entry = query
            .single(world)
            .ok()
            .and_then(|(owner, c, t, p, e, l, had)| {
                let layers = l.cloned().unwrap_or_default();
                if !allowed_layers(&layers) {
                    return None;
                }
                let old_exposure = e.copied();
                let prior = photo::Snapshot {
                    transform: *t,
                    projection: p.clone(),
                    exposure_ev100: old_exposure.unwrap_or_default().ev100,
                    layers,
                    camera_active: c.is_active,
                    focus,
                    hud_visible: true,
                    grid_visible: false,
                };
                let limits = photo::Limits {
                    local_up: (origin + t.translation.as_dvec3())
                        .normalize_or(DVec3::Y)
                        .as_vec3(),
                    ..default()
                };
                PhotoSession::begin(prior, limits)
                    .ok()
                    .map(|session| (owner, session, old_exposure, had))
            });
        if let Some((owner, session, old_exposure, had_default_ui)) = entry {
            // UI stays on the primary-window owner, even while the temporary
            // isolated render target is alive. Never mark capture camera default.
            let mut defaults = world.query_filtered::<Entity, With<IsDefaultUiCamera>>();
            if defaults.iter(world).any(|e| e != owner) {
                warn!("PHOTO denied: conflicting default UI camera");
            } else {
                let overlay = world
                    .spawn((
                        Name::new("Lokaler Fotomodus"),
                        Node {
                            position_type: PositionType::Absolute,
                            bottom: px(18.),
                            left: px(18.),
                            max_width: percent(94.),
                            padding: UiRect::all(px(12.)),
                            ..default()
                        },
                        BackgroundColor(crate::menu::theme::SURFACE),
                        Text::new(""),
                        TextFont::from_font_size(15.),
                        TextColor(crate::menu::theme::INK),
                        UiTargetCamera(owner),
                        Pickable::IGNORE,
                    ))
                    .id();
                world.entity_mut(owner).insert(IsDefaultUiCamera);
                if let Some(mut input) = world.get_resource_mut::<InputFocus>() {
                    input.clear();
                }
                *world.resource_mut::<InputMode>() = InputMode::Photo;
                run.notice.clear();
                run.active = Some(ActivePhoto {
                    session,
                    owner,
                    epoch,
                    origin,
                    old_exposure,
                    had_default_ui,
                    overlay,
                });
                info!("PHOTO local transaction entered epoch={epoch}");
            }
        }
    }
    world.insert_resource(run);
}

/// Conservative short-step clearance against the actual volume surface. No
/// teleport through thin walls: check both complete segment and endpoint.
/// In/near the base, permit composition and lens only until outside its reservation.
fn translation_clear(world: &World, from: DVec3, to: DVec3) -> bool {
    if from.distance(to) < 1e-6 {
        return true;
    }
    if !from.is_finite() || !to.is_finite() {
        return false;
    }
    let Some(grid) = world.get_resource::<PlanetGrid>() else {
        return false;
    };
    let Some(ice) = world.get_resource::<IceWorld>() else {
        return false;
    };
    if world
        .get_resource::<HomeBase>()
        .is_some_and(|base| base.reserves_surface(from, 0.5) || base.reserves_surface(to, 0.5))
    {
        return false;
    }
    if let Some(v) = ice.volume() {
        let surface = DepthSurface::new(grid, v);
        v.outer_radius(grid, to.normalize_or(DVec3::Y))
            .is_some_and(|r| to.length() >= r + 0.20)
            && segment_cast(&surface, from, to).is_ok_and(|h| h.is_none())
    } else {
        // Segment minimum radius, not just its end on the old sphere.
        let delta = to - from;
        let t = (-from.dot(delta) / delta.length_squared()).clamp(0., 1.);
        (from + delta * t).length() >= grid.radius() + 0.20
    }
}

fn update_photo(world: &mut World) {
    if world
        .get_resource::<LocalPhoto>()
        .is_none_or(|r| r.active.is_none())
    {
        return;
    }
    let Some(mut run) = world.remove_resource::<LocalPhoto>() else {
        return;
    };
    if run.active.is_none() {
        world.insert_resource(run);
        return;
    }
    if !currently_eligible(world)
        || *world.resource::<InputMode>() != InputMode::Photo
        || run
            .active
            .as_ref()
            .is_some_and(|a| a.epoch != world.resource::<SnapshotEpoch>().0)
    {
        end(world, &mut run);
        world.insert_resource(run);
        return;
    }
    if run.finished {
        revoke(world, &mut run);
    }
    let now = world.resource::<Time<Real>>().elapsed_secs_f64();
    let dt = world.resource::<Time<Real>>().delta_secs().min(0.05);
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let shoot = keys.just_pressed(KeyCode::F12);
    let toggle_help = keys.just_pressed(KeyCode::KeyH);
    let axis = |p, m| keys.pressed(p) as i8 as f32 - keys.pressed(m) as i8 as f32;
    let motion = photo::Intent {
        local_delta: Vec3::new(
            axis(KeyCode::KeyD, KeyCode::KeyA),
            axis(KeyCode::KeyE, KeyCode::KeyQ),
            axis(KeyCode::KeyW, KeyCode::KeyS),
        ) * dt
            * 2.,
        yaw_rad: axis(KeyCode::ArrowLeft, KeyCode::ArrowRight) * dt * 1.1,
        pitch_rad: axis(KeyCode::ArrowUp, KeyCode::ArrowDown) * dt * 1.1,
        fov_delta_deg: axis(KeyCode::BracketRight, KeyCode::BracketLeft) * dt * 25.,
        ev_delta: axis(KeyCode::Equal, KeyCode::Minus) * dt * 1.2,
    };
    let origin = world.resource::<WorldOrigin>().0;
    let lang = world.resource::<Preferences>().language;
    let (owner, entry_origin, epoch, overlay, pose, layers, show_help) = {
        let active = run.active.as_mut().unwrap();
        if toggle_help {
            active.session.show_controls = !active.session.show_controls;
        }
        if run.job.is_none() {
            let old = active.origin + active.session.pose().transform.translation.as_dvec3();
            let anchor = active.origin;
            active.session.adjust(motion, |p| {
                translation_clear(world, old, anchor + p.as_dvec3())
            });
        }
        (
            active.owner,
            active.origin,
            active.epoch,
            active.overlay,
            active.session.pose(),
            active.session.entry().layers.clone(),
            active.session.show_controls,
        )
    };
    let Ok(mut cam) = world.get_entity_mut(owner) else {
        end(world, &mut run);
        world.insert_resource(run);
        return;
    };
    let mut t = pose.transform;
    t.translation = (entry_origin + t.translation.as_dvec3() - origin).as_vec3();
    cam.insert((t, Exposure { ev100: pose.ev100 }));
    if let Some(mut p) = cam.get_mut::<Projection>() {
        if let Projection::Perspective(lens) = &mut *p {
            lens.fov = pose.fov_rad;
        }
    }
    if let Ok(mut e) = world.get_entity_mut(overlay) {
        if let Some(mut text) = e.get_mut::<Text>() {
            let headline = lang.text("FOTOMODUS · LOKAL", "PHOTO MODE · LOCAL");
            let help=lang.text("WASD / Q E Bewegen · Pfeile Blick · [ ] Zoom · - + EV\nF12 Foto speichern · H UI aus · F10 / Esc Zurück", "WASD / Q E Move · Arrows look · [ ] zoom · - + EV\nF12 Save photo · H hide UI · F10 / Esc return");
            text.0 = format!(
                "{headline}\n{help}\n{:.0}°   EV {:.1}   {}",
                pose.fov_rad.to_degrees(),
                pose.ev100,
                run.notice
            );
        }
        e.insert(if show_help {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    if run.job.is_some() {
        let safe = run.job.as_ref().is_some_and(|job| {
            let main = world.get::<Camera>(owner).is_some_and(|c| c.is_active)
                && world.get::<IsDefaultUiCamera>(owner).is_some();
            main && origin == job.origin && epoch == job.epoch && capture_safe(world, job)
        });
        if !safe || run.job.as_ref().is_some_and(|j| now - j.created > 4.) {
            run.notice = lang.text("Foto abgebrochen", "Photo cancelled").into();
            revoke(world, &mut run);
        } else if let Some(job) = run
            .job
            .as_mut()
            .filter(|j| !j.requested && now - j.created > 0.65)
        {
            let t = job.ticket;
            let camera = job.camera;
            let handle = job.image.clone();
            job.requested = true;
            world.spawn(Screenshot::image(handle)).observe(
                move |event: On<ScreenshotCaptured>,
                      mut run: ResMut<LocalPhoto>,
                      state: Res<State<GameState>>,
                      mode: Res<InputMode>,
                      epoch: Res<SnapshotEpoch>,
                      origin: Res<WorldOrigin>,
                      prefs: Res<Preferences>,
                      net: Option<Res<NetStatus>>,
                      role: Res<Role>,
                      targets: Query<&UiTargetCamera>,
                      computed: Query<&ComputedUiTargetCamera>,
                      cameras: Query<(Entity,&Camera,&RenderTarget,Option<&RenderLayers>,Has<IsDefaultUiCamera>)>,
                      window: Query<(Entity,&Window),With<PrimaryWindow>>| {
                    let Some(job) = run.job.as_ref() else { return };
                    if job.camera != camera || job.ticket != t {
                        return;
                    }
                    let size = event.image.texture_descriptor.size;
                    // The callback rechecks actual render-target ownership,
                    // not merely the state from when the asynchronous request
                    // was queued. Never accept a changed/default UI camera.
                    let window_ok = window.single().is_ok_and(|(_,w)| w.focused && (w.physical_width(),w.physical_height())==job.dimensions);
                    let main_ok = cameras.get(job.owner).is_ok_and(|(_,c,rt,l,default_ui)| c.is_active && default_ui
                        && l.cloned().unwrap_or_default()==job.layer
                        && (matches!(rt,RenderTarget::Window(WindowRef::Primary)) || matches!(rt,RenderTarget::Window(WindowRef::Entity(e)) if window.single().is_ok_and(|(w,_)|w==*e))));
                    let isolated_ok = cameras.get(camera).is_ok_and(|(_,c,rt,l,default_ui)| c.is_active&&!default_ui
                        && rt.as_image()==Some(&job.image) && l.is_some_and(|l| *l==job.layer) && allowed_layers(&job.layer));
                    let unique_ui = cameras.iter().filter(|(_,_,_,_,d)|*d).map(|(e,_,_,_,_)|e).eq([job.owner]);
                    let allowed = window_ok && main_ok && isolated_ok && unique_ui && *state.get() == GameState::Playing
                        && *mode == InputMode::Photo
                        && epoch.0 == job.epoch
                        && origin.0 == job.origin
                        && (*role != Role::Guest
                            || net.is_some_and(|n| matches!(*n, NetStatus::Connected)))
                        && targets.iter().all(|u| u.0 != camera)
                        && computed.iter().all(|u| u.get() != Some(camera));
                    let run = &mut *run;
                    let accepted = allowed
                        && run.gate.accepts(
                            t,
                            run.active.as_ref().map(|a| &a.session),
                            (size.width, size.height),
                        );
                    let saved = accepted && save_isolated(&event.image);
                    run.notice = prefs
                        .language
                        .text(
                            if saved {
                                "Foto lokal gespeichert"
                            } else {
                                "Foto nicht gespeichert"
                            },
                            if saved {
                                "Photo saved locally"
                            } else {
                                "Photo not saved"
                            },
                        )
                        .into();
                    run.finished = true;
                    info!(
                        "PHOTO isolated callback accepted={accepted} saved={saved} dims={}x{}",
                        size.width, size.height
                    );
                },
            );
        }
    } else if shoot {
        if let Some((_, dims, true)) = primary_window(world)
            .filter(|(_, (w, h), _)| *w > 0 && *h > 0 && *w <= 7680 && *h <= 4320)
        {
            let real_layer = world
                .get::<RenderLayers>(owner)
                .cloned()
                .unwrap_or_default();
            if real_layer == layers
                && allowed_layers(&real_layer)
                && world.get::<IsDefaultUiCamera>(owner).is_some()
                && world.get::<Camera>(owner).is_some_and(|c| c.is_active)
            {
                let projection = world.get::<Projection>(owner).cloned().unwrap();
                let clear = world.get::<Camera>(owner).unwrap().clear_color.clone();
                let mut image =
                    Image::new_target_texture(dims.0, dims.1, TextureFormat::Rgba8UnormSrgb, None);
                image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
                let image = world.resource_mut::<Assets<Image>>().add(image);
                // Copy only the actual rendered local optics of the main view;
                // no automatic UI target, post-process HUD or report surface.
                let fog = world.get::<DistanceFog>(owner).cloned();
                let vol = world.get::<VolumetricFog>(owner).copied();
                let grade = world.get::<ColorGrading>(owner).cloned();
                let bloom = world.get::<Bloom>(owner).cloned();
                let camera = world
                    .spawn((
                        PhotoRenderCamera,
                        Camera3d::default(),
                        Camera {
                            order: -10,
                            is_active: true,
                            clear_color: clear,
                            ..default()
                        },
                        Hdr,
                        Tonemapping::AgX,
                        Exposure { ev100: pose.ev100 },
                        projection,
                        t,
                        RenderTarget::Image(image.clone().into()),
                        real_layer.clone(),
                    ))
                    .id();
                let mut target = world.entity_mut(camera);
                if let Some(f) = fog {
                    target.insert(f);
                }
                if let Some(v) = vol {
                    target.insert(v);
                }
                if let Some(g) = grade {
                    target.insert(g);
                }
                if let Some(b) = bloom {
                    target.insert(b);
                }
                run.serial = run.serial.wrapping_add(1);
                run.gate.set_surface(Surface::Isolated {
                    id: run.serial,
                    width: dims.0,
                    height: dims.1,
                });
                if let Some(ticket) = run.gate.request(run.active.as_ref().map(|a| &a.session)) {
                    run.job = Some(CaptureJob {
                        camera,
                        image,
                        ticket,
                        epoch,
                        owner,
                        origin,
                        layer: real_layer,
                        dimensions: dims,
                        created: now,
                        requested: false,
                    });
                    run.notice = lang
                        .text("Foto wird aufgenommen …", "Capturing photo …")
                        .into();
                    info!("PHOTO isolated target prepared {}x{}", dims.0, dims.1);
                } else {
                    let _ = world.despawn(camera);
                    world.resource_mut::<Assets<Image>>().remove(image.id());
                    run.gate.revoke();
                }
            }
        }
    }
    world.insert_resource(run);
}

fn capture_safe(world: &mut World, job: &CaptureJob) -> bool {
    if !allowed_layers(&job.layer) || world.get::<IsDefaultUiCamera>(job.owner).is_none() {
        return false;
    }
    let defaults = {
        let mut q = world.query_filtered::<Entity, With<IsDefaultUiCamera>>();
        q.iter(world).collect::<Vec<_>>()
    };
    let no_ui = {
        let mut q = world.query::<(&ComputedUiTargetCamera, Option<&UiTargetCamera>)>();
        q.iter(world)
            .all(|(c, u)| c.get() != Some(job.camera) && u.is_none_or(|u| u.0 != job.camera))
    };
    let target = world
        .get::<RenderTarget>(job.camera)
        .is_some_and(|t| t.as_image() == Some(&job.image));
    let real = world
        .get::<RenderLayers>(job.camera)
        .is_some_and(|l| *l == job.layer)
        && world.get::<Camera>(job.camera).is_some_and(|c| c.is_active);
    let owner_target=world.get::<RenderTarget>(job.owner).is_some_and(|t|matches!(t,RenderTarget::Window(WindowRef::Primary)) || matches!(t,RenderTarget::Window(WindowRef::Entity(e)) if world.get::<PrimaryWindow>(*e).is_some()));
    let actual = world
        .get_resource::<Assets<Image>>()
        .and_then(|a| a.get(&job.image))
        .is_some_and(|i| {
            let s = i.texture_descriptor.size;
            (s.width, s.height) == job.dimensions
        });
    defaults == [job.owner]
        && no_ui
        && target
        && real
        && owner_target
        && actual
        && primary_window(world).is_some_and(|(_, d, f)| d == job.dimensions && f)
}
fn save_isolated(image: &Image) -> bool {
    let Ok(decoded) = image.clone().try_into_dynamic() else {
        return false;
    };
    let rgb = decoded.to_rgb8();
    let mut low = [255u8; 3];
    let mut high = [0u8; 3];
    for y in (0..rgb.height()).step_by(19) {
        for x in (0..rgb.width()).step_by(23) {
            for (c, v) in rgb.get_pixel(x, y).0.iter().enumerate() {
                low[c] = low[c].min(*v);
                high[c] = high[c].max(*v);
            }
        }
    }
    if (0..3).map(|c| high[c] - low[c]).max().unwrap_or(0) < 24 {
        return false;
    }
    let Ok(p) = Preferences::path() else {
        return false;
    };
    let Some(dir) = p.parent() else { return false };
    let root = dir.join("fotos");
    if std::fs::create_dir_all(&root).is_err() {
        return false;
    }
    for n in 1..=9999 {
        let slot = root.join(format!("foto-{n:04}"));
        match std::fs::create_dir(&slot) {
            Ok(()) => return rgb.save(slot.join("foto.png")).is_ok(),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn photo_layers_allow_only_real_world_and_no_map_or_unknown_layer() {
        assert!(allowed_layers(&RenderLayers::layer(0)));
        assert!(allowed_layers(&RenderLayers::from_layers(&[0, 28, 29])));
        assert!(!allowed_layers(&RenderLayers::from_layers(&[0, 7])));
        assert!(!allowed_layers(&RenderLayers::layer(29)));
    }
    #[test]
    fn actual_core_photo_enter_exit_restores_camera_without_player_changes() {
        use crate::session::types::{PlayerId, PlayerPose};
        let mut world = World::new();
        world.insert_resource(LocalPhoto::default());
        world.insert_resource(State::new(GameState::Playing));
        world.insert_resource(InputMode::Play);
        world.insert_resource(CameraMode::Walk);
        world.insert_resource(Role::Solo);
        world.insert_resource(LocalPlayer(PlayerId::HOST));
        world.insert_resource(SnapshotEpoch(4));
        world.insert_resource(WorldOrigin(DVec3::Y * 2000.));
        world.insert_resource(ButtonInput::<KeyCode>::default());
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: DVec3::Y * 2000.,
                look: DVec3::NEG_Z,
            },
        );
        let before = players.0.clone();
        world.insert_resource(players);
        let _window = world
            .spawn((
                PrimaryWindow,
                Window {
                    focused: true,
                    ..default()
                },
            ))
            .id();
        let pose = Transform::from_xyz(0., 1.7, 0.);
        let camera = world
            .spawn((
                MainCamera,
                Camera3d::default(),
                pose,
                Exposure { ev100: 10. },
                Projection::Perspective(PerspectiveProjection {
                    fov: 66f32.to_radians(),
                    ..default()
                }),
            ))
            .id();
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F10);
        toggle_photo(&mut world);
        assert_eq!(*world.resource::<InputMode>(), InputMode::Photo);
        assert!(world.resource::<LocalPhoto>().active.is_some());
        assert!(world.get::<IsDefaultUiCamera>(camera).is_some());
        assert_eq!(world.resource::<Players>().0, before);
        world
            .entity_mut(camera)
            .insert((Transform::from_xyz(3., 4., 5.), Exposure { ev100: 12. }));
        world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        toggle_photo(&mut world);
        assert_eq!(*world.resource::<InputMode>(), InputMode::Play);
        assert!(world.resource::<LocalPhoto>().active.is_none());
        assert_eq!(world.get::<Transform>(camera), Some(&pose));
        assert_eq!(world.get::<Exposure>(camera).unwrap().ev100, 10.);
        assert!(world.get::<IsDefaultUiCamera>(camera).is_none());
        assert!(
            !world
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::Escape)
        );
        assert_eq!(world.resource::<Players>().0, before);
    }
}
