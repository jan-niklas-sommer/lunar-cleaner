//! E244 deterministic world-scale settlement, path and vegetation layout.
//! Coarse graph is generation scratch only. All positions are body-space unit
//! directions from E242. Version + seed/profile + settings define persistent
//! identity; frost, camera state and mesh LOD never enter the recipe.
use crate::terrain::{ForestTerrain, ForestTerrainSettings, TerrainSample, WaterKind};
use bevy::math::DVec3;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, VecDeque};

#[path = "road_proximity_index.rs"]
mod road_proximity_index;

pub const FOREST_LAYOUT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForestLayoutSettings {
    pub graph_face_side: u16,
    pub village_count: u16,
    pub village_min_spacing_m: f64,
    pub settlement_radius_m: f64,
    pub settlement_max_slope_deg: f64,
    pub settlement_max_relief_m: f64,
    pub road_half_width_m: f64,
    pub trail_half_width_m: f64,
    pub max_road_grade_deg: f64,
    pub max_road_surface_slope_deg: f64,
    pub route_sample_step_m: f64,
    pub shoreline_margin_m: f64,
    pub additional_links: u16,
    pub vegetation_subdivisions: u8,
}

impl Default for ForestLayoutSettings {
    fn default() -> Self {
        // Provisional E244 profile for R=2000 m. E247/E248 should load
        // these world-generation values from their frozen world profile.
        Self {
            graph_face_side: 56,
            village_count: 24,
            village_min_spacing_m: 450.,
            settlement_radius_m: 24.,
            settlement_max_slope_deg: 11.,
            settlement_max_relief_m: 6.5,
            road_half_width_m: 2.2,
            trail_half_width_m: 1.1,
            max_road_grade_deg: 14.,
            max_road_surface_slope_deg: 18.,
            route_sample_step_m: 2.5,
            shoreline_margin_m: 0.30,
            additional_links: 5,
            vegetation_subdivisions: 8,
        }
    }
}

