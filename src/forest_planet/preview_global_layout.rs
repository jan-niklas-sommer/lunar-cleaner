//! E244 native-facing projection of the persistent spherical settlement recipe.
//! No second placement recipe: villages, routes and plants carry the original
//! stable IDs and are selected from ForestLayout. The local view may move
//! across cube seams or poles, without inventing opposite-side anchors.

use crate::layout::{
    ForestLayout, ForestLayoutSettings, NodeId, RoadId, RoadKind, RoadProximity, RoadSegment,
    VegetationAnchor, VegetationId, VillageAnchor, VillageId,
};
use crate::terrain::{ForestTerrain, ForestTerrainSettings};
use bevy::math::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatchBasis {
    pub up: DVec3,
    pub east: DVec3,
    pub south: DVec3,
    pub radius_m: f64,
}

impl PatchBasis {
    /// Exactly the native preview's tangent convention: x = east, z = south.
    pub fn new(up: DVec3, radius_m: f64) -> Option<Self> {
        if !radius_m.is_finite() || radius_m <= 0. {
            return None;
        }
        let up = unit(up)?;
        let east = if up.cross(DVec3::Z).length_squared() < 0.0001 {
            up.cross(DVec3::Y).normalize()
        } else {
            up.cross(DVec3::Z).normalize()
        };
        let south = east.cross(up).normalize();
        Some(Self {
            up,
            east,
            south,
            radius_m,
        })
    }

    pub fn direction(self, xz: DVec2) -> Option<DVec3> {
        if !xz.is_finite() {
            return None;
        }
        unit(self.up * self.radius_m + self.east * xz.x + self.south * xz.y)
    }

    /// Inverse of native Patch::direction. The far hemisphere must NOT be
    /// projected by a signed denominator: antipodes would masquerade as nearby.
    pub fn project(self, direction: DVec3) -> Option<DVec2> {
        let q = unit(direction)?;
        let w = q.dot(self.up);
        if w <= 0. {
            return None;
        }
        let p = DVec2::new(q.dot(self.east), q.dot(self.south)) * (self.radius_m / w);
        p.is_finite().then_some(p)
    }

    /// Native x/z are chart coordinates, while y is actual radial ground's
    /// vertical projection relative to reference sphere (exact Patch::height).
    pub fn ground_position(self, body_point: DVec3) -> Option<DVec3> {
        let xz = self.project(body_point)?;
        let y = body_point.dot(self.up) - self.radius_m;
        y.is_finite().then_some(DVec3::new(xz.x, y, xz.y))
    }

    /// Project the differential of a body-space tangent heading into the
    /// native chart, so orientation follows an anchor rather than the camera.
    pub fn heading(self, direction: DVec3, tangent: DVec3) -> Option<DVec2> {
        let q = unit(direction)?;
        let w = q.dot(self.up);
        if w <= 0. || !tangent.is_finite() {
            return None;
        }
        let dw = tangent.dot(self.up);
        let x = tangent.dot(self.east) * w - q.dot(self.east) * dw;
        let z = tangent.dot(self.south) * w - q.dot(self.south) * dw;
        DVec2::new(x, z).try_normalize()
    }
}

