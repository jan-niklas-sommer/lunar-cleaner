//! Local, visual-only Claude atlas integration for the isolated game sandbox.
//! All positions and triggers come from existing gameplay presentation or
//! confirmed world hits. The old effects remain the fallback; no state writes.
use crate::{
    balancing::Balancing,
    heat_tools::{Flame, rendered_flame_active},
    models::early::{ToolMount, model_spec},
    planet::{grid::PlanetGrid, ice::IceWorld, surface_query::outer_radius_world},
    preferences::Preferences,
    projectiles::{Projectile, Projectiles},
    session::{GameState, Players, SimSet, SnapshotEpoch, TickHits, types::*},
    tools::use_tool::ToolFrame,
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    math::DVec3,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    transform::TransformSystems,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
struct Manifest {
    blaetter: BTreeMap<String, Sheet>,
}
#[derive(Deserialize)]
struct Sheet {
    datei: String,
    breite: u32,
    hoehe: u32,
    spalten: u32,
    zeilen: u32,
    kachel_px: u32,
    bilder: usize,
    fps: f32,
    drehpunkt: [f32; 2],
    mischmodus: String,
    groesse_m: f32,
}
struct Atlas {
    sheet: Sheet,
    image: Handle<Image>,
    material: Handle<StandardMaterial>,
    frames: Vec<Handle<Mesh>>,
}
impl Atlas {
    fn ready(&self, images: &Assets<Image>) -> bool {
        images.get(&self.image).is_some()
    }
    fn frame(&self, age: f32, wrap: bool, reduced: bool) -> Handle<Mesh> {
        let step = if reduced {
            0
        } else {
            (age.max(0.) * self.sheet.fps) as usize
        };
        let at = if wrap {
            step % self.frames.len()
        } else {
            step.min(self.frames.len() - 1)
        };
        self.frames[at].clone()
    }
    fn duration(&self) -> f32 {
        self.sheet.bilder as f32 / self.sheet.fps.max(1.)
    }
}
#[derive(Resource, Default)]
struct FxBank(BTreeMap<String, Atlas>);
impl FxBank {
    fn ready(&self, images: &Assets<Image>, name: &str) -> Option<&Atlas> {
        self.0.get(name).filter(|a| a.ready(images))
    }
}

pub(crate) struct CozyToolFxPlugin;
impl Plugin for CozyToolFxPlugin {
    fn build(&self, app: &mut App) {
        if !crate::test_world::sandbox_enabled() {
            return;
        }
        app.init_resource::<FxBank>()
            .add_systems(Startup, prepare)
            .add_systems(
                FixedUpdate,
                capture_impacts
                    .in_set(SimSet::Output)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                PostUpdate,
                (draw_flight, draw_flames, animate_bursts)
                    .chain()
                    .after(ToolFrame::View)
                    .before(TransformSystems::Propagate)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}
fn prepare(
    mut bank: ResMut<FxBank>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let manifest: Manifest =
        match serde_json::from_str(include_str!("../assets/claude_fx/atlas.json")) {
            Ok(m) => m,
            Err(e) => {
                warn!("Cozy atlas manifest invalid; existing effects retained: {e}");
                return;
            }
        };
    for (name, sheet) in manifest.blaetter {
        if sheet.bilder == 0
            || sheet.spalten == 0
            || sheet.zeilen == 0
            || sheet.bilder > (sheet.spalten * sheet.zeilen) as usize
            || sheet.breite != sheet.spalten * sheet.kachel_px
            || sheet.hoehe != sheet.zeilen * sheet.kachel_px
            || sheet.groesse_m <= 0.
            || !sheet.groesse_m.is_finite()
        {
            continue;
        }
        let image: Handle<Image> = server.load(format!("claude_fx/{}", sheet.datei));
        let material = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(image.clone()),
            unlit: true,
            alpha_mode: if sheet.mischmodus == "Add" {
                AlphaMode::Add
            } else {
                AlphaMode::Blend
            },
            cull_mode: None,
            ..default()
        });
        let frames = (0..sheet.bilder)
            .map(|i| meshes.add(frame_quad(&sheet, i)))
            .collect();
        bank.0.insert(
            name,
            Atlas {
                sheet,
                image,
                material,
                frames,
            },
        );
    }
    info!(
        "COZY_TOOL_FX: registered {} authored atlas sheets",
        bank.0.len()
    );
}
fn frame_quad(s: &Sheet, i: usize) -> Mesh {
    let col = i as u32 % s.spalten;
    let row = i as u32 / s.spalten;
    // Half-texel inset in a tile's authored transparent guard area.
    let u0 = (col as f32 * s.kachel_px as f32 + 0.5) / s.breite as f32;
    let u1 = ((col + 1) as f32 * s.kachel_px as f32 - 0.5) / s.breite as f32;
    let v0 = (row as f32 * s.kachel_px as f32 + 0.5) / s.hoehe as f32;
    let v1 = ((row + 1) as f32 * s.kachel_px as f32 - 0.5) / s.hoehe as f32;
    let [px, py] = s.drehpunkt;
    let (x0, x1, y0, y1) = (-px, 1. - px, py - 1., py);
    let mut m = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    m.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[x0, y0, 0.], [x1, y0, 0.], [x1, y1, 0.], [x0, y1, 0.]],
    );
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 4]);
    m.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
    );
    m.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    m
}

