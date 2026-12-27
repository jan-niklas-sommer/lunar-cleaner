//! Impulswerkzeuge (Atem): fester Takt, kleiner Hauch und Zielring.

use super::use_tool::*;
use crate::{
    balancing::{Balancing, ToolSettings},
    heat_tools, palette,
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        patch::CELL_M,
        surface_query::{ContactKind, outer_radius_world},
    },
    preferences::Preferences,
    session::{types::*, *},
    tools::thermal,
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    math::DVec3,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::{collections::HashMap, f64::consts::PI};

const PUFF_S: f32 = 0.6;
const RING_HEIGHT_M: f64 = 0.03;
const BREATH_COLOR: Color = Color::srgb(0.9, 0.97, 1.0);
const OUT_OF_REACH: Color = Color::srgba(0.45, 0.47, 0.52, 0.55);

/// Dauerleistung in festen Impulsen statt durchgehend.
pub fn is_pulse(tool: &ToolSettings) -> bool {
    tool.projektil.is_none() && tool.m2_pro_s.is_some() && tool.intervall_s.is_some()
}

/// Fläche eines Impulses.
pub fn pulse_area_m2(tool: &ToolSettings) -> f64 {
    tool.m2_pro_s.unwrap_or(0.0) * tool.intervall_s.unwrap_or(0.0)
}

pub fn pulse_radius_m(tool: &ToolSettings) -> f64 {
    (pulse_area_m2(tool) / PI).sqrt()
}

/// Host-intern: Zeit bis zum nächsten möglichen Impuls. Läuft auch nach dem
/// Loslassen weiter, schnelles Klicken bringt deshalb nichts.
#[derive(Resource, Default)]
struct PulseCooldown(HashMap<PlayerId, f64>);

#[derive(Component)]
struct Puff {
    player: PlayerId,
    index: u8,
    age_s: f32,
    radius_m: f32,
    start: DVec3,
    target: DVec3,
}

#[derive(Component)]
struct AimRing {
    near: Handle<StandardMaterial>,
    far: Handle<StandardMaterial>,
}

pub struct BreathPlugin;

impl Plugin for BreathPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PulseCooldown>()
            .add_systems(RoundSetup, |mut cooldown: ResMut<PulseCooldown>| {
                cooldown.0.clear();
            })
            .add_systems(OnEnter(GameState::Playing), spawn_view)
            .add_systems(
                FixedUpdate,
                (
                    breathe.in_set(SimSet::Tools),
                    start_puffs.in_set(SimSet::Output),
                ),
            )
            .add_systems(PostUpdate, (show_ring, show_puffs).in_set(ToolFrame::View));
    }
}

fn breathe(
    time: Res<Time>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    players: Res<Players>,
    actions: Res<TickActions>,
    ice: Option<Res<IceWorld>>,
    mut cooldown: ResMut<PulseCooldown>,
    mut hits: ResMut<TickHits>,
) {
    let dt = time.delta_secs_f64();
    let volume = ice.as_deref().and_then(IceWorld::volume);
    for player in &players.0 {
        let left = cooldown.0.entry(player.id).or_default();
        // Im Ruhezustand wartet ein erster Impuls sofort und nicht einen Tick zu kurz.
        if *left > 0.0 {
            *left -= dt;
        }
        // Drücken und Loslassen können gebündelt im selben Tick ankommen.
        let wants = player.using_tool
            || actions.0.iter().any(|a| {
                a.player == player.id && matches!(a.kind, ActionKind::UseTool { active: true, .. })
            });
        let Some(tool) =
            held_tool(player, &values).filter(|t| player.tool == "atem" && wants && is_pulse(t))
        else {
            *left = left.max(0.0);
            continue;
        };
        if *left > 1e-9 {
            continue;
        }
        let target = match ice.as_deref() {
            Some(ice) => ground_target_world(player, &values, &grid, ice),
            None => ground_target(player, &values, grid.radius()),
        };
        let Some(target) = target.filter(|t| t.distance_m <= tool.reichweite_m) else {
            *left = 0.0;
            continue;
        };
        let thermal = match volume
            .map(|v| thermal::pulse_hit(&values, &v.profile, &player.tool))
            .transpose()
        {
            Ok(offer) => offer,
            Err(reason) => {
                error!("Atem-Wärmeangebot verworfen: {reason}");
                continue;
            }
        };
        // Höchstens einen Tick Verspätung anrechnen, damit der Takt nicht driftet.
        *left = left.max(-dt) + tool.intervall_s.unwrap_or(0.0);
        hits.0.push(SurfaceHit {
            cause: Cause::Player(player.id),
            shape: HitShape::Disc {
                center: target.point,
                // Zellmittelpunkte knapp ausserhalb des idealen Kreises mit anbieten.
                // Die Flaechenobergrenze waehlt nur die naechsten Zellen bis zum Budget.
                radius_m: pulse_radius_m(tool) + CELL_M * std::f64::consts::FRAC_1_SQRT_2,
            },
            thermal,
            max_area_m2: Some(pulse_area_m2(tool)),
        });
    }
}

