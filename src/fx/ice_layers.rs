//! E110 volume-only short material fracture and vapour. Consumes the same
//! new confirmed receipt frame as material audio. No colliders, hit components,
//! heat, credit, or gameplay particle mass at any visual budget.
use crate::{
    audio::ice_layers::{ConfirmedLayerEvents, LayerContact, LayerSet},
    balancing::strata::MaterialId,
    planet::{coast::coastal_steam_eligible, grid::PlanetGrid, ice::IceWorld},
    preferences::Preferences,
    session::{GameState, SnapshotEpoch, types::Cause},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    asset::RenderAssetUsages, light::NotShadowCaster, math::DVec3, mesh::PrimitiveTopology,
    prelude::*,
};
use std::collections::BTreeMap;

const MAX_PARTICLES: usize = 160;
const MAX_GROUPS: usize = 8;
const VISIBLE_M: f64 = 100.;
const GROUP_INTERVAL_S: f64 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Style {
    color: Color,
    steam: f32,
    chips: u8,
    roughness: f32,
}
fn style(m: MaterialId) -> Style {
    let (rgb, steam, chips, roughness) = match m {
        MaterialId::Snow => ((202, 222, 231), 1., 0, 0.93),
        MaterialId::Ice => ((133, 193, 218), 0.84, 1, 0.48),
        MaterialId::Glacier => ((105, 158, 186), 0.66, 3, 0.55),
        MaterialId::Blue => ((76, 136, 188), 0.62, 2, 0.37),
        MaterialId::Black => ((65, 84, 108), 0.43, 2, 0.72),
        MaterialId::Crystal => ((163, 218, 230), 0.41, 2, 0.28),
        MaterialId::Ancient => ((120, 139, 145), 0.52, 2, 0.84),
        MaterialId::Alien => ((139, 151, 195), 0.45, 2, 0.38),
    };
    Style {
        color: Color::srgb_u8(rgb.0, rgb.1, rgb.2),
        steam,
        chips,
        roughness,
    }
}
#[derive(Resource)]
struct LayerAssets {
    vapour_mesh: Handle<Mesh>,
    shard_mesh: Handle<Mesh>,
    steam: Handle<StandardMaterial>,
    chips: [Handle<StandardMaterial>; 8],
}

#[derive(Clone, Copy, Debug)]
enum ParticleKind {
    Vapour,
    Chip,
}
#[derive(Component)]
struct LayerParticle {
    kind: ParticleKind,
    age: f32,
    life: f32,
    size: f32,
    velocity: DVec3,
    up: DVec3,
}

