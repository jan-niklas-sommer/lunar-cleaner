//! Opt-in camera tracks for native material checks. World positions are in metres.
//! A route never opens or writes a save. Only the isolated proof patch is heated.
use super::*;
use bevy::diagnostic::DiagnosticsStore;
use std::time::Instant;

#[path = "../studio/metrics/render_timer.rs"]
mod timer;

pub struct Review;
#[derive(Resource)]
struct Route {
    shots: Vec<Shot>,
    wait: usize,
    pixel_probe: bool,
    hidden_scene: Option<Entity>,
    index: usize,
    frame: usize,
    start: Instant,
    last_gpu: Option<bevy::platform::time::Instant>,
}
struct Shot {
    name: String,
    eye: Vec3,
    target: Vec3,
    travel: Vec2,
    frames: usize,
    amber: bool,
    witness: Option<(String, usize)>,
}
impl Plugin for Review {
    fn build(&self, app: &mut App) {
        let Some(file) = std::env::var_os("FOREST_REVIEW_ROUTE") else {
            return;
        };
        let shots = std::fs::read_to_string(file)
            .expect("material review route")
            .lines()
            .filter(|s| !s.starts_with('#') && !s.trim().is_empty())
            .map(|s| {
                let mut fields = s.split_whitespace();
                let name = fields.next().unwrap();
                assert!(name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
                let frames = fields.next().unwrap().parse::<usize>().unwrap();
                assert!(frames > 0);
                let amber = match fields.next() {
                    Some("warm") => true,
                    Some("day") => false,
                    _ => panic!("expected day or warm for {name}"),
                };
                let witness = if name.starts_with("family-") {
                    let stem = fields.next().expect("nature family").to_owned();
                    let lod = fields.next().expect("nature LOD").parse::<usize>().unwrap();
                    assert!(lod <= 2);
                    Some((stem, lod))
                } else {
                    None
                };
                let v = fields
                    .map(|x| x.parse::<f32>().unwrap())
                    .collect::<Vec<_>>();
                assert_eq!(v.len(), 8);
                Shot {
                    name: name.into(),
                    eye: Vec3::from_slice(&v),
                    target: Vec3::from_slice(&v[3..]),
                    travel: Vec2::new(v[6], v[7]),
                    frames,
                    amber,
                    witness,
                }
            })
            .collect();
        app.insert_resource(Route {
            shots,
            wait: 0,
            pixel_probe: std::env::var_os("FOREST_NATURE_PIXELS").is_some(),
            hidden_scene: None,
            index: 0,
            frame: 0,
            start: Instant::now(),
            last_gpu: None,
        })
        .add_plugins(timer::MetricsGpuTimer)
        .add_systems(First, |mut route: ResMut<Route>| {
            route.start = Instant::now()
        })
        .add_systems(Last, track);
    }
}
fn track(
    mut commands: Commands,
    mut route: ResMut<Route>,
    proof: Res<Proof>,
    mut patch: ResMut<Patch>,
    mut camera: Single<&mut Transform, With<Player>>,
    mut light: Single<&mut DirectionalLight>,
    roots: Query<(&Name, &GlobalTransform)>,
    nature: NatureView,
    diagnostics: Res<DiagnosticsStore>,
    images: Res<Assets<Image>>,
    server: Res<AssetServer>,
    time: Res<Time<Real>>,
    mut exit: MessageWriter<AppExit>,
) {
    let dir = proof.directory.as_ref().unwrap();
    let route = &mut *route;
    let Some(shot) = route.shots.get(route.index) else {
        route.frame += 1;
        if route.frame == 16 {
            exit.write(AppExit::Success);
        }
        return;
    };
    if route.frame == 0 {
        if route.index == 0 {
            if std::env::var_os("FOREST_MATERIAL_AUDIT").is_some() {
                nature.sites();
            }
            for (name, t) in &roots {
                if name.contains("coastal_reed")
                    || name.contains("marsh_plant")
                    || name.contains("moss_patch")
                    || name.contains("steg")
                    || name.contains("approach step")
                    || name.contains("foundation support")
                    || name.starts_with("Woodland ") && t.translation().xz().length() < 38.
                {
                    println!("ANCHOR {name} {:?} {:?}", t.translation(), t.forward());
                }
            }
        }
        patch.begin_heat_batch();
        patch.heat(shot.target.xz(), 8., 255);
        light.color = if shot.amber {
            Color::srgb(1., 0.67, 0.41)
        } else {
            Color::srgb(1., 0.94, 0.84)
        };
    }
    let warmup = if route.index == 0 { 80 } else { 24 };
    let frame = route.frame.saturating_sub(warmup);
    let offset = shot.travel * (frame as f32 / shot.frames.saturating_sub(1).max(1) as f32).min(1.);
    let point = |p: Vec3| {
        let v = p.xz() + offset;
        Vec3::new(
            v.x,
            p.y + patch
                .water_height(v.x, v.y)
                .unwrap_or_else(|| patch.height(v.x, v.y)),
            v.y,
        )
    };
    // At a shallow bank the water can be above the whole plant. Keep the
    // camera above water, but measure the aim height from the actual root.
    let target = if let Some((stem, _)) = &shot.witness {
        let (_, _, root) = nature.site(stem, shot.target.xz());
        root.translation() + Vec3::Y * shot.target.y
    } else {
        point(shot.target)
    };
    **camera = Transform::from_translation(point(shot.eye)).looking_at(target, Vec3::Y);
    if route.frame == warmup && shot.witness.is_some() {
        let Some((entity, line)) = nature.witness(shot, &server) else {
            route.wait += 1;
            assert!(
                route.wait < 240,
                "no complete camera witness for {}",
                shot.name
            );
            return;
        };
        if route.pixel_probe {
            assert_eq!(
                shot.frames, 1,
                "plant comparisons require a stationary shot"
            );
            route.hidden_scene = Some(entity);
        }
        println!("{line}");
        route.wait = 0;
    }
    if route.frame == warmup && route.index + 1 == route.shots.len() {
        for (id, img) in images.iter() {
            let d = &img.texture_descriptor;
            if let Some(path) = server.get_path(id) {
                if path.to_string().contains("forest/claude/") {
                    println!(
                        "MAP {path} {:?} {} {}",
                        d.format, d.size.width, d.mip_level_count
                    );
                }
            }
        }
    }
    // An opt-in three-frame comparison distinguishes a frustum candidate
    // from a plant behind an opaque wall. Keep the camera and the selection
    // fixed. Only the diagnostic middle image hides the loaded scene, after
    // the first frame's culling pass. Allow visibility to propagate each way.
    if route.frame >= warmup && shot.witness.is_some() && route.pixel_probe {
        let scene = route.hidden_scene.expect("missing plant in pixel probe");
        let suffix = match frame {
            0 => {
                commands.entity(scene).insert(Visibility::Hidden);
                Some("000")
            }
            2 => {
                commands.entity(scene).insert(Visibility::Inherited);
                Some("omitted")
            }
            4 => {
                let (restored, _) = nature.witness(shot, &server).expect("plant did not return");
                assert_eq!(scene, restored);
                route.hidden_scene = None;
                Some("restored")
            }
            _ => None,
        };
        if let Some(suffix) = suffix {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(
                    dir.join(format!("{}-{suffix}.png", shot.name)),
                ));
        }
        if frame < 4 {
            route.frame += 1;
            return;
        }
        route.frame = warmup;
    } else if route.frame >= warmup {
        if shot.name.starts_with("bench") {
            let gpu = diagnostics
                .iter()
                .find(|d| d.path().as_str() == "render/e172_render_graph/elapsed_gpu")
                .and_then(|d| d.measurement())
                .filter(|m| Some(m.time) != route.last_gpu)
                .map(|m| {
                    route.last_gpu = Some(m.time);
                    m.value
                });
            println!(
                "SAMPLE {} {frame} {:.4} {:.4} {:.4}",
                shot.name,
                time.delta_secs_f64() * 1000.,
                route.start.elapsed().as_secs_f64() * 1000.,
                gpu.unwrap_or(-1.)
            );
        } else {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(
                    dir.join(format!("{}-{frame:03}.png", shot.name)),
                ));
        }
    }
    route.frame += 1;
    if route.frame == warmup + shot.frames {
        route.frame = 0;
        route.index += 1;
    }
}

