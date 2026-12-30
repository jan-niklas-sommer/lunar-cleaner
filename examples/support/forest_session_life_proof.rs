//! E339 development route FOREST_LIFE_PROOF=<folder>. Opens a fresh solo world
//! through the same fieldbook intent as the menu, waits until residents have
//! arrived by the ordinary rules, then photographs every kind of scene.
//! FOREST_LIFE_PROOF_WARM=1 treats every place as thawed and hides the snow
//! layer. Those pictures show models, poses and staging, NOT a real thaw.
use super::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use cozy_menu::{FieldIntent, FieldState, ForestBookAccess};

#[derive(Resource)]
pub(super) struct LifeProof {
    out: PathBuf,
    warm: bool,
    frame: u32,
    asked: bool,
    settled: f64,
    shots: Vec<LifeId>,
    at: usize,
    into: u32,
    clock: std::time::Instant,
    /// Milliseconds with life drawn and without.
    cost: [Vec<f32>; 2],
}
const SHOT: u32 = 84;
const COST: u32 = 360;

pub(super) fn install(app: &mut App) {
    let Some(out) = std::env::var_os("FOREST_LIFE_PROOF").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&out).expect("life proof folder");
    let warm = std::env::var("FOREST_LIFE_PROOF_WARM").as_deref() == Ok("1");
    println!("E339_PROOF assumed_thaw={warm}");
    app.insert_resource(LifeProof {
        out, warm, frame: 0, asked: false, settled: 0., shots: Vec::new(), at: 0, into: 0,
        clock: std::time::Instant::now(), cost: default(),
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1. / 30.)))
    .add_systems(Startup, |mut w: Single<&mut Window, With<PrimaryWindow>>| {
        w.visible = false;
        w.resolution = bevy::window::WindowResolution::new(1280, 720).with_scale_factor_override(1.);
        w.present_mode = bevy::window::PresentMode::AutoNoVsync;
    })
    .add_systems(Update, open)
    .add_systems(PostUpdate, (tidy, film).chain().after(super::tick).before(bevy::transform::TransformSystems::Propagate)
        .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
}
pub(super) fn warm(world: &World) -> bool {
    world.get_resource::<LifeProof>().is_some_and(|p| p.warm)
}
fn open(world: &mut World) {
    let ready = !world.contains_resource::<NativeSessionPlay>()
        && world.get_resource::<FieldState>().is_some_and(|s| !s.is_hidden())
        && world.get_resource::<ForestBookAccess>().is_some_and(|a| !a.busy && a.fresh_solo.ready());
    let mut proof = world.resource_mut::<LifeProof>();
    proof.frame += 1;
    if ready && proof.frame > 60 && !proof.asked {
        proof.asked = true;
        println!("E339_PROOF start solo frame={}", proof.frame);
        world.write_message(FieldIntent::StartSolo);
    }
    let proof = world.resource::<LifeProof>();
    if proof.frame > 9000 {
        println!("E339_PROOF timeout");
        world.write_message(AppExit::error());
    }
}
fn tidy(world: &mut World) {
    if world.get_resource::<FieldState>().is_none_or(|s| !s.is_hidden()) {
        return;
    }
    let mut ui = world.query_filtered::<&mut Visibility, (With<Node>, Without<ChildOf>)>();
    for mut v in ui.iter_mut(world) {
        v.set_if_neq(Visibility::Hidden);
    }
    if warm(world) {
        let mut snow = world.query::<(&SceneContactTag, &mut Visibility)>();
        for (tag, mut v) in snow.iter_mut(world) {
            if matches!(tag, SceneContactTag::SnowSurface(_) | SceneContactTag::ShaderVertexAlpha(_)) {
                v.set_if_neq(Visibility::Hidden);
            }
        }
    }
}
fn film(world: &mut World) {
    if !world.contains_resource::<NativeSessionPlay>() || !world.contains_resource::<Pilot>() {
        return;
    }
    if world.resource::<NativeSessionPlay>().fatal_visual {
        println!("E339_PROOF fatal {}", world.resource::<NativeSessionPlay>().status);
        world.write_message(AppExit::error());
        return;
    }
    world.resource_scope(|world, mut proof: Mut<LifeProof>| {
        world.resource_scope(|world, mut life: Mut<NativeLife>| {
            let ms = proof.clock.elapsed().as_secs_f32() * 1000.;
            proof.clock = std::time::Instant::now();
            if proof.frame % 150 == 0 {
                let of = |f: fn(&Phase) -> bool| life.places.keys().filter(|id| f(&life.cycle.phase(**id))).count();
                println!("E339_PROOF frame={} places={} thawed={} loading={} ready={} present={} ms={ms:.1}", proof.frame, life.places.len(),
                    life.thawed.values().filter(|t| **t).count(), of(|p| matches!(p, Phase::Loading)), of(|p| matches!(p, Phase::Ready { .. })),
                    life.scenes.values().filter(|s| s.shown).count());
            }
            if proof.shots.is_empty() {
                let waiting = life.scenes.values().any(|s| !s.shown);
                proof.settled = if life.scenes.values().any(|s| s.shown) && !waiting { proof.settled + 1. } else { proof.settled + 0.1 };
                if proof.settled < 150. {
                    return;
                }
                let mut seen = BTreeSet::new();
                for (id, s) in life.scenes.iter().filter(|(_, s)| s.shown) {
                    let kind = format!("{:?}", s.place.role);
                    if seen.insert(kind.split([' ', '{']).next().unwrap().to_owned() + if s.place.role.is_wild() { &kind } else { "" }) {
                        proof.shots.push(*id);
                    }
                }
                println!("E339_PROOF shots={} of {} places", proof.shots.len(), life.places.len());
                if proof.shots.is_empty() {
                    world.write_message(AppExit::error());
                }
                return;
            }
            let (at, into) = (proof.at, proof.into);
            proof.into += 1;
            let Some(id) = proof.shots.get(at).copied() else {
                // Same view of the village square, life drawn and not drawn.
                let hide = into / 60 % 2 == 1;
                if into % 60 > 15 {
                    proof.cost[usize::from(hide)].push(ms);
                }
                for s in life.scenes.values_mut() {
                    s.shown = !hide;
                }
                if let Some(s) = life.scenes.values().find(|s| s.place.role == Role::Fire) {
                    look(world, &s.place.frame, 11., 0.5, 3.2, 1.);
                }
                if into > COST {
                    let mid = |v: &mut Vec<f32>| { v.sort_by(f32::total_cmp); (v[v.len() / 2], v[v.len() * 95 / 100]) };
                    let [mut a, mut b] = std::mem::take(&mut proof.cost);
                    println!("E339_PROOF frame_ms with_life median/p95={:.2?} without={:.2?}", mid(&mut a), mid(&mut b));
                    println!("E339_PROOF done");
                    world.write_message(AppExit::Success);
                }
                return;
            };
            if let Some(s) = life.scenes.get(&id) {
                let f = s.animal.as_ref().and_then(|(a, _)| Frame::looking(a.foot, a.foot, a.heading)).unwrap_or(s.parts.first().map_or(s.place.frame, |p| s.stand(p, s.clock + s.offset())));
                let (far, around, high, aim) = match s.place.role {
                    Role::Woodyard => (3.6, 2.5, 1.7, 0.8),
                    Role::Bench => (2.8, 0.45, 1.4, 0.75),
                    Role::Talk { .. } => (3.0, 0.5, 1.6, 0.95),
                    Role::Fire => (3.4, 0.6, 1.5, 0.35),
                    Role::Cook => (1.5, 1.9, 1.75, 1.15),
                    Role::RoofCat { .. } => (1.7, 0.8, 0.7, 0.12),
                    Role::Bird { .. } => (0.9, 0.9, 0.3, 0.07),
                    Role::Dog => (1.8, 0.7, 0.8, 0.2),
                    Role::ShoreAngler => (3.6, 2.2, 1.7, 0.9),
                    Role::BoatAngler => (4.6, 0.9, 1.7, 0.6),
                    Role::Wild(_) => (2.6, 0.9, 0.8, 0.35),
                };
                look(world, &f, far, around, high, aim);
                if [24, 48, 72].contains(&into) {
                    let kind: String = format!("{:?}", s.place.role).chars().filter(char::is_ascii_alphanumeric).collect();
                    let path = proof.out.join(format!("{at:02}-{kind}-{}.png", into / 24));
                    world.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
                }
            }
            if proof.into >= SHOT {
                proof.into = 0;
                proof.at += 1;
            }
        });
    });
}
/// Camera on a circle around a frame, angle measured from its front.
fn look(world: &mut World, f: &Frame, far: f64, around: f64, high: f64, aim: f64) {
    let chart = world.resource::<Pilot>().frame;
    let eye = f.point(DVec3::new(around.sin() * far, high, -around.cos() * far));
    let p = |b: DVec3| chart.body_to_local(b).as_vec3();
    let pose = Transform::from_translation(p(eye)).looking_at(p(f.point(DVec3::Y * aim)), chart.vector_to_local(f.up).as_vec3());
    let mut q = world.query_filtered::<&mut Transform, With<GlobalCamera>>();
    if let Ok(mut t) = q.single_mut(world) {
        *t = pose;
    }
}
