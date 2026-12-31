//! E244 deterministic world placements from actual E246 collision envelopes.
//! No new asset shape, no hardcoded preview village. Positions and access
//! corridors are in body space and retain seed/village/slot identity.

use crate::layout::{ForestLayout, RoadId, VillageAnchor, VillageId};
use crate::terrain::{ForestTerrain, WaterKind};
use bevy::math::{DVec2, DVec3};

#[path = "preview_building_data.rs"]
mod building_data;
use building_data::{CABIN_DATA, CabinData};

// Separate explicitly selected new-world recipe. The frozen v1 placement
// function and all of its current save/replica consumers remain unchanged.
#[path = "world_design/village_layout.rs"]
mod village_layout;
pub use village_layout::{
    place_village_v2, VillageArchetype, VillageDecorAnchor, VillageDecorKind,
    VillageLayoutV2, VillagePlaza, VILLAGE_LAYOUT_V2_VERSION,
};

const TARGET_HOMES: usize = 3;
const GRID_STEP_M: f64 = 2.0;
const BUILDING_CLEARANCE_M: f64 = 0.8;
const ENTRY_CLEARANCE_M: f64 = 0.65;
const ROAD_CLEARANCE_M: f64 = 0.6;
const MAX_ENTRY_M: f64 = 15.0;
const MAX_FOUNDATION_RELIEF_M: f64 = 1.8;
const GROUND_SAMPLE_M: f64 = 0.8;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub struct PlacementId {
    pub seed: u64,
    pub village: VillageId,
    pub slot: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    pub min: DVec2,
    pub max: DVec2,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorldBuilding {
    pub id: PlacementId,
    pub model: &'static str,
    pub direction: DVec3,
    pub ground_position: DVec3,
    /// Front (-Z in the authored model); tangent in the global body frame.
    pub front_heading: DVec3,
    pub footprint: Footprint,
    pub road: RoadId,
    /// Direction samples from outside the authored approach to the road.
    pub entry_directions: Vec<DVec3>,
    /// Original fixed-earth elevations, before the existing foundation adaptor.
    pub foundation_relief_m: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VillageBuildings {
    pub seed: u64,
    pub village: VillageId,
    pub buildings: Vec<WorldBuilding>,
    pub homes: usize,
    pub outbuilding: bool,
}

#[derive(Clone, Copy)]
struct Chart {
    up: DVec3,
    x: DVec3,
    z: DVec3,
    radius: f64,
}
impl Chart {
    fn new(v: VillageAnchor, radius: f64) -> Self {
        let up = v.direction.normalize();
        let z = v.access_heading.normalize();
        let x = up.cross(z).normalize();
        Self { up, x, z, radius }
    }
    fn direction(self, p: DVec2) -> DVec3 {
        (self.up * self.radius + self.x * p.x + self.z * p.y).normalize()
    }
    fn project(self, q: DVec3) -> Option<DVec2> {
        let w = q.dot(self.up);
        (w > 0.).then(|| DVec2::new(q.dot(self.x), q.dot(self.z)) * self.radius / w)
    }
    fn tangent(self, p: DVec2, heading: DVec2) -> DVec3 {
        let q = self.direction(p);
        let raw = self.x * heading.x + self.z * heading.y;
        (raw - q * raw.dot(q)).normalize()
    }
}

#[derive(Clone, Copy, Debug)]
struct Segment {
    a: DVec2,
    b: DVec2,
}
impl Segment {
    fn closest(self, p: DVec2) -> DVec2 {
        let d = self.b - self.a;
        let t = if d.length_squared() > 0. {
            ((p - self.a).dot(d) / d.length_squared()).clamp(0., 1.)
        } else {
            0.
        };
        self.a + d * t
    }
    fn distance(self, p: DVec2) -> f64 {
        p.distance(self.closest(p))
    }
    fn distance_to(self, other: Self) -> f64 {
        // 2D closed line intersection, otherwise nearest endpoint projection.
        let a = self.b - self.a;
        let b = other.b - other.a;
        let denom = a.perp_dot(b);
        if denom.abs() > 1e-12 {
            let d = other.a - self.a;
            let t = d.perp_dot(b) / denom;
            let u = d.perp_dot(a) / denom;
            if (0. ..=1.).contains(&t) && (0. ..=1.).contains(&u) {
                return 0.;
            }
        }
        self.distance(other.a)
            .min(self.distance(other.b))
            .min(other.distance(self.a))
            .min(other.distance(self.b))
    }
}
#[derive(Clone, Copy)]
struct Road {
    id: RoadId,
    line: Segment,
    half: f64,
}

#[derive(Clone, Copy)]
struct Plot {
    center: DVec2,
    front: DVec2,
    bounds: Footprint,
}
impl Plot {
    fn right(self) -> DVec2 {
        DVec2::new(-self.front.y, self.front.x)
    }
    fn world(self, p: DVec2) -> DVec2 {
        self.center + self.right() * p.x - self.front * p.y
    }
    fn local(self, p: DVec2) -> DVec2 {
        let d = p - self.center;
        DVec2::new(d.dot(self.right()), -d.dot(self.front))
    }
    fn corners(self) -> [DVec2; 4] {
        let b = self.bounds;
        [
            self.world(b.min),
            self.world(DVec2::new(b.max.x, b.min.y)),
            self.world(b.max),
            self.world(DVec2::new(b.min.x, b.max.y)),
        ]
    }
    fn contains(self, p: DVec2) -> bool {
        let p = self.local(p);
        let b = self.bounds;
        p.x >= b.min.x && p.x <= b.max.x && p.y >= b.min.y && p.y <= b.max.y
    }
    fn edges(self) -> [Segment; 4] {
        let c = self.corners();
        std::array::from_fn(|i| Segment {
            a: c[i],
            b: c[(i + 1) % 4],
        })
    }
    fn distance_to(self, s: Segment) -> f64 {
        if self.contains(s.a) || self.contains(s.b) {
            return 0.;
        }
        self.edges()
            .into_iter()
            .map(|e| e.distance_to(s))
            .fold(f64::INFINITY, f64::min)
    }
    fn separated(self, other: Self) -> bool {
        // Separating-axis theorem with explicit gap around both collision bounds.
        let a = self.corners();
        let b = other.corners();
        [self.front, self.right(), other.front, other.right()]
            .into_iter()
            .any(|axis| {
                let extent = |corners: [DVec2; 4]| {
                    corners
                        .into_iter()
                        .map(|p| p.dot(axis))
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                            (lo.min(v), hi.max(v))
                        })
                };
                let (a0, a1) = extent(a);
                let (b0, b1) = extent(b);
                a1 + BUILDING_CLEARANCE_M <= b0 || b1 + BUILDING_CLEARANCE_M <= a0
            })
    }
}

