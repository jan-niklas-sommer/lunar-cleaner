//! Versioned new-world village composition. The parent module owns all exact
//! authored footprint, immutable earth and road/entry validation primitives.
//! This is a different *explicit* generation recipe, never a migration of v1.
use super::*;

pub const VILLAGE_LAYOUT_V2_VERSION: u32 = 2;
const V2_HOME_SLOT_BASE: u8 = 32;
const V2_OUTBUILDING_SLOT_BASE: u8 = 48;
const V2_TARGET_HOMES: usize = 4;
const PLAZA_RADII: [f64; 3] = [4.4, 4.0, 3.6];
// Complete authored well + frost union radius 1.916m (decor audit).
const WELL_PAD_RADIUS_M: f64 = 2.0;
const PLAZA_GAP_M: f64 = 0.65;
const GOLDEN_ANGLE: f64 = 2.399963229728653;
// Exact production spherical walking envelope witness: never enlarge the step.
const ROUTE_SAMPLE_M: f64 = 0.05;
const PLAYER_STEP_M: f64 = 0.25;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VillageArchetype {
    Courtyard,
    LaneHamlet,
    ForkMarket,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VillagePlaza {
    pub center_direction: DVec3,
    pub ground_position: DVec3,
    /// Conservative dry, clear circular walking area in the local chart.
    /// The center pad is reserved for a well; keep its annulus unobstructed.
    pub radius_m: f64,
    pub max_well_radius_m: f64,
    pub road: RoadId,
    /// From the outer plaza edge to a confirmed real road, never through
    /// the reserved center. Consumers can render their own actual lane art.
    pub road_approach: Vec<DVec3>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum VillageDecorKind {
    Well,
    Bench,
    Sign,
    Planter,
    Lantern,
    Woodpile,
    Mailbox,
    Fence,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VillageDecorAnchor {
    /// Stable role slot within this village's explicitly selected V2 recipe.
    /// Not a building PlacementId or persisted object-frost identity.
    pub slot: u8,
    pub kind: VillageDecorKind,
    pub direction: DVec3,
    pub ground_position: DVec3,
    /// Tangent facing the plaza (well faces its real pedestrian gate).
    /// Asset's authored forward rotation may
    /// differ; consumer supplies that conversion and actual collider check.
    pub heading: DVec3,
    /// Maximum conservative *horizontal envelope* radius, not asset bounds.
    /// A consumer must reject any actual model that does not fit.
    pub max_radius_m: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VillageLayoutV2 {
    pub version: u32,
    pub buildings: VillageBuildings,
    pub archetype: VillageArchetype,
    /// None on a genuinely unsuitable site. No generated fake flat ground.
    pub plaza: Option<VillagePlaza>,
    pub decor_anchors: Vec<VillageDecorAnchor>,
}

#[derive(Clone)]
struct PlazaPlot {
    center: DVec2,
    radius: f64,
    approach: Segment,
    world: VillagePlaza,
}
struct Context<'a> {
    layout: &'a ForestLayout,
    terrain: &'a ForestTerrain,
    anchor: VillageAnchor,
    chart: Chart,
    roads: Vec<Road>,
    key: u64,
    archetype: VillageArchetype,
}

fn unit_random(key: u64) -> f64 {
    // 53-bit fraction, deterministic without a process/global RNG.
    (mix(key) >> 11) as f64 * (1.0 / (1_u64 << 53) as f64)
}
fn dir2(angle: f64) -> DVec2 {
    DVec2::new(angle.cos(), angle.sin())
}
fn rotate(v: DVec2, angle: f64) -> DVec2 {
    let (sin, cos) = angle.sin_cos();
    DVec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
}
fn plot_point_distance(plot: Plot, point: DVec2) -> f64 {
    if plot.contains(point) {
        0.
    } else {
        plot.edges()
            .iter()
            .map(|edge| edge.distance(point))
            .fold(f64::INFINITY, f64::min)
    }
}
fn checked_ground_disk(c: &Context<'_>, center: DVec2, radius: f64) -> Option<f64> {
    if radius <= 0. || center.length() + radius + 0.25 > c.anchor.clearing_radius_m {
        return None;
    }
    let slope = c.layout.settings().settlement_max_slope_deg;
    let n = (radius * 2. / GROUND_SAMPLE_M).ceil().max(1.) as usize;
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut visit = |p: DVec2| {
        let y = dry_sample(c.terrain, c.chart, p, slope)?;
        low = low.min(y);
        high = high.max(y);
        (high - low <= MAX_FOUNDATION_RELIEF_M).then_some(())
    };
    visit(center)?;
    for iy in 0..=n {
        for ix in 0..=n {
            let offset =
                DVec2::new(ix as f64, iy as f64) * (radius * 2. / n as f64) - DVec2::splat(radius);
            if offset.length_squared() <= radius * radius {
                visit(center + offset)?;
            }
        }
    }
    // Boundary is sampled as well; the square lattice alone can omit the
    // annulus edge. Ground is never flattened or reclassified.
    let perimeter = (std::f64::consts::TAU * radius / GROUND_SAMPLE_M)
        .ceil()
        .max(8.) as usize;
    for i in 0..perimeter {
        visit(center + dir2(std::f64::consts::TAU * i as f64 / perimeter as f64) * radius)?;
    }
    Some(high - low)
}
fn clear_disk_from_roads(c: &Context<'_>, point: DVec2, radius: f64) -> bool {
    c.roads
        .iter()
        .all(|r| r.line.distance(point) >= r.half + radius + ROAD_CLEARANCE_M)
}

fn plaza_candidate(c: &Context<'_>, center: DVec2, radius: f64, road: Road) -> Option<PlazaPlot> {
    if !clear_disk_from_roads(c, center, radius) {
        return None;
    }
    checked_ground_disk(c, center, radius)?;
    let road_point = road.line.closest(center);
    let outward = (road_point - center).try_normalize()?;
    let approach = Segment {
        a: center + outward * radius,
        b: road_point,
    };
    let path = entry_clear(
        c.terrain,
        c.chart,
        approach,
        c.layout.settings().max_road_surface_slope_deg,
    )?;
    // A plaza's pedestrian gate must remain inside this settlement; do
    // not reserve a road corridor across distant forest or water.
    if approach.a.length() + ENTRY_CLEARANCE_M > c.anchor.clearing_radius_m
        || approach.b.length() + ENTRY_CLEARANCE_M > c.anchor.clearing_radius_m
    {
        return None;
    }
    let joined = c.layout.road_near(*path.last()?, 0.02)?;
    let center_direction = c.chart.direction(center);
    Some(PlazaPlot {
        center,
        radius,
        approach,
        world: VillagePlaza {
            center_direction,
            ground_position: c.terrain.sample(center_direction)?.ground_position(),
            radius_m: radius,
            max_well_radius_m: WELL_PAD_RADIUS_M,
            road: joined.road,
            road_approach: path,
        },
    })
}

fn select_plazas(c: &Context<'_>) -> Vec<PlazaPlot> {
    let mut choices = Vec::new();
    // Search near the actual road network rather than dropping a square
    // onto the junction. The square is off the driveable lane, with a
    // sampled short pedestrian gate. Vary sides, setbacks and along-road
    // positions with stable village-specific phase.
    let mut roads = c.roads.clone();
    roads.sort_by(|a, b| {
        a.line
            .distance(DVec2::ZERO)
            .total_cmp(&b.line.distance(DVec2::ZERO))
            .then(a.id.cmp(&b.id))
    });
    for road in roads.into_iter().take(6) {
        let Some(tangent) = (road.line.b - road.line.a).try_normalize() else {
            continue;
        };
        let normal = DVec2::new(-tangent.y, tangent.x);
        let join = road.line.closest(DVec2::ZERO);
        for (i, along) in [0., 3.4, -3.4, 6.8, -6.8, 10.2, -10.2]
            .into_iter()
            .enumerate()
        {
            let axis = road.line.closest(join + tangent * along);
            for side in [-1_f64, 1_f64] {
                for radius in PLAZA_RADII {
                    let setback = road.half
                        + radius
                        + 1.15
                        + unit_random(
                            c.key ^ road.id.0 ^ (i as u64).rotate_left(21) ^ side.to_bits(),
                        ) * 0.9;
                    let p = axis + normal * side * setback;
                    if p.length() + radius + 0.25 > c.anchor.clearing_radius_m
                        || !clear_disk_from_roads(c, p, radius)
                    {
                        continue;
                    }
                    // Prefer a spacious but central gathering place with a
                    // deterministic organic shift; no forced geometry.
                    let score = p.length() * 0.32 - radius * 2.0
                        + unit_random(c.key ^ p.x.to_bits() ^ p.y.to_bits()) * 1.1;
                    choices.push((score, p, radius, road));
                }
            }
        }
    }
    choices.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then(a.1.x.total_cmp(&b.1.x))
            .then(a.1.y.total_cmp(&b.1.y))
            .then(a.3.id.cmp(&b.3.id))
    });
    let mut result: Vec<PlazaPlot> = Vec::new();
    // At most three *distinct* square sitings are evaluated by the layout
    // solver. Smaller-radius variants at the same place are redundant.
    for (_, p, radius, road) in choices.into_iter().take(96) {
        if result.iter().any(|q| q.center.distance(p) < 3.0) {
            continue;
        }
        if let Some(plaza) = plaza_candidate(c, p, radius, road) {
            result.push(plaza);
            if result.len() == 3 {
                break;
            }
        }
    }
    result
}

fn centers(
    c: &Context<'_>,
    plaza: Option<&PlazaPlot>,
    occupied: &[Occupied],
    slot: u8,
    outbuilding: bool,
) -> Vec<DVec2> {
    let origin = plaza.map_or(DVec2::ZERO, |p| p.center);
    let key = c.key ^ (u64::from(slot).rotate_left(19));
    let phase = unit_random(c.key ^ 0x7d89_5b2a_048e_3171) * std::f64::consts::TAU
        + f64::from(slot) * GOLDEN_ANGLE;
    let preferred = origin + dir2(phase) * (plaza.map_or(11.5, |p| p.radius + 7.0));
    // Staggered polar samples plus bounded jitter of the original known-good
    // candidate bank. This makes irregular setbacks and clusters, not a
    // rigid street grid; every candidate still undergoes exact old gates.
    let mut points = Vec::new();
    for ring in [7.6_f64, 10.4, 13.2, 16.3, 19.5] {
        for i in 0..24 {
            let k = key ^ ring.to_bits() ^ (i as u64).rotate_left(28);
            let angle = phase + std::f64::consts::TAU * (i as f64 + unit_random(k) * 0.63) / 24.;
            points.push(origin + dir2(angle) * (ring + unit_random(k ^ 0x8abe) * 1.4 - 0.7));
        }
    }
    for (i, p) in candidates(c.anchor.clearing_radius_m, key)
        .into_iter()
        .enumerate()
    {
        let j = key ^ (i as u64).rotate_left(12);
        let offset =
            dir2(unit_random(j) * std::f64::consts::TAU) * (unit_random(j ^ 0xa861) * 0.72);
        points.push(p + offset);
    }
    let mut scored = points
        .into_iter()
        .filter(|p| p.length() >= 3. && p.length() < c.anchor.clearing_radius_m)
        .map(|p| {
            let nearest = c
                .roads
                .iter()
                .map(|r| r.line.distance(p) - r.half)
                .fold(f64::INFINITY, f64::min);
            let road_fit = (nearest - if outbuilding { 7.2 } else { 6.5 }).abs();
            let spacing = occupied
                .iter()
                .map(|q| (8.5 - p.distance(q.plot.center)).max(0.) * 2.0)
                .sum::<f64>();
            let ring = (p.distance(origin) - plaza.map_or(10.0, |p| p.radius + 7.0)).abs();
            let sector = p.distance(preferred);
            let shape = if outbuilding {
                road_fit * 1.7 + (c.anchor.clearing_radius_m * 0.62 - p.length()).abs() * 0.65
            } else {
                match c.archetype {
                    VillageArchetype::Courtyard => ring * 1.4 + sector * 0.26 + road_fit * 0.55,
                    VillageArchetype::LaneHamlet => road_fit * 1.65 + sector * 0.24 + ring * 0.20,
                    VillageArchetype::ForkMarket => ring * 0.8 + sector * 0.31 + road_fit * 1.0,
                }
            };
            let jitter =
                unit_random(key ^ p.x.to_bits().rotate_left(5) ^ p.y.to_bits().rotate_left(33))
                    * 1.4;
            (shape + spacing + jitter, p)
        })
        .collect::<Vec<_>>();
    scored.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then(a.1.x.total_cmp(&b.1.x))
            .then(a.1.y.total_cmp(&b.1.y))
    });
    scored.into_iter().map(|(_, p)| p).collect()
}