#[derive(Clone, Copy)]
enum Facing {
    Camera,
    Ground,
    AlongX(DVec3),
    AlongY(DVec3),
}
fn orient(facing: Facing, p: DVec3, camera: &Transform, origin: &WorldOrigin) -> Quat {
    let eye = origin.absolute(camera.translation);
    let toward = (eye - p).as_vec3().normalize_or(camera.rotation * Vec3::Z);
    let cx = camera.rotation * Vec3::X;
    let cy = camera.rotation * Vec3::Y;
    let plane = |axis: Vec3, normal: Vec3, fallback: Vec3| {
        (axis - normal * normal.dot(axis)).normalize_or(fallback)
    };
    let (right, up, normal) = match facing {
        Facing::Camera => {
            let x = plane(cx, toward, toward.any_orthonormal_vector());
            (x, toward.cross(x), toward)
        }
        Facing::Ground => {
            let n = p.normalize_or(DVec3::Y).as_vec3();
            let x = plane(cx, n, n.any_orthonormal_vector());
            (x, n.cross(x), n)
        }
        Facing::AlongX(v) => {
            let x = plane(
                v.as_vec3(),
                toward,
                plane(cx, toward, toward.any_orthonormal_vector()),
            );
            (x, toward.cross(x), toward)
        }
        Facing::AlongY(v) => {
            let y = plane(
                v.as_vec3(),
                toward,
                plane(cy, toward, toward.any_orthonormal_vector()),
            );
            (y.cross(toward), y, toward)
        }
    };
    Quat::from_mat3(&Mat3::from_cols(right, up, normal))
}
fn placement(
    p: DVec3,
    size: f32,
    facing: Facing,
    camera: &Transform,
    origin: &WorldOrigin,
) -> Transform {
    Transform::from_translation(render_translation(p, origin.0))
        .with_rotation(orient(facing, p, camera, origin))
        .with_scale(Vec3::splat(size))
}
fn outlet(
    mount: &ToolMount,
    pos: &AbsolutePosition,
    transform: &Transform,
    index: usize,
) -> Option<DVec3> {
    let local = model_spec(&mount.key)?
        .outlets
        .get(index)
        .copied()
        .flatten()?;
    Some(pos.0 + (transform.rotation * (local * transform.scale)).as_dvec3())
}
fn family(key: &str) -> Option<&'static str> {
    match key {
        "lava" => Some("lava"),
        "plasma" => Some("plasma"),
        "plasmaball" => Some("plasmaball"),
        _ => None,
    }
}
fn flame_style(key: &str) -> Option<(&'static str, f32, bool)> {
    match key {
        "feuerstock" | "feuerzeug" | "sturmfeuerzeug" => Some(("flamme_feuer", 0.28, true)),
        "bunsenbrenner" | "unkrautbrenner" | "doppel_unkrautbrenner" => {
            Some(("flamme_gas", 1.0, false))
        }
        "flammenwerfer" | "grosser_flammenwerfer" => Some(("flamme_feuer", 1.0, false)),
        _ => None,
    }
}