#[derive(Clone, Copy)]
struct Occupied {
    plot: Plot,
    entry: Segment,
}

fn envelope(data: &CabinData) -> Footprint {
    let mut min = DVec2::splat(f64::INFINITY);
    let mut max = DVec2::splat(f64::NEG_INFINITY);
    let mut add = |a: DVec2, b: DVec2| {
        min = min.min(a);
        max = max.max(b);
    };
    for b in data.boxes {
        let a = b.bounds;
        add(
            DVec2::new(a[0] as f64, a[4] as f64),
            DVec2::new(a[1] as f64, a[5] as f64),
        );
    }
    for c in data.cylinders {
        let a = c.bounds;
        let p = DVec2::new(a[0] as f64, a[1] as f64);
        add(p - DVec2::splat(a[2] as f64), p + DVec2::splat(a[2] as f64));
    }
    for d in data.doors {
        // Collision envelope conservatively includes the entire authored
        // horizontal door sweep, not just its default closed pose.
        let p = DVec2::new(d.hinge[0] as f64, d.hinge[2] as f64);
        let r = (d.leaf[0].abs().max(d.leaf[1].abs()) as f64)
            .hypot(d.depth[0].abs().max(d.depth[1].abs()) as f64);
        add(p - DVec2::splat(r), p + DVec2::splat(r));
    }
    Footprint { min, max }
}

fn approach(data: &CabinData, b: Footprint) -> DVec2 {
    let x = data
        .boxes
        .iter()
        .find(|x| x.name == "Stufe")
        .map(|x| (x.bounds[0] + x.bounds[1]) as f64 * 0.5)
        .or_else(|| {
            data.targets
                .iter()
                .find(|(n, _)| n.starts_with("vor_"))
                .map(|(_, p)| p[0] as f64)
        })
        .unwrap_or(0.);
    DVec2::new(x, b.min.y - 0.8)
}

