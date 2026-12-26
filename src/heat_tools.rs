//! Dauerwerkzeuge vom Feuerstock bis zur Lava-Gun. Treffer und Platzhalter-
//! Flammen entstehen aus derselben Form ([`footprint`]).

use crate::{
    balancing::{Balancing, ToolSettings},
    planet::grid::PlanetGrid,
    session::{types::*, *},
    tools::{breath, use_tool::*},
    world_origin::{AbsolutePosition, WorldOrigin, render_translation},
};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    math::DVec3,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::collections::HashMap;

/// Länge des Flammenflecks einer Bahn im Stand, Anteil der Bahnbreite.
const NOZZLE_DEPTH: f64 = 0.5;
/// Abstand zwischen den Bahnen des doppelten Brenners, Anteil einer Bahnbreite.
const NOZZLE_GAP: f64 = 0.25;
/// Schmalste Spur bei schnellem Schwenken, Anteil der Breite.
const MIN_SWEEP_WIDTH: f64 = 0.25;
/// Größter angezeigter Zielring.
const MAX_MARKER_M: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// Heiße Stelle am Ziel
    Point,
    /// Schmaler Strahl von den Füßen bis zum Ziel
    Beam,
    /// Breite Bahnen, die der Brenner über den Boden zieht
    Track { nozzles: usize },
    /// Flammenkegel über die volle Reichweite
    Cone,
}

fn family(key: &str) -> Option<Family> {
    Some(match key {
        "feuerstock" | "feuerzeug" | "sturmfeuerzeug" => Family::Point,
        "bunsenbrenner" | "lava_gun" => Family::Beam,
        "unkrautbrenner" => Family::Track { nozzles: 1 },
        "doppel_unkrautbrenner" => Family::Track { nozzles: 2 },
        "flammenwerfer" | "grosser_flammenwerfer" => Family::Cone,
        _ => return None,
    })
}

/// Fläche, die das Werkzeug im Stand erhitzt. Leer außerhalb der Reichweite.
/// Breite und Leistung verteilen sich gleichmäßig auf alle Formen.
fn footprint(key: &str, tool: &ToolSettings, aim: &ToolAim, radius_m: f64) -> Vec<HitShape> {
    let (Some(family), Some(width)) = (family(key), tool.breite_m) else {
        return Vec::new();
    };
    let reach = tool.reichweite_m;
    let distance = aim.target.map_or(reach, |t| t.distance_m.min(reach));
    let ahead = |meters| travel(aim.feet, aim.heading, meters, radius_m);
    match family {
        Family::Point => aim
            .target
            .filter(|t| t.distance_m <= reach)
            .map(|t| HitShape::Disc {
                center: t.point,
                radius_m: width / 2.0,
            })
            .into_iter()
            .collect(),
        Family::Beam => vec![HitShape::Lane {
            from: aim.feet,
            to: ahead(distance.max(width.min(reach))),
            width_m: width,
        }],
        Family::Cone => vec![HitShape::Cone {
            apex: aim.feet,
            to: ahead(reach),
            end_width_m: width,
        }],
        Family::Track { nozzles } => {
            let single = width / nozzles as f64;
            let depth = single * NOZZLE_DEPTH;
            // Der ganze Fleck bleibt innerhalb der Reichweite.
            let center = distance.min(reach - depth / 2.0);
            let (near, far) = (ahead(center - depth / 2.0), ahead(center + depth / 2.0));
            let side = aim.heading.cross(aim.feet);
            (0..nozzles)
                .map(|i| {
                    let slot = i as f64 - (nozzles - 1) as f64 / 2.0;
                    let offset = side * (slot * single * (1.0 + NOZZLE_GAP) / radius_m);
                    HitShape::Lane {
                        from: (near + offset).normalize(),
                        to: (far + offset).normalize(),
                        width_m: single,
                    }
                })
                .collect()
        }
    }
}

