//! Isolated, playable close-up. The display jumps between already generated
//! anchors for review only. No jump command or special wallet enters the game.
mod clearing;
mod proof;
mod scene;

use crate::museum::{
    FindId, Museum, MuseumCase, MuseumProfile,
    book::{Art, BookCamera, Journal, MuseumBookPlugin, PageAction},
    cover::Drape,
    vitrine::{PrepareVitrine, Vitrine, VitrinePlugin},
};
use crate::{
    global_heat::{GroundContact, tick_global_heat_with_receipt},
    global_save_adapter::{GlobalSaveProfile, global_save_profile, load_global, save_global},
    global_tool_presentation as tools,
    layout::{ForestLayout, ForestLayoutSettings},
    preview_economy::ForestEconomy,
    preview_world_support::NormalHomebasePlan,
    terrain::ForestTerrain,
    thaw::{FINE_FACE_RESOLUTION, FrostSurface},
};
use bevy::{
    app::ScheduleRunnerPlugin,
    asset::{AssetPlugin, io::AssetSourceBuilder},
    math::DVec3,
    prelude::*,
    time::TimeUpdateStrategy,
    window::{ExitCondition, PrimaryWindow, WindowResolution},
    winit::WinitPlugin,
};
use bevy_lunex::prelude::UiLunexPlugins;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// The pinned E247 showcase world, not a second balance profile. Production
/// supplies the current session's real terrain and saved nominal thickness.
const SHOWCASE_SEED: u64 = 42;
const SHOWCASE_SNOW: f64 = 0.15;
const SHOWCASE_START: f64 = 10.;
const REVIEW_TOOLS: [&str; 4] = [
    "bunsenbrenner",
    "unkrautbrenner",
    "flammenwerfer",
    "grosser_flammenwerfer",
];

// Same optional E268 plan and first connected road as the native E247
// launcher. Never substitute an unverified plot if the plan fails.
fn first_road_start(layout: &ForestLayout, terrain: &ForestTerrain) -> Result<DVec3, String> {
    let v = layout
        .villages()
        .iter()
        .find(|v| v.is_homebase)
        .ok_or("missing home")?;
    let end = layout
        .roads()
        .iter()
        .find_map(|road| {
            if road.from == v.node {
                Some(road.end)
            } else if road.to == v.node {
                Some(road.start)
            } else {
                None
            }
        })
        .ok_or("home has no road")?;
    let tangent = |p: DVec3| {
        (p - v.direction * p.dot(v.direction))
            .try_normalize()
            .ok_or("invalid road")
    };
    let heading = tangent(tangent(end)?)?;
    let a = SHOWCASE_START / terrain.radius_m();
    Ok((v.direction * a.cos() + heading * a.sin()).normalize())
}

fn normal_plan(
    layout: &ForestLayout,
    terrain: &ForestTerrain,
) -> Result<NormalHomebasePlan, String> {
    NormalHomebasePlan::place(layout, terrain, first_road_start(layout, terrain)?)
}

#[derive(Resource)]
struct Session {
    terrain: ForestTerrain,
    layout: ForestLayout,
    profile: GlobalSaveProfile,
    frost: FrostSurface,
    wallet: ForestEconomy,
    save: Option<PathBuf>,
    dirty: bool,
    assets: PathBuf,
}