fn mix(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58476d1ce4e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

fn local_roads(layout: &ForestLayout, chart: Chart, clearing: f64) -> Vec<Road> {
    layout
        .roads()
        .iter()
        .filter_map(|r| {
            let line = Segment {
                a: chart.project(r.start)?,
                b: chart.project(r.end)?,
            };
            // Actual arcs are straight in the local gnomonic chart. This margin
            // includes all lines which could intersect any candidate/entry belt.
            if line.distance(DVec2::ZERO) > clearing + MAX_ENTRY_M + r.half_width_m + 2. {
                return None;
            }
            Some(Road {
                id: r.id,
                line,
                half: r.half_width_m * 1.01,
            })
        })
        .collect()
}

fn dry_sample(terrain: &ForestTerrain, chart: Chart, p: DVec2, max_slope: f64) -> Option<f64> {
    let sample = terrain.sample(chart.direction(p))?;
    (sample.water == WaterKind::Dry && sample.slope_radians().to_degrees() <= max_slope)
        .then_some(sample.elevation_m)
}

fn foundation(terrain: &ForestTerrain, chart: Chart, plot: Plot, slope: f64) -> Option<f64> {
    let size = plot.bounds.max - plot.bounds.min;
    let nx = (size.x / GROUND_SAMPLE_M).ceil().max(1.) as usize;
    let nz = (size.y / GROUND_SAMPLE_M).ceil().max(1.) as usize;
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for iz in 0..=nz {
        for ix in 0..=nx {
            let p = plot.world(
                plot.bounds.min
                    + DVec2::new(
                        size.x * ix as f64 / nx as f64,
                        size.y * iz as f64 / nz as f64,
                    ),
            );
            let y = dry_sample(terrain, chart, p, slope)?;
            low = low.min(y);
            high = high.max(y);
            if high - low > MAX_FOUNDATION_RELIEF_M {
                return None;
            }
        }
    }
    Some(high - low)
}

fn entry_clear(
    terrain: &ForestTerrain,
    chart: Chart,
    entry: Segment,
    slope: f64,
) -> Option<Vec<DVec3>> {
    let length = entry.a.distance(entry.b);
    if length > MAX_ENTRY_M || length < 0.05 {
        return None;
    }
    let n = (length / GROUND_SAMPLE_M).ceil().max(1.) as usize;
    let width = (entry.b - entry.a).normalize().perp() * ENTRY_CLEARANCE_M;
    let mut points = Vec::with_capacity(n + 1);
    let mut prior: Option<f64> = None;
    for i in 0..=n {
        let p = entry.a.lerp(entry.b, i as f64 / n as f64);
        let y = dry_sample(terrain, chart, p, slope)?;
        if let Some(previous) = prior {
            if ((y - previous) / (length / n as f64))
                .atan()
                .to_degrees()
                .abs()
                > slope
            {
                return None;
            }
        }
        prior = Some(y);
        dry_sample(terrain, chart, p + width, slope)?;
        dry_sample(terrain, chart, p - width, slope)?;
        points.push(chart.direction(p));
    }
    Some(points)
}

fn candidates(radius: f64, key: u64) -> Vec<DVec2> {
    let n = (radius / GRID_STEP_M).ceil() as i32;
    let angle = (mix(key) as f64 / u64::MAX as f64) * std::f64::consts::TAU;
    let (sin, cos) = angle.sin_cos();
    let mut out = Vec::new();
    for z in -n..=n {
        for x in -n..=n {
            let p = DVec2::new(x as f64, z as f64) * GRID_STEP_M;
            if p.length() > radius || p.length() < 3. {
                continue;
            }
            let q = DVec2::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos);
            out.push((
                mix(key ^ (x as u64).rotate_left(17) ^ (z as u64).rotate_left(41)),
                q,
            ));
        }
    }
    out.sort_by_key(|(k, _)| *k);
    out.into_iter().map(|(_, p)| p).collect()
}

