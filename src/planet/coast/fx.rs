//! Small, bounded cosmetic coast mist and runoff from confirmed new volume.
//! No additional ice removal, hydrology state, sound, payout or collider.
use super::{CoastSpec, water_sample};
use crate::{
    balancing::strata::ToolFamily,
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        volume_round::{VolumeRound, VolumeSurfaceSample},
    },
    preferences::Preferences,
    session::{
        GameState, SnapshotEpoch, TickHits, TickVolume,
        types::{Cause, HitShape},
    },
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    math::{DVec3, Mat3},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

const MAX_FX: usize = 28;
const MAX_PER_BURST: usize = 2;
const COAST_FX_RANGE_M: f64 = 120.0;
const BURST_GAP_S: f64 = 0.12;
const SHORE_BAND_M: f64 = 0.55;

#[derive(Resource)]
pub(super) struct CoastFxArt {
    steam: Handle<Mesh>,
    steam_material: [Handle<StandardMaterial>; 4],
    runoff: Handle<Mesh>,
    runoff_material: [Handle<StandardMaterial>; 4],
}
#[derive(Clone, Copy)]
enum Kind {
    Steam,
    Runoff,
}
#[derive(Component)]
pub(super) struct CoastEffect {
    kind: Kind,
    age: f32,
    life: f32,
    initial_scale: Vec3,
    outward: DVec3,
}
#[derive(Default)]
pub(super) struct Seen {
    epoch: Option<u64>,
    seq: u64,
    next_s: f64,
}