/// Zieht einen Fleck lückenlos vom letzten zum aktuellen Mittelpunkt. Reicht die
/// Leistung beim Schwenken nicht für die volle Breite, wird die Spur schmaler
/// statt löchrig.
fn sweep(shape: HitShape, last: DVec3, budget_m2: f64, radius_m: f64) -> HitShape {
    let (width, lead) = match shape {
        HitShape::Disc { radius_m, .. } => (radius_m * 2.0, radius_m),
        HitShape::Lane {
            from, to, width_m, ..
        } => (width_m, arc_m(from, to, radius_m) / 2.0),
        HitShape::Cone { .. } => return shape,
    };
    let center = shape_center(&shape);
    let step = arc_m(last, center, radius_m);
    if step < width * 0.1 {
        return shape;
    }
    let Some(direction) = tangent(center, center - last) else {
        return shape;
    };
    HitShape::Lane {
        from: last,
        // Über das Ziel hinaus, damit überschüssige Leistung dort ankommt.
        to: travel(center, direction, lead, radius_m),
        width_m: (budget_m2 / step).clamp(width * MIN_SWEEP_WIDTH, width),
    }
}

fn shape_center(shape: &HitShape) -> DVec3 {
    match *shape {
        HitShape::Disc { center, .. } => center,
        HitShape::Lane { from, to, .. } => (from + to).normalize(),
        HitShape::Cone { apex, to, .. } => (apex + to).normalize(),
    }
}

/// Zielring für alle Werkzeuge ohne Projektil.
pub struct AimMarker {
    pub point: DVec3,
    pub radius_m: f64,
    pub in_reach: bool,
}

pub fn aim_marker(
    key: &str,
    tool: &ToolSettings,
    aim: &ToolAim,
    radius_m: f64,
) -> Option<AimMarker> {
    let pulse = breath::is_pulse(tool);
    let marker = if pulse {
        breath::pulse_radius_m(tool)
    } else {
        tool.breite_m? / 2.0
    };
    let point_tool = pulse || family(key)? == Family::Point;
    let distance = match aim.target {
        Some(target) => target.distance_m,
        None if point_tool => return None,
        None => tool.reichweite_m,
    };
    let in_reach = distance <= tool.reichweite_m;
    let point = match aim.target {
        Some(target) if in_reach => target.point,
        _ => travel(aim.feet, aim.heading, tool.reichweite_m, radius_m),
    };
    Some(AimMarker {
        point,
        radius_m: marker.min(MAX_MARKER_M),
        in_reach: in_reach || !point_tool,
    })
}

/// Host-intern: letzte Mittelpunkte je Spieler für lückenlose Spuren.
#[derive(Resource, Default)]
struct Trails(HashMap<PlayerId, (String, Vec<DVec3>)>);

pub struct HeatToolsPlugin;

impl Plugin for HeatToolsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Trails>()
            .add_systems(RoundSetup, |mut trails: ResMut<Trails>| trails.0.clear())
            .add_systems(OnEnter(GameState::Playing), spawn_flames)
            .add_systems(FixedUpdate, heat.in_set(SimSet::Tools))
            .add_systems(PostUpdate, show_flames.in_set(ToolFrame::View));
    }
}

fn heat(
    time: Res<Time>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    players: Res<Players>,
    mut trails: ResMut<Trails>,
    mut hits: ResMut<TickHits>,
) {
    let radius = grid.radius();
    for player in &players.0 {
        let last = trails.0.remove(&player.id);
        if !player.using_tool {
            continue;
        }
        let Some(tool) = held_tool(player, &values).filter(|t| !breath::is_pulse(t)) else {
            continue;
        };
        let (Some(power), Some(aim)) = (tool.m2_pro_s, tool_aim(player, &values, radius)) else {
            continue;
        };
        let shapes = footprint(&player.tool, tool, &aim, radius);
        if shapes.is_empty() {
            continue;
        }
        let budget = power * time.delta_secs_f64() / shapes.len() as f64;
        let drags = matches!(
            family(&player.tool),
            Some(Family::Point | Family::Track { .. })
        );
        let centers: Vec<_> = shapes.iter().map(shape_center).collect();
        // Nach Werkzeugwechsel oder Sprung beginnt eine neue Spur.
        let last = last.filter(|(key, old)| {
            drags
                && *key == player.tool
                && old.len() == centers.len()
                && old.iter().all(|&p| {
                    arc_m(p, aim.feet, radius)
                        <= tool.reichweite_m + tool.breite_m.unwrap_or(0.0) + 1.0
                })
        });
        for (i, shape) in shapes.into_iter().enumerate() {
            let shape = match &last {
                Some((_, old)) => sweep(shape, old[i], budget, radius),
                None => shape,
            };
            hits.0.push(SurfaceHit {
                cause: Cause::Player(player.id),
                shape,
                max_area_m2: Some(budget),
            });
        }
        if drags {
            trails.0.insert(player.id, (player.tool.clone(), centers));
        }
    }
}

