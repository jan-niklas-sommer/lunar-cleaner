//! Small, bounded cosmetic coast mist and runoff from confirmed new volume.
//! No additional ice removal, hydrology state, sound, payout or collider.
use super::{CoastSpec, coastal_steam_eligible, water_sample};
use crate::{
    audio::ice_layers::ConfirmedLayerEvents,
    balancing::strata::ToolFamily,
    fx::ice_layers::{FADE_STEPS, fx_limits, mist_card, pulse_bin},
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        volume_round::{VolumeRound, VolumeSurfaceSample},
    },
    preferences::Preferences,
    session::{GameState, SnapshotEpoch, TickHits, types::Cause},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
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

#[derive(Resource)]
pub(super) struct CoastFxArt {
    steam: Handle<Mesh>,
    steam_material: [Handle<StandardMaterial>; FADE_STEPS],
    runoff: Handle<Mesh>,
    runoff_material: [Handle<StandardMaterial>; FADE_STEPS],
}
#[derive(Clone, Copy)]
enum Kind {
    Steam,
    Runoff { from: DVec3, span: DVec3 },
}
#[derive(Component)]
pub(super) struct CoastEffect {
    kind: Kind,
    age: f32,
    life: f32,
    initial_scale: Vec3,
    outward: DVec3,
}
impl CoastEffect {
    pub(super) fn is_steam(&self) -> bool {
        matches!(self.kind, Kind::Steam)
    }
}
#[derive(Default)]
pub(super) struct Seen {
    epoch: Option<u64>,
    seq: u64,
    next_s: f64,
}