impl Session {
    fn open(root: &Path, transient: bool, normal: bool) -> Result<(Self, MuseumCase), String> {
        let assets = root.join("assets");
        let settings = MuseumProfile::load(&assets)?;
        let terrain = ForestTerrain::new(SHOWCASE_SEED, settings.radius_m())?;
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default())?;
        let base = normal.then(|| normal_plan(&layout, &terrain)).transpose()?;
        let profile = global_save_profile(&terrain, &layout, SHOWCASE_SNOW)?;
        let catalog = Museum::generate(&terrain, &layout, &settings, base.as_ref())?;
        let save = if transient {
            None
        } else {
            // Dedicated example path. A changed catalogue cannot reinterpret
            // an earlier example's mask. No access to personal game slots.
            let folder = root.join("target/waldmuseum");
            std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            Some(folder.join(format!(
                "museum-{:016x}.forest-globe",
                catalog.key().value()
            )))
        };
        let (frost, mut wallet) = match &save {
            Some(path) if path.try_exists().map_err(|e| e.to_string())? => {
                let restored = load_global(path, &profile, &assets, true)?;
                (restored.frost, restored.economy)
            }
            _ => (
                FrostSurface::new(terrain.radius_m(), FINE_FACE_RESOLUTION)?,
                ForestEconomy::load(&assets, true)?,
            ),
        };
        // Demo-only selection through the existing sandbox's idempotent shop.
        for id in REVIEW_TOOLS {
            let index = wallet
                .tools()
                .iter()
                .position(|t| t.id == id)
                .ok_or_else(|| format!("werkzeuge.{id}"))?;
            wallet.purchase(index)?;
        }
        let case = MuseumCase::new(catalog, &frost)?;
        println!(
            "Waldmuseum {:016x} · {} / {} · ForestSurfaceV1",
            case.catalog.key().value(),
            case.book.recovered(),
            case.book.total()
        );
        Ok((
            Self {
                terrain,
                layout,
                profile,
                frost,
                wallet,
                save,
                assets,
                dirty: false,
            },
            case,
        ))
    }

    fn flush(&mut self) -> Result<(), String> {
        if let Some(path) = self.save.as_deref().filter(|_| self.dirty) {
            save_global(path, &self.profile, &self.frost, &self.wallet)?;
            self.dirty = false;
        }
        Ok(())
    }

    fn choose(&mut self, id: &str) -> Result<(), String> {
        let i = self
            .wallet
            .tools()
            .iter()
            .position(|t| t.id == id)
            .ok_or("unknown review tool")?;
        if !self.wallet.select(i) {
            return Err(format!("werkzeuge.{id} unavailable"));
        }
        Ok(())
    }
}

#[derive(Resource)]
struct Visit {
    index: usize,
    active: Option<usize>,
    recent: Option<FindId>,
    mount: Option<Drape>,
    snow: Handle<Mesh>,
    awaiting: usize,
    revision: usize,
    redraw: bool,
    lift: Option<f32>,
    focus: Option<GroundContact>,
    fresh_pulse: bool,
    yaw: f32,
    slow: bool,
    wait_for_release: bool,
    drag_from: Option<Vec2>,
    failure: Option<String>,
    textures: Vec<Handle<Image>>,
}

impl Visit {
    fn new(index: usize, slow: bool) -> Self {
        Self {
            index,
            active: None,
            recent: None,
            mount: None,
            snow: default(),
            awaiting: 0,
            revision: 0,
            redraw: false,
            lift: None,
            focus: None,
            fresh_pulse: false,
            yaw: 0.,
            slow,
            wait_for_release: false,
            drag_from: None,
            failure: None,
            textures: vec![],
        }
    }
    fn fail(&mut self, message: String) {
        if self.failure.is_none() {
            error!("Museum: {message}");
        }
        self.failure = Some(message);
    }
    fn ready(&self, art: &Art, server: &AssetServer) -> bool {
        self.failure.is_none()
            && self.active == Some(self.index)
            && self.awaiting == 0
            && art.ready(server)
            && self
                .textures
                .iter()
                .all(|t| server.is_loaded_with_dependencies(t.id()))
    }
}

