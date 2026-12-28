//! Opt-in native proof. The first ten stages go through warm() and sound().
//! The last four are pose samples only, with no synthetic gameplay or cues.
use super::runtime::{
    Frame, IDS,
    mount::Outlets,
    strokes::{Extra, Slot, Stroke},
};
use crate::{Control, Patch, Player, Proof, preview_economy::ForestEconomy};
use bevy::{
    diagnostic::DiagnosticsStore,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    time::TimeUpdateStrategy,
};
use std::time::{Duration, Instant};

#[path = "../../studio/metrics/render_timer.rs"]
mod timer;

#[derive(Resource)]
pub(crate) struct Review {
    pub holding: bool,
    route: String,
    sequence: Vec<usize>,
    tick: usize,
    last_gpu: Option<bevy::platform::time::Instant>,
    last_frame: Instant,
}
const WARMUP: usize = 96;
const SPAN: usize = 48;

impl Review {
    fn shot(&self) -> Option<(usize, usize)> {
        let n = self.tick.checked_sub(WARMUP)?;
        self.sequence.get(n / SPAN).map(|&id| (id, n % SPAN))
    }
}

pub(super) fn install(app: &mut App) {
    let Ok(route) = std::env::var("FOREST_TOOL_REVIEW") else {
        return;
    };
    assert!(
        std::env::var_os("FOREST_PROOF").is_some()
            && std::env::var("FOREST_SANDBOX").as_deref() == Ok("1")
            && std::env::var_os("FOREST_SAVE_PATH").is_none()
            && std::env::var_os("FOREST_REVIEW_ROUTE").is_none()
            && std::env::var_os("FOREST_MATERIAL_PROOF").is_none(),
        "Tool review requires isolated FOREST_PROOF, sandbox and no save/other route"
    );
    let sequence = match route.as_str() {
        "style" => vec![0, 2, 8, 9, 13],
        "beta" | "day" | "dusk" => (0..IDS.len()).collect(),
        "listen" | "film" | "bench_hit" | "switch" => (0..10).collect(),
        "tap" => vec![0, 1],
        "shade" => (0..4).collect(),
        "depth" | "poses" => (10..14).collect(),
        "bench" | "bench_pair" => vec![6, 8, 7, 6, 8, 7, 6, 8, 7, 6, 8, 7],
        "shore" | "slope" | "wall" => vec![0, 2, 6, 8, 9],
        _ => panic!("Unknown FOREST_TOOL_REVIEW {route}"),
    };
    if route.starts_with("bench") {
        app.add_plugins(timer::MetricsGpuTimer);
    }
    if !matches!(route.as_str(), "listen" | "film" | "tap") {
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / 30.,
        )));
    }
    if route == "bench_pair" {
        app.add_systems(Update, alternate_visibility.after(super::Present));
    }
    if route == "bench_hit" {
        app.init_resource::<GroundWindow>().add_systems(
            Update,
            (
                before_ground
                    .after(crate::warm)
                    .before(crate::preview_ground::update_ground),
                after_ground
                    .after(crate::preview_ground::update_ground)
                    .before(crate::update_hud),
            ),
        );
    }
    app.insert_resource(Review {
        holding: false,
        route,
        sequence,
        tick: 0,
        last_gpu: None,
        last_frame: Instant::now(),
    })
    .add_systems(Update, drive.after(crate::control).before(crate::warm))
    .add_systems(Last, capture)
    .add_systems(PostUpdate, hide_gameplay_hud_during_pose_samples);
}