/// Soft view-facing card for the decorative breath mist; the confirmed pulse
/// still determines both starting point and exact target. Alpha fades at
/// the edge instead of the prior opaque-looking sphere silhouette.
fn puff_card() -> Mesh {
    let rings = [(0.0, 0.82), (0.28, 0.70), (0.63, 0.30), (1.0, 0.0)];
    let mut pos = Vec::new();
    let mut normals = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    const N: usize = 20;
    for (r, (radius, alpha)) in rings.into_iter().enumerate() {
        for i in 0..N {
            let a = std::f32::consts::TAU * i as f32 / N as f32;
            let (s, c) = a.sin_cos();
            pos.push([c * radius, s * radius, 0.0]);
            normals.push([0.0, 0.0, 1.0]);
            colors.push([1.0, 1.0, 1.0, alpha]);
            if r > 0 {
                let b = ((r - 1) * N + i) as u32;
                let next = ((r - 1) * N + (i + 1) % N) as u32;
                indices.extend([b, b + N as u32, next, b + N as u32, next + N as u32, next]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

fn spawn_view(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut flat = |color: Color| {
        materials.add(StandardMaterial {
            base_color: color,
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            depth_bias: 10.0,
            ..default()
        })
    };
    let near = flat(palette::ACCENT_TEAL.with_alpha(0.9));
    let far = flat(OUT_OF_REACH);
    commands.spawn((
        Name::new("Zielring"),
        Mesh3d(meshes.add(Annulus::new(0.86, 1.0))),
        MeshMaterial3d(near.clone()),
        AimRing { near, far },
        AbsolutePosition(DVec3::ZERO),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        DespawnOnExit(GameState::Playing),
    ));
    let sphere = meshes.add(puff_card());
    for player in [PlayerId::HOST, PlayerId::GUEST] {
        for index in 0..3 {
            commands.spawn((
                Name::new("Hauch"),
                Mesh3d(sphere.clone()),
                // Eigenes Material je Wolkenteil, weil jeder für sich ausblendet.
                MeshMaterial3d(flat(BREATH_COLOR)),
                Puff {
                    player,
                    index,
                    age_s: PUFF_S,
                    radius_m: 0.0,
                    start: DVec3::ZERO,
                    target: DVec3::ZERO,
                },
                AbsolutePosition(DVec3::ZERO),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                DespawnOnExit(GameState::Playing),
            ));
        }
    }
}

/// Liest die Treffer des Ticks, dadurch beim Gast ebenso wie beim Host.
fn start_puffs(
    hits: Res<TickHits>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    players: Res<Players>,
    mut puffs: Query<(&mut Puff, &mut AbsolutePosition)>,
) {
    for hit in &hits.0 {
        let (Cause::Player(id), HitShape::Disc { center, radius_m }) = (hit.cause, hit.shape)
        else {
            continue;
        };
        let Some(player) = players.get(id).filter(|p| p.tool == "atem") else {
            continue;
        };
        let Some(tool) = values.werkzeuge.get(&player.tool).filter(|t| is_pulse(t)) else {
            continue;
        };
        if !hit
            .max_area_m2
            .is_some_and(|area| (area - pulse_area_m2(tool)).abs() < 1e-10)
        {
            continue;
        }
        let up = player.pose.pos.normalize_or(DVec3::Y);
        // Confirmed directions remain the same for host and guest. If the
        // current first contact is still that direction, use its actual wall
        // point. Otherwise place steam on the authoritative changed column.
        let contact = ice
            .as_deref()
            .filter(|v| v.volume().is_some())
            .and_then(|ice| ground_target_world(player, &values, &grid, ice))
            .filter(|t| t.point.distance(center) < 1e-6);
        let Some(outer) = outer_radius_world(&grid, ice.as_deref(), center) else {
            continue;
        };
        let target = contact.map_or(center * outer, |t| t.hit_point) + center * 0.03;
        let mouth = player.pose.pos + up * (values.bewegung.augenhoehe_m * 0.88);
        let start = mouth + (target - mouth).normalize_or(-up) * 0.18;
        for (mut puff, mut position) in &mut puffs {
            if puff.player == id {
                puff.age_s = -f32::from(puff.index) * 0.055;
                puff.radius_m = radius_m as f32;
                puff.start = start;
                puff.target = target;
                position.0 = start;
            }
        }
    }
}

fn show_puffs(
    time: Res<Time>,
    origin: Res<WorldOrigin>,
    preferences: Option<Res<Preferences>>,
    camera: Query<&Transform, (With<MainCamera>, Without<Puff>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut puffs: Query<(
        &mut Puff,
        &mut AbsolutePosition,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let reduced = preferences.as_ref().is_some_and(|p| p.reduced_motion);
    for (mut puff, mut position, mut transform, mut visibility, material) in &mut puffs {
        if puff.age_s >= PUFF_S || (reduced && puff.index != 0) {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        if puff.age_s < 0.0 {
            puff.age_s += time.delta_secs();
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        let t = (puff.age_s / PUFF_S).clamp(0.0, 1.0);
        puff.age_s += time.delta_secs();
        visibility.set_if_neq(Visibility::Visible);
        let advance = if reduced { 1.0 } else { (t * 3.2).min(1.0) };
        let up = puff.target.normalize();
        // Dampf zieht vom sichtbaren Mund zum bestätigten Ziel und verfliegt.
        position.0 = puff.start.lerp(puff.target, advance as f64) + up * (0.06 * t) as f64;
        transform.translation = render_translation(position.0, origin.0);
        let size = puff.radius_m * (0.32 + 0.7 * t);
        transform.rotation = Quat::from_rotation_arc(
            Vec3::Z,
            camera
                .single()
                .ok()
                .map_or(up, |cam| {
                    (origin.absolute(cam.translation) - position.0).normalize_or(up)
                })
                .as_vec3(),
        );
        transform.scale = Vec3::new(size * 1.18, size * 0.86, size);
        if let Some(mut material) = materials.get_mut(&material.0) {
            material.base_color =
                BREATH_COLOR.with_alpha((if reduced { 0.25 } else { 0.38 }) * (1.0 - t));
        }
    }
}

/// Ring am Ziel. Punktwerkzeuge außer Reichweite zeigen ihn grau an der Grenze.
fn show_ring(
    local: Res<LocalAim>,
    me: Res<LocalPlayer>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    players: Res<Players>,
    origin: Res<WorldOrigin>,
    ring: Single<(
        &AimRing,
        &mut AbsolutePosition,
        &mut Transform,
        &mut Visibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let (ring, mut position, mut transform, mut visibility, mut material) = ring.into_inner();
    let marker = players
        .get(me.0)
        .filter(|_| local.view.is_some())
        .map(|p| local.refresh(p))
        .and_then(|player| {
            let tool = held_tool(&player, &values)?;
            let aim = match ice.as_deref() {
                Some(ice) => tool_aim_world(&player, &values, &grid, ice),
                None => tool_aim(&player, &values, grid.radius()),
            }?;
            heat_tools::aim_marker(&player.tool, tool, &aim, grid.radius())
        });
    let Some(marker) = marker else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    let actual = ice.as_deref().is_some_and(|ice| ice.volume().is_some());
    let (base, normal) = if actual {
        if let Some(hit) = marker.contact {
            let normal = if hit.contact == ContactKind::Wall {
                tangent(hit.point, hit.feet - hit.point).unwrap_or(hit.point)
            } else {
                hit.point
            };
            (hit.hit_point, normal)
        } else {
            let Some(outer) = outer_radius_world(&grid, ice.as_deref(), marker.point) else {
                visibility.set_if_neq(Visibility::Hidden);
                return;
            };
            (marker.point * outer, marker.point)
        }
    } else {
        (marker.point * grid.radius(), marker.point)
    };
    visibility.set_if_neq(Visibility::Visible);
    position.0 = if actual {
        base + normal * RING_HEIGHT_M
    } else {
        marker.point * (grid.radius() + RING_HEIGHT_M)
    };
    transform.translation = render_translation(position.0, origin.0);
    transform.rotation = Quat::from_rotation_arc(Vec3::Z, normal.as_vec3().normalize());
    transform.scale = Vec3::splat(marker.radius_m as f32);
    let wanted = if marker.in_reach {
        &ring.near
    } else {
        &ring.far
    };
    if material.0 != *wanted {
        material.0 = wanted.clone();
    }
}

#[cfg(test)]
mod volume_producer_tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn actual_breath_pulse_carries_host_energy_but_preserves_legacy_wire() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let ice = thermal::fixture_volume_ice(&values, &grid);
        let up = thermal::fixture_work_direction(&ice, &grid, 24.0);
        let rad = ice.volume().unwrap().outer_radius(&grid, up).unwrap();
        assert!((rad - grid.radius()).abs() < 1e-6, "starter plane");
        let expected = thermal::pulse_hit(&values, &ice.volume().unwrap().profile, "atem").unwrap();
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: up * rad,
                look: -up,
            },
        );
        let p = players.get_mut(PlayerId::HOST).unwrap();
        p.using_tool = true;
        p.aim_from = up * (rad + values.bewegung.augenhoehe_m);
        p.aim = -up;
        let mut clock = Time::<()>::default();
        clock.advance_by(std::time::Duration::from_secs_f64(1.0 / TICK_HZ));
        let mut world = World::new();
        world.insert_resource(values);
        world.insert_resource(grid);
        world.insert_resource(ice);
        world.insert_resource(players);
        world.insert_resource(clock);
        world.init_resource::<PulseCooldown>();
        world.init_resource::<TickActions>();
        world.init_resource::<TickHits>();
        world.run_system_once(breathe).unwrap();
        let hits = &world.resource::<TickHits>().0;
        assert_eq!(hits.len(), 1);
        let actual = hits[0];
        assert_eq!(actual.thermal, Some(expected));
        let mut legacy = actual;
        legacy.thermal = None;
        // Metadata is host-local; the old surface packet body does not change.
        assert_eq!(
            postcard::to_stdvec(&actual).unwrap(),
            postcard::to_stdvec(&legacy).unwrap()
        );
        let decoded: SurfaceHit =
            postcard::from_bytes(&postcard::to_stdvec(&actual).unwrap()).unwrap();
        assert_eq!(decoded, legacy);
        // A genuine volume ray misses when aiming into open sky, even if the
        // previous ready pulse hit the ground. No legacy-sphere fallback.
        world.resource_mut::<PulseCooldown>().0.clear();
        world.resource_mut::<TickHits>().0.clear();
        world
            .resource_mut::<Players>()
            .get_mut(PlayerId::HOST)
            .unwrap()
            .aim = up;
        world.run_system_once(breathe).unwrap();
        assert!(world.resource::<TickHits>().0.is_empty());
        world
            .resource_mut::<Players>()
            .get_mut(PlayerId::HOST)
            .unwrap()
            .aim = -up;
        world.remove_resource::<IceWorld>();
        world.resource_mut::<PulseCooldown>().0.clear();
        world.resource_mut::<TickHits>().0.clear();
        world.run_system_once(breathe).unwrap();
        let old_hits = &world.resource::<TickHits>().0;
        assert_eq!(old_hits.len(), 1);
        assert_eq!(old_hits[0].thermal, None);
        assert_eq!(old_hits[0].max_area_m2, legacy.max_area_m2);
        let (
            HitShape::Disc {
                center: a,
                radius_m: ra,
            },
            HitShape::Disc {
                center: b,
                radius_m: rb,
            },
        ) = (old_hits[0].shape, legacy.shape)
        else {
            panic!("breath disc")
        };
        assert_eq!(ra, rb);
        assert!(a.distance(b) < 1e-8);
    }
}

#[cfg(test)]
pub(crate) fn e100_raster_qa_install(app: &mut App) {
    // Production emitter and actual cadence resource, deliberately no GPU.
    app.init_resource::<PulseCooldown>()
        .add_systems(FixedUpdate, breathe.in_set(SimSet::Tools));
}