/// A short wet trace, tapering at the exact checked endpoints and side
/// rails. The rectangle from the previous native pass was barely legible;
/// no extra width beyond the existing ±35 mm clearance probes is used.
fn runoff_card() -> Mesh {
    let mut pos = Vec::new();
    let mut nor = Vec::new();
    let mut col = Vec::new();
    let mut idx = Vec::new();
    for (row, (y, width, end_alpha)) in [
        (-0.5_f32, 0.22_f32, 0.22_f32),
        (0.0, 0.5, 1.0),
        (0.5, 0.28, 0.14),
    ]
    .into_iter()
    .enumerate()
    {
        for (x, alpha) in [(-width, 0.), (0., 1.), (width, 0.)] {
            pos.push([x, y, 0.]);
            nor.push([0., 0., 1.]);
            col.push([1., 1., 1., alpha * end_alpha]);
        }
        if row > 0 {
            let b = ((row - 1) * 3) as u32;
            for k in 0..2 {
                let j = b + k;
                idx.extend([j, j + 1, j + 3, j + 1, j + 4, j + 3]);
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
    let steam_material = std::array::from_fn(|i| {
        let a = 0.59 * i as f32 / (FADE_STEPS - 1) as f32;
        mats.add(StandardMaterial {
            base_color: Color::srgba(0.965, 0.944, 0.865, a),
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            unlit: true,
            ..default()
        })
    });
    let runoff_material = std::array::from_fn(|i| {
        let a = 0.65 * i as f32 / (FADE_STEPS - 1) as f32;
        mats.add(StandardMaterial {
            base_color: Color::srgba(0.17, 0.57, 0.61, a),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.14,
            reflectance: 0.65,
            cull_mode: None,
            ..default()
        })
    });
    commands.insert_resource(CoastFxArt {
        steam: meshes.add(mist_card()),
        steam_material,
        runoff: meshes.add(runoff_card()),
        runoff_material,
    });
}

/// The center of a soft vapour card must sit above the contact by its
/// vertical radius, not just a tiny fixed offset. The initial visible
/// plume starts at the *actual* confirmed contact surface; otherwise the
/// billboard's lower half is embedded in the ice/transparent water.
/// Units and growth are cosmetic only, no displacement of the contact,
/// depth-test bypass, change in melting, or extra effect entities.
fn steam_shape(patch_m3: f64) -> (Vec3, f64) {
    let puff_radius = (0.17 + patch_m3.sqrt() * 0.35).clamp(0.17, 0.28) as f32;
    let scale = Vec3::new(puff_radius, puff_radius * 1.25, 1.0);
    (scale, f64::from(scale.y) + 0.015)
}
fn clear(s: &VolumeSurfaceSample) -> bool {
    s.material.is_none() && s.remaining_m == 0.0
}
/// A tiny existing wet-bed path may glint briefly downhill. All three
/// samples and both narrow side rails must already be cleared: the visual
/// strip cannot cross the last ice or act as a hydrology simulation.
pub(super) fn runoff_segment(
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
        for x in [-width, -width * 0.5, 0.0, width * 0.5, width] {
            let test = (d + side * (x / grid.radius())).normalize_or(d);
            let col = v.sample(grid, test).ok()?;
            if spec.protected(test)
                || !clear(&col)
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
    events: Option<Res<ConfirmedLayerEvents>>,
    hits: Option<Res<TickHits>>,
    time: Res<Time>,
    epoch: Res<SnapshotEpoch>,
    prefs: Option<Res<Preferences>>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, With<MainCamera>>,
    art: Res<CoastFxArt>,
    existing: Query<Entity, With<CoastEffect>>,
    mut seen: Local<Seen>,
    glacier: Option<Res<crate::fx::glacier::GlacierClaims>>,
) {
    let Some(v) = ice.volume() else { return };
    let Some(events) = events else {
        return;
    };
    if seen.epoch != Some(epoch.0) {
        for e in &existing {
            commands.entity(e).try_despawn();
        }
        *seen = Seen {
            epoch: Some(epoch.0),
            seq: events.seq.unwrap_or(0),
            next_s: 0.0,
        };
        return; // suppress replay when snapshot/round changes
    }
    let Some(seq) = events.seq else { return };
    if seq <= seen.seq {
        return;
    }
    seen.seq = seq;
    if time.elapsed_secs_f64() < seen.next_s || prefs.as_ref().is_some_and(|p| p.reduced_motion) {
        return;
    }
    let Ok(cam) = camera.single() else { return };
    let eye = origin.absolute(cam.translation);
    let (cap, distance) = fx_limits(prefs.as_deref());
    // Coast gets a bounded slice of the existing local particle allowance.
    let glacier_slots = if glacier.is_some() {
        crate::fx::glacier::reserved_slots(cap)
    } else {
        0
    };
    let mut remaining = MAX_FX
        .min((cap / 3).saturating_sub(glacier_slots))
        .saturating_sub(existing.iter().count())
        .min(MAX_PER_BURST);
    let mut emitted = std::collections::BTreeSet::new();
    // E110 validated the exact direct material receipt and contact height,
    // including the transient guest frame. No guessed contact positions.
    for contact in &events.contacts {
        if remaining == 0 {
            break;
        }
        if contact.cause == Cause::Dev
            || emitted.contains(&contact.cause)
            || hits.as_ref().is_some_and(|hits| {
                hits.0.iter().any(|h| {
                    h.cause == contact.cause
                        && h.thermal.is_some_and(|t| t.family == ToolFamily::Breath)
                })
            })
        {
            continue;
        }
        let Some(dir) = contact.position.try_normalize() else {
            continue;
        };
        let Ok(col) = v.sample(&grid, dir) else {
            continue;
        };
        if !coastal_steam_eligible(
            &v.profile,
            v.relief.start_direction(),
            dir,
            &col,
            contact.patch_m3,
        ) {
            continue;
        }
        let radius = water_sample(&v.profile, v.relief.start_direction(), dir, &col)
            .map_or(col.outer_radius_m, |water| water.water_radius_m);
        // Test the same true hot contact/range before deriving the
        // cosmetic plume center. Its soft card now sits above the real
        // contact instead of intersecting it during the early pulse.
        let contact_surface = dir * radius;
        if contact_surface.distance(eye) > COAST_FX_RANGE_M.min(distance) {
            continue;
        }
        emitted.insert(contact.cause);
        let (scale, center_height) = steam_shape(contact.patch_m3);
        let at = contact_surface + dir * center_height;
        commands.spawn((
            Name::new("Bestätigter Küstendampf"),
            CoastEffect {
                kind: Kind::Steam,
                age: 0.0,
                life: 0.96,
                initial_scale: scale,
                outward: dir,
            },
            Mesh3d(art.steam.clone()),
            MeshMaterial3d(art.steam_material[0].clone()),
            AbsolutePosition(at),
            Transform::from_translation(render_translation(at, origin.0)).with_scale(scale),
            NotShadowCaster,
            Pickable::IGNORE,
            DespawnOnExit(GameState::Playing),
        ));
        remaining -= 1;
        if remaining > 0
            && !glacier
                .as_ref()
                .is_some_and(|g| g.owns_runoff(seq, contact.cause))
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
            let scale = Vec3::new(0.07, (b - a).length() as f32, 1.0);
            commands.spawn((
                Name::new("Kurze Schmelzwasserspur"),
                CoastEffect {
                    kind: Kind::Runoff {
                        from: a,
                        span: b - a,
                    },
                    age: 0.0,
                    life: 1.10,
                    initial_scale: scale,
                    outward: up,
                },
                Mesh3d(art.runoff.clone()),
                MeshMaterial3d(art.runoff_material[0].clone()),
                AbsolutePosition(a),
                Transform::from_translation(render_translation(a, origin.0))
                    .with_rotation(rotation)
                    .with_scale(scale),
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
fn runoff_front(fraction: f32) -> f32 {
    let t = (fraction / 0.44).clamp(0., 1.);
    0.06 + 0.94 * t * t * (3. - 2. * t)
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
        fx.age += time.delta_secs();
        if reduced || fx.age >= fx.life {
            commands.entity(entity).try_despawn();
            continue;
        }
        let fraction = (fx.age / fx.life).clamp(0.0, 1.0);
        let bin = pulse_bin(fraction);
        match fx.kind {
            Kind::Steam => {
                pos.0 += fx.outward * 0.65 * f64::from(time.delta_secs());
                tr.scale = fx.initial_scale * Vec3::new(1.0 + fraction, 1.0 + 1.45 * fraction, 1.0);
                if let Some(eye) = eye {
                    let n = (eye - pos.0).normalize_or(fx.outward);
                    let vertical = fx
                        .outward
                        .reject_from_normalized(n)
                        .normalize_or(n.any_orthonormal_vector());
                    let right = vertical.cross(n).normalize_or(n.any_orthonormal_vector());
                    tr.rotation = Quat::from_mat3(&Mat3::from_cols(
                        right.as_vec3(),
                        vertical.as_vec3(),
                        n.as_vec3(),
                    ));
                }
                if material.0 != art.steam_material[bin] {
                    material.0 = art.steam_material[bin].clone();
                }
            }
            Kind::Runoff { from, span } => {
                // Grow only downhill from the checked upstream rail before fading.
                // Neither the taper nor its downstream tip ever crosses the sampled segment.
                let front = runoff_front(fraction);
                pos.0 = from + span * (0.5 * f64::from(front));
                tr.scale = fx.initial_scale * Vec3::new(1., front, 1.);
                if material.0 != art.runoff_material[bin] {
                    material.0 = art.runoff_material[bin].clone();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steam_card_base_stays_at_or_above_actual_contact_as_it_rises() {
        for amount in [0.00081, 0.01, 0.1, 1., 100.] {
            let (scale, height) = steam_shape(amount);
            assert!((0.17..=0.28).contains(&scale.x));
            assert!(height >= f64::from(scale.y) && height <= 0.37);
            // Same lifetime/rise/vertical expansion as the renderer.
            // Test the worst case radial extent; any camera facing
            // direction projects a smaller vertical radius.
            for i in 0..=96 {
                let fraction = f64::from(i) / 96.;
                let center = height + 0.65 * 0.96 * fraction;
                let extent = f64::from(scale.y) * (1. + 1.45 * fraction);
                assert!(center - extent >= 0.0, "steam card embedded in contact");
            }
        }
    }

    #[test]
    fn tapered_runoff_card_stays_inside_checked_wet_trace_rails() {
        use bevy::mesh::VertexAttributeValues;
        let mesh = runoff_card();
        let VertexAttributeValues::Float32x3(positions) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!("positions")
        };
        let VertexAttributeValues::Float32x4(colors) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
        else {
            panic!("colors")
        };
        for (p, color) in positions.iter().zip(colors) {
            assert!(p[0].abs() * 0.07 <= 0.035 + 1e-7 && p[1].abs() <= 0.5);
            if p[0] != 0. {
                assert_eq!(color[3], 0.);
            }
        }
        assert!(colors.iter().any(|c| c[3] == 1.));
    }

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
    #[test]
    fn wet_front_remains_inside_the_verified_downhill_span_even_while_growing() {
        let span = 0.32;
        let mut previous_tip = 0.;
        for i in 0..=100 {
            let frac = runoff_front(i as f32 / 100.);
            let center = 0.5 * span * frac;
            let half_length = 0.5 * span * frac;
            assert_eq!(center - half_length, 0., "upstream edge must not slide");
            let tip = center + half_length;
            assert!((previous_tip..=span + f32::EPSILON).contains(&tip));
            previous_tip = tip;
        }
        assert!((span - previous_tip).abs() <= f32::EPSILON);
    }
}