/// Validate the actual generated floor/stairs/door route using the production
/// support loader. The old terrain-only approach test cannot detect abrupt
/// stair transitions, authored walls or a neighbour's extended approach.
fn physical_entry_candidate(
    c: &Context<'_>,
    previous: &[WorldBuilding],
    previous_feet: &[Vec<DVec3>],
    candidate: &WorldBuilding,
) -> Option<Vec<DVec3>> {
    use crate::preview_world_support::WorldSupport;
    let mut buildings = previous.to_vec();
    buildings.push(candidate.clone());
    let homes = buildings
        .iter()
        .filter(|b| b.model.starts_with("villages/haeuser/"))
        .count();
    let mut world = WorldSupport::default();
    world
        .load_for_layout(
            c.terrain,
            c.layout,
            &VillageBuildings {
                seed: c.layout.seed(),
                village: c.anchor.id,
                homes,
                outbuilding: buildings.len() != homes,
                buildings,
            },
        )
        .ok()?;
    let actual = world.buildings().find(|b| b.id == candidate.id)?;
    // Adding a building must not invalidate previously proven routes. Old
    // world supports are unchanged; only the new authored support/collision
    // can affect their cached exact feet, so avoid repeating terrain queries.
    for foot in previous_feet.iter().flatten() {
        let d = foot.try_normalize()?;
        if actual.blocked(*foot)
            || actual
                .support_radius(d)
                .is_some_and(|r| r > foot.length() + 1e-8)
        {
            return None;
        }
    }
    let mut feet = Vec::new();
    let mut prior: Option<f64> = None;
    for pair in actual.route.windows(2) {
        let n = (pair[0].distance(pair[1]) * c.layout.radius_m() / ROUTE_SAMPLE_M)
            .ceil()
            .max(1.) as usize;
        for i in 0..=n {
            let d = pair[0].lerp(pair[1], i as f64 / n as f64).try_normalize()?;
            let foot = world.walkable_ground(c.terrain, d)?;
            let r = foot.length();
            if prior.is_some_and(|last| (r - last).abs() > PLAYER_STEP_M + 1e-8) {
                return None;
            }
            prior = Some(r);
            feet.push(foot);
        }
    }
    (!feet.is_empty()).then_some(feet)
}

