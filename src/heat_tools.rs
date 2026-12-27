//! Feuerstein und Stahl sowie Dauerwerkzeuge bis zur Lava-Gun. Treffer und Platzhalter-
//! Flammen entstehen aus derselben Form ([`footprint`]).

use crate::{
    balancing::{Balancing, ToolSettings},
    models::{
        early::{ToolModelSet, ToolMount, model_spec},
        registry::ModelReady,
    },
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        patch::CELL_M,
        surface_query::{ContactKind, outer_radius_world},
    },
    preferences::Preferences,
    session::{types::*, *},
    tools::{breath, thermal, use_tool::*},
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
use std::collections::{BTreeMap, HashMap};

/// Länge des Flammenflecks einer Bahn im Stand, Anteil der Bahnbreite.
const NOZZLE_DEPTH: f64 = 0.5;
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

/// Horizontale Reichweite aus tatsächlicher Höhe über dem Eis, nicht Augenhöhe.
fn horizontal_reach(tool: &ToolSettings, aim: &ToolAim) -> f64 {
    (tool.reichweite_m * tool.reichweite_m - aim.height_m * aim.height_m)
        .max(0.0)
        .sqrt()
}

/// Fläche, die das Werkzeug im Stand erhitzt. Leer außerhalb der Reichweite.
/// Breite und Leistung verteilen sich gleichmäßig auf alle Formen.
fn footprint(key: &str, tool: &ToolSettings, aim: &ToolAim, radius_m: f64) -> Vec<HitShape> {
    let (Some(family), Some(width)) = (family(key), tool.breite_m) else {
        return Vec::new();
    };
    let full_reach = horizontal_reach(tool, aim);
    // A real first wall intercepts the central beam. Do not extend a cone or
    // burner path beyond it or let the old minimum beam length cross it.
    let wall = aim.target.filter(|t| t.contact == ContactKind::Wall);
    let reach = wall.map_or(full_reach, |t| full_reach.min(t.surface_distance_m));
    if reach <= 0.0 {
        return Vec::new();
    }
    let distance = aim
        .target
        .map_or(reach, |t| t.surface_distance_m.min(reach));
    let ahead = |meters| travel(aim.feet, aim.heading, meters, radius_m);
    match family {
        Family::Point => aim
            .target
            .filter(|t| t.distance_m <= tool.reichweite_m)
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
            end_width_m: if wall.is_some() {
                width * reach / full_reach
            } else {
                width
            },
        }],
        Family::Track { nozzles } => {
            // Die Teilbahnen grenzen aneinander: zweimal halbe Breite, kein Zuschlag.
            let single = width / nozzles as f64;
            let depth = (single * NOZZLE_DEPTH).min(reach);
            // Der ganze Fleck bleibt innerhalb der Reichweite.
            let center = distance.clamp(depth / 2.0, reach - depth / 2.0);
            let (near, far) = (ahead(center - depth / 2.0), ahead(center + depth / 2.0));
            let side = aim.heading.cross(aim.feet);
            (0..nozzles)
                .map(|i| {
                    let slot = i as f64 - (nozzles - 1) as f64 / 2.0;
                    let offset = side * (slot * single / radius_m);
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
    /// Real contact only when the marker is placed at the actual target.
    pub contact: Option<GroundTarget>,
}

pub fn aim_marker(
    key: &str,
    tool: &ToolSettings,
    aim: &ToolAim,
    radius_m: f64,
) -> Option<AimMarker> {
    let pulse = breath::is_pulse(tool);
    let marker = if key == "feuerstock" {
        strike_radius(tool)?
    } else if pulse {
        breath::pulse_radius_m(tool)
    } else {
        tool.breite_m? / 2.0
    };
    let point_tool = pulse || family(key)? == Family::Point;
    let reach = horizontal_reach(tool, aim);
    if reach <= 0.0 {
        return Some(AimMarker {
            point: aim.feet,
            radius_m: marker.min(MAX_MARKER_M),
            in_reach: false,
            contact: None,
        });
    }
    let distance = match aim.target {
        Some(target) => target.distance_m,
        None if point_tool => return None,
        None => tool.reichweite_m,
    };
    let in_reach = distance <= tool.reichweite_m;
    let point = match aim.target {
        Some(target) if in_reach => target.point,
        _ => travel(aim.feet, aim.heading, reach, radius_m),
    };
    Some(AimMarker {
        point,
        radius_m: marker.min(MAX_MARKER_M),
        in_reach: in_reach || !point_tool,
        contact: aim.target.filter(|_| in_reach),
    })
}

/// Host-intern: letzte Mittelpunkte je Spieler für lückenlose Spuren.
#[derive(Resource, Default)]
struct Trails(HashMap<PlayerId, (String, Vec<DVec3>)>);

/// Feuerstein und Stahl: bestätigter Schlag des Hosts, auf beiden Rollen aus
/// demselben TickHits-Strom abgeleitet. Kein Savegame-Zustand, kein Nachspielen
/// bei einem Snapshot. Darstellung/Ton vergleichen die lokale Seriennummer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrikeEvent {
    pub serial: u64,
    /// Einheitsrichtung zum Auftauziel.
    pub target: DVec3,
}

#[derive(Resource, Default)]
pub struct StrikeEvents {
    pub latest: BTreeMap<PlayerId, StrikeEvent>,
}

/// Die Wartezeit läuft auch bei Loslassen und Werkzeugwechsel weiter.
#[derive(Resource, Default)]
struct StrikeCooldown(HashMap<PlayerId, f64>);

fn strike_radius(tool: &ToolSettings) -> Option<f64> {
    let area = tool.m2_pro_s? * tool.intervall_s?;
    Some(
        (tool.breite_m? / 2.0)
            .max((area / std::f64::consts::PI).sqrt() + CELL_M * std::f64::consts::FRAC_1_SQRT_2),
    )
}

fn strike(
    time: Res<Time>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    players: Res<Players>,
    ice: Option<Res<IceWorld>>,
    mut cooldown: ResMut<StrikeCooldown>,
    mut hits: ResMut<TickHits>,
) {
    let dt = time.delta_secs_f64();
    let volume = ice.as_deref().and_then(IceWorld::volume);
    for player in &players.0 {
        let left = cooldown.0.entry(player.id).or_default();
        if *left > 0.0 {
            *left -= dt;
        }
        let Some(tool) =
            held_tool(player, &values).filter(|_| player.using_tool && player.tool == "feuerstock")
        else {
            *left = left.max(0.0);
            continue;
        };
        let (Some(interval), Some(power), Some(radius_m)) =
            (tool.intervall_s, tool.m2_pro_s, strike_radius(tool))
        else {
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
                error!("Feuerstein-Wärmeangebot verworfen: {reason}");
                continue;
            }
        };
        // Pro abgelaufenem Schlagintervall genau ein Treffer, kein Nachholen
        // ausgelassener Schläge beim erneuten Drücken.
        *left = left.max(-dt) + interval;
        hits.0.push(SurfaceHit {
            cause: Cause::Player(player.id),
            shape: HitShape::Disc {
                center: target.point,
                radius_m,
            },
            thermal,
            max_area_m2: Some(power * interval),
        });
    }
}