impl ForestLayoutSettings {
    pub fn validate(self, radius: f64) -> Result<(), &'static str> {
        if !radius.is_finite() || radius <= 0. {
            return Err("layout radius");
        }
        if !(12..=128).contains(&self.graph_face_side)
            || !(2..=128).contains(&self.village_count)
            || self.additional_links > self.village_count
            || !(2..=32).contains(&self.vegetation_subdivisions)
        {
            return Err(
                "graph_face_side / village_count / additional_links / vegetation_subdivisions",
            );
        }
        for (name, value) in [
            ("village_min_spacing_m", self.village_min_spacing_m),
            ("settlement_radius_m", self.settlement_radius_m),
            ("settlement_max_relief_m", self.settlement_max_relief_m),
            ("road_half_width_m", self.road_half_width_m),
            ("trail_half_width_m", self.trail_half_width_m),
            ("route_sample_step_m", self.route_sample_step_m),
        ] {
            if !value.is_finite() || value <= 0. {
                return Err(name);
            }
        }
        for (name, value) in [
            ("settlement_max_slope_deg", self.settlement_max_slope_deg),
            ("max_road_grade_deg", self.max_road_grade_deg),
            (
                "max_road_surface_slope_deg",
                self.max_road_surface_slope_deg,
            ),
        ] {
            if !value.is_finite() || !(1.0..=45.0).contains(&value) {
                return Err(name);
            }
        }
        if !self.shoreline_margin_m.is_finite() || self.shoreline_margin_m < 0. {
            return Err("shoreline_margin_m");
        }
        if self.trail_half_width_m > self.road_half_width_m
            || self.road_half_width_m > self.settlement_radius_m
            || self.settlement_radius_m >= self.village_min_spacing_m * 0.45
            || self.village_min_spacing_m >= radius * 2.
            || self.max_road_grade_deg > self.max_road_surface_slope_deg
            || self.route_sample_step_m > radius / 20.
            || radius / self.graph_face_side as f64 / self.route_sample_step_m > 400.
            || self.road_half_width_m > radius / 30.
            || radius / (self.graph_face_side as f64) < 2.0 * self.road_half_width_m
        {
            return Err("incompatible spherical layout distances/grades");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VillageId(pub u32);
/// Sorted pair of coarse node IDs, independent of direction of travel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RoadId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VegetationId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoadKind {
    CountryLane,
    Footpath,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VillageAnchor {
    pub id: VillageId,
    pub node: NodeId,
    pub direction: DVec3,
    pub ground_position: DVec3,
    /// Heading in the tangent plane toward first stable road connection.
    pub access_heading: DVec3,
    pub is_homebase: bool,
    pub clearing_radius_m: f64,
    pub sampled_max_slope_deg: f64,
    pub sampled_relief_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadSegment {
    pub id: RoadId,
    pub from: NodeId,
    pub to: NodeId,
    pub start: DVec3,
    pub end: DVec3,
    pub kind: RoadKind,
    pub half_width_m: f64,
    pub length_m: f64,
    pub sampled_max_grade_deg: f64,
    pub sampled_max_surface_slope_deg: f64,
    pub sampled_min_elevation_m: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadProximity {
    pub road: RoadId,
    pub kind: RoadKind,
    pub centerline_distance_m: f64,
    pub half_width_m: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutSample {
    pub village: Option<VillageId>,
    pub road: Option<RoadProximity>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VegetationKind {
    Conifer,
    Broadleaf,
    Birch,
    Understory,
    Deadwood,
    Meadow,
    ShorePlant,
// E290_LAYOUT_EXTENSION_BEGIN
    // Selected habitat roles with distinct palettes of approved low plants.
    FlowerMeadow,
    Alpine,
    Tundra,
    Arid,
    AridRock,
// E290_LAYOUT_EXTENSION_END
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VegetationAnchor {
    pub id: VegetationId,
    pub direction: DVec3,
    pub ground_position: DVec3,
    pub kind: VegetationKind,
    pub yaw_radians: f64,
    pub scale_hint: f64,
}

// Derived broad phase only. Euclidean chord distance on unit directions is
// independent of cube face/longitude. Triangle inequality gives a conservative
// intersection test for two spherical caps. The same 1e-12 dot tolerance as
// road_near increases the chord by at most sqrt(2e-12); additional slack covers
// ordinary unit-vector, short-arc orientation and BVH arithmetic roundoff.
// Exact existing arc/edge predicates and ID ordering remain authoritative.
const INDEX_CHORD_PAD: f64 = 2.0e-6;
fn angular_chord(angle: f64) -> f64 {
    2. * (angle.min(std::f64::consts::PI) * 0.5).sin()
}
#[derive(Clone, Copy)]
struct CapEntry {
    index: usize,
    center: DVec3,
    reach: f64,
}
impl CapEntry {
    fn new(index: usize, center: DVec3, angle: f64) -> Option<Self> {
        if !angle.is_finite() || !(0. ..=1.5).contains(&angle)
            || !center.is_finite() || (center.length_squared()-1.).abs()>1e-10 {
            return None;
        }
        Some(Self { index, center, reach: angular_chord(angle) + INDEX_CHORD_PAD })
    }
}
enum CapChildren {
    Leaf(Box<[CapEntry]>),
    Branch(Box<CapNode>, Box<CapNode>),
}
struct CapNode {
    min: DVec3,
    max: DVec3,
    children: CapChildren,
}
impl CapNode {
    fn build(entries: &mut [CapEntry]) -> Box<Self> {
        let mut min = DVec3::splat(f64::INFINITY);
        let mut max = DVec3::splat(f64::NEG_INFINITY);
        for e in entries.iter() {
            min = min.min(e.center - DVec3::splat(e.reach));
            max = max.max(e.center + DVec3::splat(e.reach));
        }
        let children = if entries.len() <= 8 {
            CapChildren::Leaf(entries.to_vec().into_boxed_slice())
        } else {
            let extent = max - min;
            let axis = if extent.x >= extent.y && extent.x >= extent.z { 0 }
                else if extent.y >= extent.z { 1 } else { 2 };
            let mid = entries.len() / 2;
            entries.select_nth_unstable_by(mid, |a,b|
                a.center[axis].total_cmp(&b.center[axis]).then(a.index.cmp(&b.index)));
            let (left,right) = entries.split_at_mut(mid);
            CapChildren::Branch(Self::build(left), Self::build(right))
        };
        Box::new(Self { min, max, children })
    }
    fn gather(&self, center: DVec3, chord: f64, out: &mut Vec<usize>) {
        // Query chord-ball lies inside its Cartesian box. Every sub-node box
        // encloses its full conservative cap-reach boxes, so disjoint boxes
        // prove no candidate hit. The leaf test refines box false positives.
        let lo = center - DVec3::splat(chord);
        let hi = center + DVec3::splat(chord);
        if hi.x < self.min.x || lo.x > self.max.x
            || hi.y < self.min.y || lo.y > self.max.y
            || hi.z < self.min.z || lo.z > self.max.z {
            return;
        }
        match &self.children {
            CapChildren::Leaf(entries) => {
                for e in entries.iter() {
                    let reach = chord + e.reach;
                    if center.distance_squared(e.center) <= reach * reach {
                        out.push(e.index);
                    }
                }
            }
            CapChildren::Branch(left,right) => {
                left.gather(center,chord,out);
                right.gather(center,chord,out);
            }
        }
    }
}
struct SpatialCapIndex {
    count: usize,
    root: Option<Box<CapNode>>,
}
impl SpatialCapIndex {
    fn new(entries: impl Iterator<Item=Option<CapEntry>>) -> Self {
        let Some(mut rows) = entries.collect::<Option<Vec<_>>>() else {
            // Exceptional numerical domains never drop a row.
            return Self { count: 0, root: None };
        };
        let count = rows.len();
        let root = (!rows.is_empty()).then(|| CapNode::build(&mut rows));
        Self { count, root }
    }
    fn candidates(&self, center: DVec3, angle: f64, count: usize) -> Vec<usize> {
        // Large/exceptional query angles and degenerate index inputs use the
        // original full candidate sequence; no truncated result is returned.
        let Some(center) = unit(center).filter(|_| angle.is_finite() && (0. ..=1.0).contains(&angle)) else {
            return (0..count).collect();
        };
        let Some(root) = self.root.as_ref().filter(|_| self.count == count) else {
            return (0..count).collect();
        };
        let mut result = Vec::new();
        root.gather(center, angular_chord(angle) + INDEX_CHORD_PAD, &mut result);
        result.sort_unstable(); // original array order, independent of tree traversal
        result
    }
}

/// Persistent geometry is sparse: selected sites and verified road edges.
/// Coarse graph and route cache are discarded; vegetation is lazy per cell.
pub struct ForestLayout {
    seed: u64,
    radius_m: f64,
    settings: ForestLayoutSettings,
    terrain_profile: ForestTerrainSettings,
// E290_LAYOUT_EXTENSION_BEGIN
    selected_recipe: Option<crate::terrain::SelectedPlanetRecipe>,
// E290_LAYOUT_EXTENSION_END
    villages: Vec<VillageAnchor>,
    roads: Vec<RoadSegment>,
    road_caps: Vec<(DVec3, f64)>,
    // Derived once from the FINAL immutable geometry. Not part of recipe/save.
    road_index: SpatialCapIndex,
    village_index: SpatialCapIndex,
// E289_HOMEBASE_RESERVATION_BEGIN
    // Selected Normal construction plot only; stable raw slot IDs remain
    // unchanged elsewhere. Set before the layout becomes shared.
    normal_homebase_excluded:BTreeSet<VegetationId>,
// E289_HOMEBASE_RESERVATION_END
}

impl ForestLayout {
    pub fn new(terrain: &ForestTerrain, settings: ForestLayoutSettings) -> Result<Self, String> {
        let radius = terrain.radius_m();
        settings
            .validate(radius)
            .map_err(|e| format!("invalid {e}"))?;
// E290_LAYOUT_EXTENSION_BEGIN
        let selected_recipe = terrain.selected_planet_recipe();
        if let Some(recipe) = selected_recipe {
            if recipe.graph_face_side != settings.graph_face_side
                || recipe.village_count != settings.village_count
                || recipe.additional_links != settings.additional_links
                || recipe.vegetation_subdivisions != settings.vegetation_subdivisions {
                return Err("selected habitat/layout geometry recipe mismatch".into());
            }
        }
// E290_LAYOUT_EXTENSION_END
        let seed = terrain.seed();
        let grid = Grid::new(terrain, settings);
        let primary = grid.largest_coarse_component();
        let candidates: Vec<Site> = primary
            .iter()
            .copied()
            .filter_map(|n| site_fit(terrain, &grid, n, settings))
            .collect();
        if candidates.len() < settings.village_count as usize {
            return Err(format!(
                "only {} suitable dry sites for {} villages",
                candidates.len(),
                settings.village_count
            ));
        }
        // Seed-specific home region. Try alternate starts if initial region is
        // isolated on the exact dry road graph rather than violate constraints.
        let reference = seeded_direction(seed ^ 0x796f_6c64_6c61_796f);
        let mut home_order: Vec<usize> = (0..candidates.len()).collect();
        home_order.sort_by(|&a, &b| {
            candidates[b]
                .dir
                .dot(reference)
                .total_cmp(&candidates[a].dir.dot(reference))
                .then_with(|| candidates[a].node.cmp(&candidates[b].node))
        });
        let mut edge_cache = HashMap::<RoadId, Option<EdgeProof>>::new();
        let mut best = 0usize;
        for &home in home_order.iter().take(6) {
            let Some((selected, mut roads, village_links)) = build_connected(
                terrain,
                &grid,
                &candidates,
                home,
                settings,
                &mut edge_cache,
                &mut best,
            ) else {
                continue;
            };
            add_loops(
                terrain,
                &grid,
                &selected,
                &village_links,
                settings,
                &mut edge_cache,
                &mut roads,
            );
            let roads: Vec<RoadSegment> = roads.into_values().collect();
            let villages: Vec<VillageAnchor> = selected
                .iter()
                .enumerate()
                .map(|(i, site)| {
                    let access = roads
                        .iter()
                        .find_map(|r| {
                            let adjacent = if r.from.0 as usize == site.node {
                                Some(r.end)
                            } else if r.to.0 as usize == site.node {
                                Some(r.start)
                            } else {
                                None
                            };
                            adjacent.map(|b| tangent_towards(site.dir, b))
                        })
                        .expect("each selected village has verified road adjacency");
                    VillageAnchor {
                        id: VillageId(site.node as u32),
                        node: NodeId(site.node as u32),
                        direction: site.dir,
                        ground_position: terrain.ground_position(site.dir).unwrap(),
                        access_heading: access,
                        is_homebase: i == 0,
                        clearing_radius_m: settings.settlement_radius_m,
                        sampled_max_slope_deg: site.max_slope_deg,
                        sampled_relief_m: site.relief_m,
                    }
                })
                .collect();
            let road_caps: Vec<(DVec3, f64)> = roads
                .iter()
                .map(|r| ((r.start + r.end).normalize(), r.length_m / (2. * radius)))
                .collect();
            let road_index = SpatialCapIndex::new(roads.iter().zip(&road_caps).enumerate()
                .map(|(index, (road, &(center, half_arc)))| {
                    // In addition to canonical road_near, preserve decor and
                    // projection arc predicates. Grid edges are short minor arcs.
                    let angle = arc_angle(road.start, road.end);
                    ((1.0..=1_000_000.0).contains(&radius)
                        && (1e-5..=1.0).contains(&angle)
                        && (angle * 0.5 - half_arc).abs() <= 1e-10)
                        .then(|| CapEntry::new(index, center,
                            half_arc.max(angle * 0.5) + road.half_width_m / radius))
                        .flatten()
                }));
            let village_index = SpatialCapIndex::new(villages.iter().enumerate()
                .map(|(index, village)| (1.0..=1_000_000.0).contains(&radius)
                    .then(|| CapEntry::new(index, village.direction,
                        village.clearing_radius_m / radius)).flatten()));
            return Ok(Self {
                seed,
                radius_m: radius,
                settings,
                terrain_profile: terrain.settings(),
// E290_LAYOUT_EXTENSION_BEGIN
                selected_recipe,
// E290_LAYOUT_EXTENSION_END
                villages,
                roads,
                road_caps,
                road_index,
                village_index,
// E289_HOMEBASE_RESERVATION_BEGIN
                normal_homebase_excluded:BTreeSet::new(),
// E289_HOMEBASE_RESERVATION_END
            });
        }
        Err(format!(
            "only {best} villages could connect to valid dry roads"
        ))
    }
    pub fn seed(&self) -> u64 {
        self.seed
    }
    pub fn radius_m(&self) -> f64 {
        self.radius_m
    }
// E289_HOMEBASE_RESERVATION_BEGIN
    /// One-time deterministic world-construction reservation. This is not a
    /// gameplay tree removal and cannot mint frost/area receipts. Only the
    /// selected local verified plan supplies exact raw intersecting slot IDs.
    pub(crate) fn set_normal_homebase_exclusions(&mut self,ids:BTreeSet<VegetationId>)->Result<(),String>{
        if !self.normal_homebase_excluded.is_empty()||ids.is_empty()||ids.len()>1024{
            return Err("invalid or duplicate normal Homebase construction reservation".into());
        }
        self.normal_homebase_excluded=ids;Ok(())
    }
    pub(crate) fn normal_homebase_exclusions(&self)->&BTreeSet<VegetationId>{&self.normal_homebase_excluded}
    pub(crate) fn discard_unpublished_normal_homebase_exclusions(&mut self){self.normal_homebase_excluded.clear();}
// E289_HOMEBASE_RESERVATION_END
    pub fn settings(&self) -> ForestLayoutSettings {
        self.settings
    }
    /// One frozen terrain identity for geometry, ecology and road proof.
    /// A water/moisture-only profile change can keep every village's earth
    /// height identical but invalidate the dry corridor and forest recipe.
    pub fn terrain_settings(&self) -> ForestTerrainSettings {
        self.terrain_profile
    }
// E290_LAYOUT_EXTENSION_BEGIN
    /// Exact selected recipe marker: IDs may be interpreted only with the
    /// same generation/profile version, never a legacy look-alike terrain.
    pub fn selected_planet_recipe(&self) -> Option<crate::terrain::SelectedPlanetRecipe> {
        self.selected_recipe
    }
// E290_LAYOUT_EXTENSION_END
    pub fn matches_terrain(&self, terrain: &ForestTerrain) -> bool {
        self.seed == terrain.seed()
            && self.radius_m.to_bits() == terrain.radius_m().to_bits()
// E290_LAYOUT_EXTENSION_BEGIN
            && self.selected_recipe == terrain.selected_planet_recipe()
// E290_LAYOUT_EXTENSION_END
            && self.terrain_profile == terrain.settings()
    }
    pub fn villages(&self) -> &[VillageAnchor] {
        &self.villages
    }
    pub fn roads(&self) -> &[RoadSegment] {
        &self.roads
    }
    /// Resolve a persisted road identity directly, independent of which road
    /// happens to win a nearest-distance tie at a junction.
    pub fn road_by_id(&self, id: RoadId) -> Option<&RoadSegment> {
        self.roads
            .binary_search_by_key(&id, |r| r.id)
            .ok()
            .map(|i| &self.roads[i])
    }
    /// Same exact spherical minor-arc query as road_near, restricted to a
    /// stable road ID. For an entry anchor, compare this distance to half width.
    pub fn road_proximity(&self, id: RoadId, direction: DVec3) -> Option<RoadProximity> {
        let q = unit(direction)?;
        let r = self.road_by_id(id)?;
        Some(RoadProximity {
            road: r.id,
            kind: r.kind,
            centerline_distance_m: distance_to_arc(q, r.start, r.end) * self.radius_m,
            half_width_m: r.half_width_m,
        })
    }
    pub fn coarse_cell_count(&self) -> usize {
        6 * (self.settings.graph_face_side as usize).pow(2)
    }
    pub fn cell_for(&self, direction: DVec3) -> Option<NodeId> {
        Some(NodeId(
            cell_for(unit(direction)?, self.settings.graph_face_side as usize) as u32,
        ))
    }
    /// Conservative body-space candidates whose base influence caps can meet
    /// the specified observer/patch cap. Results are immutable array indices
    /// in original order; caller MUST retain its exact narrow phase.
    pub(crate) fn road_candidates(&self, center: DVec3, angle: f64) -> Vec<usize> {
        self.road_index.candidates(center, angle, self.roads.len())
    }
    pub(crate) fn village_candidates(&self, center: DVec3, angle: f64) -> Vec<usize> {
        self.village_index.candidates(center, angle, self.villages.len())
    }

    /// Exact distance to the minor great-circle road arc, conservative
    /// spherical cap prefilter; signed edge distance handles intersections.
    pub fn road_near(&self, direction: DVec3, extra_m: f64) -> Option<RoadProximity> {
        let q = unit(direction)?;
        if !extra_m.is_finite() || extra_m < 0. {
            return None;
        }
        self.road_near_candidates(q, extra_m, self.road_candidates(q, extra_m / self.radius_m))
    }
    fn road_near_candidates(&self, q: DVec3, extra_m: f64,
        candidates: impl IntoIterator<Item = usize>) -> Option<RoadProximity> {
        let mut best: Option<(f64, RoadProximity)> = None;
        for index in candidates {
            let road = &self.roads[index];
            let (center, half_arc) = &self.road_caps[index];
            let reach = ((road.half_width_m + extra_m) / self.radius_m + half_arc)
                .min(std::f64::consts::PI);
            if q.dot(*center) < reach.cos() - 1e-12 {
                continue;
            }
            let d = distance_to_arc(q, road.start, road.end) * self.radius_m;
            let edge = d - road.half_width_m;
            if edge <= extra_m
                && best
                    .as_ref()
                    .is_none_or(|(old, b)| edge < *old || (edge == *old && road.id < b.road))
            {
                best = Some((
                    edge,
                    RoadProximity {
                        road: road.id,
                        kind: road.kind,
                        centerline_distance_m: d,
                        half_width_m: road.half_width_m,
                    },
                ));
            }
        }
        best.map(|(_, v)| v)
    }
    pub fn village_near(&self, direction: DVec3, extra_m: f64) -> Option<VillageId> {
        let q = unit(direction)?;
        if !extra_m.is_finite() || extra_m < 0. {
            return None;
        }
        self.village_near_candidates(q, extra_m,
            self.village_candidates(q, extra_m / self.radius_m))
    }
    fn village_near_candidates(&self, q: DVec3, extra_m: f64,
        candidates: impl IntoIterator<Item = usize>) -> Option<VillageId> {
        candidates.into_iter()
            .filter_map(|index| {
                let v = &self.villages[index];
                let d = arc_angle(q, v.direction) * self.radius_m;
                (d <= v.clearing_radius_m + extra_m).then_some((d, v.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, id)| id)
    }
    pub fn query(&self, direction: DVec3) -> Option<LayoutSample> {
        let q = unit(direction)?;
        Some(LayoutSample {
            village: self.village_near(q, 0.),
            road: self.road_near(q, 0.),
        })
    }
    pub fn allows_vegetation(&self, direction: DVec3, clearance_m: f64) -> bool {
        unit(direction).is_some()
            && clearance_m.is_finite()
            && clearance_m >= 0.
            && self.village_near(direction, clearance_m).is_none()
            && self.road_near(direction, clearance_m).is_none()
    }
    pub fn forest_density(&self, sample: &TerrainSample) -> f64 {
        self.forest_density_using(sample, |q, clearance| self.allows_vegetation(q, clearance))
    }
    fn forest_density_using(&self, sample: &TerrainSample,
        allowed: impl Fn(DVec3, f64) -> bool) -> f64 {
        if sample.water != WaterKind::Dry || !allowed(sample.direction, 2.0) {
            return 0.;
        }
        let p = sample.direction * self.radius_m;
        // Coherent broad fields create irregular forest edges without geometry.
        let phase = rand01(self.seed ^ 0x6269_6f6d_6521) * std::f64::consts::TAU;
        let a = (p.x * 0.012 + p.y * 0.007 - p.z * 0.010 + phase).sin();
        let b = (p.z * 0.030 - p.x * 0.017 + p.y * 0.022 + phase * 1.7).sin();
        (0.50 + 0.29 * a + 0.17 * b + 0.30 * (sample.moisture - 0.5)).clamp(0.06, 0.96)
    }
    /// Stable demand-generated forest slots independent of streaming order.
    pub fn vegetation_for_cell(
        &self,
        terrain: &ForestTerrain,
        cell: NodeId,
    ) -> Vec<VegetationAnchor> {
        self.vegetation_for_cell_impl(terrain, cell, true)
    }
    fn vegetation_for_cell_impl(&self, terrain: &ForestTerrain, cell: NodeId,
        use_index: bool) -> Vec<VegetationAnchor> {
        if !self.matches_terrain(terrain) || cell.0 as usize >= self.coarse_cell_count() {
            return Vec::new();
        }
        let n = self.settings.graph_face_side as usize;
        let (face, i, j) = unpack(cell.0 as usize, n);
        let sub = self.settings.vegetation_subdivisions as usize;
        // Every raw jittered slot lies inside this cube-cell rectangle. Along
        // a straight raw-coordinate segment, normalization has angular speed
        // <= |raw derivative| because the fixed face coordinate has abs=1.
        // Thus sqrt(2)/n bounds its angular distance from the cell center.
        // Both density (2m) and every existing kind margin (<=3m) share one
        // conservative candidate query per cell instead of a world scan/slot.
        let center = face_dir(face, center_coord(i as f64, n), center_coord(j as f64, n));
        let cell_angle = 2.0_f64.sqrt() / n as f64;
        let reach = cell_angle + 3. / self.radius_m;
        let road_candidates = if use_index { self.road_candidates(center, reach) }
            else { (0..self.roads.len()).collect() };
        let village_candidates = if use_index { self.village_candidates(center, reach) }
            else { (0..self.villages.len()).collect() };
        let cell_chord = angular_chord(cell_angle) + INDEX_CHORD_PAD;
        let allowed = |direction: DVec3, clearance_m: f64| {
            let Some(q) = unit(direction) else { return false; };
            if !clearance_m.is_finite() || clearance_m < 0. { return false; }
            if clearance_m > 3. || q.distance_squared(center) > cell_chord * cell_chord {
                return self.allows_vegetation(direction, clearance_m);
            }
            self.village_near_candidates(q, clearance_m, village_candidates.iter().copied()).is_none()
                && self.road_near_candidates(q, clearance_m, road_candidates.iter().copied()).is_none()
        };
// E290_LAYOUT_EXTENSION_BEGIN
        // The only possible arch is the central slot of an even interior
        // coarse cell. Predetermine it with the very same immutable recipe,
        // so all other anchors can keep a clear physical ring without
        // depending on streaming order or recursive neighbour generation.
        let arch_candidate=if ARID_ROCK_ACTIVE&&self.selected_recipe.is_some()
            && i>0&&j>0&&i+1<n&&j+1<n&&i%2==0&&j%2==0 {
            let sx=sub/2;let sy=sub/2;
            let id=VegetationId((cell.0 as u64)<<16|(sy*sub+sx) as u64);
            let key=mix(self.seed ^ id.0.rotate_left(21) ^ 0x5645_4745_5441_5445);
            let dx=(rand01(key)-0.5)*0.58;let dy=(rand01(key^0x8e31)-0.5)*0.58;
            let u=2.*(i as f64+(sx as f64+0.5+dx)/sub as f64)/n as f64-1.;
            let v=2.*(j as f64+(sy as f64+0.5+dy)/sub as f64)/n as f64-1.;
            let q=face_dir(face,u,v);
            terrain.sample(q).and_then(|sample|{
                let biome=crate::terrain::biome::mix(self.seed,self.radius_m,terrain.settings().lake_level_m,&sample).select(rand01(key^0xe290_101));
                let density=self.forest_density_using(&sample,&allowed);
                (sample.water==WaterKind::Dry&&sample.slope_radians().to_degrees()<=24.
                    && rand01(key^0xc3a7)<=((density*0.72+0.10)*biome.density_factor()).min(0.96)
                    && habitat_kind(biome.flora(rand01(key^0x423e)))==VegetationKind::Arid
                    && rand01(key^0xe290_a2c)<0.35&&allowed(q,2.8)
                    && valid_arch_footing(terrain,&sample,rand01(key^0xb468)*std::f64::consts::TAU,
                        f64::from(((0.80+0.45*rand01(key^0xa5a5)) as f32).min(0.9_f32))))
                    .then_some((id,q))
            })
        }else{None};
// E290_LAYOUT_EXTENSION_END
        let mut result = Vec::new();
        for sy in 0..sub {
            for sx in 0..sub {
                let slot = (sy * sub + sx) as u64;
                let id = VegetationId((cell.0 as u64) << 16 | slot);
                let key = mix(self.seed ^ id.0.rotate_left(21) ^ 0x5645_4745_5441_5445);
                let dx = (rand01(key) - 0.5) * 0.58;
                let dy = (rand01(key ^ 0x8e31) - 0.5) * 0.58;
                let u = 2. * (i as f64 + (sx as f64 + 0.5 + dx) / sub as f64) / n as f64 - 1.;
                let v = 2. * (j as f64 + (sy as f64 + 0.5 + dy) / sub as f64) / n as f64 - 1.;
                let q = face_dir(face, u, v);
                let s = terrain.sample(q).unwrap();
                if s.slope_radians().to_degrees() > 24. || s.water == WaterKind::Lake {
                    continue;
                }
                let choose = rand01(key ^ 0xc3a7);
// E290_LAYOUT_EXTENSION_BEGIN
                // No world-wide vegetation array or random biome tile. Use
                // the one live TerrainSample and the stable independent slot
                // roll to draw from the continuous physical climate weights.
                let selected_biome = self.selected_recipe.map(|_| {
                    crate::terrain::biome::mix(self.seed, self.radius_m,
                        terrain.settings().lake_level_m, &s).select(rand01(key ^ 0xe290_101))
                });
// E290_LAYOUT_EXTENSION_END
                let kind = if s.water == WaterKind::Wetland {
                    if choose > 0.38 {
                        continue;
                    }
                    VegetationKind::ShorePlant
// E290_LAYOUT_EXTENSION_BEGIN
                } else if let Some(biome) = selected_biome {
                    // Occupied-slot density follows the drawn habitat. A
                    // dense forest transitions naturally to sparse dry tufts.
                    let density = self.forest_density_using(&s, &allowed);
                    if choose > ((density * 0.72 + 0.10) * biome.density_factor()).min(0.96) {
                        continue;
                    }
                    let role=habitat_kind(biome.flora(rand01(key ^ 0x423e)));
                    if arch_candidate.is_some_and(|(anchor,_)|anchor==id) {VegetationKind::AridRock} else {role}
// E290_LAYOUT_EXTENSION_END
                } else {
                    let density = self.forest_density_using(&s, &allowed);
                    if choose > density * 0.72 + 0.10 {
                        continue;
                    }
                    let style = rand01(key ^ 0x423e);
                    if density < 0.30 {
                        if style < 0.75 {
                            VegetationKind::Meadow
                        } else {
                            VegetationKind::Understory
                        }
                    } else if style < 0.32 {
                        VegetationKind::Conifer
                    } else if style < 0.50 {
                        VegetationKind::Broadleaf
                    } else if style < 0.66 {
                        VegetationKind::Birch
                    } else if style < 0.88 {
                        VegetationKind::Understory
                    } else {
                        VegetationKind::Deadwood
                    }
                };
                let clearance = match kind {
                    VegetationKind::Conifer | VegetationKind::Broadleaf | VegetationKind::Birch => {
                        3.0
                    }
                    VegetationKind::Deadwood => 1.7,
// E290_LAYOUT_EXTENSION_BEGIN
                    VegetationKind::AridRock => 2.8,
// E290_LAYOUT_EXTENSION_END
                    _ => 0.9,
                };
// E290_LAYOUT_EXTENSION_BEGIN
                if arch_candidate.is_some_and(|(anchor,dir)|anchor!=id && arc_angle(q,dir)*self.radius_m<2.0+clearance){
                    continue;
                }
// E290_LAYOUT_EXTENSION_END
                if !allowed(q, clearance) {
                    continue;
                }
                result.push(VegetationAnchor {
                    id,
                    direction: q,
                    ground_position: s.ground_position(),
                    kind,
                    yaw_radians: rand01(key ^ 0xb468) * std::f64::consts::TAU,
                    scale_hint: 0.80 + 0.45 * rand01(key ^ 0xa5a5),
                });
// E290_LAYOUT_EXTENSION_BEGIN
                // Alpine and polar tree groups stay physically modest while
                // using the same real woody support/frost/collision paths.
                if matches!(selected_biome, Some(crate::terrain::biome::Biome::Highland | crate::terrain::biome::Biome::Tundra))
                    && matches!(kind, VegetationKind::Conifer | VegetationKind::Broadleaf | VegetationKind::Birch) {
                    result.last_mut().unwrap().scale_hint = 0.61 + 0.20 * rand01(key ^ 0xa5a5);
                }
// E290_LAYOUT_EXTENSION_END
            }
        }
// E289_HOMEBASE_RESERVATION_BEGIN
        // Filter after original generation, never change sibling random slots.
        result.retain(|v|!self.normal_homebase_excluded.contains(&v.id));
// E289_HOMEBASE_RESERVATION_END
        result
    }
}

// E290_LAYOUT_EXTENSION_BEGIN
pub(crate) const ARID_ROCK_ACTIVE:bool=true;
/// Same original upright yaw and f32 scale as DecorBodyPose::plant and the
/// measured arch footprint; stricter than native contact publication.
fn valid_arch_footing(terrain:&ForestTerrain,s:&TerrainSample,yaw:f64,scale:f64)->bool {
    let Some(up)=unit(s.direction)else{return false;};
    let x=if up.cross(DVec3::Z).length_squared()<0.0001{up.cross(DVec3::Y).normalize()}else{up.cross(DVec3::Z).normalize()};
    let z=x.cross(up).normalize();let (si,co)=yaw.sin_cos();
    let origin=s.ground_position();
    let right=x*co-z*si;let back=x*si+z*co;
    let sample=|x:f64,z:f64|->Option<f64>{
        let d=(origin+right*x+back*z).try_normalize()?;
        if terrain.sample(d)?.water!=WaterKind::Dry{return None;}
        let mut y=0.0;
        for _ in 0..5 {
            let d=(origin+right*x+up*y+back*z).try_normalize()?;
            let r=terrain.ground_radius_m(d)?;let rad=r*r-x*x-z*z;
            if rad<=0.0{return None;}
            y=rad.sqrt()-origin.dot(up);
        }
        Some(y)
    };
    // Dry footprint ring excludes wet/sloped terrain before an anchor enters
    // decor selection. Exact two-foot samples use conservative inward slack.
    for i in 0..12 {
        let a=i as f64*std::f64::consts::TAU/12.0;
        if sample(1.5*a.cos(),1.5*a.sin()).is_none_or(|h|h.abs()>0.15){return false;}
    }
    for side in [-1.,1.] {for x in [1.20,1.45,1.65] {for z in [-0.30,0.,0.30] {
        if sample(side*x*scale,z*scale).is_none_or(|h|h< -0.29*scale||h>0.22*scale){return false;}
    }}}
    true
}
fn habitat_kind(role: crate::terrain::biome::FloraRole) -> VegetationKind {
    use crate::terrain::biome::FloraRole as Role;
    match role {
        Role::Conifer => VegetationKind::Conifer,
        Role::Broadleaf => VegetationKind::Broadleaf,
        Role::Birch => VegetationKind::Birch,
        Role::Understory => VegetationKind::Understory,
        Role::Deadwood => VegetationKind::Deadwood,
        Role::FlowerMeadow => VegetationKind::FlowerMeadow,
        Role::Riparian => VegetationKind::ShorePlant,
        Role::Alpine => VegetationKind::Alpine,
        Role::Tundra => VegetationKind::Tundra,
        Role::Arid => VegetationKind::Arid,
    }
}

// E290_LAYOUT_EXTENSION_END
fn mix(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}
fn rand01(x: u64) -> f64 {
    (mix(x) >> 11) as f64 / (1u64 << 53) as f64
}
fn seeded_direction(seed: u64) -> DVec3 {
    let y = 2. * rand01(seed) - 1.;
    let phi = rand01(seed ^ 0xbcc9) * std::f64::consts::TAU;
    let r = (1. - y * y).max(0.).sqrt();
    DVec3::new(r * phi.cos(), y, r * phi.sin())
}
fn unit(d: DVec3) -> Option<DVec3> {
    if !d.is_finite() {
        return None;
    }
    let max = d.abs().max_element();
    if max <= 0. {
        return None;
    }
    Some((d / max).normalize())
}
fn arc_angle(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b))
}
fn tangent_towards(a: DVec3, b: DVec3) -> DVec3 {
    (b - a * b.dot(a)).normalize()
}
fn point_on_arc(a: DVec3, b: DVec3, t: f64) -> DVec3 {
    let at = arc_angle(a, b) * t;
    (a * at.cos() + tangent_towards(a, b) * at.sin()).normalize()
}
fn offset(q: DVec3, tangent: DVec3, m: f64, radius: f64) -> DVec3 {
    let a = m / radius;
    (q * a.cos() + tangent * a.sin()).normalize()
}
fn distance_to_arc(q: DVec3, a: DVec3, b: DVec3) -> f64 {
    let normal = a.cross(b).normalize();
    let proj = q - normal * q.dot(normal);
    if proj.length_squared() > 1e-24 {
        let p = proj.normalize();
        if a.cross(p).dot(normal) >= -1e-12 && p.cross(b).dot(normal) >= -1e-12 {
            return arc_angle(q, p);
        }
    }
    arc_angle(q, a).min(arc_angle(q, b))
}

// A cube-wide cell key. Cells are entered by normalized vector instead of a
// face-local wrap convention, so all signs, poles, edges and corners agree.
fn face_dir(face: usize, u: f64, v: f64) -> DVec3 {
    match face {
        0 => DVec3::new(1., u, v),
        1 => DVec3::new(-1., u, v),
        2 => DVec3::new(u, 1., v),
        3 => DVec3::new(u, -1., v),
        4 => DVec3::new(u, v, 1.),
        _ => DVec3::new(u, v, -1.),
    }
    .normalize()
}
fn pack(face: usize, i: usize, j: usize, n: usize) -> usize {
    face * n * n + j * n + i
}
fn unpack(id: usize, n: usize) -> (usize, usize, usize) {
    (id / (n * n), id % n, (id / n) % n)
}
fn face_uv(q: DVec3) -> (usize, f64, f64) {
    let a = q.abs();
    if a.x >= a.y && a.x >= a.z {
        (if q.x >= 0. { 0 } else { 1 }, q.y / a.x, q.z / a.x)
    } else if a.y >= a.z {
        (if q.y >= 0. { 2 } else { 3 }, q.x / a.y, q.z / a.y)
    } else {
        (if q.z >= 0. { 4 } else { 5 }, q.x / a.z, q.y / a.z)
    }
}
fn cell_for(q: DVec3, n: usize) -> usize {
    let (face, u, v) = face_uv(q);
    let discretize = |a: f64| (((a + 1.) * 0.5 * n as f64).floor() as usize).min(n - 1);
    pack(face, discretize(u), discretize(v), n)
}
fn center_coord(grid: f64, n: usize) -> f64 {
    2. * (grid + 0.5) / n as f64 - 1.
}

#[derive(Clone, Copy)]
struct GridNode {
    dir: DVec3,
    road_ok: bool,
    max_slope: f64,
    elevation: f64,
}
struct Grid {
    nodes: Vec<GridNode>,
    adj: Vec<Vec<usize>>,
}
impl Grid {
    fn new(terrain: &ForestTerrain, settings: ForestLayoutSettings) -> Self {
        let n = settings.graph_face_side as usize;
        let count = 6 * n * n;
        let mut nodes = Vec::with_capacity(count);
        let mut adj = vec![Vec::<usize>::new(); count];
        for id in 0..count {
            let (face, i, j) = unpack(id, n);
            let key = mix(terrain.seed() ^ id as u64 ^ 0x4c41_594f_5554);
            let x = i as f64 + (rand01(key) - 0.5) * 0.62;
            let y = j as f64 + (rand01(key ^ 0x91cf) - 0.5) * 0.62;
            let dir = face_dir(face, center_coord(x, n), center_coord(y, n));
            let s = terrain.sample(dir).unwrap();
            nodes.push(GridNode {
                dir,
                road_ok: road_point_ok(terrain, &s, settings),
                max_slope: s.slope_radians().to_degrees(),
                elevation: s.elevation_m,
            });
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let q = face_dir(
                        face,
                        center_coord(i as f64 + dx as f64, n),
                        center_coord(j as f64 + dy as f64, n),
                    );
                    let to = cell_for(q, n);
                    if to != id {
                        adj[id].push(to);
                        adj[to].push(id);
                    }
                }
            }
        }
        for ns in &mut adj {
            ns.sort_unstable();
            ns.dedup();
        }
        Self { nodes, adj }
    }
    fn largest_coarse_component(&self) -> Vec<usize> {
        let mut seen = vec![false; self.nodes.len()];
        let mut best = Vec::new();
        for start in 0..self.nodes.len() {
            if seen[start] || !self.nodes[start].road_ok {
                continue;
            }
            let mut queue = VecDeque::from([start]);
            seen[start] = true;
            let mut group = Vec::new();
            while let Some(n) = queue.pop_front() {
                group.push(n);
                for &adj in &self.adj[n] {
                    if !seen[adj] && self.nodes[adj].road_ok {
                        seen[adj] = true;
                        queue.push_back(adj);
                    }
                }
            }
            if group.len() > best.len() {
                best = group;
            }
        }
        best.sort_unstable();
        best
    }
}
#[derive(Clone, Copy)]
struct Site {
    node: usize,
    dir: DVec3,
    max_slope_deg: f64,
    relief_m: f64,
}
fn tangent_basis(q: DVec3) -> (DVec3, DVec3) {
    let axis = if q.y.abs() < 0.9 { DVec3::Y } else { DVec3::X };
    let u = q.cross(axis).normalize();
    (u, q.cross(u).normalize())
}
fn site_fit(
    terrain: &ForestTerrain,
    grid: &Grid,
    id: usize,
    s: ForestLayoutSettings,
) -> Option<Site> {
    let node = grid.nodes[id];
    if !node.road_ok || node.max_slope > s.settlement_max_slope_deg * 0.82 {
        return None;
    }
    let (u, v) = tangent_basis(node.dir);
    let mut lo = node.elevation;
    let mut hi = lo;
    let mut slope = node.max_slope;
    for ring in [0.45, 0.92, 1.] {
        for k in 0..8 {
            let theta =
                (k as f64 + if ring == 0.92 { 0.5 } else { 0. }) * std::f64::consts::TAU / 8.;
            let q = offset(
                node.dir,
                u * theta.cos() + v * theta.sin(),
                s.settlement_radius_m * ring,
                terrain.radius_m(),
            );
            let g = terrain.sample(q)?;
            if !road_point_ok(terrain, &g, s) {
                return None;
            }
            let deg = g.slope_radians().to_degrees();
            if deg > s.settlement_max_slope_deg {
                return None;
            }
            slope = slope.max(deg);
            lo = lo.min(g.elevation_m);
            hi = hi.max(g.elevation_m);
            if hi - lo > s.settlement_max_relief_m {
                return None;
            }
        }
    }
    Some(Site {
        node: id,
        dir: node.dir,
        max_slope_deg: slope,
        relief_m: hi - lo,
    })
}
fn road_point_ok(terrain: &ForestTerrain, g: &TerrainSample, s: ForestLayoutSettings) -> bool {
    // Conservatively above wetland band; avoid narrow shoreline crossings.
    let p = terrain.settings();
    g.water == WaterKind::Dry
        && g.elevation_m >= p.lake_level_m + p.wetland_height_m + s.shoreline_margin_m
        && g.slope_radians().to_degrees() <= s.max_road_surface_slope_deg
}
fn road_id(a: usize, b: usize) -> RoadId {
    RoadId(((a.min(b) as u64) << 32) | a.max(b) as u64)
}
#[derive(Clone, Copy)]
struct EdgeProof {
    length: f64,
    max_grade: f64,
    max_surface_slope: f64,
    min_elevation: f64,
}
fn inspect_edge(
    terrain: &ForestTerrain,
    a: DVec3,
    b: DVec3,
    s: ForestLayoutSettings,
) -> Option<EdgeProof> {
    let radius = terrain.radius_m();
    let length = arc_angle(a, b) * radius;
    if length <= 0.00001 || length > radius * 0.4 {
        return None;
    }
    let steps = (length / s.route_sample_step_m).ceil().max(1.) as usize;
    let lateral = a.cross(b).normalize();
    let mut max_grade: f64 = 0.;
    let mut max_surface: f64 = 0.;
    let mut min_elevation = f64::INFINITY;
    let mut previous: Option<[f64; 3]> = None;
    for i in 0..=steps {
        let q = point_on_arc(a, b, i as f64 / steps as f64);
        let mut elevations = [0.; 3];
        for (k, side) in [0., -s.road_half_width_m, s.road_half_width_m]
            .into_iter()
            .enumerate()
        {
            let g = terrain.sample(offset(q, lateral, side, radius))?;
            if !road_point_ok(terrain, &g, s) {
                return None;
            }
            max_surface = max_surface.max(g.slope_radians().to_degrees());
            // The normal also bounds directional grade at the sample itself;
            // endpoint-average rise alone can hide a locally steep section.
            let along = lateral.cross(g.direction).normalize();
            let grade = (g.normal.dot(along).abs() / g.normal.dot(g.direction).max(1e-12))
                .atan()
                .to_degrees();
            if grade > s.max_road_grade_deg {
                return None;
            }
            max_grade = max_grade.max(grade);
            elevations[k] = g.elevation_m;
            min_elevation = min_elevation.min(g.elevation_m);
        }
        if let Some(old) = previous {
            for k in 0..3 {
                let grade = ((elevations[k] - old[k]).abs() / (length / steps as f64))
                    .atan()
                    .to_degrees();
                if grade > s.max_road_grade_deg {
                    return None;
                }
                max_grade = max_grade.max(grade);
            }
        }
        previous = Some(elevations);
    }
    Some(EdgeProof {
        length,
        max_grade,
        max_surface_slope: max_surface,
        min_elevation,
    })
}
fn edge_proof(
    terrain: &ForestTerrain,
    grid: &Grid,
    a: usize,
    b: usize,
    s: ForestLayoutSettings,
    cache: &mut HashMap<RoadId, Option<EdgeProof>>,
) -> Option<EdgeProof> {
    if !grid.nodes[a].road_ok || !grid.nodes[b].road_ok {
        return None;
    }
    let id = road_id(a, b);
    *cache.entry(id).or_insert_with(|| {
        // Conservative headroom between finite samples, checked independently
        // in a denser test using the public requested profile limits.
        let mut planning = s;
        planning.max_road_grade_deg -= (s.max_road_grade_deg * 0.1).min(0.35);
        planning.max_road_surface_slope_deg -= (s.max_road_surface_slope_deg * 0.1).min(0.25);
        planning.shoreline_margin_m += 0.12;
        inspect_edge(
            terrain,
            grid.nodes[a.min(b)].dir,
            grid.nodes[a.max(b)].dir,
            planning,
        )
    })
}
#[derive(Clone, Copy)]
struct QueueEntry {
    node: usize,
    g: f64,
    f: f64,
}
impl PartialEq for QueueEntry {
    fn eq(&self, o: &Self) -> bool {
        self.node == o.node && self.g == o.g && self.f == o.f
    }
}
impl Eq for QueueEntry {}
impl PartialOrd for QueueEntry {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for QueueEntry {
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.total_cmp(&self.f)
            .then_with(|| o.g.total_cmp(&self.g))
            .then_with(|| o.node.cmp(&self.node))
    }
}
fn find_route(
    terrain: &ForestTerrain,
    grid: &Grid,
    start: usize,
    goal: usize,
    s: ForestLayoutSettings,
    cache: &mut HashMap<RoadId, Option<EdgeProof>>,
    unreachable: &mut [bool],
) -> Option<Vec<usize>> {
    let mut queue = BinaryHeap::new();
    let mut distance = vec![f64::INFINITY; grid.nodes.len()];
    let mut previous = vec![usize::MAX; grid.nodes.len()];
    let mut closed = vec![false; grid.nodes.len()];
    let heuristic =
        |n: usize| arc_angle(grid.nodes[n].dir, grid.nodes[goal].dir) * terrain.radius_m();
    distance[start] = 0.;
    queue.push(QueueEntry {
        node: start,
        g: 0.,
        f: heuristic(start),
    });
    while let Some(current) = queue.pop() {
        let n = current.node;
        if closed[n] || current.g > distance[n] {
            continue;
        }
        if n == goal {
            let mut path = vec![n];
            let mut it = n;
            while it != start {
                it = previous[it];
                path.push(it);
            }
            path.reverse();
            return Some(path);
        }
        closed[n] = true;
        for &to in &grid.adj[n] {
            if closed[to] || unreachable[to] {
                continue;
            }
            let Some(proof) = edge_proof(terrain, grid, n, to, s, cache) else {
                continue;
            };
            let grade_weight = 0.25 * (proof.max_grade / s.max_road_grade_deg).powi(2);
            let organic = 0.06 * rand01(road_id(n, to).0 ^ terrain.seed());
            let next = current.g + proof.length * (1. + grade_weight + organic);
            if next < distance[to] {
                distance[to] = next;
                previous[to] = n;
                queue.push(QueueEntry {
                    node: to,
                    g: next,
                    f: next + heuristic(to),
                });
            }
        }
    }
    // Exhausted symmetric component cannot reach existing connected network.
    for (i, c) in closed.into_iter().enumerate() {
        if c {
            unreachable[i] = true;
        }
    }
    None
}
fn append_route(
    terrain: &ForestTerrain,
    grid: &Grid,
    path: &[usize],
    kind: RoadKind,
    s: ForestLayoutSettings,
    cache: &mut HashMap<RoadId, Option<EdgeProof>>,
    roads: &mut BTreeMap<RoadId, RoadSegment>,
) {
    for pair in path.windows(2) {
        let a = pair[0].min(pair[1]);
        let b = pair[0].max(pair[1]);
        let id = road_id(a, b);
        let width = if kind == RoadKind::CountryLane {
            s.road_half_width_m
        } else {
            s.trail_half_width_m
        };
        if let Some(old) = roads.get_mut(&id) {
            if width > old.half_width_m {
                old.half_width_m = width;
                old.kind = kind;
            }
            continue;
        }
        let proof =
            edge_proof(terrain, grid, a, b, s, cache).expect("route contains checked edges");
        roads.insert(
            id,
            RoadSegment {
                id,
                from: NodeId(a as u32),
                to: NodeId(b as u32),
                start: grid.nodes[a].dir,
                end: grid.nodes[b].dir,
                kind,
                half_width_m: width,
                length_m: proof.length,
                sampled_max_grade_deg: proof.max_grade,
                sampled_max_surface_slope_deg: proof.max_surface_slope,
                sampled_min_elevation_m: proof.min_elevation,
            },
        );
    }
}
type Connected = (
    Vec<Site>,
    BTreeMap<RoadId, RoadSegment>,
    BTreeSet<(usize, usize)>,
);
fn ordered(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}
// E290_LAYOUT_EXTENSION_BEGIN
// Exact per-candidate nearest admitted site row. On Large the old nested
// nearest scan would revisit all earlier selected villages for every trial.
// Seed once and compare against just the newly CONNECTED site thereafter.
fn initial_nearest_sites(candidates:&[Site],first:Site)->Vec<(usize,f64)>{
    candidates.iter().map(|c|(0,c.dir.distance_squared(first.dir))).collect()
}
fn extend_nearest_sites(candidates:&[Site],nearest:&mut [(usize,f64)],index:usize,site:Site){
    debug_assert_eq!(candidates.len(),nearest.len());
    for (c,row) in candidates.iter().zip(nearest){
        let d=c.dir.distance_squared(site.dir);
        // Original total_cmp then lower admitted index. An exact tie never
        // replaces an earlier admitted site, even duplicate directions.
        if d.total_cmp(&row.1).is_lt(){*row=(index,d);}
    }
}
// E290_LAYOUT_EXTENSION_END
fn build_connected(
    terrain: &ForestTerrain,
    grid: &Grid,
    candidates: &[Site],
    home: usize,
    s: ForestLayoutSettings,
    cache: &mut HashMap<RoadId, Option<EdgeProof>>,
    best: &mut usize,
) -> Option<Connected> {
    let mut selected = vec![candidates[home]];
    let mut roads = BTreeMap::new();
    let mut links = BTreeSet::new();
    let mut rejected = vec![false; grid.nodes.len()];
    rejected[candidates[home].node] = true;
    let mut disconnected = vec![false; grid.nodes.len()];
// E290_LAYOUT_EXTENSION_BEGIN
    // Selected size/biome recipes ONLY. Legacy closest-site scan below is
    // untouched; selected rows cache that exact answer, not approximate it.
    let mut selected_nearest=terrain.selected_planet_recipe().map(|_|
        initial_nearest_sites(candidates,candidates[home]));
// E290_LAYOUT_EXTENSION_END
    while selected.len() < s.village_count as usize {
        // Maximise distance to nearest existing settlement (sphere chord order
        // matches geodesic order); stable node ties, no face-dependent bias.
        let mut pick: Option<(f64, Site, usize)> = None;
// E290_LAYOUT_EXTENSION_BEGIN
        let mut nearest_rows=selected_nearest.as_ref().map(|rows|rows.iter());
// E290_LAYOUT_EXTENSION_END
        for c in candidates.iter().copied() {
// E290_LAYOUT_EXTENSION_BEGIN
            // Consume the candidate row BEFORE either skip: rejected and
            // route-disconnected nodes must never shift subsequent rows.
            let cached=nearest_rows.as_mut().map(|rows|*rows.next().expect("exact candidate cache"));
// E290_LAYOUT_EXTENSION_END
            if rejected[c.node] || disconnected[c.node] {
                continue;
            }
// E290_LAYOUT_EXTENSION_BEGIN
            if let Some((nearest,dist))=cached{
                if pick.is_none_or(|(old,p,_)|dist>old||(dist==old&&c.node<p.node)){
                    pick=Some((dist,c,nearest));
                }
                continue;
            }
// E290_LAYOUT_EXTENSION_END
            let (nearest, dist) = selected
                .iter()
                .enumerate()
                .map(|(i, p)| (i, c.dir.distance_squared(p.dir)))
                .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)))
                .unwrap();
            if pick.is_none_or(|(old, p, _)| dist > old || (dist == old && c.node < p.node)) {
                pick = Some((dist, c, nearest));
            }
        }
        let Some((_, candidate, nearest)) = pick else {
            return None;
        };
        let goal = selected[nearest];
        if arc_angle(candidate.dir, goal.dir) * terrain.radius_m() < s.village_min_spacing_m {
            return None;
        }
        rejected[candidate.node] = true;
        let Some(path) = find_route(
            terrain,
            grid,
            candidate.node,
            goal.node,
            s,
            cache,
            &mut disconnected,
        ) else {
            continue;
        };
        append_route(
            terrain,
            grid,
            &path,
            RoadKind::CountryLane,
            s,
            cache,
            &mut roads,
        );
        links.insert(ordered(candidate.node, goal.node));
        selected.push(candidate);
// E290_LAYOUT_EXTENSION_BEGIN
        // Admission follows successful route append and selected.push only.
        // A failed/disconnected candidate never enters any nearest-site row.
        if let Some(rows)=selected_nearest.as_mut(){
            extend_nearest_sites(candidates,rows,selected.len()-1,candidate);
        }
// E290_LAYOUT_EXTENSION_END
        *best = (*best).max(selected.len());
    }
    Some((selected, roads, links))
}
fn add_loops(
    terrain: &ForestTerrain,
    grid: &Grid,
    selected: &[Site],
    links: &BTreeSet<(usize, usize)>,
    s: ForestLayoutSettings,
    cache: &mut HashMap<RoadId, Option<EdgeProof>>,
    roads: &mut BTreeMap<RoadId, RoadSegment>,
) {
    let mut pairs = Vec::new();
    for a in 0..selected.len() {
        for b in a + 1..selected.len() {
            let p = selected[a];
            let q = selected[b];
            if !links.contains(&ordered(p.node, q.node)) {
                pairs.push((p.dir.distance_squared(q.dir), p.node, q.node));
            }
        }
    }
    pairs.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    let mut count = 0;
    let mut disconnected = vec![false; grid.nodes.len()];
    for (_, a, b) in pairs {
        if count >= s.additional_links {
            break;
        }
        let Some(path) = find_route(terrain, grid, a, b, s, cache, &mut disconnected) else {
            continue;
        };
        if path
            .windows(2)
            .all(|p| roads.contains_key(&road_id(p[0], p[1])))
        {
            continue;
        }
        append_route(terrain, grid, &path, RoadKind::Footpath, s, cache, roads);
        count += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spatial_caps_preserve_full_exact_queries_and_vegetation_all_selected_sizes() {
        use crate::terrain::SelectedPlanetRecipe;
        for (size_id,radius,raster,n,villages,links,sub) in [
            (0,1000.,131_072,28,6,2,8),
            (1,2000.,262_144,56,24,5,8),
            (2,6250.,1_048_576,128,120,16,11),
        ] {
            let settings=ForestLayoutSettings {
                graph_face_side:n,village_count:villages,additional_links:links,
                vegetation_subdivisions:sub,..Default::default()
            };
            let terrain=ForestTerrain::with_selected_recipe(42,radius,ForestTerrainSettings::default(),
                SelectedPlanetRecipe {size_id,version:1,face_resolution:raster,graph_face_side:n,
                    village_count:villages,additional_links:links,vegetation_subdivisions:sub,
                    biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION}).unwrap();
            let layout=ForestLayout::new(&terrain,settings).unwrap();
            assert!(layout.road_index.root.is_some() && layout.village_index.root.is_some());
            let mut directions=vec![DVec3::Y,DVec3::NEG_Y,DVec3::X,DVec3::NEG_Z,
                DVec3::new(1.,1.,0.).normalize(),DVec3::new(1.,-1.,1.).normalize()];
            directions.extend(layout.villages.iter().take(2).map(|v|v.direction));
            let road_count=layout.roads.len();
            for road in layout.roads.iter().step_by((road_count/8).max(1))
                .chain(layout.roads.iter().find(|r|face_uv(r.start).0!=face_uv(r.end).0)) {
                let mid=point_on_arc(road.start,road.end,0.5);
                let across=road.start.cross(road.end).normalize();
                directions.extend([road.start,road.end,mid,
                    offset(mid,across,road.half_width_m,radius),
                    offset(mid,across,road.half_width_m+3.,radius)]);
            }
            let mut cells=BTreeSet::new();
            for q in directions {
                let q=unit(q*12345.).unwrap();
                for extra in [0.,0.9,3.,140.,f64::MAX] {
                    let actual=layout.road_near(q,extra);
                    let exact=layout.road_near_candidates(unit(q).unwrap(),extra,0..road_count);
                    assert_eq!(actual,exact);
                    let actual=layout.village_near(q,extra);
                    let exact=layout.village_near_candidates(unit(q).unwrap(),extra,0..layout.villages.len());
                    assert_eq!(actual,exact);
                }
                // Compare exact stable ID, ground, role, scale, and yaw.
                cells.insert(layout.cell_for(q).unwrap());
            }
            for cell in cells.into_iter().take(18) {
                assert_eq!(layout.vegetation_for_cell(&terrain,cell),
                    layout.vegetation_for_cell_impl(&terrain,cell,false));
            }
            let home=layout.villages[0].direction;
            assert!(layout.road_candidates(home,3./radius).len()<road_count);
            assert!(layout.village_candidates(home,3./radius).len()<layout.villages.len());
            assert_eq!(layout.road_candidates(home,f64::MAX).len(),road_count);
        }
    }

    #[test]
    fn spatial_cap_tree_is_conservative_at_poles_seams_and_invalid_bounds() {
        let centers=[DVec3::Y,DVec3::NEG_Y,DVec3::X,DVec3::NEG_X,DVec3::Z,DVec3::NEG_Z,
            DVec3::new(1.,1.,1.).normalize(), DVec3::new(1.,-1.,-1.).normalize(),
            DVec3::new(-1.,1.,-1.).normalize(), DVec3::new(-1.,-1.,1.).normalize()];
        let angles=[0.0001,0.001,0.1,0.02,0.01,0.3,0.004,0.07,0.19,0.2];
        let index=SpatialCapIndex::new(centers.into_iter().zip(angles).enumerate()
            .map(|(i,(q,a))|CapEntry::new(i,q,a)));
        for center in centers {
            for reach in [0.,0.01,0.3,0.7] {
                let got=index.candidates(center,reach,centers.len());
                for (i,(q,a)) in centers.into_iter().zip(angles).enumerate() {
                    if arc_angle(center,q)<=reach+a {
                        assert!(got.contains(&i));
                    }
                }
            }
        }
        let invalid=SpatialCapIndex::new([None,CapEntry::new(1,DVec3::Y,0.1)].into_iter());
        assert_eq!(invalid.candidates(DVec3::X,0.01,2),vec![0,1]);
        assert_eq!(index.candidates(DVec3::ZERO,0.01,centers.len()).len(),centers.len());
    }
// E290_LAYOUT_EXTENSION_BEGIN
    #[test]
    fn selected_nearest_cache_exact_after_successful_routes_preserves_ties_and_skips(){
        let site=|node,dir|Site{node,dir,max_slope_deg:0.,relief_m:0.};
        // Deliberately non-node order, symmetric equal distances, duplicate
        // directions and an omitted failed candidate before later picks.
        let candidates=[site(10,DVec3::Y),site(4,DVec3::X),site(15,DVec3::Z),
            site(2,-DVec3::X),site(22,-DVec3::Y),site(1,DVec3::X),site(9,-DVec3::Z)];
        let mut admitted=vec![candidates[0]];
        let mut cache=initial_nearest_sites(&candidates,admitted[0]);
        let exact=|c:Site,admitted:&[Site]|admitted.iter().enumerate()
            .map(|(i,p)|(i,c.dir.distance_squared(p.dir)))
            .min_by(|a,b|a.1.total_cmp(&b.1).then_with(||a.0.cmp(&b.0))).unwrap();
        for (i,c) in candidates.iter().copied().enumerate(){assert_eq!(cache[i],exact(c,&admitted));}
        // Route failure at index 2 causes no extension. Route admissions at
        // 1,3,5 yield several exact ties, and 5 repeats admitted direction 1.
        for index in [1,3,5,4]{
            let candidate=candidates[index];
            admitted.push(candidate);
            extend_nearest_sites(&candidates,&mut cache,admitted.len()-1,candidate);
            let mut rows=cache.iter();
            let mut cached_pick:Option<(f64,usize,usize)>=None;
            let mut original_pick:Option<(f64,usize,usize)>=None;
            for (i,c) in candidates.iter().copied().enumerate(){
                let (near,d)=*rows.next().unwrap();
                let original=exact(c,&admitted);
                assert_eq!((near,d),original);
                if i==2||admitted.iter().any(|a|a.node==c.node){continue;}
                if cached_pick.is_none_or(|(old,node,_)|d>old||(d==old&&c.node<node)){
                    cached_pick=Some((d,c.node,near));
                }
                let (near,d)=original;
                if original_pick.is_none_or(|(old,node,_)|d>old||(d==old&&c.node<node)){
                    original_pick=Some((d,c.node,near));
                }
            }
            assert!(rows.next().is_none());assert_eq!(cached_pick,original_pick);
        }
        assert_eq!(cache[5],(1,0.)); // earliest admitted X stays even duplicate X.
        assert!(admitted.iter().all(|c|c.node!=candidates[2].node));
    }
    #[test]
    fn selected_habitat_and_dune_roads_are_deterministic_and_legacy_distinct() {
        use crate::terrain::{SelectedPlanetRecipe, ForestTerrainSettings};
        let settings=ForestLayoutSettings::default();
        let recipe=SelectedPlanetRecipe{size_id:1,version:1,face_resolution:262_144,
            graph_face_side:settings.graph_face_side,village_count:settings.village_count,
            additional_links:settings.additional_links,vegetation_subdivisions:settings.vegetation_subdivisions,
            biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION};
        let legacy=ForestTerrain::new(42,2000.).unwrap();
        let selected=ForestTerrain::with_selected_recipe(42,2000.,ForestTerrainSettings::default(),recipe).unwrap();
        let old=ForestLayout::new(&legacy,settings).unwrap();
        let live=ForestLayout::new(&selected,settings).unwrap();
        assert_eq!(live.selected_planet_recipe(),Some(recipe));
        assert_eq!(old.selected_planet_recipe(),None);
        let same=ForestLayout::new(&selected,settings).unwrap();
        assert_eq!(same.villages(),live.villages());
        assert_eq!(same.roads(),live.roads());
        let old_repeat=ForestLayout::new(&legacy,settings).unwrap();
        assert_eq!(old.villages(),old_repeat.villages());
        assert_eq!(old.roads(),old_repeat.roads());
        assert!(!live.matches_terrain(&legacy)&&!old.matches_terrain(&selected));
        assert!(live.matches_terrain(&selected)&&old.matches_terrain(&legacy));
        let mut wrong=settings; wrong.vegetation_subdivisions+=1;
        assert!(ForestLayout::new(&selected,wrong).is_err());
        let mut count=0;
        for i in (0..live.coarse_cell_count()).step_by(191) {
            let cell=NodeId(i as u32);
            let plants=live.vegetation_for_cell(&selected,cell);
            assert_eq!(plants, live.vegetation_for_cell(&selected,cell));
            assert!(live.vegetation_for_cell(&legacy,cell).is_empty());
            for a in plants {
                let sample=selected.sample(a.direction).unwrap();
                assert_eq!(sample.ground_position(),a.ground_position);
                assert_ne!(sample.water,WaterKind::Lake);
                let clearance=match a.kind {VegetationKind::Conifer|VegetationKind::Broadleaf|VegetationKind::Birch=>3.,VegetationKind::Deadwood=>1.7,VegetationKind::AridRock=>2.8,_=>0.9};
                assert!(live.allows_vegetation(a.direction,clearance));
                assert_eq!(a.id.0>>16,u64::from(cell.0));
                assert!(a.scale_hint.is_finite()&&a.scale_hint>0.);
                count+=1;
            }
        }
        assert!(count>0);
    }
// E290_LAYOUT_EXTENSION_END
    fn assert_network(seed: u64) {
        let terrain = ForestTerrain::new(seed, 2000.).unwrap();
        let settings = ForestLayoutSettings::default();
        let layout = ForestLayout::new(&terrain, settings).unwrap();
        assert_eq!(layout.villages().len(), settings.village_count as usize);
        assert!(layout.villages()[0].is_homebase);
        let mut edges = BTreeMap::<NodeId, Vec<NodeId>>::new();
        let mut lanes = 0;
        let mut trails = 0;
        let mut visited_faces = BTreeSet::new();
        let mut max_grade: f64 = 0.;
        let mut min_elevation = f64::INFINITY;
        for r in layout.roads() {
            edges.entry(r.from).or_default().push(r.to);
            edges.entry(r.to).or_default().push(r.from);
            assert!(r.sampled_max_grade_deg <= settings.max_road_grade_deg);
            assert!(r.sampled_max_surface_slope_deg <= settings.max_road_surface_slope_deg);
            max_grade = max_grade.max(r.sampled_max_grade_deg);
            min_elevation = min_elevation.min(r.sampled_min_elevation_m);
            if r.kind == RoadKind::CountryLane {
                lanes += 1;
            } else {
                trails += 1;
            }
            let q = point_on_arc(r.start, r.end, 0.5);
            assert!(layout.road_near(q, 0.).is_some());
            // A second pass uses a denser independent sampling lattice.
            let mut independent = settings;
            independent.route_sample_step_m *= 0.5;
            independent.road_half_width_m = r.half_width_m;
            let fine = inspect_edge(&terrain, r.start, r.end, independent).unwrap_or_else(|| {
                panic!("fine route grade or dry corridor violation on {:?}", r.id)
            });
            max_grade = max_grade.max(fine.max_grade);
            // Recheck shoulders and center at independent positions from planning.
            let lateral = r.start.cross(r.end).normalize();
            for t in [0.13, 0.37, 0.69, 0.91] {
                let pos = point_on_arc(r.start, r.end, t);
                for offset_m in [-r.half_width_m, 0., r.half_width_m] {
                    let g = terrain
                        .sample(offset(pos, lateral, offset_m, 2000.))
                        .unwrap();
                    assert_eq!(g.water, WaterKind::Dry, "wet road {:?} t={t}", r.id);
                }
            }
        }
        assert!(lanes > 0 && trails > 0);
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::from([layout.villages()[0].node]);
        while let Some(n) = queue.pop_front() {
            if !seen.insert(n) {
                continue;
            }
            queue.extend(edges[&n].iter().copied());
        }
        for v in layout.villages() {
            assert!(seen.contains(&v.node));
            assert!(v.sampled_max_slope_deg <= settings.settlement_max_slope_deg);
            assert!(v.sampled_relief_m <= settings.settlement_max_relief_m);
            assert!(v.access_heading.dot(v.direction).abs() < 1e-9);
            assert!(layout.village_near(v.direction, 0.).is_some());
            assert!(!layout.allows_vegetation(v.direction, 0.));
            visited_faces.insert(face_uv(v.direction).0);
        }
        // Distribution across all six hemispheres and a near-antipodal pair.
        assert_eq!(visited_faces.len(), 6);
        for axis in [
            DVec3::X,
            -DVec3::X,
            DVec3::Y,
            -DVec3::Y,
            DVec3::Z,
            -DVec3::Z,
        ] {
            assert!(
                layout
                    .villages()
                    .iter()
                    .any(|v| v.direction.dot(axis) > 0.68)
            );
        }
        assert!(layout.villages().iter().any(|a| {
            layout
                .villages()
                .iter()
                .any(|b| a.direction.dot(b.direction) < -0.94)
        }));
        let seams = layout
            .roads()
            .iter()
            .filter(|r| face_uv(r.start).0 != face_uv(r.end).0)
            .count();
        assert!(seams > 0);
        let mut plants = 0;
        let mut ids = BTreeSet::new();
        for i in (0..layout.coarse_cell_count()).step_by(173) {
            let anchors = layout.vegetation_for_cell(&terrain, NodeId(i as u32));
            assert_eq!(
                anchors,
                layout.vegetation_for_cell(&terrain, NodeId(i as u32))
            );
            for a in anchors {
                assert!(ids.insert(a.id));
                assert_eq!(layout.cell_for(a.direction), Some(NodeId(i as u32)));
                assert!(layout.allows_vegetation(a.direction, 0.8));
                let g = terrain.sample(a.direction).unwrap();
                assert_ne!(g.water, WaterKind::Lake);
                assert_eq!(g.ground_position(), a.ground_position);
                plants += 1;
            }
        }
        assert!(plants > 100);
        println!(
            "E244 seed={seed} villages={} roads={} lanes={lanes} trails={trails} seams={seams} max_grade={max_grade:.2} min_elevation={min_elevation:.2} vegetation_samples={plants}",
            layout.villages().len(),
            layout.roads().len()
        );
    }
    #[test]
    fn sphere_seed_42() {
        assert_network(42);
    }
    #[test]
    fn sphere_seed_95() {
        assert_network(95);
    }
    #[test]
    fn sphere_seed_237() {
        assert_network(237);
    }
    #[test]
    fn exact_reproducibility_and_arc_seam_antipode() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let settings = ForestLayoutSettings::default();
        let a = ForestLayout::new(&terrain, settings).unwrap();
        let b = ForestLayout::new(&terrain, settings).unwrap();
        assert_eq!(a.villages(), b.villages());
        assert_eq!(a.roads(), b.roads());
        let seam = a
            .roads()
            .iter()
            .find(|r| face_uv(r.start).0 != face_uv(r.end).0)
            .unwrap();
        let q = point_on_arc(seam.start, seam.end, 0.5);
        assert!(a.road_near(q, 0.).is_some());
        // Scaled radial vectors describe the same physical position. The
        // small floating tolerance permits normalisation round-off only.
        let p = a.road_near(q, 0.).unwrap();
        let scaled = a.road_near(q * 12345., 0.).unwrap();
        assert_eq!(p.road, scaled.road);
        assert!((p.centerline_distance_m - scaled.centerline_distance_m).abs() < 1e-8);
        assert!(distance_to_arc(-q, seam.start, seam.end) > 3.0);
        assert!(a.query(DVec3::ZERO).is_none());
        assert!(a.query(DVec3::splat(f64::NAN)).is_none());
        let n = settings.graph_face_side as usize;
        for face in 0..6 {
            for i in 0..n {
                for j in [0, n - 1] {
                    let v = face_dir(face, center_coord(i as f64, n), center_coord(j as f64, n));
                    assert_eq!(cell_for(v, n), pack(face, i, j, n));
                }
            }
        }
    }
    #[test]
    fn invalid_profile_rejected() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let mut settings = ForestLayoutSettings::default();
        settings.road_half_width_m = f64::NAN;
        assert!(ForestLayout::new(&terrain, settings).is_err());
    }
}