fn choose_plot_v2(
    c: &Context<'_>,
    data: &CabinData,
    slot: u8,
    plaza: Option<&PlazaPlot>,
    occupied: &[Occupied],
    outbuilding: bool,
    previous: &[WorldBuilding],
    previous_feet: &[Vec<DVec3>],
) -> Option<(WorldBuilding, Occupied, Vec<DVec3>)> {
    let bounds = envelope(data);
    let slope = c.layout.settings().settlement_max_slope_deg;
    let path_slope = c.layout.settings().max_road_surface_slope_deg;
    for center in centers(c, plaza, occupied, slot, outbuilding) {
        let mut roads = c
            .roads
            .iter()
            .filter(|r| r.line.distance(center) < MAX_ENTRY_M + 8.)
            .copied()
            .collect::<Vec<_>>();
        roads.sort_by(|a, b| {
            a.line
                .distance(center)
                .total_cmp(&b.line.distance(center))
                .then(a.id.cmp(&b.id))
        });
        for road in roads.into_iter().take(3) {
            let Some(to_road) = (road.line.closest(center) - center).try_normalize() else {
                continue;
            };
            let to_plaza = plaza
                .and_then(|p| (p.center - center).try_normalize())
                .filter(|f| f.dot(to_road) > 0.25);
            let prefer_plaza = !outbuilding && c.archetype != VillageArchetype::LaneHamlet;
            let directions = if prefer_plaza {
                [to_plaza, Some(to_road)]
            } else {
                [Some(to_road), to_plaza]
            };
            let yaw = (unit_random(c.key ^ u64::from(slot).rotate_left(37) ^ center.x.to_bits())
                - 0.5)
                * 0.34;
            for direction in directions.into_iter().flatten() {
                for angle in [yaw, 0., -yaw] {
                    let front = rotate(direction, angle).normalize();
                    let plot = Plot {
                        center,
                        front,
                        bounds,
                    };
                    if plot
                        .corners()
                        .iter()
                        .any(|q| q.length() + 0.75 > c.anchor.clearing_radius_m)
                        || c.roads
                            .iter()
                            .any(|r| plot.distance_to(r.line) < r.half + ROAD_CLEARANCE_M)
                    {
                        continue;
                    }
                    let outside = plot.world(approach(data, bounds));
                    let entry = Segment {
                        a: outside,
                        b: road.line.closest(outside),
                    };
                    if plot.distance_to(entry) < 0.05
                        || outside.length() + ENTRY_CLEARANCE_M > c.anchor.clearing_radius_m
                        || entry.b.length() + ENTRY_CLEARANCE_M > c.anchor.clearing_radius_m
                    {
                        continue;
                    }
                    if let Some(p) = plaza {
                        // Leave the entire square open; residential walks
                        // may touch its annulus but never cross the well disk
                        // or let a building obstruct the pedestrian gate.
                        if plot_point_distance(plot, p.center) < p.radius + PLAZA_GAP_M
                            || plot.distance_to(p.approach) < ENTRY_CLEARANCE_M
                            || entry.distance(p.center) < WELL_PAD_RADIUS_M + ENTRY_CLEARANCE_M
                        {
                            continue;
                        }
                    }
                    if occupied.iter().any(|o| {
                        !plot.separated(o.plot)
                            || o.plot.distance_to(entry) < ENTRY_CLEARANCE_M
                            || plot.distance_to(o.entry) < ENTRY_CLEARANCE_M
                    }) {
                        continue;
                    }
                    let Some(relief) = foundation(c.terrain, c.chart, plot, slope) else {
                        continue;
                    };
                    let Some(entry_directions) = entry_clear(c.terrain, c.chart, entry, path_slope)
                    else {
                        continue;
                    };
                    let Some(joined) = c.layout.road_near(*entry_directions.last()?, 0.02) else {
                        continue;
                    };
                    let direction = c.chart.direction(center);
                    let ground_position = c.terrain.sample(direction)?.ground_position();
                    let candidate = WorldBuilding {
                        id: PlacementId {
                            seed: c.layout.seed(),
                            village: c.anchor.id,
                            slot,
                        },
                        model: data.model,
                        direction,
                        ground_position,
                        front_heading: c.chart.tangent(center, front),
                        footprint: bounds,
                        road: joined.road,
                        entry_directions,
                        foundation_relief_m: relief,
                    };
                    // Geometric eligibility is necessary but not sufficient.
                    // Keep the search order and try a real alternative on a
                    // failed support/step/door witness, not a fake flat pad.
                    let Some(feet) =
                        physical_entry_candidate(c, previous, previous_feet, &candidate)
                    else {
                        continue;
                    };
                    return Some((candidate, Occupied { plot, entry }, feet));
                }
            }
        }
    }
    None
}