fn unit(v: DVec3) -> Option<DVec3> {
    if !v.is_finite() {
        return None;
    }
    let scale = v.abs().max_element();
    if scale == 0. {
        return None;
    }
    (v / scale).try_normalize()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatchBounds {
    pub min: DVec2,
    pub max: DVec2,
}

impl PatchBounds {
    pub fn new(min: DVec2, max: DVec2) -> Option<Self> {
        (min.is_finite() && max.is_finite() && min.x < max.x && min.y < max.y)
            .then_some(Self { min, max })
    }

    pub fn symmetric(half_width_m: f64) -> Option<Self> {
        Self::new(DVec2::splat(-half_width_m), DVec2::splat(half_width_m))
    }

    pub fn contains(self, point: DVec2) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }

    fn padded(self, pad: f64) -> Self {
        Self {
            min: self.min - DVec2::splat(pad),
            max: self.max + DVec2::splat(pad),
        }
    }

    fn corners(self) -> [DVec2; 4] {
        [
            self.min,
            DVec2::new(self.max.x, self.min.y),
            self.max,
            DVec2::new(self.min.x, self.max.y),
        ]
    }

    fn valid(self) -> bool {
        Self::new(self.min, self.max).is_some()
    }

    // Upper-bound local gnomonic scale at chart corners plus modest padding.
    // Road rendering may need its width even with centerline just outside.
    fn scale_bound(self, radius: f64, width: f64) -> f64 {
        let far = self
            .corners()
            .into_iter()
            .map(|p| p.length())
            .fold(0., f64::max);
        let angle =
            ((far / radius).atan() + width / radius).min(std::f64::consts::FRAC_PI_2 - 0.001);
        1. / angle.cos().powi(2)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocalVillage {
    pub anchor: VillageAnchor,
    pub position: DVec3,
    pub access_heading: DVec2,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocalRoad {
    pub id: RoadId,
    pub kind: RoadKind,
    pub half_width_m: f64,
    /// Clipped centreline sampled on actual earth; x/z in preview chart.
    /// Small parts may lie outside the exact patch for visible road edges.
    pub points: Vec<DVec3>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocalVegetation {
    pub anchor: VegetationAnchor,
    pub position: DVec3,
    pub heading: DVec2,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocalLayout {
    pub seed: u64,
    pub settings: ForestLayoutSettings,
    terrain_profile: ForestTerrainSettings,
    pub basis: PatchBasis,
    pub bounds: PatchBounds,
    pub villages: Vec<LocalVillage>,
    pub roads: Vec<LocalRoad>,
    pub vegetation: Vec<LocalVegetation>,
    pub source_cells: Vec<NodeId>,
}

impl LocalLayout {
    /// Retain the immutable Earth profile as well as seed/layout settings.
    /// A projection created under a different wetland/moisture configuration
    /// must not be used to select roads or plants in an otherwise same-seed world.
    pub fn matches_layout(&self, layout: &ForestLayout) -> bool {
        self.seed == layout.seed()
            && self.settings == layout.settings()
            && self.terrain_profile == layout.terrain_settings()
            && self.basis.radius_m.to_bits() == layout.radius_m().to_bits()
    }
    /// Exact spherical road edge distance, not nearest projected polyline
    /// approximation. Use this for ground materials and path-width decisions.
    pub fn road_near(
        &self,
        layout: &ForestLayout,
        xz: DVec2,
        extra_m: f64,
    ) -> Option<RoadProximity> {
        if !self.matches_layout(layout) {
            return None;
        }
        layout.road_near(self.basis.direction(xz)?, extra_m)
    }

    pub fn village_near(
        &self,
        layout: &ForestLayout,
        xz: DVec2,
        extra_m: f64,
    ) -> Option<VillageId> {
        if !self.matches_layout(layout) {
            return None;
        }
        layout.village_near(self.basis.direction(xz)?, extra_m)
    }
}

/// Project stable world anchors for a local native patch. Must use the same
/// saved terrain profile supplied to ForestLayout. No renderer/asset IO.
fn validated_patch_corners(
    layout:&ForestLayout,terrain:&ForestTerrain,basis:PatchBasis,bounds:PatchBounds,
)->Result<[DVec3;4],String>{
    if !bounds.valid()
        || PatchBasis::new(basis.up, basis.radius_m).is_none_or(|expected| {
            expected.up.distance(basis.up) > 1e-10
                || expected.east.distance(basis.east) > 1e-10
                || expected.south.distance(basis.south) > 1e-10
        })
        || !layout.matches_terrain(terrain)
        || layout.radius_m().to_bits() != basis.radius_m.to_bits()
    {
        return Err("forest layout and terrain/basis/bounds mismatch".into());
    }
    // The immutable terrain's complete seed, radius, settings and selected
    // recipe were compared above. ForestLayout construction sampled all fixed
    // village positions from that exact deterministic ground sampler; there
    // is no mutable terrain/geometry state (homebase exclusions only change
    // vegetation IDs). In the bounded normal domain re-sampling every village
    // and its unused normal/moisture on each observer move is redundant.
    // Preserve the historical defensive check for exceptional profiles.
    if !bounded_sampler_domain(terrain,basis.radius_m) && layout.villages().iter().any(|v| {
        terrain
            .sample(v.direction)
            .is_none_or(|s| s.ground_position().distance(v.ground_position) > 1e-7)
    }) {
        return Err("forest layout terrain profile mismatch".into());
    }
    let [a, b, c, d] = bounds.corners().map(|p| basis.direction(p));
    Ok([
        a.ok_or("invalid patch corner")?,
        b.ok_or("invalid patch corner")?,
        c.ok_or("invalid patch corner")?,
        d.ok_or("invalid patch corner")?,
    ])
}

/// Project stable world anchors for a local native patch using the same
/// saved terrain profile supplied to ForestLayout. No renderer/asset IO.
pub fn project_patch(
    layout: &ForestLayout,
    terrain: &ForestTerrain,
    basis: PatchBasis,
    bounds: PatchBounds,
) -> Result<LocalLayout, String> {
    project_patch_inner(layout, terrain, basis, bounds, None)
}

/// The bridge owns these already published immutable canonical anchors.
/// No second vegetation selection or generation; all original chart geometry
/// and source-cell inclusion remain unchanged.
pub(crate) struct PublishedPatchAnchors {
    pub vegetation: BTreeMap<VegetationId, VegetationAnchor>,
    pub roads: BTreeMap<RoadId, RoadSegment>,
    pub villages: BTreeSet<VillageId>,
}

pub(crate) fn project_published_patch(
    layout: &ForestLayout, terrain: &ForestTerrain, basis: PatchBasis,
    bounds: PatchBounds, anchors: &PublishedPatchAnchors,
) -> Result<LocalLayout, String> {
    let patch = project_patch_inner(layout, terrain, basis, bounds, Some(anchors))?;
    if patch.vegetation.iter().map(|v| v.anchor.id).collect::<BTreeSet<_>>()
        != anchors.vegetation.keys().copied().collect()
        || patch.roads.iter().map(|r| r.id).collect::<BTreeSet<_>>()
            != anchors.roads.keys().copied().collect()
        || patch.villages.iter().map(|v| v.anchor.id).collect::<BTreeSet<_>>() != anchors.villages
    {
        return Err("decor presentation missing published anchors".into());
    }
    Ok(patch)
}

fn project_patch_inner(
    layout: &ForestLayout, terrain: &ForestTerrain, basis: PatchBasis,
    bounds: PatchBounds, published: Option<&PublishedPatchAnchors>,
) -> Result<LocalLayout, String> {
    let corners=validated_patch_corners(layout,terrain,basis,bounds)?;
    #[cfg(feature = "perf-chrome-trace")]
    let village_span = bevy::log::info_span!("forest_decor_project_villages").entered();
    let mut villages = Vec::new();
    for index in projected_cap_candidates(layout,basis,bounds,false) {
        let anchor = layout.villages()[index];
        if published.is_some_and(|p| !p.villages.contains(&anchor.id)) { continue; }
        let Some(position) = basis.ground_position(anchor.ground_position) else {
            continue;
        };
        let distance = patch_distance(anchor.direction, basis, bounds, corners) * basis.radius_m;
        if distance > anchor.clearing_radius_m {
            continue;
        }
        let access_heading = basis
            .heading(anchor.direction, anchor.access_heading)
            .unwrap_or(DVec2::X);
        villages.push(LocalVillage {
            anchor,
            position,
            access_heading,
        });
    }
    villages.sort_by_key(|v| v.anchor.id);

    #[cfg(feature = "perf-chrome-trace")]
    drop(village_span);
    #[cfg(feature = "perf-chrome-trace")]
    let road_span = bevy::log::info_span!("forest_decor_project_roads").entered();
    let mut roads = Vec::new();
    for index in projected_cap_candidates(layout,basis,bounds,true) {
        let road = &layout.roads()[index];
        let Some((a,b,steps))=projected_road_request(road,basis,bounds,layout.settings().route_sample_step_m)? else{continue;};
        let selected = match published {
            Some(p) => match p.roads.get(&road.id) {
                Some(candidate) if candidate != road => return Err("foreign published road anchor".into()),
                Some(_) => true,
                None => false,
            },
            None => true,
        };
        // Same defensive admission as residency: never skip historical errors
        // in exotic charts. For bounded valid radial terrain a clipped finite
        // near-chart segment cannot produce an invalid sample/projection.
        if !selected && bounded_sampler_domain(terrain, basis.radius_m)
            && [a,b].iter().all(|p| p.is_finite() && p.abs().max_element() <= basis.radius_m*2.)
        { continue; }
        let mut points = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let p = a.lerp(b, i as f64 / steps as f64);
            let dir = basis
                .direction(p)
                .ok_or("invalid projected road direction")?;
            let ground = terrain
                .sample(dir)
                .ok_or("invalid road terrain sample")?
                .ground_position();
            points.push(
                basis
                    .ground_position(ground)
                    .ok_or("invalid local road point")?,
            );
        }
        if !selected { continue; }
        roads.push(LocalRoad {
            id: road.id,
            kind: road.kind,
            half_width_m: road.half_width_m,
            points,
        });
    }
    roads.sort_by_key(|r| r.id);

    #[cfg(feature = "perf-chrome-trace")]
    drop(road_span);
    #[cfg(feature = "perf-chrome-trace")]
    let vegetation_span = bevy::log::info_span!("forest_decor_project_vegetation").entered();
    let source_cells = candidate_cells(layout, basis, bounds);
    let vegetation = if let Some(published) = published {
        let mut vegetation = Vec::with_capacity(published.vegetation.len());
        for (&id, &anchor) in &published.vegetation {
            let Some(cell) = layout.cell_for(anchor.direction) else {
                return Err("invalid published vegetation direction".into());
            };
            // Canonical jitter is strictly inside its source cell. Require
            // exact ID provenance and the original source-cell chart test.
            if id != anchor.id || id.0 >> 16 != u64::from(cell.0)
                || layout.normal_homebase_exclusions().contains(&id)
                || !anchor.yaw_radians.is_finite() || !anchor.scale_hint.is_finite()
            {
                return Err("invalid published vegetation provenance".into());
            }
            if source_cells.binary_search(&cell).is_err() { continue; }
            let Some(position) = basis.ground_position(anchor.ground_position) else { continue; };
            if bounds.contains(DVec2::new(position.x, position.z)) {
                vegetation.push(local_vegetation(basis, anchor, position));
            }
        }
        // BTreeMap order is exactly old stable-ID sort.
        vegetation
    } else {
        collect_projected_vegetation(layout,terrain,basis,bounds,&source_cells,None,
            |anchor,position|local_vegetation(basis,anchor,position),|v|v.anchor.id)?
    };
    #[cfg(feature = "perf-chrome-trace")]
    drop(vegetation_span);
    Ok(LocalLayout {
        seed: layout.seed(),
        settings: layout.settings(),
        terrain_profile: terrain.settings(),
        basis,
        bounds,
        villages,
        roads,
        vegetation,
        source_cells,
    })
}

fn local_vegetation(basis: PatchBasis, anchor: VegetationAnchor, position: DVec3) -> LocalVegetation {
    let tangent_basis=PatchBasis::new(anchor.direction,basis.radius_m).unwrap();
    let tangent=tangent_basis.east*anchor.yaw_radians.cos()
        +tangent_basis.south*anchor.yaw_radians.sin();
    let heading=basis.heading(anchor.direction,tangent).unwrap_or(DVec2::X);
    LocalVegetation{anchor,position,heading}
}

/// Shared canonical vegetation placement and exact existing chart
/// inclusion. Bounds are only imposed by the requesting policy; ordinary
/// historical streaming must not inherit the remote optical cap.
fn collect_projected_vegetation<T>(layout:&ForestLayout,terrain:&ForestTerrain,basis:PatchBasis,
    bounds:PatchBounds,cells:&[NodeId],max_anchors:Option<usize>,
    mut project:impl FnMut(VegetationAnchor,DVec3)->T,
    key:impl FnMut(&T)->VegetationId,
)->Result<Vec<T>,String>{
    let mut found=Vec::new();
    for &cell in cells {
        for anchor in COOKED_VEGETATION.get().and_then(|get|get(layout,terrain,cell)).unwrap_or_else(||layout.vegetation_for_cell(terrain,cell)){
            let Some(position)=basis.ground_position(anchor.ground_position)else{continue;};
            if !bounds.contains(DVec2::new(position.x,position.z)){continue;}
            if max_anchors.is_some_and(|max|found.len()>=max){
                return Err("canonical vegetation patch exceeds anchor bound".into());
            }
            found.push(project(anchor,position));
        }
    }
    found.sort_by_key(key);
    Ok(found)
}

fn projected_road_request(road:&RoadSegment,basis:PatchBasis,bounds:PatchBounds,step:f64)
    ->Result<Option<(DVec2,DVec2,usize)>,String>{
    let padding=road.half_width_m*bounds.scale_bound(basis.radius_m,road.half_width_m);
    let Some((a,b))=clip_road(road,basis,bounds.padded(padding))else{return Ok(None);};
    let distance=a.distance(b);
    let steps=((distance/step).ceil() as usize).max(1);
    // Same exact clipped road and historical error.
    if steps>100_000{return Err("local road sampling exceeds patch work bound".into());}
    Ok(Some((a,b,steps)))
}

fn bounded_sampler_domain(terrain: &ForestTerrain, r: f64) -> bool {
    let (lo,hi)=terrain.settings().elevation_bounds_m();
    (1.0..=1_000_000.0).contains(&r)
        && (r*0.1..=r*10.0).contains(&(r+lo))
        && (r*0.1..=r*10.0).contains(&(r+hi))
}

/// A gnomonic near-chart rectangle lies within atan(max_corner_length/R)
/// of its basis up. Road clipping first pads each width by the old chart
/// scale bound; monotonicity in width means the configured maximum padding
/// encloses EVERY original clip rectangle. Village boundary predicates use
/// nondegenerate short minor arcs. All exceptional/numerically marginal
/// charts use the original full ordered candidate sequence.
fn projected_cap_angle(layout: &ForestLayout, basis: PatchBasis, bounds: PatchBounds,
    roads: bool) -> Option<f64> {
    let r = basis.radius_m;
    if !(1.0..=1_000_000.0).contains(&r) || !bounds.valid()
        || !basis.up.is_finite() || !basis.east.is_finite() || !basis.south.is_finite() {
        return None;
    }
    let b = if roads {
        let width = layout.settings().road_half_width_m;
        bounds.padded(width * bounds.scale_bound(r,width))
    } else { bounds };
    let corners = b.corners();
    let far = corners.iter().map(|p| p.length()).fold(0.,f64::max);
    if !b.valid() || !far.is_finite() || far > r { return None; }
    // Minor-arc tolerance in patch_distance must not admit a spurious arc
    // when an exceptional tiny chart edge is virtually degenerate.
    let [a,b,c,d]=corners.map(|p|basis.direction(p));
    let dirs=[a?,b?,c?,d?];
    if (0..4).any(|i| !(1e-5..=1.5).contains(&angle_between(dirs[i],dirs[(i+1)%4]))) {
        return None;
    }
    Some((far/r).atan() + 1e-8)
}
fn projected_cap_candidates(layout: &ForestLayout, basis: PatchBasis, bounds: PatchBounds,
    roads: bool) -> Vec<usize> {
    match (roads, projected_cap_angle(layout,basis,bounds,roads)) {
        (true,Some(angle))=>layout.road_candidates(basis.up,angle),
        (false,Some(angle))=>layout.village_candidates(basis.up,angle),
        (true,None)=>(0..layout.roads().len()).collect(),
        (false,None)=>(0..layout.villages().len()).collect(),
    }
}

/// A real resident road anchor is selected separately from its mesh. The
/// vegetation caller never uses the sampled points. Skip only their
/// materialization in the bounded near-chart domain of the actual normal
/// game: validated terrain has a positive bounded radial support and an
/// interpolated point between two finite near-chart endpoints always has
/// a finite nonzero direction strictly in the near hemisphere. Thus the
/// old point-projection checks cannot fail there. Any exceptional numerical
/// domain uses the actual old full projection, not a shortened candidate.
fn residency_road_samples_redundant(layout:&ForestLayout,terrain:&ForestTerrain,
    basis:PatchBasis,bounds:PatchBounds)->Result<bool,String>{
    let r=basis.radius_m;
    if !bounded_sampler_domain(terrain,r) {
        return Ok(false);
    }
    for index in projected_cap_candidates(layout,basis,bounds,true) {
        let road = &layout.roads()[index];
        let Some((a,b,_))=projected_road_request(road,basis,bounds,layout.settings().route_sample_step_m)? else{continue;};
        if [a,b].iter().any(|p|!p.is_finite()||p.abs().max_element()>r*2.){
            return Ok(false);
        }
    }
    Ok(true)
}

/// Original decor residency, not a second selection policy. Exact original
/// chart/terrain/village binding, road-work admission and anchor order;
/// skip the unused village/road/heading outputs. Preserve historic uncapped
/// vegetation discovery: the existing remote optical helper has stricter
/// per-query caps which would incorrectly reject some large valid patches.
pub(crate) fn project_residency_vegetation(layout:&ForestLayout,terrain:&ForestTerrain,basis:PatchBasis,
    bounds:PatchBounds)->Result<Vec<VegetationAnchor>,String>{
    validated_patch_corners(layout,terrain,basis,bounds)?;
    if !residency_road_samples_redundant(layout,terrain,basis,bounds)?{
        return project_patch(layout,terrain,basis,bounds)
            .map(|p|p.vegetation.into_iter().map(|v|v.anchor).collect());
    }
    let cells=candidate_cells(layout,basis,bounds);
    collect_projected_vegetation(layout,terrain,basis,bounds,&cells,None,
        |anchor,_|anchor,|a|a.id)
}

/// All minor great-circle arcs become straight lines in the tangent chart.
/// Clip the original homogeneous parameterization BEFORE division by w:
/// one behind-horizon endpoint does not invalidate a visible near piece.
fn clip_road(road: &RoadSegment, basis: PatchBasis, bounds: PatchBounds) -> Option<(DVec2, DVec2)> {
    let a = unit(road.start)?;
    let b = unit(road.end)?;
    if a.dot(b) <= -1. + 1e-12 {
        return None;
    }
    clip_arc(a, b, basis, bounds)
}

fn planes(basis: PatchBasis, bounds: PatchBounds) -> [DVec3; 5] {
    [
        basis.up,
        (basis.east * basis.radius_m - basis.up * bounds.min.x).normalize(),
        (basis.up * bounds.max.x - basis.east * basis.radius_m).normalize(),
        (basis.south * basis.radius_m - basis.up * bounds.min.y).normalize(),
        (basis.up * bounds.max.y - basis.south * basis.radius_m).normalize(),
    ]
}

fn clip_arc(a: DVec3, b: DVec3, basis: PatchBasis, bounds: PatchBounds) -> Option<(DVec2, DVec2)> {
    let mut lo = 0.0f64;
    let mut hi = 1.0f64;
    for normal in planes(basis, bounds) {
        let f0 = normal.dot(a);
        let f1 = normal.dot(b);
        if f0 < 0. && f1 < 0. {
            return None;
        }
        if f0 >= 0. && f1 >= 0. {
            continue;
        }
        let t = f0 / (f0 - f1);
        if f0 < 0. {
            lo = lo.max(t);
        } else {
            hi = hi.min(t);
        }
        if lo > hi {
            return None;
        }
    }
    Some((basis.project(a.lerp(b, lo))?, basis.project(a.lerp(b, hi))?))
}

fn angle_between(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b))
}

fn patch_distance(q: DVec3, basis: PatchBasis, bounds: PatchBounds, corners: [DVec3; 4]) -> f64 {
    if basis.project(q).is_some_and(|p| bounds.contains(p)) {
        return 0.;
    }
    let mut distance = std::f64::consts::PI;
    for i in 0..4 {
        let a = corners[i];
        let b = corners[(i + 1) % 4];
        distance = distance.min(angle_between(q, a)).min(angle_between(q, b));
        let Some(n) = a.cross(b).try_normalize() else {
            continue;
        };
        let Some(p) = (q - n * q.dot(n)).try_normalize() else {
            continue;
        };
        // Check the minor arc orientation, not its complete great circle.
        if a.cross(p).dot(n) >= -1e-12 && p.cross(b).dot(n) >= -1e-12 {
            distance = distance.min(angle_between(q, p));
        }
    }
    distance
}

// Mirrors layout's cube-face chart only to conservatively discover candidate
// cells. The authoritative NodeId still comes from layout.cell_for; actual
// vegetation placement comes exclusively from layout.vegetation_for_cell.
fn cube_raw(face: usize, u: f64, v: f64) -> DVec3 {
    match face {
        0 => DVec3::new(1., u, v),
        1 => DVec3::new(-1., u, v),
        2 => DVec3::new(u, 1., v),
        3 => DVec3::new(u, -1., v),
        4 => DVec3::new(u, v, 1.),
        _ => DVec3::new(u, v, -1.),
    }
}

/// Exact existing coarse cube-cell selection and anchor recipe without
/// constructing local roads, village models or a second decor renderer.
/// Used by an independently bounded remote physical query. No truncated
/// prefix can masquerade as full coverage. The chart and vegetation
/// inclusion are identical to project_patch.
pub(crate) fn project_vegetation_only(layout:&ForestLayout,terrain:&ForestTerrain,basis:PatchBasis,
    bounds:PatchBounds,max_source_cells:usize,max_anchors:usize)->Result<Vec<VegetationAnchor>,String>{
    const MAX_CANDIDATE_CELLS:usize=98_304; // 6 * 128^2, hard coarse scan bound
    const MAX_SELECTED_CELLS:usize=128;
    const MAX_EXAMINED_SLOTS:usize=32_768;
    const MAX_ANCHORS:usize=2048;
    if max_source_cells==0||max_source_cells>MAX_SELECTED_CELLS||max_anchors==0||max_anchors>MAX_ANCHORS
        ||layout.coarse_cell_count()>MAX_CANDIDATE_CELLS||!bounds.valid()
        ||PatchBasis::new(basis.up,basis.radius_m).is_none_or(|expected|expected.up.distance(basis.up)>1e-10
            ||expected.east.distance(basis.east)>1e-10||expected.south.distance(basis.south)>1e-10)
        ||!layout.matches_terrain(terrain)||layout.radius_m().to_bits()!=basis.radius_m.to_bits(){
        return Err("invalid bounded canonical vegetation patch".into());
    }
    if bounds.corners().into_iter().any(|p|basis.direction(p).is_none()){return Err("invalid vegetation patch corner".into());}
    let cells=candidate_cells(layout,basis,bounds);
    let sub=usize::from(layout.settings().vegetation_subdivisions);
    if cells.len()>max_source_cells||cells.len().checked_mul(sub).and_then(|v|v.checked_mul(sub)).is_none_or(|v|v>MAX_EXAMINED_SLOTS){
        return Err("canonical vegetation patch exceeds cell/slot work bound".into());
    }
    let anchors=collect_projected_vegetation(layout,terrain,basis,bounds,&cells,Some(max_anchors),
        |anchor,_|anchor,|a|a.id)?;
    if anchors.windows(2).any(|p|p[0].id==p[1].id){return Err("duplicate canonical vegetation identity".into());}
    Ok(anchors)
}

fn candidate_cells(layout: &ForestLayout, basis: PatchBasis, bounds: PatchBounds) -> Vec<NodeId> {
    let n = layout.settings().graph_face_side as usize;
    let planes = planes(basis, bounds);
    let uv = |index: usize| 2. * index as f64 / n as f64 - 1.;
    let mut ids = BTreeSet::new();
    // Rectangular raw cube-face coordinates before normalization are affine.
    // A linear plane attaining its maximum at one of the four corners proves
    // that every contained leaf would be excluded by that same plane. Recurse
    // only where potentially visible; exact historical test on each leaf.
    // Extra slack for internal pruning protects the old -1e-12 boundary from
    // rounding of affine coordinates. NaN planes never prove exclusion.
    for face in 0..6 {
        gather_candidate_cells(layout,face,0,n,0,n,&uv,&planes,&mut ids);
    }
    ids.into_iter().collect()
}

fn gather_candidate_cells(layout:&ForestLayout,face:usize,
    i0:usize,i1:usize,j0:usize,j1:usize,uv:&impl Fn(usize)->f64,
    planes:&[DVec3;5],ids:&mut BTreeSet<NodeId>) {
    let (u0,u1,v0,v1)=(uv(i0),uv(i1),uv(j0),uv(j1));
    let corners=[cube_raw(face,u0,v0),cube_raw(face,u1,v0),
        cube_raw(face,u0,v1),cube_raw(face,u1,v1)];
    let leaf=i1-i0==1 && j1-j0==1;
    let threshold=if leaf {-1e-12} else {-2e-12};
    if planes.iter().any(|plane|corners.iter().all(|p|plane.dot(*p)<threshold)) {return;}
    if leaf {
        let center=cube_raw(face,(u0+u1)*0.5,(v0+v1)*0.5);
        if let Some(id)=layout.cell_for(center){ids.insert(id);}
    } else if i1-i0>=j1-j0 {
        let mid=i0+(i1-i0)/2;
        gather_candidate_cells(layout,face,i0,mid,j0,j1,uv,planes,ids);
        gather_candidate_cells(layout,face,mid,i1,j0,j1,uv,planes,ids);
    } else {
        let mid=j0+(j1-j0)/2;
        gather_candidate_cells(layout,face,i0,i1,j0,mid,uv,planes,ids);
        gather_candidate_cells(layout,face,i0,i1,mid,j1,uv,planes,ids);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hierarchical_coarse_cells_and_projected_caps_match_full_scan() {
        let terrain=ForestTerrain::new(95,2000.).unwrap();
        let layout=ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap();
        let n=layout.settings().graph_face_side as usize;
        let uv=|index:usize|2.*index as f64/n as f64-1.;
        for observer in [DVec3::Y,DVec3::NEG_Y,DVec3::new(1.,1.,0.),
            DVec3::new(1.,-1.,1.),layout.villages()[0].direction] {
            let basis=PatchBasis::new(observer,terrain.radius_m()).unwrap();
            for bounds in [PatchBounds::symmetric(160.).unwrap(),
                PatchBounds::new(DVec2::new(-100.,-37.),DVec2::new(201.,50.)).unwrap(),
                PatchBounds::symmetric(1e-7).unwrap(),PatchBounds::symmetric(5000.).unwrap()] {
                // Independent copy of the old exhaustive coarse-leaf test.
                let normals=planes(basis,bounds);
                let mut expected=BTreeSet::new();
                for face in 0..6 { for j in 0..n { for i in 0..n {
                    let c=[cube_raw(face,uv(i),uv(j)),cube_raw(face,uv(i+1),uv(j)),
                        cube_raw(face,uv(i),uv(j+1)),cube_raw(face,uv(i+1),uv(j+1))];
                    if normals.iter().any(|plane|c.iter().all(|p|plane.dot(*p)< -1e-12)){continue;}
                    expected.insert(layout.cell_for(cube_raw(face,
                        (uv(i)+uv(i+1))*0.5,(uv(j)+uv(j+1))*0.5)).unwrap());
                }}}
                assert_eq!(candidate_cells(&layout,basis,bounds),expected.into_iter().collect::<Vec<_>>());
                let road_ids=projected_cap_candidates(&layout,basis,bounds,true);
                let village_ids=projected_cap_candidates(&layout,basis,bounds,false);
                let corners=bounds.corners().map(|p|basis.direction(p).unwrap());
                for (index,road) in layout.roads().iter().enumerate() {
                    if !matches!(projected_road_request(road,basis,bounds,layout.settings().route_sample_step_m),Ok(None)) {
                        assert!(road_ids.contains(&index),"discarded contributing or failing clipped road");
                    }
                }
                for (index,village) in layout.villages().iter().enumerate() {
                    if basis.ground_position(village.ground_position).is_some()
                        && patch_distance(village.direction,basis,bounds,corners)*basis.radius_m<=village.clearing_radius_m {
                        assert!(village_ids.contains(&index),"discarded contributing village");
                    }
                }
            }
        }
    }
    #[test]
    fn native_projection_exact_at_seams_poles_and_antipodes() {
        for q in [
            DVec3::X,
            DVec3::Z,
            DVec3::Y,
            DVec3::NEG_Y,
            DVec3::new(1., 1., 0.),
            DVec3::new(1., -1., 1.),
        ] {
            let basis = PatchBasis::new(q, 2000.).unwrap();
            for p in [
                DVec2::ZERO,
                DVec2::new(-140., 140.),
                DVec2::new(139.9, -51.5),
            ] {
                let d = basis.direction(p).unwrap();
                assert!(basis.project(d).unwrap().distance(p) < 1e-10);
                assert!(basis.project(-d).is_none());
                let ground = d * 2012.;
                let local = basis.ground_position(ground).unwrap();
                assert!((local.y - (2012. * d.dot(basis.up) - 2000.)).abs() < 1e-10);
            }
        }
    }

    #[test]
    fn arc_clip_crosses_local_patch_and_rejects_far_side() {
        let basis = PatchBasis::new(DVec3::Y, 2000.).unwrap();
        let bounds = PatchBounds::symmetric(140.).unwrap();
        let a = basis.direction(DVec2::new(-300., 0.)).unwrap();
        let b = basis.direction(DVec2::new(300., 0.)).unwrap();
        let (p0, p1) = clip_arc(a, b, basis, bounds).unwrap();
        assert!((p0.x + 140.).abs() < 1e-10);
        assert!((p1.x - 140.).abs() < 1e-10);
        assert!(clip_arc(-a, -b, basis, bounds).is_none());
        let far = basis.east - basis.up * 0.2;
        assert!(clip_arc(a, far.normalize(), basis, bounds).is_some());
    }

    #[test]
    fn remote_vegetation_only_uses_exact_existing_recipe_and_rejects_caps(){
        let terrain=ForestTerrain::new(95,2000.).unwrap();
        let layout=ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap();
        for observer in [DVec3::Y,DVec3::new(1.,1.,0.),DVec3::new(1.,1.,1.)]{
            let basis=PatchBasis::new(observer,2000.).unwrap();
            let bounds=PatchBounds::symmetric(36.).unwrap();
            let full=project_patch(&layout,&terrain,basis,bounds).unwrap();
            let exact=project_vegetation_only(&layout,&terrain,basis,bounds,64,1024).unwrap();
            let expected:Vec<_>=full.vegetation.into_iter().map(|v|v.anchor).collect();
            assert_eq!(exact,expected);
            if expected.len()>1{
                assert!(project_vegetation_only(&layout,&terrain,basis,bounds,64,1).is_err());
            }
        }
        let basis=PatchBasis::new(DVec3::Y,2000.).unwrap();
        assert!(project_vegetation_only(&layout,&terrain,basis,PatchBounds::symmetric(140.).unwrap(),1,1024).is_err());
        let foreign=ForestTerrain::new(96,2000.).unwrap();
        assert!(project_vegetation_only(&layout,&foreign,basis,PatchBounds::symmetric(36.).unwrap(),64,1024).is_err());
    }

    #[test]
    fn native_decor_residency_projection_preserves_full_exit_patch_and_order(){
        let terrain=ForestTerrain::new(95,2000.).unwrap();
        let layout=ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap();
        let half=terrain.radius_m()*(160.0_f64/terrain.radius_m()).tan()+0.001;
        let bounds=PatchBounds::symmetric(half).unwrap();
        for observer in [layout.villages().iter().find(|v|v.is_homebase).unwrap().direction,
            DVec3::Y,DVec3::new(1.,1.,1.)]{
            let basis=PatchBasis::new(observer,terrain.radius_m()).unwrap();
            assert!(residency_road_samples_redundant(&layout,&terrain,basis,bounds).unwrap());
            let expected:Vec<_>=project_patch(&layout,&terrain,basis,bounds).unwrap().vegetation
                .into_iter().map(|v|v.anchor).collect();
            let actual=project_residency_vegetation(&layout,&terrain,basis,bounds).unwrap();
            assert_eq!(actual,expected);
            if actual.len()>1{
                // The independent remote work cap does not become a decor
                // capacity limit even though both use the same recipe.
                assert!(project_vegetation_only(&layout,&terrain,basis,bounds,128,1).is_err());
            }
        }
        let basis=PatchBasis::new(DVec3::Y,2000.).unwrap();
        let foreign=ForestTerrain::new(96,2000.).unwrap();
        assert_eq!(project_residency_vegetation(&layout,&foreign,basis,bounds).unwrap_err(),
            project_patch(&layout,&foreign,basis,bounds).unwrap_err());
    }

    fn check_seed(seed: u64, seam: DVec3) {
        let terrain = ForestTerrain::new(seed, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let bounds = PatchBounds::symmetric(140.).unwrap();
        let basis = PatchBasis::new(home.direction, 2000.).unwrap();
        let local = project_patch(&layout, &terrain, basis, bounds).unwrap();
        assert!(local.matches_layout(&layout));
        // The previous height-only check passed this profile change exactly:
        // only moisture changes (Earth elevations remain bit-identical).
        let mut foreign_settings = terrain.settings();
        foreign_settings.moisture_wavelength_m *= 1.1;
        let foreign = ForestTerrain::with_settings(seed, 2000., foreign_settings).unwrap();
        assert_eq!(
            terrain.ground_position(home.direction),
            foreign.ground_position(home.direction)
        );
        assert!(!layout.matches_terrain(&foreign));
        assert!(project_patch(&layout, &foreign, basis, bounds).is_err());
        let local_again = project_patch(&layout, &terrain, basis, bounds).unwrap();
        assert_eq!(local, local_again);
        let v = local
            .villages
            .iter()
            .find(|v| v.anchor.id == home.id)
            .unwrap();
        assert!(DVec2::new(v.position.x, v.position.z).length() < 1e-8);
        assert!(!local.roads.is_empty());
        assert!(!local.vegetation.is_empty());
        println!(
            "seed {seed}: home {:?}, local roads={}, vegetation={}, cells={}",
            home.id,
            local.roads.len(),
            local.vegetation.len(),
            local.source_cells.len()
        );
        assert_eq!(local.village_near(&layout, DVec2::ZERO, 0.), Some(home.id));
        for road in &local.roads {
            assert!(
                layout
                    .roads()
                    .iter()
                    .any(|r| r.id == road.id && r.kind == road.kind)
            );
            for p in &road.points {
                let xz = DVec2::new(p.x, p.z);
                let d = basis.direction(xz).unwrap();
                let g = terrain.sample(d).unwrap().ground_position();
                assert!((p.y - (g.dot(basis.up) - basis.radius_m)).abs() < 1e-8);
                assert!(local.road_near(&layout, xz, 0.01).is_some());
            }
        }
        assert!(local.source_cells.len() < layout.coarse_cell_count() / 10);
        let shifted =
            PatchBasis::new(basis.direction(DVec2::new(35., 27.)).unwrap(), 2000.).unwrap();
        let other = project_patch(&layout, &terrain, shifted, bounds).unwrap();
        assert!(other.villages.iter().any(|v| v.anchor.id == home.id));
        for a in &local.vegetation {
            if shifted
                .project(a.anchor.direction)
                .is_some_and(|p| bounds.contains(p))
            {
                let b = other
                    .vegetation
                    .iter()
                    .find(|b| b.anchor.id == a.anchor.id)
                    .expect("same stable vegetation slot across overlapping patch");
                assert_eq!(a.anchor, b.anchor);
            }
        }
        let opposite = project_patch(
            &layout,
            &terrain,
            PatchBasis::new(-home.direction, 2000.).unwrap(),
            bounds,
        )
        .unwrap();
        assert!(!opposite.villages.iter().any(|v| v.anchor.id == home.id));
        let seam_basis = PatchBasis::new(seam, 2000.).unwrap();
        let seam_local = project_patch(&layout, &terrain, seam_basis, bounds).unwrap();
        for p in [
            DVec2::ZERO,
            DVec2::new(139., 139.),
            DVec2::new(-139., -139.),
            DVec2::new(139., -139.),
        ] {
            let id = layout.cell_for(seam_basis.direction(p).unwrap()).unwrap();
            assert!(seam_local.source_cells.contains(&id));
        }
        for i in 0..=20 {
            for j in 0..=20 {
                let p = DVec2::new(-140. + 14. * i as f64, -140. + 14. * j as f64);
                let id = layout.cell_for(seam_basis.direction(p).unwrap()).unwrap();
                assert!(seam_local.source_cells.contains(&id));
            }
        }
        // Every generated sample must belong to front chart; exact native y.
        for anchor in &seam_local.vegetation {
            assert!(anchor.anchor.direction.dot(seam_basis.up) > 0.);
            let p = seam_basis.project(anchor.anchor.direction).unwrap();
            assert!(bounds.contains(p));
        }
    }

    #[test]
    fn actual_seed42_cube_seam() {
        check_seed(42, DVec3::new(1., 1., 0.));
    }
    #[test]
    fn actual_seed95_north_pole() {
        check_seed(95, DVec3::Y);
    }
    #[test]
    fn actual_seed237_south_pole_corner() {
        check_seed(237, DVec3::NEG_Y);
    }
}

type CookedVegetation=fn(&ForestLayout,&ForestTerrain,NodeId)->Option<Vec<VegetationAnchor>>;
static COOKED_VEGETATION:std::sync::OnceLock<CookedVegetation>=std::sync::OnceLock::new();
pub(crate) fn install_cooked_vegetation(get:CookedVegetation){let _=COOKED_VEGETATION.set(get);}