// Attach an optional witness to a normal review shot. The plant and its level
// must come from the production distance selector, never a proof-side override.
#[derive(bevy::ecs::system::SystemParam)]
struct NatureView<'w, 's> {
    sites: Query<
        'w,
        's,
        (
            Entity,
            &'static preview_layout::nature_lod::NaturePlant,
            &'static GlobalTransform,
        ),
    >,
    children: Query<'w, 's, &'static Children>,
    camera: Single<'w, 's, &'static bevy::camera::visibility::VisibleEntities, With<Player>>,
    meshes: Query<'w, 's, &'static Mesh3d>,
}

impl NatureView<'_, '_> {
    fn sites(&self) {
        for (_, plant, at) in &self.sites {
            let p = at.translation();
            println!(
                "NATURE_SITE {} {} {} {} {} {}",
                plant.stem,
                plant.tree,
                p.x,
                p.y,
                p.z,
                at.scale().x
            );
        }
    }

    fn site(
        &self,
        stem: &str,
        target: Vec2,
    ) -> (
        Entity,
        &preview_layout::nature_lod::NaturePlant,
        &GlobalTransform,
    ) {
        let site = self
            .sites
            .iter()
            .filter(|(_, plant, _)| plant.stem == stem)
            .min_by(|a, b| {
                let d = |t: &GlobalTransform| t.translation().xz().distance_squared(target);
                d(a.2).total_cmp(&d(b.2))
            })
            .expect("missing nature family");
        assert!(
            site.2.translation().xz().distance(target) < 0.01,
            "moved nature site {stem}"
        );
        site
    }

    fn witness(&self, shot: &Shot, server: &AssetServer) -> Option<(Entity, String)> {
        let (stem, wanted) = shot.witness.as_ref()?;
        let (_, plant, _) = self.site(stem, shot.target.xz());
        if plant.active.0 != *wanted {
            return None;
        }
        let visible = self
            .camera
            .iter(std::any::TypeId::of::<Mesh3d>())
            .copied()
            .collect::<std::collections::HashSet<_>>();
        let mut all = 0;
        let mut seen = 0;
        let path = preview_layout::nature_lod::path(plant.stem, *wanted);
        for id in self.children.iter_descendants(plant.active.1) {
            if let Ok(mesh) = self.meshes.get(id)
                && let Some(src) = server.get_path(mesh.id())
                && src.path() == std::path::Path::new(&path)
            {
                all += 1;
                if visible.contains(&id) {
                    seen += 1;
                }
            }
        }
        (all > 0 && seen == all).then(|| {
            (
                plant.active.1,
                format!(
                    "NATURE_FRAME {} {path} total={all} candidates={seen}",
                    shot.name
                ),
            )
        })
    }
}