struct Arrangement {
    buildings: Vec<WorldBuilding>,
    occupied: Vec<Occupied>,
    proven_feet: Vec<Vec<DVec3>>,
    homes: usize,
    outbuilding: bool,
    plaza: Option<PlazaPlot>,
}
impl Arrangement {
    fn try_outbuilding(&mut self, c: &Context<'_>, out_data: &[(usize, &CabinData)]) {
        for &(i, data) in out_data {
            if let Some((b, o, feet)) = choose_plot_v2(
                c,
                data,
                V2_OUTBUILDING_SLOT_BASE + i as u8,
                self.plaza.as_ref(),
                &self.occupied,
                true,
                &self.buildings,
                &self.proven_feet,
            ) {
                self.buildings.push(b);
                self.occupied.push(o);
                self.proven_feet.push(feet);
                self.outbuilding = true;
                break;
            }
        }
    }
}
fn arrange(c: &Context<'_>, plaza: Option<PlazaPlot>, out_first: bool) -> Arrangement {
    let mut homes = CABIN_DATA
        .iter()
        .enumerate()
        .filter(|(_, d)| d.model.starts_with("villages/haeuser/"))
        .collect::<Vec<_>>();
    homes.sort_by_key(|(i, _)| mix(c.key ^ (*i as u64).rotate_left(13)));
    let mut out = CABIN_DATA
        .iter()
        .filter(|d| d.model.starts_with("villages/nebengebaeude/"))
        .enumerate()
        .collect::<Vec<_>>();
    if c.key & 1 != 0 {
        out.reverse();
    }
    let mut a = Arrangement {
        buildings: Vec::new(),
        occupied: Vec::new(),
        proven_feet: Vec::new(),
        homes: 0,
        outbuilding: false,
        plaza,
    };
    if out_first {
        a.try_outbuilding(c, &out);
    }
    for (i, data) in homes {
        if a.homes == V2_TARGET_HOMES {
            break;
        }
        // V2 address range is distinct from all frozen v1 slots. Family
        // identity does not depend on packing search order or LOD.
        if let Some((b, o, feet)) = choose_plot_v2(
            c,
            data,
            V2_HOME_SLOT_BASE + i as u8,
            a.plaza.as_ref(),
            &a.occupied,
            false,
            &a.buildings,
            &a.proven_feet,
        ) {
            a.buildings.push(b);
            a.occupied.push(o);
            a.proven_feet.push(feet);
            a.homes += 1;
        }
    }
    if !out_first {
        a.try_outbuilding(c, &out);
    }
    a.buildings.sort_by_key(|b| b.id);
    a
}
fn arrangement_rank(a: &Arrangement) -> (bool, bool, bool, usize) {
    // A real small inhabited village wins over a plaza surrounded by too
    // few valid plots. Among viable villages favor the coherent open square,
    // a service building and then extra homes.
    (
        a.homes >= 3 && a.outbuilding,
        a.homes >= 3,
        a.plaza.is_some(),
        a.homes + usize::from(a.outbuilding),
    )
}