pub fn run() -> Result<AppExit, String> {
    // A standalone review copy may carry the same pair of asset roots
    // alongside the executable. Cargo examples use their own worktree.
    let binary = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = binary
        .parent()
        .filter(|dir| dir.join("assets/museum/paper/book.png").is_file())
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")));
    let options = proof::Options::read()?;
    let offscreen = options.directory.is_some();
    let (session, case) = Session::open(root, offscreen || options.fresh, options.normal_homebase)?;
    let index = if let Some(n) = options.site {
        if n == 0 || n > case.catalog.sites().len() {
            return Err("invalid --site".into());
        }
        n - 1
    } else {
        case.catalog
            .sites()
            .iter()
            .position(|s| !case.book.contains(s.id))
            .unwrap_or(0)
    };
    let mut app = App::new();
    let plugins = DefaultPlugins
        .set(AssetPlugin {
            file_path: session.assets.to_string_lossy().into(),
            ..default()
        })
        .set(WindowPlugin {
            primary_window: (!offscreen).then(|| Window {
                title: if options.fresh {
                    "Eisplanet · Heimatmuseum · Ohne Speichern".into()
                } else {
                    "Eisplanet · Heimatmuseum".into()
                },
                resolution: WindowResolution::new(options.size.x, options.size.y)
                    .with_scale_factor_override(1.),
                ..default()
            }),
            exit_condition: if offscreen {
                ExitCondition::DontExit
            } else {
                ExitCondition::OnPrimaryClosed
            },
            ..default()
        })
        .set(bevy::render::RenderPlugin {
            synchronous_pipeline_compilation: offscreen,
            ..default()
        })
        .disable::<bevy::gilrs::GilrsPlugin>()
        .disable::<bevy::audio::AudioPlugin>();
    let art = root.join("art");
    app.register_asset_source(
        "art",
        AssetSourceBuilder::platform_default(&art.to_string_lossy(), None),
    );
    if offscreen {
        app.add_plugins(plugins.disable::<WinitPlugin>())
            .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_millis(8)))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                proof::DT,
            )));
    } else {
        app.add_plugins(plugins);
    }
    app.add_plugins(tools::ToolPresentation(session.assets.clone()));
    if options.slow {
        tools::set_reduced_motion(app.world_mut(), true);
    }
    app.insert_resource(Journal {
        viewport: offscreen.then_some(options.size.as_vec2()),
        ..default()
    })
    .insert_resource(session)
    .insert_resource(case)
    .insert_resource(Visit::new(index, options.slow))
    .insert_resource(proof::Capture::new(options))
    .add_plugins((
        UiLunexPlugins,
        MuseumBookPlugin,
        VitrinePlugin { layer: 27 },
    ))
    .configure_sets(Update, crate::museum::book::SyncJournal.before(interact))
    .configure_sets(
        Update,
        PrepareVitrine.after(interact).before(proof::capture),
    )
    .add_systems(Startup, scene::setup)
    .add_systems(
        Update,
        (
            failures,
            interact,
            scene::install,
            scene::update,
            scene::present,
            scene::hud,
            proof::capture,
        )
            .chain()
            .before(tools::Present),
    )
    .add_systems(
        PostUpdate,
        scene::foliage.after(bevy::transform::TransformSystems::Propagate),
    )
    .add_systems(Last, save_on_close);
    let exit = app.run();
    Ok(exit)
}

/// Explicit keyboard assist. Aim at actual still-iced cells of the selected
/// mask. Uses the same first-hit query, selected tool, cadence, range and
/// wallet as a pointer ray. The host never accepts a desired final fraction.
fn aim_at_ice(case: &MuseumCase, session: &Session, index: usize, eye: DVec3) -> Option<DVec3> {
    let site = &case.catalog.sites()[index];
    let cell = case.catalog.remaining_cell(&session.frost, index)?;
    aim_column(site, session, cell, eye)
}

fn aim_column(
    site: &crate::museum::Site,
    session: &Session,
    cell: crate::thaw::FrostCell,
    eye: DVec3,
) -> Option<DVec3> {
    let dir = session.frost.cell_direction(cell)?;
    let depth = f64::from(session.frost.frost_at(dir)?) / f64::from(crate::thaw::FULL_FROST);
    let ground = session.terrain.ground_position(dir)?;
    let thickness = session.profile.identity().nominal_frost_thickness_m;
    let (tool, _) = session
        .wallet
        .server_pulse_profile(session.wallet.selected_index())?;
    let origin = site.frame.local_to_body(eye);
    // A height discontinuity can leave a narrow upright lip. An oblique ray
    // touching only its upper edge may pass it between two terrain samples.
    // Aim through the column, checking the real first hit against the tool's
    // exact heat disk. Never mutate the frost or increase reach to recover it.
    for portion in [0.5, 1., 0., 0.25, 0.75] {
        let point = ground + dir * (thickness * depth * portion);
        if let Some(hit) = crate::global_heat::first_ground_contact(
            &session.terrain,
            &session.frost,
            thickness,
            origin,
            point - origin,
            f64::from(tool.reach_m),
            None,
        ) && hit.direction.angle_between(dir) * session.terrain.radius_m()
            < f64::from(tool.radius_m)
        {
            return Some(site.frame.body_to_local(point));
        }
    }
    None
}

struct Pulse {
    focus: Option<GroundContact>,
    changed: bool,
    discovered: Vec<FindId>,
}