// Separate actual draw cost from variations between process runs. Same
// camera, pose, free aim, texture allocation and simulation for both halves.
// Reverse the order every tool, so each tool gets both AB and BA blocks.
fn alternate_visibility(review: Res<Review>, mut slots: Query<&mut Visibility, With<Slot>>) {
    if let Some((_, t)) = review.shot() {
        let block = (review.tick - WARMUP) / SPAN;
        if block % 2 == t / (SPAN / 2) {
            for mut slot in &mut slots {
                slot.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

// This interval includes scheduling and any parallel work in the update
// chain. It is not a CPU profiler sample or an isolated function timer.
#[derive(Resource, Default)]
struct GroundWindow(Option<Instant>);

fn before_ground(mut window: ResMut<GroundWindow>) {
    window.0 = Some(Instant::now());
}

fn after_ground(window: Res<GroundWindow>, review: Res<Review>) {
    if let Some((id, _)) = review.shot() {
        let ms = window.0.unwrap().elapsed().as_secs_f64() * 1000.;
        println!("VFX_GROUND {} {} {ms:.4}", review.tick, IDS[id]);
    }
}

// These four tools cannot be selected in this slice. Keep the actual
// selection untouched and avoid mislabelling their isolated pictures with
// the previous tool's gameplay HUD. The pose samples end the proof route.
fn hide_gameplay_hud_during_pose_samples(
    review: Res<Review>,
    mut roots: Query<&mut Visibility, (With<Node>, Without<ChildOf>)>,
) {
    if review.shot().is_some_and(|(id, _)| id >= 10) {
        for mut root in &mut roots {
            root.set_if_neq(Visibility::Hidden);
        }
    }
}

fn drive(
    mut review: ResMut<Review>,
    mut control: ResMut<Control>,
    mut economy: ResMut<ForestEconomy>,
    patch: Res<Patch>,
    mut eye: Single<&mut Transform, With<Player>>,
    mut light: Single<&mut DirectionalLight>,
    mut ambient: ResMut<GlobalAmbientLight>,
) {
    review.holding = false;
    let Some((id, t)) = review.shot() else {
        return;
    };
    if t == 0 {
        assert_eq!(
            economy.tools()[id].supported,
            id < 10,
            "The live catalog changed. Review poses must stay separate from gameplay."
        );
    }
    if t == 0 && economy.tools()[id].supported {
        economy.purchase(id).unwrap();
        assert!(economy.select(id));
    }
    let tool = &economy.tools()[id];
    control.capture = true;
    control.delay = 0.;
    let bench = matches!(review.route.as_str(), "bench" | "bench_pair");
    let switching = review.route == "switch";
    let miss = bench
        || if switching {
            (14..26).contains(&t)
        } else {
            (31..43).contains(&t)
        };
    review.holding = if review.route == "tap" {
        t == 7 // release on the very next frame, before the clip's peak
    } else {
        tool.supported && (switching || (7..23).contains(&t) || miss)
    };
    let mut at = Vec2::new(0., 20.);
    match review.route.as_str() {
        "dusk" => {
            light.color = Color::srgb(1., 0.52, 0.27);
            light.illuminance = 1200.;
            ambient.brightness = 125.;
        }
        "shore" => {
            let wet = (15..115)
                .map(|n| Vec2::new(-(n as f32), -90.))
                .find(|p| patch.water_height(p.x, p.y).is_some())
                .unwrap();
            at = wet + Vec2::X * 2.;
        }
        "shade" => at = Vec2::new(-1.3, 18.),
        "slope" => at = Vec2::new(-91., -15.),
        "wall" | "depth" | "beta" if review.route != "beta" || (id < 10 && t >= 26) => {
            let (outside, inside) =
                crate::preview_layout::cabin_route("villages/haeuser/huette_foerster").unwrap();
            let tangent = (inside - outside).normalize().perp();
            at = outside + tangent * 1.35;
            if review.route == "beta" {
                // Approach the actual cabin, respecting the production walking
                // collision. A short reach can switch from free aim to contact.
                for _ in 0..t.saturating_sub(31).min(11) {
                    let next = at + (inside - outside).normalize() * 0.075;
                    if crate::preview_layout::blocked(next.x, next.y) {
                        break;
                    }
                    at = next;
                }
            }
            let position = Vec3::new(at.x, patch.support(at.x, at.y) + 1.4, at.y);
            let d = inside - outside;
            **eye = Transform::from_translation(position)
                .looking_at(position + Vec3::new(d.x, 0., d.y), Vec3::Y);
            return;
        }
        _ => (),
    }
    // Distinct untouched points for successive shots; no resetting the mask.
    if !bench {
        at.x += match id {
            0 => 0.,
            1 => -0.7,
            2 => 0.7,
            3 => -1.6,
            4 => 1.6,
            5 => -3.,
            6 => 3.,
            7 => -6.,
            8 => 7.,
            9 => -1.0,
            _ => 0.,
        };
    }
    if miss || !tool.supported {
        at = Vec2::new(0., 20.);
    } else if (4..=8).contains(&id) && matches!(review.route.as_str(), "day" | "dusk" | "style") {
        // Sweep across clean snow so a held action can continue after the
        // first patch clears. Do not synthesize receipts or edit the mask.
        let stride = if id >= 7 { 0.36 } else { 0.09 };
        at.y += (t.clamp(7, 22) - 7) as f32 * stride;
    }
    if switching && !miss && t >= 26 {
        at.y -= 2.;
    }
    let base = patch.height(at.x, at.y);
    if t == 0 && review.route == "slope" {
        let dx = patch.height(at.x + 0.5, at.y) - patch.height(at.x - 0.5, at.y);
        let dz = patch.height(at.x, at.y + 0.5) - patch.height(at.x, at.y - 0.5);
        println!(
            "VFX_SLOPE {} x={} z={} grade={:.4}",
            tool.id,
            at.x,
            at.y,
            dx.hypot(dz)
        );
    }
    let focus = Vec3::new(at.x, base + 0.15, at.y);
    let depth = tool.reach_m.min(6.) * 0.78;
    let standing = id < 2 && review.route == "beta";
    let h = if standing {
        crate::EYE
    } else if id < 4 {
        0.43
    } else {
        (depth * 0.67).min(1.68)
    };
    let start = if standing {
        Vec3::new(at.x, base + h, at.y + 1.)
    } else if id == 0 {
        Vec3::new(at.x + 0.17, base + h, at.y + 0.18)
    } else {
        Vec3::new(at.x, base + h, at.y + depth * 0.82)
    };
    **eye = if miss || !tool.supported {
        let height = if switching { crate::CROUCH_EYE } else { 1.68 };
        Transform::from_xyz(at.x, base + height, at.y).looking_to(
            Vec3::new(0., if tool.supported { 0.24 } else { -0.14 }, -1.),
            Vec3::Y,
        )
    } else {
        Transform::from_translation(start).looking_at(focus, Vec3::Y)
    };
}

// Explicit visual fixtures for the four locked stages. No purchase,
// contact, audio start, trajectory integration or frost write is made.
pub(super) fn samples(
    review: Option<Res<Review>>,
    mut frame: ResMut<Frame>,
    extra: Option<ResMut<Extra>>,
) {
    let Some((id, t)) = review.as_ref().and_then(|r| r.shot()) else {
        return;
    };
    if id < 10 {
        return;
    }
    frame.id = IDS[id];
    frame.end = None;
    frame.splash = None;
    frame.equipped = true;
    frame.active = (7..32).contains(&t);
    frame.age = t.saturating_sub(7) as f32 / 30.;
    if review.as_ref().is_some_and(|r| r.route == "depth") {
        return;
    }
    let Some(mut extra) = extra else { return };
    let f = frame.age;
    let alpha = ((t as f32 - 6.) / 4.).clamp(0., 1.) * ((38. - t as f32) / 8.).clamp(0., 1.);
    // A lateral presentation pass in camera space. Only a turntable:
    // no collision query, impact or projectile is simulated.
    let travel = if frame.reduced {
        0.5
    } else {
        ((t as f32 - 7.) / 26.).clamp(0., 1.)
    };
    let end =
        frame
            .eye
            .transform_point(Vec3::new(0.10 - 0.98 * travel, 0.07 + 0.20 * travel, -2.4));
    let start = end + frame.eye.rotation * Vec3::new(1.28, -0.36, 0.);
    extra.submit(Stroke {
        id: IDS[id],
        start,
        end,
        width: 0.66,
        phase: f * 1.7,
        opacity: alpha,
    });
}

// Render fixed specimens against the same opaque post, without probing
// the scene, sending a cue, or feeding any result back into the game.
pub(super) fn depth(
    review: Res<Review>,
    frame: Res<Frame>,
    tips: Res<Outlets>,
    mut extra: ResMut<Extra>,
) {
    let Some((id, t)) = review.shot() else { return };
    let mouth = tips.0[0].expect("missing original E226 effect outlet");
    let eye = frame.eye;
    let (start, end, width) = match t {
        7..=13 => (
            mouth,
            mouth + eye.rotation * Vec3::new(-0.25, 0.075, -0.10),
            0.16,
        ),
        14..=29 => {
            // Same apparent extent on either side of the solid cabin post.
            let d = if t < 22 { 0.6 } else { 6.0 };
            let p = |x| eye.transform_point(Vec3::new(x, 0., -1.) * d);
            (p(0.048), p(-0.036), 0.049 * d)
        }
        30..=37 => {
            let p = |d: f32| eye.transform_point(Vec3::new(0., 0., -d));
            (p(0.4), p(0.6), 0.095)
        }
        _ => return,
    };
    assert!(extra.submit(Stroke {
        id: IDS[id],
        start,
        end,
        width,
        phase: 0.25,
        opacity: 1.,
    }));
}

fn capture(
    mut commands: Commands,
    mut review: ResMut<Review>,
    proof: Res<Proof>,
    state: Res<Control>,
    f: Res<Frame>,
    tips: Res<Outlets>,
    slots: Query<&Visibility, With<Slot>>,
    economy: Res<ForestEconomy>,
    patch: Res<Patch>,
    time: Res<Time>,
    diagnostics: Res<DiagnosticsStore>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = Instant::now();
    let elapsed = now.duration_since(review.last_frame);
    review.last_frame = now;
    if let Some((id, t)) = review.shot() {
        let active = slots.iter().filter(|v| **v != Visibility::Hidden).count();
        let name = IDS[id];
        if review.route.starts_with("bench") {
            // A minimized window can silently produce 1x1 swapchain frames.
            // Never compare those with normal-sized GPU measurements.
            assert_eq!(
                window.resolution.physical_size(),
                UVec2::new(1440, 900),
                "Benchmark requires a 1440 × 900 physical window"
            );
            let gpu = diagnostics
                .iter()
                .find(|d| d.path().as_str() == "render/e172_render_graph/elapsed_gpu")
                .and_then(|d| d.measurement())
                .filter(|m| Some(m.time) != review.last_gpu)
                .map(|m| {
                    review.last_gpu = Some(m.time);
                    m.value
                })
                .unwrap_or(-1.);
            println!(
                "VFX_PERF {} {name} {t} {active} {:.4} {gpu:.4}",
                review.tick,
                elapsed.as_secs_f64() * 1000.
            );
        } else if review.route == "beta" {
            if (7..=43).contains(&t) {
                println!(
                    "VFX_BETA {name} {t} aim={:?} active={active} plane={} receipt={} hot={} revision={} frame={} distance={:.4} ms={:.3}",
                    state.tool_aim,
                    f.surface.is_some(),
                    state.tool_receipt,
                    state.hot,
                    patch.revision,
                    time.elapsed_secs_f64(),
                    f.surface
                        .map_or(-1., |(p, _)| p.distance(f.eye.translation)),
                    elapsed.as_secs_f64() * 1000.
                );
            }
            if state.tool_receipt && !slots.is_empty() {
                assert!(active > 0, "missing effect on {name} receipt");
            }
            if state.tool_aim == super::Aim::Blocked {
                assert!(!state.hot && !state.tool_receipt);
                if f.surface.is_some() && id >= 2 && !slots.is_empty() {
                    assert!(active > 0, "missing reflection at {name}");
                }
            }
        } else if matches!(review.route.as_str(), "listen" | "film" | "tap") {
            info!(
                "TOOL_MIX_FRAME tool={name} revision={} frame={} active={active} tick={t} aim={:?}",
                patch.revision,
                time.elapsed_secs_f64(),
                state.tool_aim
            );
            if review.route == "film" {
                let dir = proof.directory.as_ref().unwrap();
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(dir.join(format!("{id:02}-{name}-{t:02}.png"))));
            }
        } else if (review.route == "switch"
            && matches!(t, 0 | 1 | 2 | 3 | 14 | 25 | 26 | 27 | 44 | 47))
            || review.route == "poses"
            || (review.route == "style" && t % 2 == 0)
            || matches!(
                t,
                4 | 7 | 9 | 12 | 15 | 19 | 22 | 24 | 28 | 32 | 36 | 41 | 46
            )
        {
            if review.route == "switch" {
                assert_eq!(f.id, name);
                let count = tips.0.iter().flatten().count();
                assert_eq!(
                    count,
                    if id == 6 { 2 } else { 1 },
                    "stale or absent rig on switch to {name}"
                );
                if state.tool_receipt && !slots.is_empty() {
                    assert!(active > 0, "missing local effect for {name}");
                }
            }
            let dir = proof.directory.as_ref().unwrap();
            println!(
                "VFX_VIEW {name} {t} aim={:?} active={active} outlets={} opacity={:.3} revision={} area={:.9} balance={:.9}",
                state.tool_aim,
                tips.0.iter().flatten().count(),
                f.opacity,
                patch.revision,
                economy.area(),
                economy.balance()
            );
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(dir.join(format!("{id:02}-{name}-{t:02}.png"))));
        }
    }
    if review.tick == WARMUP + SPAN * review.sequence.len() + 16 {
        let snapshot = postcard::to_allocvec(&patch.mask.snapshot()).unwrap();
        std::fs::write(
            proof.directory.as_ref().unwrap().join("frost.bin"),
            snapshot,
        )
        .unwrap();
        println!(
            "VFX_DONE area={:.12} balance={:.12} revision={}",
            economy.area(),
            economy.balance(),
            patch.revision
        );
        exit.write(AppExit::Success);
    }
    review.tick += 1;
}
