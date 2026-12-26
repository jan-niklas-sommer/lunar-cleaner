//! Sparsame rein visuelle Basaltgruppen. Kein zweiter Boden und kein
//! Gameplay-Hindernis. Replizierter Feldabschluss/Seed bestimmt die Orte.
use crate::{
    models::registry::{ModelFallback, ModelSlot},
    noise::hash_u32,
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{GameState, Players, RoundInfo, SnapshotEpoch, types::HexId},
    supply::{gas::GasNetwork, placement::Buildings},
    vehicles::fleet::Fleet,
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{
    math::{DVec2, DVec3},
    prelude::*,
};
use std::collections::BTreeMap;

const MAX_ROCKS: usize = 28;
const DRAW_M: f64 = 165.0;
const CLEAR_ACTOR_M: f64 = 5.0;
const ROCK_MODEL: &str = "models/terrain/basalt_cluster.glb";

pub struct TerrainPlugin;
impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, fallback)
            .add_systems(Update, landmarks.run_if(in_state(GameState::Playing)));
    }
}

#[derive(Resource)]
struct RockFallback(Handle<Mesh>, Handle<StandardMaterial>);
fn fallback(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(RockFallback(
        meshes.add(Sphere::new(0.5).mesh().uv(6, 4)),
        mats.add(StandardMaterial {
            base_color: Color::srgb(0.32, 0.25, 0.20),
            perceptual_roughness: 0.93,
            ..default()
        }),
    ));
}

#[derive(Component)]
struct RockGroup {
    hex: HexId,
    pos: DVec3,
}

fn deterministic_position(grid: &PlanetGrid, hex: HexId, seed: u64) -> Option<(DVec3, f32)> {
    let code = hash_u32(hex.0 ^ (seed as u32) ^ (seed >> 32) as u32);
    if code % 5 != 0 {
        return None;
    }
    let corners = grid.corners(hex);
    let i = (code as usize / 5) % corners.len();
    let center = grid.center(hex);
    // Im äußeren Feldbereich, abseits der Feldmitte und regulärer Startplätze.
    let toward = center.lerp(corners[i], 0.65).normalize();
    let p = grid.to_local(hex, toward);
    if p.length() < 2.0 {
        return None;
    }
    let phase = (hash_u32(code.wrapping_add(1)) as f32 / u32::MAX as f32) * std::f32::consts::TAU;
    let offset = DVec2::new(phase.cos() as f64, phase.sin() as f64) * 0.45;
    let dir = grid.from_local(hex, p + offset);
    if grid.hex_at(dir) != hex {
        return None;
    }
    Some((dir * grid.radius(), phase))
}

fn landmarks(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    seed: Res<RoundInfo>,
    epoch: Res<SnapshotEpoch>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, With<MainCamera>>,
    gas: Res<GasNetwork>,
    buildings: Res<Buildings>,
    players: Res<Players>,
    fleet: Res<Fleet>,
    fallback: Res<RockFallback>,
    mut existing: Query<(Entity, &RockGroup, &mut Visibility)>,
    mut tick: Local<f32>,
    mut last_epoch: Local<Option<u64>>,
) {
    let Ok(cam) = camera.single() else { return };
    let eye = origin.absolute(cam.translation);
    // Bewegungskorridore freihalten: Gruppen sind keine Kollisionsgeometrie,
    // blenden aus bevor Spieler/Fahrzeug sie durchfahren könnten.
    let actors_clear = |pos: DVec3| {
        players
            .0
            .iter()
            .filter(|p| p.connected)
            .all(|p| p.pose.pos.distance(pos) > CLEAR_ACTOR_M)
            && fleet
                .all
                .values()
                .all(|v| v.pos.distance(pos) > CLEAR_ACTOR_M)
    };
    for (_, group, mut vis) in &mut existing {
        vis.set_if_neq(
            if actors_clear(group.pos) && eye.distance(group.pos) < DRAW_M {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        );
    }
    *tick += time.delta_secs();
    let changed = *last_epoch != Some(epoch.0);
    if !changed && *tick < 0.4 {
        return;
    }
    *tick = 0.0;
    *last_epoch = Some(epoch.0);
    let mut candidates = Vec::new();
    for hex in grid.ids() {
        // Nie ein bearbeitbares Eisrest verdecken; vollständig abgeschlossenes
        // Feld ist für alle Teilnehmer dasselbe. Maschinen bearbeiten offene Felder.
        if !ice.is_complete(hex) || (grid.center(hex) * grid.radius()).distance(eye) > DRAW_M + 80.0
        {
            continue;
        }
        let Some((pos, phase)) = deterministic_position(&grid, hex, seed.seed) else {
            continue;
        };
        if pos.distance(eye) > DRAW_M
            || gas.fields.iter().any(|f| f.pos.distance(pos) < 12.0)
            || buildings.all.values().any(|b| b.pos.distance(pos) < 9.0)
        {
            continue;
        }
        candidates.push((pos.distance_squared(eye), hex, pos, phase));
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut wanted: BTreeMap<_, _> = candidates
        .into_iter()
        .take(MAX_ROCKS)
        .map(|(_, h, p, yaw)| (h, (p, yaw)))
        .collect();
    for (entity, rock, _) in &mut existing {
        if !changed && wanted.get(&rock.hex).is_some_and(|(p, _)| *p == rock.pos) {
            wanted.remove(&rock.hex);
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (hex, (pos, yaw)) in wanted {
        let up = pos.normalize_or(DVec3::Y);
        let rotation = Quat::from_rotation_arc(Vec3::Y, up.as_vec3()) * Quat::from_rotation_y(yaw);
        let visible = if actors_clear(pos) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        commands.spawn((
            Name::new("Basaltgruppe"),
            RockGroup { hex, pos },
            AbsolutePosition(pos),
            Transform::from_rotation(rotation),
            visible,
            ModelSlot::new("basalt_cluster", ROCK_MODEL),
            DespawnOnExit(GameState::Playing),
            children![(
                ModelFallback,
                Mesh3d(fallback.0.clone()),
                MeshMaterial3d(fallback.1.clone()),
                Transform::from_xyz(0.0, 0.15, 0.0).with_scale(Vec3::new(1.0, 0.75, 0.9)),
            )],
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn felsstandorte_stabil_und_im_feld() {
        let grid = PlanetGrid::new(1000.0, 20000.0);
        let mut count = 0;
        for hex in grid.ids() {
            let a = deterministic_position(&grid, hex, 123);
            assert_eq!(a, deterministic_position(&grid, hex, 123));
            if let Some((p, _)) = a {
                assert_eq!(grid.hex_at(p), hex);
                assert!((p.length() - grid.radius()).abs() < 1e-8);
                count += 1;
            }
        }
        assert!(count > 0 && count < grid.len() / 2);
    }
}