/// Derselbe bestätigte Treffer steuert Ton/Animation auf Host und Gast.
pub fn record_strikes(
    values: Res<Balancing>,
    players: Res<Players>,
    hits: Res<TickHits>,
    mut events: ResMut<StrikeEvents>,
) {
    let Some(tool) = values.werkzeuge.get("feuerstock") else {
        return;
    };
    let (Some(power), Some(interval), Some(radius)) =
        (tool.m2_pro_s, tool.intervall_s, strike_radius(tool))
    else {
        return;
    };
    for hit in &hits.0 {
        let (Cause::Player(player), HitShape::Disc { center, radius_m }, Some(area)) =
            (hit.cause, hit.shape, hit.max_area_m2)
        else {
            continue;
        };
        if !players.get(player).is_some_and(|p| p.tool == "feuerstock")
            || (area - power * interval).abs() > 1e-10
            || (radius_m - radius).abs() > 1e-10
        {
            continue;
        }
        let serial = events
            .latest
            .get(&player)
            .map_or(1, |last| last.serial.wrapping_add(1));
        events.latest.insert(
            player,
            StrikeEvent {
                serial,
                target: center,
            },
        );
    }
}

pub struct HeatToolsPlugin;

impl Plugin for HeatToolsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Trails>()
            .init_resource::<StrikeCooldown>()
            .init_resource::<StrikeEvents>()
            .add_systems(
                RoundSetup,
                |mut trails: ResMut<Trails>,
                 mut strike: ResMut<StrikeCooldown>,
                 mut events: ResMut<StrikeEvents>| {
                    trails.0.clear();
                    strike.0.clear();
                    events.latest.clear();
                },
            )
            .add_systems(OnEnter(GameState::Playing), spawn_flames)
            .add_systems(FixedUpdate, (heat, strike).in_set(SimSet::Tools))
            .add_systems(FixedUpdate, record_strikes.in_set(SimSet::Output))
            .add_systems(
                PostUpdate,
                show_flames.in_set(ToolFrame::View).after(ToolModelSet),
            );
    }
}