#[derive(Component)]
struct FlightVisual(u32);
#[derive(Default)]
struct FlightSeen {
    epoch: Option<u64>,
    ids: BTreeSet<u32>,
}
#[derive(Component)]
struct FlameVisual {
    player: PlayerId,
    nozzle: usize,
    sheet: &'static str,
}
#[derive(Component)]
struct Burst {
    sheet: String,
    pos: DVec3,
    facing: Facing,
    age: f32,
    scale: f32,
    epoch: u64,
}
fn burst(
    commands: &mut Commands,
    name: String,
    a: &Atlas,
    p: DVec3,
    facing: Facing,
    scale: f32,
    epoch: u64,
) {
    commands.spawn((
        Name::new(format!("Cozy FX {name}")),
        Burst {
            sheet: name,
            pos: p,
            facing,
            age: 0.,
            scale,
            epoch,
        },
        Mesh3d(a.frames[0].clone()),
        MeshMaterial3d(a.material.clone()),
        AbsolutePosition(p),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        DespawnOnExit(GameState::Playing),
    ));
}
fn draw_flight(
    mut commands: Commands,
    projectiles: Res<Projectiles>,
    bank: Res<FxBank>,
    images: Res<Assets<Image>>,
    time: Res<Time>,
    origin: Res<WorldOrigin>,
    epoch: Res<SnapshotEpoch>,
    preferences: Option<Res<Preferences>>,
    cameras: Query<&Transform, (With<MainCamera>, Without<FlightVisual>)>,
    mounts: Query<(&ToolMount, &AbsolutePosition, &Transform), Without<FlightVisual>>,
    mut old: Query<
        (&Name, &AbsolutePosition, &mut Visibility),
        (
            Without<FlightVisual>,
            Without<MainCamera>,
            Without<ToolMount>,
        ),
    >,
    mut own: Query<(
        Entity,
        &FlightVisual,
        &mut AbsolutePosition,
        &mut Transform,
        &mut Mesh3d,
        &mut Visibility,
    )>,
    mut seen: Local<FlightSeen>,
) {
    let Ok(camera) = cameras.single() else {
        return;
    };
    let reduced = preferences.as_ref().is_some_and(|p| p.reduced_motion);
    if seen.epoch != Some(epoch.0) {
        for (e, _, _, _, _, _) in &mut own {
            commands.entity(e).despawn();
        }
        seen.epoch = Some(epoch.0);
        seen.ids = projectiles.flying.iter().map(|p| p.id).collect();
        return;
    }
    let current: BTreeSet<u32> = projectiles.flying.iter().map(|p| p.id).collect();
    let mut retained = BTreeSet::new();
    let mut target = |p: &Projectile, atlas: &Atlas| -> (DVec3, Visibility) {
        // Re-use the original representation's world position when it is visible.
        // Only suppress a matched sphere once the atlas is actually loaded.
        // Near-camera safety remains identical to the existing renderer.
        let eye = origin.absolute(camera.translation);
        if p.pos.distance(eye) <= 1.0 + 0.4 * atlas.sheet.groesse_m as f64 {
            return (p.pos, Visibility::Hidden);
        }
        let mut closest = None;
        let mut dist = 6.0;
        for (index, (name, pos, visibility)) in old.iter_mut().enumerate() {
            if name.as_str() != "Geschoss" || *visibility == Visibility::Hidden {
                continue;
            }
            let d = p.pos.distance(pos.0);
            if d < dist {
                dist = d;
                closest = Some(index);
            }
        }
        if let Some(index) = closest {
            if let Some((_, pos, mut visible)) = old.iter_mut().nth(index) {
                *visible = Visibility::Hidden;
                return (pos.0, Visibility::Inherited);
            }
        }
        // No visible match means original culling/prediction took precedence;
        // do not show the atlas through an unconfirmed terrain surface.
        (p.pos, Visibility::Hidden)
    };
    for (e, v, mut p, mut t, mut mesh, mut visible) in &mut own {
        let Some(projectile) = projectiles.flying.iter().find(|p| p.id == v.0) else {
            commands.entity(e).despawn();
            continue;
        };
        let Some(key) = family(&projectile.key) else {
            commands.entity(e).despawn();
            continue;
        };
        let Some(atlas) = bank.ready(&images, &format!("projektil_{key}")) else {
            commands.entity(e).despawn();
            continue;
        };
        retained.insert(v.0);
        let (pos, vis) = target(projectile, atlas);
        p.0 = pos;
        *t = placement(
            pos,
            atlas.sheet.groesse_m,
            Facing::AlongX(projectile.velocity),
            camera,
            &origin,
        );
        *mesh = Mesh3d(atlas.frame(time.elapsed_secs() + v.0 as f32 * 0.13, true, reduced));
        *visible = vis;
    }
    for projectile in &projectiles.flying {
        let Some(key) = family(&projectile.key) else {
            continue;
        };
        if !retained.contains(&projectile.id) {
            if let Some(atlas) = bank.ready(&images, &format!("projektil_{key}")) {
                let (p, v) = target(projectile, atlas);
                commands.spawn((
                    Name::new("Cozy atlas projectile"),
                    FlightVisual(projectile.id),
                    Mesh3d(atlas.frames[0].clone()),
                    MeshMaterial3d(atlas.material.clone()),
                    AbsolutePosition(p),
                    placement(
                        p,
                        atlas.sheet.groesse_m,
                        Facing::AlongX(projectile.velocity),
                        camera,
                        &origin,
                    ),
                    v,
                    NotShadowCaster,
                    DespawnOnExit(GameState::Playing),
                ));
            }
        }
        if !seen.ids.contains(&projectile.id) && !reduced {
            let name = format!("muendung_{key}");
            if let Some(atlas) = bank.ready(&images, &name) {
                if let Some((m, p, t)) =
                    mounts.iter().find(|(m, _, _)| m.player == projectile.owner)
                {
                    if let Some(p) = outlet(m, p, t, 0) {
                        burst(
                            &mut commands,
                            name,
                            atlas,
                            p,
                            Facing::AlongX(projectile.velocity),
                            1.,
                            epoch.0,
                        );
                    }
                }
            }
        }
    }
    seen.ids = current;
}
fn draw_flames(
    mut commands: Commands,
    bank: Res<FxBank>,
    images: Res<Assets<Image>>,
    players: Res<Players>,
    time: Res<Time>,
    origin: Res<WorldOrigin>,
    epoch: Res<SnapshotEpoch>,
    preferences: Option<Res<Preferences>>,
    cameras: Query<&Transform, (With<MainCamera>, Without<FlameVisual>)>,
    mounts: Query<(&ToolMount, &AbsolutePosition, &Transform), Without<FlameVisual>>,
    flames: Query<(&Flame, &Visibility)>,
    mut own: Query<
        (
            Entity,
            &FlameVisual,
            &mut AbsolutePosition,
            &mut Transform,
            &mut Mesh3d,
            &mut Visibility,
        ),
        Without<Flame>,
    >,
) {
    let Ok(camera) = cameras.single() else {
        return;
    };
    let reduced = preferences.as_ref().is_some_and(|p| p.reduced_motion);
    let mut live = BTreeSet::new();
    // Existing Flame visibility is the actual world-aware confirmed footprint,
    // not merely mouse state; we detail the nozzle and leave its wide footprint.
    let active = |id: PlayerId| {
        rendered_flame_active(&flames, id)
            && players
                .get(id)
                .is_some_and(|p| p.connected && p.vehicle.is_none())
    };
    for (m, pos, t) in &mounts {
        if !active(m.player) {
            continue;
        }
        let Some((name, factor, is_lighter)) = flame_style(&m.key) else {
            continue;
        };
        let Some(atlas) = bank.ready(&images, name) else {
            continue;
        };
        for nozzle in 0..2 {
            let Some(p) = outlet(m, pos, t, nozzle) else {
                continue;
            };
            let direction =
                (t.rotation * if is_lighter { Vec3::Y } else { Vec3::NEG_Z }).as_dvec3();
            let size = atlas.sheet.groesse_m * factor;
            live.insert((m.player, nozzle, name));
            let transform = placement(p, size, Facing::AlongY(direction), camera, &origin);
            if let Some((_, _, mut a, mut tr, mut mesh, mut visible)) =
                own.iter_mut().find(|(_, v, _, _, _, _)| {
                    v.player == m.player && v.nozzle == nozzle && v.sheet == name
                })
            {
                a.0 = p;
                *tr = transform;
                *mesh =
                    Mesh3d(atlas.frame(time.elapsed_secs() + nozzle as f32 * 0.2, true, reduced));
                *visible = Visibility::Inherited;
            } else {
                commands.spawn((
                    Name::new("Cozy atlas flame"),
                    FlameVisual {
                        player: m.player,
                        nozzle,
                        sheet: name,
                    },
                    Mesh3d(atlas.frames[0].clone()),
                    MeshMaterial3d(atlas.material.clone()),
                    AbsolutePosition(p),
                    transform,
                    Visibility::Inherited,
                    NotShadowCaster,
                    DespawnOnExit(GameState::Playing),
                ));
                if name == "flamme_feuer" && !is_lighter && !reduced {
                    if let Some(a) = bank.ready(&images, "muendung_feuer") {
                        burst(
                            &mut commands,
                            "muendung_feuer".into(),
                            a,
                            p,
                            Facing::AlongX(direction),
                            1.,
                            epoch.0,
                        );
                    }
                }
            }
        }
    }
    for (e, v, _, _, _, _) in &mut own {
        if !live.contains(&(v.player, v.nozzle, v.sheet)) {
            commands.entity(e).despawn();
        }
    }
}
fn capture_impacts(
    mut commands: Commands,
    hits: Res<TickHits>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    bank: Res<FxBank>,
    images: Res<Assets<Image>>,
    epoch: Res<SnapshotEpoch>,
    preferences: Option<Res<Preferences>>,
    mut previous: Local<Option<u64>>,
) {
    if *previous != Some(epoch.0) {
        *previous = Some(epoch.0);
        return;
    }
    let reduced = preferences.as_ref().is_some_and(|p| p.reduced_motion);
    for hit in hits.0.iter().take(32) {
        let (Cause::Player(_), HitShape::Disc { center, radius_m }) = (hit.cause, hit.shape) else {
            continue;
        };
        if hit.max_area_m2.is_some() {
            continue;
        }
        let Some((key, _)) = values.projektile.iter().find(|(_, v)| {
            ((v.flaeche_m2 / std::f64::consts::PI).sqrt() - radius_m).abs() < 1e-6 * radius_m
        }) else {
            continue;
        };
        let Some(key) = family(key) else {
            continue;
        };
        let Some(radius) = outer_radius_world(&grid, ice.as_deref(), center) else {
            continue;
        };
        let dir = center.normalize_or(DVec3::Y);
        let ground = dir * (radius + 0.18);
        let name = format!("einschlag_{key}");
        if let Some(a) = bank.ready(&images, &name) {
            burst(
                &mut commands,
                name,
                a,
                ground + dir * 0.43,
                Facing::Camera,
                1.,
                epoch.0,
            );
        }
        let name = format!("bodenring_{key}");
        if let Some(a) = bank.ready(&images, &name) {
            burst(&mut commands, name, a, ground, Facing::Ground, 1., epoch.0);
        }
        if !reduced {
            if let Some(a) = bank.ready(&images, "dampf") {
                burst(
                    &mut commands,
                    "dampf".into(),
                    a,
                    ground,
                    Facing::AlongY(dir),
                    1.,
                    epoch.0,
                );
            }
        }
    }
}
fn animate_bursts(
    mut commands: Commands,
    bank: Res<FxBank>,
    images: Res<Assets<Image>>,
    time: Res<Time>,
    origin: Res<WorldOrigin>,
    epoch: Res<SnapshotEpoch>,
    preferences: Option<Res<Preferences>>,
    cameras: Query<&Transform, (With<MainCamera>, Without<Burst>)>,
    mut bursts: Query<(
        Entity,
        &mut Burst,
        &mut Transform,
        &mut Mesh3d,
        &mut Visibility,
    )>,
) {
    let Ok(camera) = cameras.single() else {
        return;
    };
    let reduced = preferences.as_ref().is_some_and(|p| p.reduced_motion);
    for (e, mut b, mut t, mut mesh, mut visible) in &mut bursts {
        let Some(a) = bank.ready(&images, &b.sheet) else {
            commands.entity(e).despawn();
            continue;
        };
        b.age += time.delta_secs().min(0.1);
        if b.epoch != epoch.0 || b.age >= a.duration() {
            commands.entity(e).despawn();
            continue;
        }
        *t = placement(
            b.pos,
            a.sheet.groesse_m * b.scale,
            b.facing,
            camera,
            &origin,
        );
        *mesh = Mesh3d(a.frame(b.age, false, reduced));
        *visible = Visibility::Inherited;
    }
}