fn decor_anchors(c: &Context<'_>, a: &Arrangement) -> Vec<VillageDecorAnchor> {
    let Some(p) = &a.plaza else {
        return Vec::new();
    };
    let mut occupied_pads = vec![(p.center, WELL_PAD_RADIUS_M)];
    let mut result = vec![VillageDecorAnchor {
        slot: 0,
        kind: VillageDecorKind::Well,
        direction: p.world.center_direction,
        ground_position: p.world.ground_position,
        heading: c
            .chart
            .tangent(p.center, (p.approach.b - p.center).normalize()),
        max_radius_m: WELL_PAD_RADIUS_M,
    }];
    for (slot, kind, radius) in [
        (1, VillageDecorKind::Bench, 0.95),
        (2, VillageDecorKind::Bench, 0.95),
        (3, VillageDecorKind::Sign, 0.95),
        (4, VillageDecorKind::Planter, 1.10),
        (5, VillageDecorKind::Lantern, 0.90),
        (6, VillageDecorKind::Woodpile, 1.75),
        (7, VillageDecorKind::Mailbox, 0.40),
        (8, VillageDecorKind::Fence, 1.20),
    ] {
        let phase = unit_random(c.key ^ u64::from(slot).rotate_left(31)) * std::f64::consts::TAU;
        for i in 0..32 {
            let angle = phase + i as f64 * GOLDEN_ANGLE;
            // Keep every optional object *outside* the walkable disk, so
            // the central well never eliminates its accessible annulus.
            let center = p.center + dir2(angle) * (p.radius + radius + 0.35);
            if !clear_disk_from_roads(c, center, radius)
                || p.approach.distance(center) < radius + ENTRY_CLEARANCE_M
                || a.occupied.iter().any(|o| {
                    plot_point_distance(o.plot, center) < radius + PLAZA_GAP_M
                        || o.entry.distance(center) < radius + ENTRY_CLEARANCE_M
                })
                || occupied_pads
                    .iter()
                    .any(|(q, r)| q.distance(center) < r + radius + 0.4)
                || checked_ground_disk(c, center, radius).is_none()
            {
                continue;
            }
            let direction = c.chart.direction(center);
            let Some(sample) = c.terrain.sample(direction) else {
                continue;
            };
            result.push(VillageDecorAnchor {
                slot,
                kind,
                direction,
                ground_position: sample.ground_position(),
                heading: c.chart.tangent(center, (p.center - center).normalize()),
                max_radius_m: radius,
            });
            occupied_pads.push((center, radius));
            break;
        }
    }
    result
}