fn heat_at(
    session: &mut Session,
    case: &mut MuseumCase,
    index: usize,
    dt: f64,
    held: bool,
    eye: DVec3,
    forward: Option<DVec3>,
) -> Result<Pulse, String> {
    let site = &case.catalog.sites()[index];
    let origin = site.frame.local_to_body(eye);
    let ray = site.frame.local_to_body(forward.unwrap_or(DVec3::Y)) - site.frame.origin_body();
    let mut error = None;
    let mut discovered = Vec::new();
    let tick = tick_global_heat_with_receipt(
        &session.terrain,
        &mut session.frost,
        &mut session.wallet,
        session.profile.identity().nominal_frost_thickness_m,
        dt,
        held && forward.is_some(),
        origin,
        ray,
        None,
        |after, receipt| {
            if receipt.delta.changed_cells == 0 {
                return;
            }
            match case.observe(after, &receipt.delta) {
                Ok(ids) => discovered.extend(ids),
                Err(e) => error = Some(e),
            }
        },
    );
    let tick = tick?;
    // A later rejection never rolls back an earlier confirmed pulse.
    let changed = tick.receipts.iter().any(|r| r.delta.changed_cells > 0);
    session.dirty |= changed;
    if let Some(e) = error.or(tick.rejected) {
        session.flush().map_err(|why| format!("{e} · {why}"))?;
        return Err(e);
    }
    let focus = tick.contact.filter(|_| held);
    Ok(Pulse {
        changed,
        focus,
        discovered,
    })
}

fn failures(
    mut failed: MessageReader<bevy::asset::UntypedAssetLoadFailedEvent>,
    mut visit: ResMut<Visit>,
) {
    for f in failed.read() {
        visit.fail(format!("{} · {}", f.path, f.error));
    }
}

fn save_on_close(
    mut closes: MessageReader<bevy::window::WindowCloseRequested>,
    mut session: ResMut<Session>,
    mut exit: MessageWriter<AppExit>,
) {
    if closes.read().next().is_some()
        && let Err(e) = session.flush()
    {
        error!("Museum save on close: {e}");
        exit.write(AppExit::error());
    }
}