/// Soft radial alpha card, not an opaque particle ball.
fn steam_card() -> Mesh {
    const N: usize = 16;
    let rings = [(0.0, 0.82), (0.3, 0.75), (0.65, 0.30), (1.0, 0.0)];
    let mut pos = Vec::new();
    let mut nor = Vec::new();
    let mut col = Vec::new();
    let mut idx = Vec::new();
    for (r, (radius, alpha)) in rings.into_iter().enumerate() {
        for i in 0..N {
            let (s, c) = (std::f32::consts::TAU * i as f32 / N as f32).sin_cos();
            pos.push([c * radius, s * radius, 0.0]);
            nor.push([0.0, 0.0, 1.0]);
            col.push([1.0, 1.0, 1.0, alpha]);
            if r > 0 {
                let b = ((r - 1) * N + i) as u32;
                let next = ((r - 1) * N + (i + 1) % N) as u32;
                idx.extend([b, b + N as u32, next, b + N as u32, next + N as u32, next]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
    .with_inserted_indices(Indices::U32(idx))
}
pub(super) fn assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let steam_material = [0.25, 0.17, 0.10, 0.04].map(|a| {
        mats.add(StandardMaterial {
            base_color: Color::srgba(0.82, 0.90, 0.92, a),
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            unlit: true,
            ..default()
        })
    });
    let runoff_material = [0.26, 0.18, 0.10, 0.035].map(|a| {
        mats.add(StandardMaterial {
            base_color: Color::srgba(0.20, 0.53, 0.63, a),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.18,
            cull_mode: None,
            ..default()
        })
    });
    commands.insert_resource(CoastFxArt {
        steam: meshes.add(steam_card()),
        steam_material,
        runoff: meshes.add(Rectangle::new(1.0, 1.0)),
        runoff_material,
    });
}

fn hit_center(shape: HitShape) -> Option<DVec3> {
    let d = match shape {
        HitShape::Disc { center, .. } => center,
        HitShape::Lane { from, to, .. } => (from + to) * 0.5,
        HitShape::Cone { apex, to, .. } => (apex + to) * 0.5,
    };
    d.try_normalize().filter(|v| v.is_finite())
}

fn clear(s: &VolumeSurfaceSample) -> bool {
    s.material.is_none() && s.remaining_m == 0.0
}
/// A tiny existing wet-bed path may glint briefly downhill. All three
/// samples and both narrow side rails must already be cleared: the visual
/// strip cannot cross the last ice or act as a hydrology simulation.
fn runoff_segment(
    grid: &PlanetGrid,
    v: &VolumeRound,
    dir: DVec3,
    first: &VolumeSurfaceSample,
) -> Option<(DVec3, DVec3, DVec3)> {
    if !clear(first) || water_sample(&v.profile, v.relief.start_direction(), dir, first).is_some() {
        return None;
    }
    let spec = CoastSpec::from_profile(&v.profile, v.relief.start_direction())?;
    let down = first.normal.reject_from_normalized(dir).try_normalize()?;
    let side = down.cross(dir).try_normalize()?;
    let length = 0.32;
    let width = 0.035;
    let mut end = first.ground_radius_m;
    let mut p0 = DVec3::ZERO;
    let mut p1 = DVec3::ZERO;
    let steps = (length / (crate::planet::patch::CELL_M * 0.49)).ceil() as usize;
    for i in 0..=steps {
        let d = (dir + down * (length * i as f64 / steps as f64 / grid.radius())).normalize_or(dir);
        for x in [-width, 0.0, width] {
            let test = (d + side * (x / grid.radius())).normalize_or(d);
            let col = v.sample(grid, test).ok()?;
            if !clear(&col)
                || water_sample(&v.profile, v.relief.start_direction(), test, &col).is_some()
            {
                return None;
            }
            if x == 0.0 {
                if i == 0 {
                    p0 = d * (col.ground_radius_m + 0.006);
                }
                if i == steps {
                    end = col.ground_radius_m;
                    p1 = d * (end + 0.006);
                }
            }
        }
    }
    if end >= first.ground_radius_m - 0.002 || p0.distance(p1) < 0.02 {
        return None;
    }
    Some((p0, p1, dir))
}

pub(super) fn spawn(
    mut commands: Commands,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    tick: Option<Res<TickVolume>>,
    hits: Option<Res<TickHits>>,
    time: Res<Time>,
    epoch: Res<SnapshotEpoch>,
    prefs: Option<Res<Preferences>>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, With<MainCamera>>,
    art: Res<CoastFxArt>,
    existing: Query<Entity, With<CoastEffect>>,
    mut seen: Local<Seen>,
) {
    let Some(v) = ice.volume() else { return };
    let (Some(tick), Some(hits)) = (tick, hits) else {
        return;
    };
    if seen.epoch != Some(epoch.0) {
        for e in &existing {
            commands.entity(e).try_despawn();
        }
        *seen = Seen {
            epoch: Some(epoch.0),
            seq: tick.receipt.as_ref().map_or(0, |r| r.seq),
            next_s: 0.0,
        };
        return; // suppress replay when snapshot/round changes
    }
    let Some(receipt) = &tick.receipt else { return };
    if receipt.seq <= seen.seq {
        return;
    }
    seen.seq = receipt.seq;
    if time.elapsed_secs_f64() < seen.next_s || prefs.as_ref().is_some_and(|p| p.reduced_motion) {
        return;
    }
    let Ok(cam) = camera.single() else { return };
    let eye = origin.absolute(cam.translation);
    let mut remaining = MAX_FX
        .saturating_sub(existing.iter().count())
        .min(MAX_PER_BURST);
    let sea = v.profile.radius_m + v.profile.strata.relief.kueste_hoehe_m;
    let Some(spec) = CoastSpec::from_profile(&v.profile, v.relief.start_direction()) else {
        return;
    };
    let mut emitted = std::collections::BTreeSet::new();
    for h in &hits.0 {
        if remaining == 0 {
            break;
        }
        if h.cause == Cause::Dev
            || emitted.contains(&h.cause)
            || h.thermal.is_some_and(|t| t.family == ToolFamily::Breath)
        {
            continue;
        }
        let Some(dir) = hit_center(h.shape) else {
            continue;
        };
        if spec.protected(dir) {
            continue;
        }
        let hex = grid.hex_at(dir);
        // No steam from rejected offers or automatic remainder payout. A
        // small positive volume threshold also covers guest packets that do
        // not serialize the local thermal family metadata.
        let confirmed = tick.deltas.iter().any(|d| {
            d.hex == hex
                && d.cause == h.cause
                && d.direct_mm_cells
                    .iter()
                    .copied()
                    .fold(0_u128, u128::saturating_add) as f64
                    * d.reference_cell_area_m2
                    / 1000.0
                    > 0.0008
        });
        if !confirmed {
            continue;
        }
        let Ok(col) = v.sample(&grid, dir) else {
            continue;
        };
        if col.removed_m <= 0.0 || col.ground_radius_m > sea + SHORE_BAND_M {
            continue;
        }
        let radius = water_sample(&v.profile, v.relief.start_direction(), dir, &col)
            .map_or(col.outer_radius_m, |water| water.water_radius_m);
        let at = dir * (radius + 0.05);
        if at.distance(eye) > COAST_FX_RANGE_M {
            continue;
        }
        emitted.insert(h.cause);
        let scale = Vec3::splat(0.12);
        commands.spawn((
            Name::new("Bestätigter Küstendampf"),
            CoastEffect {
                kind: Kind::Steam,
                age: 0.0,
                life: 0.70,
                initial_scale: scale,
                outward: dir,
            },
            Mesh3d(art.steam.clone()),
            MeshMaterial3d(art.steam_material[0].clone()),
            AbsolutePosition(at),
            Transform::from_scale(scale),
            NotShadowCaster,
            Pickable::IGNORE,
            DespawnOnExit(GameState::Playing),
        ));
        remaining -= 1;
        if remaining > 0
            && let Some((a, b, up)) = runoff_segment(&grid, v, dir, &col)
        {
            let along = (b - a).normalize();
            let lateral = along.cross(up).normalize_or(up.any_orthonormal_vector());
            let normal = lateral.cross(along).normalize_or(up);
            let rotation = Quat::from_mat3(&Mat3::from_cols(
                lateral.as_vec3(),
                along.as_vec3(),
                normal.as_vec3(),
            ));
            let scale = Vec3::new(0.035, (b - a).length() as f32, 1.0);
            commands.spawn((
                Name::new("Kurze Schmelzwasserspur"),
                CoastEffect {
                    kind: Kind::Runoff,
                    age: 0.0,
                    life: 1.10,
                    initial_scale: scale,
                    outward: up,
                },
                Mesh3d(art.runoff.clone()),
                MeshMaterial3d(art.runoff_material[0].clone()),
                AbsolutePosition((a + b) * 0.5),
                Transform::from_rotation(rotation).with_scale(scale),
                NotShadowCaster,
                Pickable::IGNORE,
                DespawnOnExit(GameState::Playing),
            ));
            remaining -= 1;
        }
    }
    if !emitted.is_empty() {
        seen.next_s = time.elapsed_secs_f64() + BURST_GAP_S;
    }
}
pub(super) fn animate(
    mut commands: Commands,
    time: Res<Time>,
    art: Res<CoastFxArt>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, (With<MainCamera>, Without<CoastEffect>)>,
    prefs: Option<Res<Preferences>>,
    mut effects: Query<(
        Entity,
        &mut CoastEffect,
        &mut AbsolutePosition,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let eye = camera.single().ok().map(|t| origin.absolute(t.translation));
    let reduced = prefs.as_ref().is_some_and(|p| p.reduced_motion);
    for (entity, mut fx, mut pos, mut tr, mut material) in &mut effects {
        fx.age += time.delta_secs().min(0.1);
        if reduced || fx.age >= fx.life {
            commands.entity(entity).try_despawn();
            continue;
        }
        let fraction = (fx.age / fx.life).clamp(0.0, 1.0);
        let bin = ((fraction * 4.0) as usize).min(3);
        match fx.kind {
            Kind::Steam => {
                pos.0 += fx.outward * 0.52 * f64::from(time.delta_secs().min(0.1));
                tr.scale = fx.initial_scale * (1.0 + 1.6 * fraction);
                if let Some(eye) = eye {
                    let n = (eye - pos.0).normalize_or(fx.outward);
                    tr.rotation = Quat::from_rotation_arc(Vec3::Z, n.as_vec3());
                }
                material.0 = art.steam_material[bin].clone();
            }
            Kind::Runoff => {
                material.0 = art.runoff_material[bin].clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_zero_remaining_uncovered_column_may_receive_runoff() {
        let mut sample = VolumeSurfaceSample {
            ground_radius_m: 100.0,
            outer_radius_m: 100.0,
            remaining_m: 0.0,
            removed_m: 1.0,
            material: None,
            normal: DVec3::Y,
        };
        assert!(clear(&sample));
        sample.remaining_m = 0.001;
        sample.material = Some(crate::balancing::strata::MaterialId::Ice);
        assert!(!clear(&sample));
    }
}