fn choose_plot(
    data: &CabinData,
    slot: u8,
    key: u64,
    anchor: VillageAnchor,
    chart: Chart,
    layout: &ForestLayout,
    terrain: &ForestTerrain,
    roads: &[Road],
    occupied: &[Occupied],
) -> Option<(WorldBuilding, Occupied)> {
    let bounds = envelope(data);
    let slope = layout.settings().settlement_max_slope_deg;
    let path_slope = layout.settings().max_road_surface_slope_deg;
    for center in candidates(anchor.clearing_radius_m, key) {
        let Some(road) = roads.iter().min_by(|a, b| {
            a.line
                .distance(center)
                .total_cmp(&b.line.distance(center))
                .then(a.id.cmp(&b.id))
        }) else {
            continue;
        };
        let join = road.line.closest(center);
        let Some(front) = (join - center).try_normalize() else {
            continue;
        };
        let plot = Plot {
            center,
            front,
            bounds,
        };
        if plot
            .corners()
            .iter()
            .any(|p| p.length() + 0.75 > anchor.clearing_radius_m)
        {
            continue;
        }
        if roads
            .iter()
            .any(|r| plot.distance_to(r.line) < r.half + ROAD_CLEARANCE_M)
        {
            continue;
        }
        let outside = plot.world(approach(data, bounds));
        let road_point = road.line.closest(outside);
        let entry = Segment {
            a: outside,
            b: road_point,
        };
        if plot.distance_to(entry) < 0.05 {
            continue;
        }
        if occupied.iter().any(|o| {
            !plot.separated(o.plot)
                || o.plot.distance_to(entry) < ENTRY_CLEARANCE_M
                || plot.distance_to(o.entry) < ENTRY_CLEARANCE_M
        }) {
            continue;
        }
        let Some(relief) = foundation(terrain, chart, plot, slope) else {
            continue;
        };
        let Some(entry_directions) = entry_clear(terrain, chart, entry, path_slope) else {
            continue;
        };
        let direction = chart.direction(center);
        let road_end = *entry_directions.last().unwrap();
        let Some(joined_road) = layout.road_near(road_end, 0.02) else {
            continue;
        };
        let ground_position = terrain.sample(direction)?.ground_position();
        let world = WorldBuilding {
            id: PlacementId {
                seed: layout.seed(),
                village: anchor.id,
                slot,
            },
            model: data.model,
            direction,
            ground_position,
            front_heading: chart.tangent(center, front),
            footprint: bounds,
            road: joined_road.road,
            entry_directions,
            foundation_relief_m: relief,
        };
        return Some((world, Occupied { plot, entry }));
    }
    None
}