/// Explicit candidate for a *new* generation/profile only. This intentionally
/// does not replace place_village() or reinterpret any saved v1 identities.
pub fn place_village_v2(
    layout: &ForestLayout,
    terrain: &ForestTerrain,
    id: VillageId,
) -> Result<VillageLayoutV2, String> {
    if !layout.matches_terrain(terrain) {
        return Err("village profile mismatch".into());
    }
    if let Some(plan)=COOKED_V2.get().and_then(|get|get(layout,terrain,id)){return Ok(plan);}
    let anchor = *layout
        .villages()
        .iter()
        .find(|v| v.id == id)
        .ok_or("unknown village ID")?;
    if terrain
        .sample(anchor.direction)
        .is_none_or(|s| s.ground_position().distance(anchor.ground_position) > 1e-7)
    {
        return Err("village terrain profile mismatch".into());
    }
    let chart = Chart::new(anchor, layout.radius_m());
    let roads = local_roads(layout, chart, anchor.clearing_radius_m);
    let key = mix(layout.seed() ^ (id.0 as u64).rotate_left(31) ^ 0x5649_4c4c_4147_4532);
    let incident = roads
        .iter()
        .filter(|r| r.line.distance(DVec2::ZERO) < 1.)
        .count();
    let archetype = if incident >= 3 && key % 3 != 0 {
        VillageArchetype::ForkMarket
    } else if key & 1 == 0 {
        VillageArchetype::Courtyard
    } else {
        VillageArchetype::LaneHamlet
    };
    let c = Context {
        layout,
        terrain,
        anchor,
        chart,
        roads,
        key,
        archetype,
    };
    let plazas = select_plazas(&c);
    let mut best: Option<Arrangement> = None;
    for plaza in plazas.into_iter().map(Some).chain(std::iter::once(None)) {
        let a = arrange(&c, plaza.clone(), false);
        if a.homes >= V2_TARGET_HOMES && a.outbuilding && a.plaza.is_some() {
            best = Some(a);
            break;
        }
        if best
            .as_ref()
            .is_none_or(|b| arrangement_rank(&a) > arrangement_rank(b))
        {
            best = Some(a);
        }
        // Only use barn-first retry for a genuinely cramped candidate.
        if best
            .as_ref()
            .is_some_and(|a| a.homes >= 3 && a.outbuilding && a.plaza.is_some())
        {
            continue;
        }
        let a = arrange(&c, plaza, true);
        if best
            .as_ref()
            .is_none_or(|b| arrangement_rank(&a) > arrangement_rank(b))
        {
            best = Some(a);
        }
        if best
            .as_ref()
            .is_some_and(|a| a.homes >= V2_TARGET_HOMES && a.outbuilding && a.plaza.is_some())
        {
            break;
        }
    }
    let a = best.ok_or("no village composition candidates")?;
    let anchors = decor_anchors(&c, &a);
    Ok(VillageLayoutV2 {
        version: VILLAGE_LAYOUT_V2_VERSION,
        buildings: VillageBuildings {
            seed: layout.seed(),
            village: id,
            buildings: a.buildings,
            homes: a.homes,
            outbuilding: a.outbuilding,
        },
        archetype,
        plaza: a.plaza.map(|p| p.world),
        decor_anchors: anchors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::ForestLayoutSettings;
    use std::collections::BTreeSet;

    fn plot_of(chart: Chart, b: &WorldBuilding) -> Plot {
        let center = chart.project(b.direction).unwrap();
        let front = DVec2::new(
            b.front_heading.dot(chart.x) - center.x / chart.radius * b.front_heading.dot(chart.up),
            b.front_heading.dot(chart.z) - center.y / chart.radius * b.front_heading.dot(chart.up),
        )
        .normalize();
        Plot {
            center,
            front,
            bounds: b.footprint,
        }
    }

    fn actual(seed: u64, indices: &[usize]) {
        let terrain = ForestTerrain::new(seed, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        actual_layout(&terrain, &layout, seed, indices);
    }

    fn actual_layout(terrain: &ForestTerrain, layout: &ForestLayout, seed: u64, indices: &[usize]) {
        let mut archetypes = BTreeSet::new();
        let (mut inhabited, mut services, mut plazas, mut props, mut min_homes) =
            (0, 0, 0, 0, usize::MAX);
        for &index in indices {
            let anchor = layout.villages()[index];
            let old = super::super::place_village(&layout, &terrain, anchor.id).unwrap();
            let start = std::time::Instant::now();
            let v = place_village_v2(layout, terrain, anchor.id).unwrap();
            let build_us = start.elapsed().as_micros();
            assert_eq!(v.version, VILLAGE_LAYOUT_V2_VERSION);
            assert_eq!(v, place_village_v2(&layout, &terrain, anchor.id).unwrap());
            assert_eq!(
                old,
                super::super::place_village(&layout, &terrain, anchor.id).unwrap(),
                "explicit V2 must not affect old frozen placement"
            );
            archetypes.insert(v.archetype as u8);
            let chart = Chart::new(anchor, layout.radius_m());
            let c = Context {
                layout: &layout,
                terrain: &terrain,
                anchor,
                chart,
                roads: local_roads(&layout, chart, anchor.clearing_radius_m),
                key: 0,
                archetype: v.archetype,
            };
            let mut placed: Vec<Occupied> = Vec::new();
            let mut ids = BTreeSet::new();
            inhabited += usize::from(v.buildings.homes >= 3);
            min_homes = min_homes.min(v.buildings.homes);
            services += usize::from(v.buildings.outbuilding);
            for b in &v.buildings.buildings {
                let data = CABIN_DATA.iter().find(|d| d.model == b.model).unwrap();
                assert_eq!(b.footprint, envelope(data));
                assert_eq!(b.id.seed, seed);
                assert_eq!(b.id.village, anchor.id);
                assert!(ids.insert(b.id));
                assert!((32..38).contains(&b.id.slot) || (48..50).contains(&b.id.slot));
                assert!(old.buildings.iter().all(|other| other.id != b.id));
                let plot = plot_of(chart, b);
                assert!(
                    plot.corners()
                        .iter()
                        .all(|q| q.length() + 0.75 <= anchor.clearing_radius_m + 1e-7)
                );
                assert!(
                    c.roads
                        .iter()
                        .all(|r| plot.distance_to(r.line) >= r.half + ROAD_CLEARANCE_M - 1e-7)
                );
                assert!(
                    foundation(
                        &terrain,
                        chart,
                        plot,
                        layout.settings().settlement_max_slope_deg
                    )
                    .is_some()
                );
                assert!(
                    b.ground_position
                        .distance(terrain.sample(b.direction).unwrap().ground_position())
                        < 1e-7
                );
                let entry = Segment {
                    a: chart.project(b.entry_directions[0]).unwrap(),
                    b: chart.project(*b.entry_directions.last().unwrap()).unwrap(),
                };
                assert!(
                    entry_clear(
                        &terrain,
                        chart,
                        entry,
                        layout.settings().max_road_surface_slope_deg
                    )
                    .is_some()
                );
                assert!(plot.distance_to(entry) >= 0.05 - 1e-7);
                assert_eq!(
                    layout
                        .road_near(*b.entry_directions.last().unwrap(), 0.02)
                        .unwrap()
                        .road,
                    b.road
                );
                for o in &placed {
                    assert!(plot.separated(o.plot));
                    assert!(plot.distance_to(o.entry) >= ENTRY_CLEARANCE_M - 1e-7);
                    assert!(o.plot.distance_to(entry) >= ENTRY_CLEARANCE_M - 1e-7);
                }
                placed.push(Occupied { plot, entry });
            }
            // Independent production-support replay of every admitted route;
            // not just the cached candidate predicate. This tests final
            // neighbours and authored actor-body/door/step collisions.
            let mut world = crate::preview_world_support::WorldSupport::default();
            world
                .load_for_layout(terrain, layout, &v.buildings)
                .unwrap();
            for b in world.buildings() {
                let mut last: Option<f64> = None;
                for pair in b.route.windows(2) {
                    let n = (pair[0].distance(pair[1]) * layout.radius_m() / 0.05)
                        .ceil()
                        .max(1.) as usize;
                    for i in 0..=n {
                        let d = pair[0].lerp(pair[1], i as f64 / n as f64).normalize();
                        let foot = world.walkable_ground(terrain, d).unwrap_or_else(|| {
                            panic!("blocked physical route {:?} {}", b.id, b.model)
                        });
                        let r = foot.length();
                        assert!(
                            last.is_none_or(|old| (r - old).abs() <= 0.25 + 1e-8),
                            "unwalkable step {:?} {}",
                            b.id,
                            b.model
                        );
                        last = Some(r);
                    }
                }
            }
            if let Some(p) = &v.plaza {
                plazas += 1;
                let center = chart.project(p.center_direction).unwrap();
                assert!(
                    p.max_well_radius_m >= 1.916 && p.radius_m - p.max_well_radius_m >= 1.6 - 1e-7
                );
                assert!(checked_ground_disk(&c, center, p.radius_m).is_some());
                assert!(clear_disk_from_roads(&c, center, p.radius_m));
                let approach = Segment {
                    a: chart.project(p.road_approach[0]).unwrap(),
                    b: chart.project(*p.road_approach.last().unwrap()).unwrap(),
                };
                assert!((approach.a.distance(center) - p.radius_m).abs() < 1e-7);
                assert!(
                    entry_clear(
                        &terrain,
                        chart,
                        approach,
                        layout.settings().max_road_surface_slope_deg
                    )
                    .is_some()
                );
                assert_eq!(
                    layout
                        .road_near(*p.road_approach.last().unwrap(), 0.02)
                        .unwrap()
                        .road,
                    p.road
                );
                for o in &placed {
                    assert!(plot_point_distance(o.plot, center) >= p.radius_m + PLAZA_GAP_M - 1e-7);
                    assert!(o.plot.distance_to(approach) >= ENTRY_CLEARANCE_M - 1e-7);
                    assert!(
                        o.entry.distance(center) >= p.max_well_radius_m + ENTRY_CLEARANCE_M - 1e-7
                    );
                }
                let mut pads: Vec<(DVec2, f64)> = Vec::new();
                let mut role_slots = BTreeSet::new();
                assert!(
                    v.decor_anchors
                        .iter()
                        .any(|a| a.kind == VillageDecorKind::Well && a.slot == 0)
                );
                for a in &v.decor_anchors {
                    props += 1;
                    assert!(role_slots.insert(a.slot));
                    assert!(a.heading.dot(a.direction).abs() < 1e-9);
                    assert!(
                        a.ground_position
                            .distance(terrain.sample(a.direction).unwrap().ground_position())
                            < 1e-7
                    );
                    let q = chart.project(a.direction).unwrap();
                    let radius = a.max_radius_m;
                    assert!(checked_ground_disk(&c, q, radius).is_some());
                    assert!(clear_disk_from_roads(&c, q, radius));
                    if a.kind == VillageDecorKind::Well {
                        assert!(q.distance(center) < 1e-7 && radius == p.max_well_radius_m);
                    } else {
                        assert!(q.distance(center) >= p.radius_m + radius + 0.35 - 1e-7);
                        assert!(approach.distance(q) >= radius + ENTRY_CLEARANCE_M - 1e-7);
                    }
                    assert!(placed.iter().all(|o| plot_point_distance(o.plot, q)
                        >= radius + PLAZA_GAP_M - 1e-7
                        && o.entry.distance(q) >= radius + ENTRY_CLEARANCE_M - 1e-7));
                    assert!(
                        pads.iter()
                            .all(|(q0, r)| q.distance(*q0) >= r + radius + 0.4 - 1e-7)
                    );
                    pads.push((q, radius));
                }
            } else {
                assert!(v.decor_anchors.is_empty());
            }
            println!(
                "VILLAGE_V2 seed={seed} id={} archetype={:?} homes={} service={} plaza={} prop_pads={} build_us={build_us}",
                anchor.id.0,
                v.archetype,
                v.buildings.homes,
                v.buildings.outbuilding,
                v.plaza.is_some(),
                v.decor_anchors.len()
            );
        }
        println!(
            "VILLAGE_V2_SUMMARY seed={seed} tested={} inhabited={inhabited} services={services} plaza={plazas} prop_pads={props} min_homes={min_homes} archetypes={}",
            indices.len(),
            archetypes.len()
        );
        assert_eq!(inhabited, indices.len());
        assert_eq!(services, indices.len());
        assert!(plazas >= indices.len() * 3 / 4);
        if indices.len() >= 6 {
            assert!(archetypes.len() >= 2);
        }
    }

    #[test]
    fn actual_organic_villages_on_seed42() {
        actual(42, &[0, 1, 2, 3, 6, 9, 12, 15, 18, 21]);
    }
    #[test]
    fn actual_organic_villages_on_seed95() {
        actual(95, &[0, 3, 6, 9, 13, 17, 21]);
    }
    #[test]
    fn actual_organic_villages_on_typed_small_and_medium_worlds() {
        use crate::terrain::{ForestTerrainSettings, SelectedPlanetRecipe};
        for (size_id, radius, raster, n, villages, links, sub, indices) in [
            (0, 1000., 131_072, 28, 6, 2, 8, [0, 2, 4]),
            (1, 2000., 262_144, 56, 24, 5, 8, [0, 7, 17]),
        ] {
            let settings = ForestLayoutSettings {
                graph_face_side: n,
                village_count: villages,
                additional_links: links,
                vegetation_subdivisions: sub,
                ..Default::default()
            };
            let terrain = ForestTerrain::with_selected_recipe(
                42,
                radius,
                ForestTerrainSettings::default(),
                SelectedPlanetRecipe {
                    size_id,
                    version: 1,
                    face_resolution: raster,
                    graph_face_side: n,
                    village_count: villages,
                    additional_links: links,
                    vegetation_subdivisions: sub,
                    biome_version: crate::terrain::biome::BIOME_RECIPE_VERSION,
                },
            )
            .unwrap();
            let layout = ForestLayout::new(&terrain, settings).unwrap();
            println!("VILLAGE_V2_TYPED size={size_id} radius={radius}");
            actual_layout(&terrain, &layout, 42, &indices);
        }
    }

    #[test]
    fn v2_rejects_foreign_terrain_and_unknown_villages() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let foreign = ForestTerrain::new(43, 2000.).unwrap();
        assert_eq!(
            place_village_v2(&layout, &foreign, layout.villages()[0].id).unwrap_err(),
            "village profile mismatch"
        );
        assert_eq!(
            place_village_v2(&layout, &terrain, VillageId(u32::MAX)).unwrap_err(),
            "unknown village ID"
        );
    }
}
// Dispatch is registered exclusively after verified curated-world admission.
type CookedV2=fn(&ForestLayout,&ForestTerrain,VillageId)->Option<VillageLayoutV2>;
static COOKED_V2:std::sync::OnceLock<CookedV2>=std::sync::OnceLock::new();
impl VillageLayoutV2{
    pub(crate) fn install_cooked(get:CookedV2){let _=COOKED_V2.set(get);}
}
