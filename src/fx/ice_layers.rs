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
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    math::DVec3,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::collections::BTreeMap;

const MAX_PARTICLES: usize = 160;
const MAX_GROUPS: usize = 8;
// Shared, immutable opacity ramp. Only a handle changes when the bin changes.
pub(crate) const FADE_STEPS: usize = 13;
pub(crate) fn fx_limits(p: Option<&Preferences>) -> (usize, f64) {
    p.map_or((96, 120.), |p| {
        (p.graphics.particles_count(), f64::from(p.graphics.sight_m))
    })
}
pub(crate) fn pulse_bin(t: f32) -> usize {
    fn smooth(v: f32) -> f32 {
        let v = v.clamp(0., 1.);
        v * v * (3. - 2. * v)
    }
    ((FADE_STEPS - 1) as f32 * smooth(t / 0.18) * smooth((1. - t) / 0.70)).round() as usize
}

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
    steam: [Handle<StandardMaterial>; FADE_STEPS],
    bead: Handle<StandardMaterial>,
    bead_mesh: Handle<Mesh>,
    chips: [Handle<StandardMaterial>; 8],
}

#[derive(Clone, Copy, Debug)]
enum ParticleKind {
    Vapour,
    Chip,
    Bead,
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
pub(crate) fn shard() -> Mesh {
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
/// Soft radial alpha card, not an opaque particle ball.
pub(crate) fn mist_card() -> Mesh {
    const N: usize = 16;
    let rings = [(0.3, 0.75), (0.65, 0.30), (1.0, 0.0)];
    let mut pos = vec![[0.0, 0.0, 0.0]];
    let mut nor = vec![[0.0, 0.0, 1.0]];
    let mut col = vec![[1.0, 1.0, 1.0, 0.82]];
    let mut idx = Vec::new();
    for (r, (radius, alpha)) in rings.into_iter().enumerate() {
        for i in 0..N {
            let (s, c) = (std::f32::consts::TAU * i as f32 / N as f32).sin_cos();
            // A rising wisp narrows at its foot and folds slightly at its crown.
            // Skew increases outward, so rings never intersect.
            let taper = 0.77 + 0.18 * s;
            pos.push([(c * taper + s * s * 0.13) * radius, s * radius, 0.0]);
            nor.push([0.0, 0.0, 1.0]);
            col.push([1.0, 1.0, 1.0, alpha]);
            if r == 0 {
                idx.extend([0, (1 + i) as u32, (1 + (i + 1) % N) as u32]);
            } else {
                let b = (1 + (r - 1) * N + i) as u32;
                let next = (1 + (r - 1) * N + (i + 1) % N) as u32;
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
/// Rotate the soft card towards the gameplay view, retaining local planetary up.
fn face_view(up: DVec3, view: DVec3) -> Quat {
    let n = view.normalize_or(up);
    let y = up
        .reject_from_normalized(n)
        .normalize_or(n.any_orthonormal_vector());
    let x = y.cross(n);
    Quat::from_mat3(&bevy::math::Mat3::from_cols(
        x.as_vec3(),
        y.as_vec3(),
        n.as_vec3(),
    ))
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let steam = std::array::from_fn(|i| {
        materials.add(StandardMaterial {
            base_color: Color::srgba(0.86, 0.93, 0.91, 0.49 * i as f32 / (FADE_STEPS - 1) as f32),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            ..default()
        })
    });
    let bead = materials.add(StandardMaterial {
        base_color: Color::srgb(0.45, 0.78, 0.83),
        perceptual_roughness: 0.16,
        reflectance: 0.62,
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
        vapour_mesh: meshes.add(mist_card()),
        bead_mesh: meshes.add(Sphere::new(1.).mesh().uv(8, 5)),
        bead,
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
    glacier: Option<Res<crate::fx::glacier::GlacierClaims>>,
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
    let (cap, distance) = fx_limits(prefs.as_deref());
    if cap == 0 {
        return;
    }
    let mut near = events
        .contacts
        .iter()
        .filter(|c| c.position.distance(eye) < distance.min(100.))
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
    // Coast owns at most one third; this pass cannot steal its slots.
    let mut slots = MAX_PARTICLES
        .min(cap - cap / 3)
        .saturating_sub(existing.iter().count());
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
                MeshMaterial3d(assets.steam[0].clone()),
                // The card's foot, not its center, meets the post-melt surface.
                AbsolutePosition(at + up * f64::from(vapour_size)),
                Transform::from_translation(render_translation(
                    at + up * f64::from(vapour_size),
                    origin.0,
                ))
                .with_rotation(face_view(up, eye - at))
                .with_scale(Vec3::new(vapour_size, vapour_size, 1.)),
                LayerParticle {
                    kind: ParticleKind::Vapour,
                    age: 0.,
                    life: 0.47 + 0.25 * v,
                    size: vapour_size,
                    velocity: up * (0.19 + 0.3 * f64::from(v)) + tangent * 0.035,
                    up,
                },
                NotShadowCaster,
                Pickable::IGNORE,
                DespawnOnExit(GameState::Playing),
            ));
            slots -= 1;
        }
        if reduced
            || v < 0.08
            || s.chips == 0
            || glacier.as_ref().is_some_and(|g| g.owns_fracture(seq, c))
        {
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
            // One of the existing fragment slots may become a single liquid bead.
            // An actual wet post-ablation contact, not a second emitter or a spray.
            if i == 0 && !coastal_steam && bead_due(seq, c) {
                let r = 0.012 + v * 0.018;
                let origin_at = c.position + up * f64::from(2. * r);
                commands.spawn((
                    Mesh3d(assets.bead_mesh.clone()),
                    MeshMaterial3d(assets.bead.clone()),
                    AbsolutePosition(origin_at),
                    Transform::from_translation(render_translation(origin_at, origin.0))
                        .with_rotation(Quat::from_rotation_arc(Vec3::Y, up.as_vec3()))
                        .with_scale(Vec3::new(r, r * 1.24, r)),
                    LayerParticle {
                        kind: ParticleKind::Bead,
                        age: 0.,
                        life: 0.36,
                        size: r,
                        velocity: up * 0.54 + out * 0.14,
                        up,
                    },
                    NotShadowCaster,
                    Pickable::IGNORE,
                    DespawnOnExit(GameState::Playing),
                ));
                slots -= 1;
                continue;
            }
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
fn bead_due(seq: u64, c: &LayerContact) -> bool {
    c.material != MaterialId::Snow
        && c.cause != Cause::Dev
        && c.patch_m3 >= 0.001
        && seq.wrapping_add(c.material.index() as u64) % 4 == 0
}

fn animate(
    mut commands: Commands,
    time: Res<Time>,
    art: Res<LayerAssets>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, (With<MainCamera>, Without<LayerParticle>)>,
    mut particles: Query<(
        Entity,
        &mut LayerParticle,
        &mut AbsolutePosition,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let dt = time.delta_secs();
    let eye = camera.single().ok().map(|t| origin.absolute(t.translation));
    for (entity, mut p, mut pos, mut transform, mut material) in &mut particles {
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
                let width = p.size * (1. + progress * 0.66);
                transform.scale = Vec3::new(width, p.size * (1. + progress * 0.55), 1.);
                if let Some(eye) = eye {
                    transform.rotation = face_view(p.up, eye - pos.0);
                }
                let handle = &art.steam[pulse_bin(progress)];
                if &material.0 != handle {
                    material.0 = handle.clone();
                }
            }
            ParticleKind::Bead => {
                // Short exact parabola: invariant to frame cadence, with no collision
                // or landing event. Lifespan ends just above its starting elevation.
                let gravity = p.up * 2.8;
                let t = f64::from(dt);
                pos.0 += p.velocity * t - gravity * (0.5 * t * t);
                p.velocity -= gravity * t;
                let r = p.size * remaining.sqrt();
                transform.scale = Vec3::new(r, r * 1.24, r);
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
                    .after(crate::fx::glacier::GlacierFxSet)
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
    #[test]
    fn wisp_and_runoff_ease_in_and_out_instead_of_flashing_on_frame_one() {
        let bins = (0..=100)
            .map(|i| pulse_bin(i as f32 / 100.))
            .collect::<Vec<_>>();
        assert_eq!((bins[0], bins[100]), (0, 0));
        assert!(bins[..25].is_sorted());
        assert!(bins[30..].windows(2).all(|p| p[0] >= p[1]));
        assert_eq!(bins[20], FADE_STEPS - 1);
        assert!(bins.windows(2).all(|pair| pair[0].abs_diff(pair[1]) <= 1));
    }

    #[test]
    fn confirmed_production_breath_anchors_vapour_only_on_new_local_removal() {
        use crate::{
            audio::{ice_layers::IceLayerAudioPlugin, mixer::AudioRequests},
            balancing::{Balancing, strata::WorldSeed},
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            planet::{excavation::VolumeHit, patch::CELL_M, volume_round::VolumeRound},
            session::{
                LocalPlayer, RoundSetup, SimSet, TickVolume,
                types::{HitShape, PlayerId, SurfaceHit},
            },
            tools::{breath, thermal::pulse_hit},
        };
        use bevy::state::app::StatesPlugin;
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let mut settings = strata.unwrap();
        values.welt.radius_m = 12.;
        values.welt.hex_ziel_m2 = 100.;
        settings.relief.start_korridor_radius_m = 1.;
        settings.relief.start_uebergang_m = 2.;
        let profile = settings.freeze(WorldSeed(44), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let center = volume.relief.start_direction();
        let thermal = pulse_hit(&values, &volume.profile, "atem").unwrap();
        let radius = breath::pulse_radius_m(&values.werkzeuge["atem"])
            + CELL_M * std::f64::consts::FRAC_1_SQRT_2;
        let hit = VolumeHit {
            thermal,
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center,
                    radius_m: radius,
                },
                thermal: Some(thermal),
                max_area_m2: Some(breath::pulse_area_m2(&values.werkzeuge["atem"])),
            },
        };
        let mut ledger = Ledger::default();
        let (report, receipt) = (0..12)
            .find_map(|_| {
                let (r, paid) = volume.process(&grid, &values, &mut ledger, &[hit]).unwrap();
                paid.map(|p| (r, p))
            })
            .expect("actual engine removed some snow");
        let removed = volume.removed_m3();
        let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        ice.install_volume(volume);
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            IceLayerAudioPlugin,
            LayerFxPlugin,
        ))
        .init_state::<GameState>()
        .init_resource::<AudioRequests>()
        .init_resource::<LocalPlayer>()
        .init_resource::<WorldOrigin>()
        .init_resource::<SnapshotEpoch>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<TickVolume>()
        .configure_sets(FixedUpdate, (SimSet::AfterThaw, SimSet::Output).chain())
        .insert_resource(grid)
        .insert_resource(ice);
        let w = app.world_mut();
        w.resource_mut::<NextState<GameState>>()
            .set(GameState::Playing);
        w.run_schedule(StateTransition);
        w.run_schedule(RoundSetup);
        w.run_schedule(Startup);
        w.spawn((
            MainCamera,
            Transform::from_translation((center * 14.).as_vec3()),
        ));
        w.run_schedule(FixedUpdate);
        assert_eq!(w.query::<&LayerParticle>().iter(w).count(), 0);
        *w.resource_mut::<TickVolume>() = TickVolume {
            deltas: report.deltas,
            receipt: Some(receipt),
            contacts: report.contacts,
        };
        w.run_schedule(FixedUpdate);
        let contacts = w.resource::<ConfirmedLayerEvents>().contacts.clone();
        let particles = w
            .query::<(&LayerParticle, &AbsolutePosition)>()
            .iter(w)
            .map(|(p, at)| (p.kind, p.size, at.0))
            .collect::<Vec<_>>();
        assert!(!particles.is_empty());
        for (c, size, pos) in &particles {
            assert!(matches!(c, ParticleKind::Vapour));
            let hit = contacts
                .iter()
                .find(|h| h.material == MaterialId::Snow)
                .unwrap();
            let up = hit.position.normalize();
            let foot = *pos - up * f64::from(*size);
            assert!(foot.distance(hit.position + up * 0.02) < 1e-8);
        }
        w.run_schedule(FixedUpdate);
        assert_eq!(
            w.query::<&LayerParticle>().iter(w).count(),
            particles.len(),
            "no replay"
        );
        w.resource_mut::<SnapshotEpoch>().0 += 1;
        w.run_schedule(FixedUpdate);
        assert_eq!(
            w.query::<&LayerParticle>().iter(w).count(),
            0,
            "old receipt cannot follow rejoin"
        );
        assert_eq!(
            w.resource::<IceWorld>().volume().unwrap().removed_m3(),
            removed
        );
    }
}
