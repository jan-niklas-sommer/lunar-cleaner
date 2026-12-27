//! E200 one actual native isolated campaign discovery, from virgin ice through
//! real E97 partial/full receipts. This is a review heat fixture, not a player
//! earning a reward or a fabricated campaign achievement entitlement.
use crate::{
    balancing::{Balancing, strata::ToolFamily},
    input::CameraMode,
    menu::widgets::WidgetKey,
    models::{
        discoveries::{DiscoveryVisualRoot, DiscoveryVisualState},
        registry::ModelReady,
    },
    net::sync::NetStatus,
    planet::{
        discoveries::{
            DiscoveryFamily, DiscoveryJournal, DiscoveryLayout, DiscoverySite, RevealStage,
        },
        discovery_runtime::DiscoveryRuntime,
        excavation::melt_cell,
        grid::PlanetGrid,
        ice::IceWorld,
        patch::CELL_M,
        volume_view::DiscoveryMaskRenderStatus,
    },
    session::{
        GameState, LocalPlayer, Role, RoundInfo, SimSet, TickHits,
        mode::{ModeRecord, Origin, WorldMode},
        types::*,
    },
    test_world::{self, Mode},
    tools::thermal::ThermalHit,
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    app::AppExit,
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    ui::InteractionDisabled,
    ui_widgets::Activate,
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};
const CASE: &str = "e200:discovery";
const SEED: u64 = 42;
const MAX_SECONDS: f64 = 180.;
const MAX_PULSES: usize = 9;
pub(super) fn seed() -> Option<u64> {
    (std::env::var("EISPLANET_REVIEW_CASE").as_deref() == Ok(CASE)
        && test_world::active().mode() == Mode::Review
        && test_world::active().root().is_some())
    .then_some(SEED)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Menu,
    Before,
    Thin,
    Released,
    Done,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Capture {
    Pending,
    Okay,
    Failed,
}
#[derive(Resource)]
struct Review {
    root: PathBuf,
    proof: PathBuf,
    final_png: PathBuf,
    start: Instant,
    phase: Phase,
    site: Option<DiscoverySite>,
    eye: DVec3,
    target: DVec3,
    shot: Option<Capture>,
    frame_ready: u8,
    pending: Option<SurfaceHit>,
    awaiting: bool,
    offered_floor: Option<u64>,
    pulses: usize,
    logs: Vec<String>,
    last_menu: Option<Entity>,
}
fn new_file(path: &Path, text: &str) -> std::io::Result<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()
}
fn plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink() && not_reparse(&m))
}
fn not_reparse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 == 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        true
    }
}
fn absent(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}
fn context_ok(world: &World, r: &Review) -> bool {
    let ctx = test_world::for_world(world);
    ctx.mode() == Mode::Review
        && ctx.root() == Some(r.root.as_path())
        && world
            .get_resource::<Role>()
            .is_some_and(|role| *role == Role::Solo)
        && matches!(world.get_resource::<NetStatus>(), Some(NetStatus::Offline))
}
fn finish(world: &mut World, r: &mut Review, ok: bool, reason: &str) {
    r.phase = Phase::Done;
    r.pending = None;
    let body = format!(
        "E200 Review only, seed {SEED}; no reward claimed or user playtest\n{reason}\n{}\n",
        r.logs.join("\n")
    );
    let path = r.proof.join(if ok { "e200.ok" } else { "e200.fail" });
    let wrote = new_file(&path, &body).is_ok();
    info!("REVIEW E200 {} {reason}", ok && wrote);
    world.write_message(if ok && wrote {
        AppExit::Success
    } else {
        AppExit::error()
    });
}
fn set_view(world: &mut World, r: &Review) {
    *world.resource_mut::<CameraMode>() = CameraMode::Fly;
    let origin = *world.resource::<WorldOrigin>();
    let mut q = world.query_filtered::<&mut Transform, With<MainCamera>>();
    if let Ok(mut camera) = q.single_mut(world) {
        *camera = Transform::from_translation(render_translation(r.eye, origin.0)).looking_at(
            render_translation(r.target, origin.0),
            r.eye.normalize().as_vec3(),
        );
    }
}
fn take_shot(world: &mut World, r: &mut Review, name: &str, final_shot: bool) -> bool {
    match r.shot {
        Some(Capture::Okay) => return true,
        Some(Capture::Pending | Capture::Failed) => return false,
        None => {}
    }
    let path = if final_shot {
        r.final_png.clone()
    } else {
        r.proof.join(name)
    };
    if !absent(&path) {
        r.shot = Some(Capture::Failed);
        return false;
    }
    r.shot = Some(Capture::Pending);
    let size = crate::review_ui::size();
    world.spawn(Screenshot::primary_window()).observe(
        move |evt: On<ScreenshotCaptured>, mut review: ResMut<Review>| {
            let good = (|| {
                let rgb = evt.image.clone().try_into_dynamic().ok()?.to_rgb8();
                if (rgb.width(), rgb.height()) != size {
                    return None;
                }
                let mut lo = 255u8;
                let mut hi = 0u8;
                let mut light = 0u32;
                let mut count = 0u32;
                for y in (size.1 / 8..size.1 * 7 / 8).step_by(4) {
                    for x in (size.0 / 8..size.0 * 7 / 8).step_by(4) {
                        let [r, g, b] = rgb.get_pixel(x, y).0;
                        let v = r.max(g).max(b);
                        lo = lo.min(v);
                        hi = hi.max(v);
                        light += u32::from(v > 28);
                        count += 1;
                    }
                }
                if count == 0 || light * 10 < count || hi.saturating_sub(lo) < 24 || !absent(&path)
                {
                    return None;
                }
                rgb.save(&path).ok()?;
                Some(())
            })();
            review.shot = Some(if good.is_some() {
                Capture::Okay
            } else {
                Capture::Failed
            });
        },
    );
    false
}
fn heat_plan(world: &World, site: &DiscoverySite, full: bool) -> Result<SurfaceHit, String> {
    let grid = world.resource::<PlanetGrid>();
    let volume = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("actual E97 volume missing")?;
    let owner = world.resource::<LocalPlayer>().0;
    let radius = site.footprint_ref_m + 2.5;
    let energy = if full {
        500_000_000_000_000u64
    } else {
        let cover = world
            .resource::<DiscoveryRuntime>()
            .outline_cover_for(site.id.family)
            .ok_or("actual frozen outline threshold missing")?;
        let target = ((site.height_m + cover * 0.5) * 1000.).ceil() as u32;
        let baseline = volume.strata.baseline(grid, &volume.relief);
        let col = volume
            .excavation
            .sample_at(grid, &baseline, site.direction)?;
        let area = volume
            .excavation
            .field(col.key.hex)
            .map_or(CELL_M.powi(2), |f| f.reference_cell_area_m2);
        let rules = volume.rules.for_cell_area(area)?;
        let (mut l, mut h) = (0u64, 1_000_000_000u64);
        while l < h {
            let mid = l + (h - l) / 2;
            let next = melt_cell(&col.baseline, col.cell, ToolFamily::Plasma, mid, &rules)
                .map_err(|e| e.to_string())?
                .next;
            if col.baseline.remaining_mm(next) <= target {
                h = mid
            } else {
                l = mid + 1;
            }
        }
        let amount = l as f64 / area * std::f64::consts::PI * radius * radius * 0.8;
        if !amount.is_finite() || amount < 1. || amount >= 5e14 {
            return Err("bounded actual thin dose failed".into());
        }
        amount.ceil() as u64
    };
    Ok(SurfaceHit {
        cause: Cause::Player(owner),
        shape: HitShape::Disc {
            center: site.direction,
            radius_m: radius,
        },
        max_area_m2: None,
        thermal: Some(ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: energy,
        }),
    })
}
/// Real normal fixed-tick E97/E101/E199 chain, after existing simulated tools
/// and before thaw; no direct DepthCell, Ledger, journal or entitlement edit.
fn queue_heat(world: &mut World) {
    let valid = world
        .get_resource::<Review>()
        .is_some_and(|r| context_ok(world, r) && r.phase != Phase::Done);
    if !valid {
        return;
    }
    if let Some(h) = world.resource_mut::<Review>().pending.take() {
        world.resource_mut::<TickHits>().0.push(h);
    }
}
fn tick(world: &mut World, r: &mut Review) -> Result<(), String> {
    if r.phase == Phase::Done {
        return Ok(());
    }
    if r.start.elapsed().as_secs_f64() > MAX_SECONDS {
        return Err("native proof timeout".into());
    }
    if world.resource::<State<GameState>>().get() == &GameState::Menu {
        if r.phase != Phase::Menu {
            return Err("review unexpectedly left actual game".into());
        }
        let next = {
            let mut q = world.query::<(Entity, &WidgetKey)>();
            super::next_solo_route(
                q.iter(world)
                    .filter(|(e, _)| world.get::<InteractionDisabled>(*e).is_none()),
            )
        };
        if let Some((entity, key, _)) = next {
            if key == "menu:Solo" {
                return Err("actual Campaign route unavailable; refusing legacy fallback".into());
            }
            if r.last_menu != Some(entity) {
                world.trigger(Activate { entity });
                r.last_menu = Some(entity);
            }
        }
        return Ok(());
    }
    if !context_ok(world, r) {
        return Err("review lost marked solo/offline context".into());
    }
    if r.phase == Phase::Menu {
        let record = world
            .get_resource::<ModeRecord>()
            .ok_or("actual mode record missing")?;
        if record.mode() != WorldMode::Campaign
            || record.origin() != Origin::Review
            || world.resource::<RoundInfo>().seed != SEED
        {
            return Err("actual review campaign identity/seed not confirmed".into());
        }
        let runtime = world
            .get_resource::<DiscoveryRuntime>()
            .ok_or("actual E199 runtime absent in review campaign")?;
        if !runtime.active() {
            return Err("actual E199 runtime fault".into());
        }
        let layout = world.resource::<DiscoveryLayout>();
        let site = layout
            .sites()
            .find(|s| s.id.family == DiscoveryFamily::Dinosaur)
            .ok_or("actual generated dinosaur missing")?
            .clone();
        let raw = world
            .resource::<IceWorld>()
            .volume()
            .ok_or("actual E97 volume missing")?
            .sample(world.resource::<PlanetGrid>(), site.direction)?;
        if raw.removed_m != 0. || raw.remaining_m <= site.height_m {
            return Err("selected actual discovery not virgin/covered".into());
        }
        let side = site.direction.any_orthonormal_vector();
        r.eye = site.direction * (raw.outer_radius_m + 4.0) + side * 1.1;
        r.target = site.ground_pos + site.normal * 0.5;
        r.logs.push(format!(
            "actual world={} id={:?} site={:?} eye={:?} target={:?} raw_remaining={:.4}",
            layout.world, site.id, site.ground_pos, r.eye, r.target, raw.remaining_m
        ));
        r.site = Some(site);
        r.phase = Phase::Before;
    }
    let site = r.site.as_ref().ok_or("actual review site missing")?.clone();
    set_view(world, r);
    if matches!(r.shot, Some(Capture::Failed)) {
        return Err("image size/content/path gate failed".into());
    }
    let grid = world.resource::<PlanetGrid>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("actual E97 volume missing")?;
    let stage = site.stage(v, grid)?;
    let raw = v.sample(grid, site.direction)?;
    let floor = v.accounting.last_seq();
    let journal = world.resource::<DiscoveryJournal>();
    let entry = journal.entry(site.id).cloned();
    let valid_journal = journal.last_seen_seq() == floor;
    let ready = crate::planet::volume_view::review_volume_surface_ready(world, site.id.field);
    let stats = world.resource::<DiscoveryVisualState>();
    let marks = stats
        .near_mask_requests
        .iter()
        .filter(|p| p.placement.id == site.id)
        .count();
    let art = stats.approved_art_families == 7;
    let mask_connected = world
        .get_resource::<DiscoveryMaskRenderStatus>()
        .is_some_and(|s| s.world == Some(site.id.world) && s.published_markers > 0);
    let cue = stats
        .visible_reveal_cues
        .iter()
        .find(|c| c.id == site.id)
        .copied();
    let roots = {
        let mut q = world.query::<(&DiscoveryVisualRoot, &AbsolutePosition, Option<&ModelReady>)>();
        q.iter(world)
            .filter(|(id, _, _)| id.0 == site.id)
            .map(|(_, p, r)| (p.0, r.is_some()))
            .collect::<Vec<_>>()
    };
    if roots.len() > 1 || marks > 1 || (marks > 0 && !roots.is_empty()) {
        return Err("duplicate actual model/mask ownership".into());
    }
    if r.awaiting {
        if floor == r.offered_floor {
            return Ok(());
        }
        r.awaiting = false;
    }
    let good = valid_journal
        && ready
        && art
        && match r.phase {
            Phase::Before => {
                stage == RevealStage::Buried
                    && entry.is_none()
                    && roots.is_empty()
                    && marks == 0
                    && raw.removed_m == 0.
            }
            Phase::Thin => {
                stage == RevealStage::Thin
                    && entry.is_none()
                    && roots.is_empty()
                    && marks == 1
                    && mask_connected
                    && raw.remaining_m > 0.
                    && raw.removed_m > 0.
            }
            Phase::Released => {
                stage == RevealStage::Exposed
                    && entry.is_some()
                    && raw.remaining_m == 0.
                    && marks == 0
                    && roots.len() == 1
                    && roots[0].1
                    && roots[0].0.distance(site.ground_pos) < 1e-8
                    && cue.is_some_and(|c| {
                        entry
                            .as_ref()
                            .is_some_and(|e| e.confirmed_seq == c.confirmed_seq)
                    })
            }
            _ => false,
        };
    if good {
        r.frame_ready = r.frame_ready.saturating_add(1);
    } else {
        r.frame_ready = 0;
    }
    if r.frame_ready >= if r.phase == Phase::Released { 1 } else { 5 } || r.shot.is_some() {
        let name = match r.phase {
            Phase::Before => "before.png",
            Phase::Thin => "thin.png",
            _ => "released.png",
        };
        let final_shot = r.phase == Phase::Released;
        if take_shot(world, r, name, final_shot) {
            r.logs.push(format!("{name} stage={stage:?} remaining={:.4} removed={:.4} journal={:?} receipt_floor={floor:?} mask={marks} ready_roots={roots:?} reveal={cue:?}",raw.remaining_m,raw.removed_m,entry.as_ref().map(|e|e.confirmed_seq)));
            if r.phase == Phase::Released {
                finish(
                    world,
                    r,
                    true,
                    "actual same generated discovery, real partial/full heat receipts, native original GLB and confirmed reveal cue. Visual judgement and E200 recovery/reward still separate",
                );
                return Ok(());
            }
            r.phase = if r.phase == Phase::Before {
                Phase::Thin
            } else {
                Phase::Released
            };
            r.shot = None;
            r.frame_ready = 0;
            r.pulses = 0;
        }
        return Ok(());
    }
    if !valid_journal || !ready || !art {
        return Ok(());
    }
    if (r.phase == Phase::Thin && stage == RevealStage::Buried)
        || (r.phase == Phase::Released && stage != RevealStage::Exposed)
    {
        if r.pulses >= MAX_PULSES {
            return Err("bounded real heat failed to attain required depth stage".into());
        }
        r.pending = Some(heat_plan(world, &site, r.phase == Phase::Released)?);
        r.offered_floor = floor;
        r.awaiting = true;
        r.pulses += 1;
    }
    Ok(())
}
fn frame(world: &mut World) {
    world.resource_scope(|world, mut r: Mut<Review>| {
        if let Err(e) = tick(world, &mut r) {
            finish(world, &mut r, false, &e);
        }
    });
}
pub(super) fn install(app: &mut App, case: &str, png: &Path) -> bool {
    if case != CASE {
        return false;
    }
    let ctx = test_world::active();
    let eligible = seed().is_some()
        && ctx.data_root().is_some_and(plain_dir)
        && png.parent().is_some_and(plain_dir)
        && absent(png)
        && ctx
            .root()
            .and_then(|r| fs::canonicalize(r).ok())
            .zip(png.parent().and_then(|p| fs::canonicalize(p).ok()))
            .is_some_and(|(root, proof)| proof.starts_with(root))
        && png
            .parent()
            .and_then(|p| fs::read_dir(p).ok())
            .is_some_and(|mut d| d.next().is_none());
    if !eligible {
        eprintln!(
            "E200 requires fresh marked Review profile, empty proof directory within it and no existing output"
        );
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            exit.write(AppExit::error());
        });
        return true;
    }
    app.insert_resource(Review {
        root: ctx.root().unwrap().to_path_buf(),
        proof: png.parent().unwrap().to_path_buf(),
        final_png: png.to_owned(),
        start: Instant::now(),
        phase: Phase::Menu,
        site: None,
        eye: DVec3::ZERO,
        target: DVec3::ZERO,
        shot: None,
        frame_ready: 0,
        pending: None,
        awaiting: false,
        offered_floor: None,
        pulses: 0,
        logs: Vec::new(),
        last_menu: None,
    })
    .add_systems(
        FixedUpdate,
        queue_heat
            .after(SimSet::Tools)
            .before(SimSet::Thaw)
            .run_if(in_state(GameState::Playing)),
    )
    .add_systems(PostUpdate, frame);
    true
}
