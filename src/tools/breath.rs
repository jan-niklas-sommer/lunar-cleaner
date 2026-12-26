//! Impulswerkzeuge (Atem): fester Takt, kleiner Hauch und Zielring.

use super::use_tool::*;
use crate::{
    balancing::{Balancing, ToolSettings},
    heat_tools, palette,
    planet::{grid::PlanetGrid, patch::CELL_M},
    session::{types::*, *},
    world_origin::{AbsolutePosition, WorldOrigin, render_translation},
};
use bevy::{light::NotShadowCaster, math::DVec3, prelude::*};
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
    age_s: f32,
    radius_m: f32,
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
    mut cooldown: ResMut<PulseCooldown>,
    mut hits: ResMut<TickHits>,
) {
    let dt = time.delta_secs_f64();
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
        let Some(target) = ground_target(player, &values, grid.radius())
            .filter(|t| t.distance_m <= tool.reichweite_m)
        else {
            *left = 0.0;
            continue;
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
            max_area_m2: Some(pulse_area_m2(tool)),
        });
    }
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
    let sphere = meshes.add(Sphere::new(1.0).mesh().uv(16, 10));
    for player in [PlayerId::HOST, PlayerId::GUEST] {
        commands.spawn((
            Name::new("Hauch"),
            Mesh3d(sphere.clone()),
            // Eigenes Material je Hauch, weil jeder für sich ausblendet.
            MeshMaterial3d(flat(BREATH_COLOR)),
            Puff {
                player,
                age_s: PUFF_S,
                radius_m: 0.0,
            },
            AbsolutePosition(DVec3::ZERO),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
            DespawnOnExit(GameState::Playing),
        ));
    }
}

/// Liest die Treffer des Ticks, dadurch beim Gast ebenso wie beim Host.
fn start_puffs(
    hits: Res<TickHits>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    players: Res<Players>,
    mut puffs: Query<(&mut Puff, &mut AbsolutePosition)>,
) {
    for hit in &hits.0 {
        let (Cause::Player(id), HitShape::Disc { center, radius_m }) = (hit.cause, hit.shape)
        else {
            continue;
        };
        let pulse = players
            .get(id)
            .filter(|p| p.tool == "atem")
            .and_then(|p| values.werkzeuge.get(&p.tool))
            .is_some_and(is_pulse);
        if !pulse {
            continue;
        }
        for (mut puff, mut position) in &mut puffs {
            if puff.player == id {
                puff.age_s = 0.0;
                puff.radius_m = radius_m as f32;
                position.0 = center * (grid.radius() + 0.03);
            }
        }
    }
}

fn show_puffs(
    time: Res<Time>,
    origin: Res<WorldOrigin>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut puffs: Query<(
        &mut Puff,
        &AbsolutePosition,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
    )>,
) {
    for (mut puff, position, mut transform, mut visibility, material) in &mut puffs {
        if puff.age_s >= PUFF_S {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        let t = puff.age_s / PUFF_S;
        puff.age_s += time.delta_secs();
        visibility.set_if_neq(Visibility::Visible);
        let up = position.0.normalize();
        // Steigt leicht auf und verfliegt.
        transform.translation = render_translation(position.0 + up * (0.08 * t) as f64, origin.0);
        transform.scale = Vec3::splat(puff.radius_m * (0.35 + 0.9 * t));
        if let Some(mut material) = materials.get_mut(&material.0) {
            material.base_color = BREATH_COLOR.with_alpha(0.55 * (1.0 - t));
        }
    }
}

/// Ring am Ziel. Punktwerkzeuge außer Reichweite zeigen ihn grau an der Grenze.
fn show_ring(
    local: Res<LocalAim>,
    me: Res<LocalPlayer>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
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
            let aim = tool_aim(&player, &values, grid.radius())?;
            heat_tools::aim_marker(&player.tool, tool, &aim, grid.radius())
        });
    let Some(marker) = marker else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    visibility.set_if_neq(Visibility::Visible);
    position.0 = marker.point * (grid.radius() + RING_HEIGHT_M);
    transform.translation = render_translation(position.0, origin.0);
    transform.rotation = Quat::from_rotation_arc(Vec3::Z, marker.point.as_vec3().normalize());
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