fn heat(
    time: Res<Time>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    players: Res<Players>,
    ice: Option<Res<IceWorld>>,
    mut trails: ResMut<Trails>,
    mut hits: ResMut<TickHits>,
) {
    let radius = grid.radius();
    let volume = ice.as_deref().and_then(IceWorld::volume);
    for player in &players.0 {
        let last = trails.0.remove(&player.id);
        if !player.using_tool {
            continue;
        }
        let Some(tool) = held_tool(player, &values).filter(|t| !breath::is_pulse(t)) else {
            continue;
        };
        let aim = match ice.as_deref() {
            Some(ice) => tool_aim_world(player, &values, &grid, ice),
            None => tool_aim(player, &values, radius),
        };
        let (Some(power), Some(aim)) = (tool.m2_pro_s, aim) else {
            continue;
        };
        let shapes = footprint(&player.tool, tool, &aim, radius);
        if shapes.is_empty() {
            continue;
        }
        let shape_count = shapes.len();
        let whole_offer = match volume
            .map(|v| thermal::continuous_hit(&values, &v.profile, &player.tool, v.simulation_tick))
            .transpose()
        {
            Ok(offer) => offer,
            Err(reason) => {
                error!("Dauerwärmeangebot verworfen: {reason}");
                continue;
            }
        };
        let budget = power * time.delta_secs_f64() / shapes.len() as f64;
        let drags = !aim.target.is_some_and(|t| t.contact == ContactKind::Wall)
            && matches!(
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
                thermal: whole_offer.and_then(|offer| offer.split(i, shape_count)),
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

/// Existing render-only flame signal, updated after the actual world-aware
/// footprint and flame mesh construction in ToolFrame::View.
#[derive(Component)]
pub(crate) struct Flame(PlayerId);

/// Shared cosmetic feedback: use the real rendered flame, not a second aim
/// approximation. An out-of-reach point tool, blocked/invalid terrain ray or
/// empty footprint is already hidden by show_flames. No simulation writes.
pub(crate) fn rendered_flame_active(
    flames: &Query<(&Flame, &Visibility)>,
    player: PlayerId,
) -> bool {
    flames
        .iter()
        .any(|(flame, visibility)| flame.0 == player && *visibility == Visibility::Visible)
}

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
        "bunsenbrenner" => ([0.83, 1.0, 1.0], [0.19, 0.68, 0.96]),
        "sturmfeuerzeug" => ([0.58, 0.87, 1.0], [0.14, 0.5, 1.0]),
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
        surface: Option<&dyn Fn(DVec3) -> Option<f64>>,
    ) -> Option<()> {
        for i in 0..=SEGMENTS {
            let t = i as f64 / SEGMENTS as f64;
            let direction = a.0.lerp(b.0, t).normalize();
            let raised = a.1 + (b.1 - a.1) * t;
            let middle = direction * (radius_m + raised);
            let color =
                std::array::from_fn(|c| colors[0][c] + (colors[1][c] - colors[0][c]) * t as f32);
            let half = across * (width(t) / 2.0);
            let (left, right) = if let Some(sample) = surface {
                // Ground ribbons follow both edges of the actual depth field,
                // not an arbitrary flat reference plane.
                let a = (direction * radius_m - half).normalize();
                let b = (direction * radius_m + half).normalize();
                (a * (sample(a)? + raised), b * (sample(b)? + raised))
            } else {
                (middle - half, middle + half)
            };
            let left = self.vertex(left, color);
            let right = self.vertex(right, color);
            if i > 0 {
                self.indices
                    .extend([left - 2, right - 2, left, left, right - 2, right]);
            }
        }
        Some(())
    }

    fn disc(
        &mut self,
        center: DVec3,
        size_m: f64,
        radius_m: f64,
        color: [f32; 4],
        surface: Option<&dyn Fn(DVec3) -> Option<f64>>,
    ) -> Option<()> {
        let (x, y) = center.any_orthonormal_pair();
        let middle = center
            * (match surface {
                Some(sample) => sample(center)?,
                None => radius_m,
            } + GROUND_M);
        let hub = self.vertex(middle, color);
        const CORNERS: u32 = 20;
        for i in 0..CORNERS {
            let (sin, cos) = (std::f64::consts::TAU * i as f64 / CORNERS as f64).sin_cos();
            let point = middle + (x * cos + y * sin) * size_m;
            let point = if let Some(sample) = surface {
                let dir = point.normalize();
                dir * (sample(dir)? + GROUND_M)
            } else {
                point
            };
            self.vertex(point, color);
            self.indices
                .extend([hub, hub + 1 + i, hub + 1 + (i + 1) % CORNERS]);
        }
        Some(())
    }

    /// Wall-contact glow uses the actual hit plane, not the top of the rim.
    fn wall_disc(&mut self, contact: GroundTarget, size_m: f64, color: [f32; 4]) {
        let normal = tangent(contact.point, contact.feet - contact.point).unwrap_or(contact.point);
        let center = contact.hit_point + normal * GROUND_M;
        let (x, y) = normal.any_orthonormal_pair();
        let hub = self.vertex(center, color);
        const CORNERS: u32 = 20;
        for i in 0..CORNERS {
            let (sin, cos) = (std::f64::consts::TAU * i as f64 / CORNERS as f64).sin_cos();
            self.vertex(center + (x * cos + y * sin) * size_m, color);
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
    grid: &PlanetGrid,
    ice: Option<&IceWorld>,
    seconds: f64,
    outlets: [Option<DVec3>; 2],
    reduced: bool,
) -> Option<FlameMesh> {
    let tool =
        held_tool(player, values).filter(|_| player.using_tool && player.tool != "feuerstock")?;
    let radius_m = grid.radius();
    let volume = ice.is_some_and(|ice| ice.volume().is_some());
    let aim = match ice {
        Some(ice) => tool_aim_world(player, values, grid, ice),
        None => tool_aim(player, values, radius_m),
    }?;
    let sample = |dir| outer_radius_world(grid, ice, dir);
    let surface = volume.then_some(&sample as &dyn Fn(DVec3) -> Option<f64>);
    let shapes = footprint(&player.tool, tool, &aim, radius_m);
    if shapes.is_empty() {
        return None;
    }
    let (core, edge) = flame_colors(&player.tool);
    let tint = |c: [f32; 3], alpha: f32| [c[0], c[1], c[2], alpha];
    let side = aim.heading.cross(aim.feet);
    // Hand rechts unterhalb der Augen, bei Doppeldüsen beidseitig.
    let hand_height = (if volume {
        player.pose.pos.length() - radius_m
    } else {
        aim.height_m
    }) + values.bewegung.augenhoehe_m * 0.72;
    let both_hands = shapes.len() > 1;

    let mut mesh = FlameMesh {
        anchor: if volume {
            player.pose.pos
        } else {
            aim.feet * radius_m
        },
        ..default()
    };
    for (i, shape) in shapes.iter().enumerate() {
        let ground = tint(edge, if reduced { 0.20 } else { 0.35 });
        // Ende und Breite der Flamme in der Luft kommen aus der Trefferform.
        let (end, end_width) = match *shape {
            HitShape::Disc {
                center,
                radius_m: size,
            } => {
                if let Some(contact) = aim
                    .target
                    .filter(|t| t.contact == ContactKind::Wall && t.point.distance(center) < 1e-6)
                {
                    mesh.wall_disc(contact, size, ground);
                } else {
                    mesh.disc(center, size, radius_m, ground, surface)?;
                }
                (center, size * 2.0)
            }
            HitShape::Lane { from, to, width_m } => {
                let ends = [(from, GROUND_M), (to, GROUND_M)];
                mesh.ribbon(radius_m, ends, side, |_| width_m, [ground; 2], surface)?;
                let beam = family(&player.tool) == Some(Family::Beam);
                (if beam { to } else { shape_center(shape) }, width_m)
            }
            HitShape::Cone {
                apex,
                to,
                end_width_m,
            } => {
                let ends = [(apex, GROUND_M), (to, GROUND_M)];
                mesh.ribbon(
                    radius_m,
                    ends,
                    side,
                    |t| end_width_m * t,
                    [ground; 2],
                    surface,
                )?;
                (to, end_width_m)
            }
        };
        let hand_side = if both_hands && i == 0 { -0.25 } else { 0.25 };
        let hand = (aim.feet * radius_m + aim.heading * 0.3 + side * hand_side).normalize();
        let start = outlets
            .get(i)
            .copied()
            .flatten()
            .unwrap_or(hand * (radius_m + hand_height));
        let end_pos = if volume {
            if let Some(contact) = aim.target.filter(|t| t.point.distance(end) < 1e-6) {
                let normal = if contact.contact == ContactKind::Wall {
                    tangent(contact.point, contact.feet - contact.point).unwrap_or(contact.point)
                } else {
                    contact.point
                };
                contact.hit_point + normal * GROUND_M * 2.0
            } else {
                end * (sample(end)? + GROUND_M * 2.0)
            }
        } else {
            end * (radius_m + GROUND_M * 2.0)
        };
        let along = if volume {
            (end_pos - start).normalize_or(aim.heading)
        } else {
            (end * radius_m - start).normalize_or(aim.heading)
        };
        let upright = side.cross(along).normalize_or(aim.feet);
        let flicker = |t: f64| {
            if reduced {
                1.0
            } else {
                0.93 + 0.07 * (seconds * 31.0 + t * 9.0 + i as f64).sin()
            }
        };
        let ends = [
            (start.normalize(), start.length() - radius_m),
            if volume {
                (end_pos.normalize(), end_pos.length() - radius_m)
            } else {
                (end, GROUND_M * 2.0)
            },
        ];
        let colors = [
            tint(core, if reduced { 0.32 } else { 0.68 }),
            tint(edge, if reduced { 0.14 } else { 0.30 }),
        ];
        let muzzle = (end_width * 0.15).min(0.06);
        let wide = |t: f64| (muzzle + (end_width - muzzle) * t) * flicker(t);
        let tall = |t: f64| (muzzle + (end_width.min(0.7) - muzzle) * t) * flicker(t);
        mesh.ribbon(radius_m, ends, side, wide, colors, None)?;
        mesh.ribbon(radius_m, ends, upright, tall, colors, None)?;
    }
    Some(mesh)
}

fn show_flames(
    time: Res<Time>,
    local: Res<LocalAim>,
    me: Res<LocalPlayer>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    players: Res<Players>,
    origin: Res<WorldOrigin>,
    preferences: Option<Res<Preferences>>,
    mounts: Query<(&ToolMount, &AbsolutePosition, &Transform), (With<ModelReady>, Without<Flame>)>,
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
            let outlets = mounts
                .iter()
                .find(|(mount, _, _)| mount.player == player.id && mount.key == player.tool)
                .and_then(|(_, pos, transform)| {
                    model_spec(&player.tool).map(|spec| {
                        spec.outlets
                            .map(|point| point.map(|p| pos.0 + (transform.rotation * p).as_dvec3()))
                    })
                })
                .unwrap_or([None; 2]);
            flame_mesh(
                player,
                &values,
                &grid,
                ice.as_deref(),
                time.elapsed_secs_f64(),
                outlets,
                preferences.as_ref().is_some_and(|p| p.reduced_motion),
            )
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

#[cfg(test)]
mod strike_tests {
    use super::*;
    use std::time::Duration;

    fn fixture() -> App {
        let values = Balancing::parse(include_str!("../assets/balancing.toml")).unwrap();
        let radius = f64::from(values.welt.radius_m);
        let mut players = Players::default();
        for (id, up) in [(PlayerId::HOST, DVec3::Y), (PlayerId::GUEST, DVec3::Z)] {
            players.join(
                id,
                PlayerPose {
                    pos: up * radius,
                    look: -up,
                },
            );
            let p = players.get_mut(id).unwrap();
            p.tool = "feuerstock".into();
            p.aim_from = up * (radius + values.bewegung.augenhoehe_m);
            p.aim = -up;
        }
        let mut app = App::new();
        app.insert_resource(PlanetGrid::new(radius, values.welt.hex_ziel_m2))
            .insert_resource(values)
            .insert_resource(players)
            .init_resource::<Time>()
            .init_resource::<TickHits>()
            .init_resource::<StrikeCooldown>()
            .init_resource::<StrikeEvents>()
            .add_systems(FixedUpdate, (strike, record_strikes).chain());
        app
    }

    fn tick(app: &mut App, active: bool) -> Vec<SurfaceHit> {
        let world = app.world_mut();
        for p in &mut world.resource_mut::<Players>().0 {
            p.using_tool = active;
        }
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / TICK_HZ));
        world.resource_mut::<TickHits>().0.clear();
        world.run_schedule(FixedUpdate);
        world.resource::<TickHits>().0.clone()
    }

    #[test]
    fn rendered_flame_signal_refuses_point_tool_without_footprint() {
        use bevy::ecs::system::RunSystemOnce;
        let app = fixture();
        let values = app.world().resource::<Balancing>();
        let grid = app.world().resource::<PlanetGrid>();
        let mut player = app
            .world()
            .resource::<Players>()
            .get(PlayerId::HOST)
            .unwrap()
            .clone();
        player.tool = "feuerzeug".into();
        player.using_tool = true;
        // Valid horizontal eye ray, but the point tool has no ground hit/footprint.
        player.pose.look = DVec3::X;
        player.aim = DVec3::X;
        let tangent = tool_aim(&player, values, grid.radius()).unwrap();
        assert!(tangent.target.is_none());
        assert!(
            footprint(
                &player.tool,
                &values.werkzeuge[&player.tool],
                &tangent,
                grid.radius()
            )
            .is_empty()
        );
        assert!(flame_mesh(&player, values, grid, None, 0., [None; 2], true).is_none());
        player.pose.look = -DVec3::Y;
        player.aim = -DVec3::Y;
        assert!(flame_mesh(&player, values, grid, None, 0., [None; 2], true).is_some());

        // The visibility read by E151 optics and E154 wear is the actual
        // current-frame render gate, separate for each player.
        let mut world = World::new();
        let host = world
            .spawn((Flame(PlayerId::HOST), Visibility::Hidden))
            .id();
        world.spawn((Flame(PlayerId::GUEST), Visibility::Visible));
        let observed = |q: Query<(&Flame, &Visibility)>| {
            (
                rendered_flame_active(&q, PlayerId::HOST),
                rendered_flame_active(&q, PlayerId::GUEST),
            )
        };
        assert_eq!(world.run_system_once(observed).unwrap(), (false, true));
        world.entity_mut(host).insert(Visibility::Visible);
        assert_eq!(world.run_system_once(observed).unwrap(), (true, true));
        world.entity_mut(host).insert(Visibility::Hidden);
        assert_eq!(world.run_system_once(observed).unwrap(), (false, true));
    }

    #[test]
    fn volume_strike_and_double_nozzle_emit_one_exact_budget_per_source() {
        let mut app = fixture();
        let ice = thermal::fixture_volume_ice(
            app.world().resource::<Balancing>(),
            app.world().resource::<PlanetGrid>(),
        );
        let up = thermal::fixture_work_direction(&ice, app.world().resource::<PlanetGrid>(), 24.0);
        let radius = ice
            .volume()
            .unwrap()
            .outer_radius(app.world().resource::<PlanetGrid>(), up)
            .unwrap();
        let eye = app.world().resource::<Balancing>().bewegung.augenhoehe_m;
        let expected = thermal::pulse_hit(
            app.world().resource::<Balancing>(),
            &ice.volume().unwrap().profile,
            "feuerstock",
        )
        .unwrap();
        app.world_mut().insert_resource(ice);
        for p in &mut app.world_mut().resource_mut::<Players>().0 {
            p.pose.pos = up * radius;
            p.pose.look = -up;
            p.aim = -up;
            p.aim_from = up * (radius + eye);
        }
        let strikes = tick(&mut app, true);
        assert_eq!(strikes.len(), 2);
        assert!(strikes.iter().all(|h| h.thermal == Some(expected)));
        app.init_resource::<Trails>().add_systems(FixedUpdate, heat);
        for p in &mut app.world_mut().resource_mut::<Players>().0 {
            p.tool = "doppel_unkrautbrenner".into();
        }
        let expected = {
            let w = app.world();
            let v = w.resource::<IceWorld>().volume().unwrap();
            thermal::continuous_hit(
                w.resource::<Balancing>(),
                &v.profile,
                "doppel_unkrautbrenner",
                v.simulation_tick,
            )
            .unwrap()
        };
        let hits = tick(&mut app, true);
        assert_eq!(
            hits.len(),
            4,
            "two actual nozzle footprints for each player"
        );
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            let energy: u64 = hits
                .iter()
                .filter(|h| h.cause == Cause::Player(id))
                .map(|h| {
                    let offer = h.thermal.unwrap();
                    assert_eq!(offer.family, expected.family);
                    offer.energy_uj
                })
                .sum();
            assert_eq!(
                energy, expected.energy_uj,
                "nozzle count must not duplicate power"
            );
        }
    }

    #[test]
    fn schlagserie_hat_feste_kadenz_und_flaechenbudget() {
        let mut app = fixture();
        let (interval, power) = {
            let t = &app.world().resource::<Balancing>().werkzeuge["feuerstock"];
            (t.intervall_s.unwrap(), t.m2_pro_s.unwrap())
        };
        let mut count = 0;
        for i in 0..30 {
            let hits = tick(&mut app, true);
            assert!(hits.len() <= 2);
            if i == 0 {
                assert_eq!(hits.len(), 2);
            }
            count += hits.len();
            for hit in hits {
                assert!((hit.max_area_m2.unwrap() - power * interval).abs() < 1e-12);
            }
        }
        assert_eq!(count, 8);
        let events = app.world().resource::<StrikeEvents>();
        for p in [PlayerId::HOST, PlayerId::GUEST] {
            assert_eq!(events.latest[&p].serial, 4);
        }
        for _ in 0..30 {
            assert!(tick(&mut app, false).is_empty());
        }
        assert_eq!(tick(&mut app, true).len(), 2);
    }

    #[test]
    fn schnelles_klicken_und_wechsel_beschleunigen_nicht() {
        let mut app = fixture();
        assert_eq!(tick(&mut app, true).len(), 2);
        // Mehrfach sehr schnell loslassen, drücken und wechseln.
        let mut count = 2;
        for i in 1..8 {
            for p in &mut app.world_mut().resource_mut::<Players>().0 {
                p.tool = if i % 2 == 0 { "feuerstock" } else { "atem" }.into();
            }
            count += tick(&mut app, i % 2 == 0).len();
        }
        assert_eq!(count, 2);
        for p in &mut app.world_mut().resource_mut::<Players>().0 {
            p.tool = "feuerstock".into();
        }
        assert_eq!(tick(&mut app, true).len(), 2);
        assert!(tick(&mut app, false).is_empty());
    }

    #[test]
    fn first_wall_caps_beam_cone_and_double_track_longitudinal_footprints() {
        let values = Balancing::parse(include_str!("../assets/balancing.toml")).unwrap();
        let radius = values.welt.radius_m as f64;
        let wall = travel(DVec3::Y, DVec3::X, 1.0, radius);
        let aim = ToolAim {
            feet: DVec3::Y,
            heading: DVec3::X,
            height_m: 0.0,
            target: Some(GroundTarget {
                point: wall,
                feet: DVec3::Y,
                surface_distance_m: 1.0,
                distance_m: 1.0,
                hit_point: wall * (radius + 0.4),
                contact: ContactKind::Wall,
            }),
        };
        let towards = |p: DVec3| p.dot(DVec3::X).atan2(p.dot(DVec3::Y)) * radius;
        for key in [
            "bunsenbrenner",
            "lava_gun",
            "flammenwerfer",
            "doppel_unkrautbrenner",
        ] {
            let tool = &values.werkzeuge[key];
            let shapes = footprint(key, tool, &aim, radius);
            assert!(!shapes.is_empty());
            for shape in shapes {
                match shape {
                    HitShape::Lane { from, to, .. } => {
                        assert!(
                            towards(from) <= 1.00001 && towards(to) <= 1.00001,
                            "{key} extended through wall"
                        );
                    }
                    HitShape::Cone {
                        to, end_width_m, ..
                    } => {
                        assert!(towards(to) <= 1.00001);
                        assert!(
                            (end_width_m - tool.breite_m.unwrap() / tool.reichweite_m).abs()
                                < 1e-10
                        );
                    }
                    _ => panic!("extended footprint expected"),
                }
            }
            let marker = aim_marker(key, tool, &aim, radius).unwrap();
            assert_eq!(marker.contact, aim.target);
        }
    }

    #[test]
    fn dauerwerkzeuge_begrenzen_bodenform_mit_spielerhoehe() {
        let values = Balancing::parse(include_str!("../assets/balancing.toml")).unwrap();
        let tool = &values.werkzeuge["lava_gun"];
        let radius = f64::from(values.welt.radius_m);
        let mut aim = ToolAim {
            feet: DVec3::Y,
            heading: DVec3::X,
            target: None,
            height_m: 18.0,
        };
        let shapes = footprint("lava_gun", tool, &aim, radius);
        let [HitShape::Lane { from, to, .. }] = &shapes[..] else {
            panic!("Strahl fehlt");
        };
        let horizontal = arc_m(*from, *to, radius);
        assert!((horizontal.hypot(aim.height_m) - tool.reichweite_m).abs() < 1e-8);
        aim.height_m = tool.reichweite_m + 0.1;
        assert!(footprint("lava_gun", tool, &aim, radius).is_empty());
        assert!(!aim_marker("lava_gun", tool, &aim, radius).unwrap().in_reach);
    }
}

#[cfg(test)]
pub(crate) fn e100_raster_qa_install(app: &mut App) {
    // Exactly the production heat and strike systems, without render-only FX.
    app.init_resource::<Trails>()
        .init_resource::<StrikeCooldown>()
        .add_systems(FixedUpdate, (heat, strike).in_set(SimSet::Tools));
}