/// Stable per-village demand generation. A site with insufficient usable
/// terrain returns fewer buildings explicitly, rather than forcing overlap,
/// submerged cabins or inaccessible doors. Caller can inspect homes/outbuilding.
pub fn place_village(
    layout: &ForestLayout,
    terrain: &ForestTerrain,
    id: VillageId,
) -> Result<VillageBuildings, String> {
    if !layout.matches_terrain(terrain) {
        return Err("village profile mismatch".into());
    }
    if terrain.selected_planet_recipe().is_some_and(|r| r.version()==2) {
        return place_village_v2(layout,terrain,id).map(|p|p.buildings);
    }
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
    let key = mix(layout.seed() ^ (id.0 as u64).rotate_left(31));
    let (mut buildings, mut occupied) = (Vec::new(), Vec::new());
    let home_data: Vec<_> = CABIN_DATA
        .iter()
        .filter(|d| d.model.starts_with("villages/haeuser/"))
        .collect();
    let mut order: Vec<_> = (0..home_data.len()).collect();
    order.sort_by_key(|&i| mix(key ^ i as u64));
    let mut outbuilding = false;
    // Large outbuilding first, alternating authored barn/shed and falling
    // back to the other if the preferred footprint has no valid plot.
    let mut out_data: Vec<_> = CABIN_DATA
        .iter()
        .filter(|d| d.model.starts_with("villages/nebengebaeude/"))
        .collect();
    if key & 1 != 0 {
        out_data.reverse();
    }
    for data in out_data {
        if let Some((b, o)) = choose_plot(
            data,
            0,
            key ^ 0x5678,
            anchor,
            chart,
            layout,
            terrain,
            &roads,
            &occupied,
        ) {
            buildings.push(b);
            occupied.push(o);
            outbuilding = true;
            break;
        }
    }
    let mut homes = 0;
    for i in order {
        if homes == TARGET_HOMES {
            break;
        }
        let data = home_data[i];
        let slot = 1 + i as u8; // Identity tied to approved family, not search order.
        if let Some((b, o)) = choose_plot(
            data,
            slot,
            key ^ (slot as u64).rotate_left(19),
            anchor,
            chart,
            layout,
            terrain,
            &roads,
            &occupied,
        ) {
            buildings.push(b);
            occupied.push(o);
            homes += 1;
        }
    }
    buildings.sort_by_key(|b| b.id);
    Ok(VillageBuildings {
        seed: layout.seed(),
        village: id,
        buildings,
        homes,
        outbuilding,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::ForestLayoutSettings;
    use std::collections::BTreeSet;

    #[test]
    fn exact_collision_envelope_all_approved_families() {
        assert_eq!(CABIN_DATA.len(), 8);
        for data in CABIN_DATA {
            let b = envelope(data);
            assert!(b.min.x < b.max.x && b.min.y < b.max.y);
            for item in data.boxes {
                let x = item.bounds;
                assert!(
                    b.min.x <= x[0] as f64
                        && b.max.x >= x[1] as f64
                        && b.min.y <= x[4] as f64
                        && b.max.y >= x[5] as f64
                );
            }
            assert!(approach(data, b).y < b.min.y);
        }
    }

    #[test]
    fn village_rejects_moisture_only_profile_change() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let anchor = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let mut settings = terrain.settings();
        settings.moisture_wavelength_m *= 1.1;
        let foreign = ForestTerrain::with_settings(42, 2000., settings).unwrap();

        // The previous seed/radius and anchor-height checks cannot detect
        // this change to the water and ecology contract.
        assert_eq!(
            terrain.sample(anchor.direction).unwrap().ground_position(),
            foreign.sample(anchor.direction).unwrap().ground_position()
        );
        assert!(!layout.matches_terrain(&foreign));
        assert_eq!(
            place_village(&layout, &foreign, anchor.id).unwrap_err(),
            "village profile mismatch"
        );
    }

    fn actual(seed: u64) {
        let terrain = ForestTerrain::new(seed, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let mut total_homes = 0;
        let mut total_out = 0;
        let mut families = BTreeSet::new();
        let mut ids = BTreeSet::new();
        let mut minimum = usize::MAX;
        for anchor in layout.villages() {
            let v = place_village(&layout, &terrain, anchor.id).unwrap();
            assert_eq!(v, place_village(&layout, &terrain, anchor.id).unwrap());
            total_homes += v.homes;
            total_out += usize::from(v.outbuilding);
            minimum = minimum.min(v.homes);
            let chart = Chart::new(*anchor, layout.radius_m());
            let mut placed = Vec::<Occupied>::new();
            for b in v.buildings {
                families.insert(b.model);
                assert!(ids.insert(b.id));
                assert_eq!(b.id.village, anchor.id);
                assert_eq!(b.id.seed, seed);
                assert!(b.foundation_relief_m <= MAX_FOUNDATION_RELIEF_M);
                let center = chart.project(b.direction).unwrap();
                // Recover projected heading from body tangent differential.
                let front = DVec2::new(
                    b.front_heading.dot(chart.x)
                        - center.x / chart.radius * b.front_heading.dot(chart.up),
                    b.front_heading.dot(chart.z)
                        - center.y / chart.radius * b.front_heading.dot(chart.up),
                )
                .normalize();
                let plot = Plot {
                    center,
                    front,
                    bounds: b.footprint,
                };
                let entry = Segment {
                    a: chart.project(b.entry_directions[0]).unwrap(),
                    b: chart.project(*b.entry_directions.last().unwrap()).unwrap(),
                };
                for o in &placed {
                    assert!(plot.separated(o.plot));
                    assert!(plot.distance_to(o.entry) >= ENTRY_CLEARANCE_M - 1e-7);
                    assert!(o.plot.distance_to(entry) >= ENTRY_CLEARANCE_M - 1e-7);
                }
                placed.push(Occupied { plot, entry });
                let extent = plot.bounds.max - plot.bounds.min;
                let nx = extent.x.ceil() as usize;
                let nz = extent.y.ceil() as usize;
                for iz in 0..=nz {
                    for ix in 0..=nx {
                        let p = plot.world(
                            plot.bounds.min
                                + DVec2::new(
                                    extent.x * ix as f64 / nx as f64,
                                    extent.y * iz as f64 / nz as f64,
                                ),
                        );
                        assert_eq!(
                            terrain.sample(chart.direction(p)).unwrap().water,
                            WaterKind::Dry
                        );
                        assert!(p.length() <= anchor.clearing_radius_m);
                        assert!(
                            layout
                                .road_near(chart.direction(p), ROAD_CLEARANCE_M - 0.01)
                                .is_none()
                        );
                    }
                }
                assert_eq!(terrain.sample(b.direction).unwrap().water, WaterKind::Dry);
                for q in &b.entry_directions {
                    assert_eq!(terrain.sample(*q).unwrap().water, WaterKind::Dry);
                }
                assert_eq!(
                    layout
                        .road_near(*b.entry_directions.last().unwrap(), 0.02)
                        .unwrap()
                        .road,
                    b.road
                );
            }
        }
        println!(
            "seed {seed}: homes={total_homes}, outbuildings={total_out}, minimum homes={minimum}, families={}",
            families.len()
        );
        assert_eq!(total_homes, layout.villages().len() * TARGET_HOMES);
        assert_eq!(total_out, layout.villages().len());
        assert_eq!(families.len(), 8);
    }

    #[test]
    fn actual_seed42() {
        actual(42);
    }
    #[test]
    fn actual_seed95() {
        actual(95);
    }
    #[test]
    fn actual_seed237() {
        actual(237);
    }
}