/// Thick, asymmetrical, angular splinter (not a box placeholder). Flat
/// authored faces reflect light coherently, no per-particle mesh creation.
fn shard() -> Mesh {
    let vertices = [
        Vec3::new(-0.49, -0.35, -0.24),
        Vec3::new(0.39, -0.38, -0.30),
        Vec3::new(0.19, -0.40, 0.33),
        Vec3::new(-0.21, -0.42, 0.41),
        Vec3::new(-0.29, 0.18, -0.13),
        Vec3::new(0.30, 0.57, -0.18),
        Vec3::new(0.12, 0.82, 0.08),
        Vec3::new(-0.18, 0.09, 0.31),
    ];
    let faces = [
        [0, 2, 1],
        [0, 3, 2],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
        [4, 5, 6],
        [4, 6, 7],
    ];
    let mut p = Vec::new();
    let mut n = Vec::new();
    let center = vertices.iter().copied().sum::<Vec3>() / vertices.len() as f32;
    for [a, b, c] in faces {
        let pa = vertices[a];
        let mut pb = vertices[b];
        let mut pc = vertices[c];
        if (pb - pa).cross(pc - pa).dot((pa + pb + pc) / 3. - center) < 0. {
            std::mem::swap(&mut pb, &mut pc);
        }
        let normal = (pb - pa).cross(pc - pa).normalize_or_zero();
        for v in [pa, pb, pc] {
            p.push(v.to_array());
            n.push(normal.to_array());
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
}
fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let steam = materials.add(StandardMaterial {
        base_color: Color::srgba(0.76, 0.88, 0.95, 0.13),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let chips = std::array::from_fn(|i| {
        let s = style(MaterialId::ALL[i]);
        materials.add(StandardMaterial {
            base_color: s.color,
            perceptual_roughness: s.roughness,
            metallic: 0.,
            reflectance: 0.43,
            ..default()
        })
    });
    commands.insert_resource(LayerAssets {
        vapour_mesh: meshes.add(Sphere::new(1.).mesh().uv(10, 6)),
        shard_mesh: meshes.add(shard()),
        steam,
        chips,
    });
}

#[derive(Default)]
struct FxCursor {
    epoch: Option<u64>,
    last: BTreeMap<(Cause, MaterialId), f64>,
}

fn strength(c: &LayerContact) -> f32 {
    // Artistic size from exactly-confirmed direct patch amount; values are
    // not mass, volumes, or new playable pieces.
    (c.patch_m3 / (c.patch_m3 + 0.006)).sqrt().clamp(0., 1.) as f32
}

fn spawn(
    mut commands: Commands,
    time: Res<Time<Real>>,
    events: Res<ConfirmedLayerEvents>,
    epoch: Res<SnapshotEpoch>,
    assets: Res<LayerAssets>,
    ice: Res<IceWorld>,
    grid: Res<PlanetGrid>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, With<MainCamera>>,
    prefs: Option<Res<Preferences>>,
    existing: Query<Entity, With<LayerParticle>>,
    mut cursor: Local<FxCursor>,
) {
    if cursor.epoch != Some(epoch.0) {
        for e in &existing {
            commands.entity(e).try_despawn();
        }
        *cursor = FxCursor {
            epoch: Some(epoch.0),
            ..default()
        };
        return;
    }
    let Some(seq) = events.seq else { return };
    let now = time.elapsed_secs_f64();
    cursor.last.retain(|_, at| now - *at < 1.);
    let Some(eye) = camera.iter().next().map(|t| origin.absolute(t.translation)) else {
        return;
    };
    let mut near = events
        .contacts
        .iter()
        .filter(|c| c.position.distance(eye) < VISIBLE_M)
        .collect::<Vec<_>>();
    near.sort_by(|a, b| {
        let priority = |c: &LayerContact| !matches!(c.cause, Cause::Player(_));
        priority(a)
            .cmp(&priority(b))
            .then(
                a.position
                    .distance_squared(eye)
                    .total_cmp(&b.position.distance_squared(eye)),
            )
            .then(a.material.cmp(&b.material))
    });
    let reduced = prefs.as_deref().is_some_and(|p| p.reduced_motion);
    let mut slots = MAX_PARTICLES.saturating_sub(existing.iter().count());
    let mut groups = 0;
    for c in near {
        if slots == 0 || groups >= MAX_GROUPS {
            break;
        }
        let key = (c.cause, c.material);
        if cursor
            .last
            .get(&key)
            .is_some_and(|t| now - *t < GROUP_INTERVAL_S)
        {
            continue;
        }
        cursor.last.insert(key, now);
        groups += 1;
        let s = style(c.material);
        let v = strength(c);
        let up = c.position.normalize_or(DVec3::Y);
        let tangent = up.any_orthonormal_vector();
        // Float above actual post-melt point; no horizontal disc crossing
        // stepped ice walls, no permanent decals or additional geometry layer.
        let at = c.position + up * 0.02;
        let vapour_size = (0.045 + 0.13 * v) * s.steam;
        // E108 owns near-shore steam when its exact shared eligibility
        // predicate accepts the confirmed contact. Keep material chips, but
        // never emit two vapour layers from the same material event.
        let coastal_steam = ice.volume().is_some_and(|volume| {
            volume.sample(&grid, up).is_ok_and(|surface| {
                coastal_steam_eligible(
                    &volume.profile,
                    volume.relief.start_direction(),
                    up,
                    &surface,
                    c.patch_m3,
                )
            })
        });
        if !coastal_steam && s.steam > 0.15 && (!reduced || v > 0.2) {
            commands.spawn((
                Mesh3d(assets.vapour_mesh.clone()),
                MeshMaterial3d(assets.steam.clone()),
                AbsolutePosition(at),
                Transform::from_translation(render_translation(at, origin.0))
                    .with_scale(Vec3::splat(vapour_size)),
                LayerParticle {
                    kind: ParticleKind::Vapour,
                    age: 0.,
                    life: 0.47 + 0.25 * v,
                    size: vapour_size,
                    velocity: up * (0.19 + 0.3 * f64::from(v)) + tangent * 0.035,
                    up,
                },
                NotShadowCaster,
                DespawnOnExit(GameState::Playing),
            ));
            slots -= 1;
        }
        if reduced || v < 0.08 || s.chips == 0 {
            continue;
        }
        for i in 0..usize::from(s.chips).min(slots) {
            let phase = ((seq.wrapping_add(i as u64 * 37 + c.material.index() as u64 * 17) % 97)
                as f64
                / 97.)
                * std::f64::consts::TAU;
            let out = tangent * phase.cos() + up.cross(tangent) * phase.sin();
            let size = 0.022 + 0.055 * v;
            let offset = at + out * 0.018 * i as f64;
            commands.spawn((
                Mesh3d(assets.shard_mesh.clone()),
                MeshMaterial3d(assets.chips[c.material.index()].clone()),
                AbsolutePosition(offset),
                Transform::from_translation(render_translation(offset, origin.0))
                    .with_rotation(
                        Quat::from_rotation_arc(Vec3::Y, up.as_vec3())
                            * Quat::from_rotation_y(phase as f32),
                    )
                    .with_scale(Vec3::splat(size)),
                LayerParticle {
                    kind: ParticleKind::Chip,
                    age: 0.,
                    life: 0.24 + 0.21 * v,
                    size,
                    velocity: up * (0.42 + 0.66 * f64::from(v))
                        + out * (0.24 + 0.37 * f64::from(v)),
                    up,
                },
                NotShadowCaster,
                DespawnOnExit(GameState::Playing),
            ));
            slots -= 1;
        }
    }
    if std::env::var("EISPLANET_ICE_REVIEW").is_ok_and(|s| s == "1") && groups > 0 {
        println!("ICE_LAYER_FX seq={seq} groups={groups}");
    }
}
fn animate(
    mut commands: Commands,
    time: Res<Time>,
    mut particles: Query<(
        Entity,
        &mut LayerParticle,
        &mut AbsolutePosition,
        &mut Transform,
    )>,
) {
    let dt = time.delta_secs();
    for (entity, mut p, mut pos, mut transform) in &mut particles {
        p.age += dt;
        if p.age >= p.life {
            commands.entity(entity).try_despawn();
            continue;
        }
        let progress = (p.age / p.life).clamp(0., 1.);
        let remaining = 1. - progress;
        match p.kind {
            ParticleKind::Vapour => {
                pos.0 += p.velocity * f64::from(dt);
                transform.scale = Vec3::splat(p.size * (1. + progress * 0.65) * remaining.sqrt());
            }
            ParticleKind::Chip => {
                // Tiny visual arc; dissipate before any ground collision.
                let gravity = p.up * 1.1 * f64::from(dt);
                p.velocity -= gravity;
                pos.0 += p.velocity * f64::from(dt);
                transform.rotate_local_z(dt * 5.);
                transform.scale = Vec3::splat(p.size * remaining.sqrt());
            }
        }
    }
}
pub struct LayerFxPlugin;
impl Plugin for LayerFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(
                FixedUpdate,
                spawn
                    .in_set(LayerSet::Feedback)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(Update, animate.run_if(in_state(GameState::Playing)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snow_is_powder_and_glacier_crystal_have_distinct_fragment_styles() {
        let snow = style(MaterialId::Snow);
        let glacier = style(MaterialId::Glacier);
        let crystal = style(MaterialId::Crystal);
        assert_eq!(snow.chips, 0);
        assert!(glacier.chips > 0 && crystal.chips > 0 && snow.steam > crystal.steam);
        assert_ne!(glacier.color, crystal.color);
        assert_ne!(glacier.roughness, crystal.roughness);
    }
}