fn interact(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui: Res<UiScale>,
    cam: Single<(&Camera, &GlobalTransform), With<BookCamera>>,
    meshes: Res<Assets<Mesh>>,
    mut session: ResMut<Session>,
    mut case: ResMut<MuseumCase>,
    mut page: ResMut<Journal>,
    mut visit: ResMut<Visit>,
    mut proof: ResMut<proof::Capture>,
    art: Res<Art>,
    server: Res<AssetServer>,
    mut exit: MessageWriter<AppExit>,
    mut gallery: ResMut<Vitrine>,
) {
    visit.fresh_pulse = false;
    if visit.failure.is_some() {
        if keys.just_pressed(KeyCode::Escape) {
            if let Err(e) = session.flush() {
                error!("Museum save on failure: {e}");
            }
            exit.write(AppExit::error());
        }
        return;
    }
    if !proof.enabled()
        && session.dirty
        && (!mouse.pressed(MouseButton::Left) && !keys.pressed(KeyCode::Space) || page.open)
    {
        if let Err(e) = session.flush() {
            visit.fail(e);
            return;
        }
    }
    if !visit.ready(&art, &server) || proof.waiting {
        return;
    }
    let dt = if proof.enabled() {
        proof::DT
    } else {
        time.delta_secs_f64().min(0.1)
    };
    let window = windows.single().ok();
    let cursor = window.and_then(Window::cursor_position);
    let clicked = mouse.just_pressed(MouseButton::Left);
    let dx = i32::from(keys.just_pressed(KeyCode::ArrowRight))
        - i32::from(keys.just_pressed(KeyCode::ArrowLeft));
    visit.focus = None;
    let held_axis =
        (i32::from(keys.pressed(KeyCode::KeyD)) - i32::from(keys.pressed(KeyCode::KeyA))) as f32;
    if proof.enabled() {
        proof.advance(&case, &visit, &mut page, &mut gallery);
    } else if page.open {
        visit.wait_for_release = true;
        page.hover = cursor
            .zip(window)
            .and_then(|(p, w)| Journal::hit(w.size() / ui.0, p / ui.0));
        if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::KeyB) {
            page.navigate(&case, PageAction::Close);
        } else if dx != 0 {
            page.navigate(&case, PageAction::Turn(dx));
        } else if keys.just_pressed(KeyCode::KeyV) {
            page.navigate(&case, PageAction::Study);
        } else if keys.just_pressed(KeyCode::Tab) || keys.just_pressed(KeyCode::Enter) {
            page.navigate(&case, PageAction::OtherFind);
        } else if let Some(action) = page.hover.filter(|_| clicked) {
            page.navigate(&case, action);
        }
        if page.study_id(&case).is_some() {
            gallery.rotate(held_axis * dt as f32 * 1.65);
            if let Some((p, w)) = cursor
                .zip(window)
                .filter(|_| mouse.pressed(MouseButton::Left))
            {
                if clicked && Journal::on_plate(w.size() / ui.0, p / ui.0) {
                    visit.drag_from = Some(p);
                }
                if let Some(previous) = visit.drag_from {
                    gallery.rotate((p.x - previous.x) / w.height().max(1.) * std::f32::consts::TAU);
                    visit.drag_from = Some(p);
                }
            } else {
                visit.drag_from = None;
            }
        } else {
            visit.drag_from = None;
        }
        return;
    } else {
        if keys.just_pressed(KeyCode::Escape) {
            if let Err(e) = session.flush() {
                visit.fail(e);
                return;
            }
            exit.write(AppExit::Success);
            return;
        }
        let badge = cursor
            .zip(window)
            .is_some_and(|(p, w)| scene::badge_hit(w.size(), p));
        if keys.just_pressed(KeyCode::KeyB) || (clicked && badge) {
            let current = case.catalog.sites()[visit.index].id;
            page.show(
                &case,
                if case.book.contains(current) {
                    Some(current)
                } else {
                    visit.recent
                },
            );
            return;
        }
        if keys.just_pressed(KeyCode::F5) {
            if let Err(e) = session.flush() {
                visit.fail(e);
                return;
            }
        }
        if dx != 0 {
            if let Err(e) = session.flush() {
                visit.fail(e);
                return;
            }
            visit.wait_for_release = true;
            visit.index =
                (visit.index as i32 + dx).rem_euclid(case.catalog.sites().len() as i32) as usize;
            return;
        }
        visit.yaw += held_axis * dt as f32;
        if !mouse.pressed(MouseButton::Left) && !keys.pressed(KeyCode::Space) {
            visit.wait_for_release = false;
        }
        if badge && mouse.pressed(MouseButton::Left) {
            visit.wait_for_release = true;
        }
    }
    if page.open {
        return;
    }
    if let Some(t) = visit.lift {
        let next = t + dt as f32 / proof::LIFT_SECONDS;
        visit.lift = (next < 1.).then_some(next);
        visit.redraw = true;
        return;
    }
    let index = visit.index;
    let site = &case.catalog.sites()[index];
    if case.book.contains(site.id) {
        return;
    }
    let assisted = keys.pressed(KeyCode::Space) || proof.heating();
    let held = !visit.wait_for_release
        && (assisted || (mouse.pressed(MouseButton::Left) && cursor.is_some()));
    let eye = cam.1.translation().as_dvec3();
    let forward = if assisted {
        aim_at_ice(&case, &session, index, eye).and_then(|p| (p - eye).try_normalize())
    } else {
        cursor
            .filter(|_| held)
            .and_then(|p| cam.0.viewport_to_world(cam.1, p).ok())
            .and_then(|ray| {
                visit
                    .mount
                    .as_ref()?
                    .pointer_cell(meshes.get(&visit.snow)?, ray, &session.frost)
            })
            .and_then(|cell| aim_column(site, &session, cell, eye))
            .and_then(|p| (p - eye).try_normalize())
    };
    let pulse = match heat_at(&mut session, &mut case, index, dt, held, eye, forward) {
        Ok(v) => v,
        Err(e) => {
            visit.fail(e);
            return;
        }
    };
    visit.redraw |= pulse.changed;
    visit.focus = pulse.focus;
    visit.fresh_pulse = pulse.changed;
    let discovered = pulse.discovered;
    for id in discovered {
        visit.recent = Some(id);
        if id == case.catalog.sites()[index].id && !visit.slow {
            visit.lift = Some(0.);
        }
        if let Err(e) = session.flush() {
            visit.fail(e);
        }
    }
}

#[cfg(test)]
mod tests;