// Darstellung: ein kleines Netz je Spieler, relativ zu seinen Füßen.

const GROUND_M: f64 = 0.025;
const SEGMENTS: usize = 14;

#[derive(Component)]
struct Flame(PlayerId);

fn spawn_flames(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        depth_bias: 5.0,
        ..default()
    });
    for player in [PlayerId::HOST, PlayerId::GUEST] {
        // Unsichtbares Startdreieck, leere Netze mag der Renderer nicht.
        let mut blank = FlameMesh::default();
        for _ in 0..3 {
            let index = blank.vertex(DVec3::ZERO, [0.0; 4]);
            blank.indices.push(index);
        }
        commands.spawn((
            Name::new("Flamme"),
            Flame(player),
            Mesh3d(meshes.add(blank.build())),
            MeshMaterial3d(material.clone()),
            AbsolutePosition(DVec3::ZERO),
            Transform::default(),
            Visibility::Hidden,
            NoFrustumCulling,
            NotShadowCaster,
            DespawnOnExit(GameState::Playing),
        ));
    }
}

/// Kern- und Randfarbe (linear) der Flamme.
fn flame_colors(key: &str) -> ([f32; 3], [f32; 3]) {
    match key {
        "feuerstock" => ([1.0, 0.35, 0.08], [0.9, 0.15, 0.02]),
        "sturmfeuerzeug" | "bunsenbrenner" => ([0.35, 0.7, 1.0], [0.1, 0.25, 1.0]),
        "lava_gun" => ([1.0, 0.45, 0.05], [1.0, 0.08, 0.0]),
        _ => ([1.0, 0.75, 0.2], [1.0, 0.25, 0.02]),
    }
}

#[derive(Default)]
struct FlameMesh {
    anchor: DVec3,
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

/// Punkt über dem Boden: Richtung vom Mittelpunkt und Höhe.
type Raised = (DVec3, f64);

impl FlameMesh {
    fn vertex(&mut self, position: DVec3, color: [f32; 4]) -> u32 {
        self.positions
            .push((position - self.anchor).as_vec3().to_array());
        self.colors.push(color);
        self.positions.len() as u32 - 1
    }

    /// Band entlang der Kugel; `across` ist die Breitenrichtung.
    fn ribbon(
        &mut self,
        radius_m: f64,
        [a, b]: [Raised; 2],
        across: DVec3,
        width: impl Fn(f64) -> f64,
        colors: [[f32; 4]; 2],
    ) {
        for i in 0..=SEGMENTS {
            let t = i as f64 / SEGMENTS as f64;
            let middle = a.0.lerp(b.0, t).normalize() * (radius_m + a.1 + (b.1 - a.1) * t);
            let color =
                std::array::from_fn(|c| colors[0][c] + (colors[1][c] - colors[0][c]) * t as f32);
            let half = across * (width(t) / 2.0);
            let left = self.vertex(middle - half, color);
            let right = self.vertex(middle + half, color);
            if i > 0 {
                self.indices
                    .extend([left - 2, right - 2, left, left, right - 2, right]);
            }
        }
    }

    fn disc(&mut self, center: DVec3, size_m: f64, radius_m: f64, color: [f32; 4]) {
        let (x, y) = center.any_orthonormal_pair();
        let middle = center * (radius_m + GROUND_M);
        let hub = self.vertex(middle, color);
        const CORNERS: u32 = 20;
        for i in 0..CORNERS {
            let (sin, cos) = (std::f64::consts::TAU * i as f64 / CORNERS as f64).sin_cos();
            self.vertex(middle + (x * cos + y * sin) * size_m, color);
            self.indices
                .extend([hub, hub + 1 + i, hub + 1 + (i + 1) % CORNERS]);
        }
    }

    fn build(self) -> Mesh {
        let normals = vec![[0.0, 1.0, 0.0]; self.positions.len()];
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

fn flame_mesh(
    player: &PlayerState,
    values: &Balancing,
    radius_m: f64,
    seconds: f64,
) -> Option<FlameMesh> {
    let tool = held_tool(player, values).filter(|_| player.using_tool)?;
    let aim = tool_aim(player, values, radius_m)?;
    let shapes = footprint(&player.tool, tool, &aim, radius_m);
    if shapes.is_empty() {
        return None;
    }
    let (core, edge) = flame_colors(&player.tool);
    let tint = |c: [f32; 3], alpha: f32| [c[0], c[1], c[2], alpha];
    let side = aim.heading.cross(aim.feet);
    // Hand rechts unterhalb der Augen, bei Doppeldüsen beidseitig.
    let hand_height = values.bewegung.augenhoehe_m * 0.72;
    let both_hands = shapes.len() > 1;

    let mut mesh = FlameMesh {
        anchor: aim.feet * radius_m,
        ..default()
    };
    for (i, shape) in shapes.iter().enumerate() {
        let ground = tint(edge, 0.35);
        // Ende und Breite der Flamme in der Luft kommen aus der Trefferform.
        let (end, end_width) = match *shape {
            HitShape::Disc {
                center,
                radius_m: size,
            } => {
                mesh.disc(center, size, radius_m, ground);
                (center, size * 2.0)
            }
            HitShape::Lane { from, to, width_m } => {
                let ends = [(from, GROUND_M), (to, GROUND_M)];
                mesh.ribbon(radius_m, ends, side, |_| width_m, [ground; 2]);
                let beam = family(&player.tool) == Some(Family::Beam);
                (if beam { to } else { shape_center(shape) }, width_m)
            }
            HitShape::Cone {
                apex,
                to,
                end_width_m,
            } => {
                let ends = [(apex, GROUND_M), (to, GROUND_M)];
                mesh.ribbon(radius_m, ends, side, |t| end_width_m * t, [ground; 2]);
                (to, end_width_m)
            }
        };
        let hand_side = if both_hands && i == 0 { -0.25 } else { 0.25 };
        let hand = (aim.feet * radius_m + aim.heading * 0.3 + side * hand_side).normalize();
        let start = hand * (radius_m + hand_height);
        let along = (end * radius_m - start).normalize_or(aim.heading);
        let upright = side.cross(along).normalize_or(aim.feet);
        let flicker = |t: f64| 0.88 + 0.12 * (seconds * 31.0 + t * 9.0 + i as f64).sin();
        let ends = [(hand, hand_height), (end, GROUND_M * 2.0)];
        let colors = [tint(core, 0.75), tint(edge, 0.3)];
        let muzzle = (end_width * 0.15).min(0.06);
        let wide = |t: f64| (muzzle + (end_width - muzzle) * t) * flicker(t);
        let tall = |t: f64| (muzzle + (end_width.min(0.7) - muzzle) * t) * flicker(t);
        mesh.ribbon(radius_m, ends, side, wide, colors);
        mesh.ribbon(radius_m, ends, upright, tall, colors);
    }
    Some(mesh)
}

fn show_flames(
    time: Res<Time>,
    local: Res<LocalAim>,
    me: Res<LocalPlayer>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    players: Res<Players>,
    origin: Res<WorldOrigin>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut flames: Query<(
        &Flame,
        &Mesh3d,
        &mut AbsolutePosition,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    for (flame, handle, mut position, mut transform, mut visibility) in &mut flames {
        let mesh = players.get(flame.0).and_then(|player| {
            let fresh = (flame.0 == me.0).then(|| local.refresh(player));
            let player = fresh.as_ref().unwrap_or(player);
            flame_mesh(player, &values, grid.radius(), time.elapsed_secs_f64())
        });
        let Some(mesh) = mesh else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        position.0 = mesh.anchor;
        transform.translation = render_translation(mesh.anchor, origin.0);
        visibility.set_if_neq(Visibility::Visible);
        if let Some(mut asset) = meshes.get_mut(&handle.0) {
            *asset = mesh.build();
        }
    }
}
