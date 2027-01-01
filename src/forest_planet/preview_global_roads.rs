//! E244 native local road surface, generated from the persistent spherical road
//! graph. The rendered footprint is a single tessellated approximation of the union of spherical
//! capsules: no independent overlapping segment quads at junctions, no invented
//! road width or flattening of the canonical earth.
use crate::{
    layout::{ForestLayout, RoadSegment},
    preview_global_layout::{LocalLayout, PatchBasis},
    preview_streaming_mesh::LocalFrame,
    terrain::{ForestTerrain, WaterKind},
};
use bevy::{
    asset::RenderAssetUsages,
    math::{DVec2, DVec3},
    mesh::{Indices, PrimitiveTopology},
    prelude::Mesh,
};
use std::collections::{BTreeSet, HashMap, HashSet};
#[cfg(test)]
use std::collections::BTreeMap;

/// Rendering-only spacing and tiny normal bias; neither changes the saved road
/// graph, collision/support, elevation, or width in the world profile.
const GRID_M: f64 = 0.5;
const ROAD_BIAS_M: f64 = 0.030;
const MAX_CELLS: usize = 180_000;
const MAX_VERTICES: usize = 400_000;
const UV_REPEAT_M: f64 = 4.;
const CONTOUR_STEPS: usize = 14;

type Grid = (i32, i32);
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum VertexKey {
    Corner(Grid),
    Crossing(Grid, Grid),
}
#[derive(Clone, Copy)]
struct Route {
    road: RoadSegment,
    tangent: DVec3,
    axis: DVec3,
    length: f64,
}
impl Route {
    fn new(road: RoadSegment) -> Option<Self> {
        let axis = road.start.cross(road.end).try_normalize()?;
        let tangent = axis.cross(road.start).try_normalize()?;
        let length = road
            .start
            .cross(road.end)
            .length()
            .atan2(road.start.dot(road.end));
        Some(Self {
            road,
            tangent,
            axis,
            length,
        })
    }
    // Keep the original great-circle projection and arithmetic exactly. A
    // distance/sign probe never needs the losing routes' lateral UVs.
    fn edge_station(self, q: DVec3, radius: f64) -> (f64, f64) {
        let along = q.dot(self.tangent).atan2(q.dot(self.road.start));
        let station = along.clamp(0., self.length);
        let foot = self.road.start * station.cos() + self.tangent * station.sin();
        let distance = q.cross(foot).length().atan2(q.dot(foot)) * radius;
        (distance - self.road.half_width_m, station)
    }
    fn point(self, q: DVec3, radius: f64, edge: f64, station: f64) -> RoadPoint {
        let across = q.dot(self.axis).clamp(-1., 1.).asin() * radius;
        RoadPoint {
            edge,
            u: (0.5 + across / (2. * self.road.half_width_m)).clamp(0., 1.),
            v: station * radius / UV_REPEAT_M,
        }
    }
    #[cfg(test)]
    fn near(self, q: DVec3, radius: f64) -> RoadPoint {
        let (edge, station) = self.edge_station(q, radius);
        self.point(q, radius, edge, station)
    }
}
#[derive(Clone, Copy)]
struct RoadPoint {
    edge: f64,
    u: f64,
    v: f64,
}

fn nearest_route(routes: &[Route], d: DVec3, radius: f64) -> Option<(Route, f64, f64)> {
    // Same iteration order and total_cmp as the old RoadPoint minimum. In
    // particular, persistence-ID tie ownership and the winning station stay
    // identical, including shared rounded ends and junctions.
    routes
        .iter()
        .map(|&r| {
            let (edge, station) = r.edge_station(d, radius);
            (r, edge, station)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}
fn nearest(routes: &[Route], p: DVec2, basis: PatchBasis) -> Option<RoadPoint> {
    let d = basis.direction(p)?;
    let (route, edge, station) = nearest_route(routes, d, basis.radius_m)?;
    Some(route.point(d, basis.radius_m, edge, station))
}
// Only prune a losing route with a strict conservative lower bound. The
// existing cap reach contains every exact foot and its width in chord space;
// chord <= angle. Any possible tie or improvement still evaluates the exact
// original edge, station and UV; insertion order therefore remains unchanged.
fn nearest_bounded(routes:&[Route],p:DVec2,basis:PatchBasis,caps:Option<&[SignCap]>)->Option<RoadPoint>{
    let Some(caps)=caps.filter(|c|c.len()==routes.len()) else{return nearest(routes,p,basis);};
    let q=basis.direction(p)?;
    if !q.is_finite()||(q.length_squared()-1.).abs()>1e-10{return nearest(routes,p,basis);}
    let mut best:Option<(Route,f64,f64)>=None;
    for (&r,cap) in routes.iter().zip(caps){
        if best.is_some_and(|(_,edge,_)|{
            let lower=(q.distance(cap.center)-cap.reach)*basis.radius_m;
            lower.is_finite()&&edge.is_finite()&&lower>edge
        }){continue;}
        let (edge,station)=r.edge_station(q,basis.radius_m);
        if best.is_none_or(|(_,old,_)|edge.total_cmp(&old).is_lt()){
            best=Some((r,edge,station));
        }
    }
    let (route,edge,station)=best?;
    Some(route.point(q,basis.radius_m,edge,station))
}
fn nearest_edge(routes: &[Route], p: DVec2, basis: PatchBasis) -> Option<f64> {
    let d = basis.direction(p)?;
    Some(nearest_route(routes, d, basis.radius_m)?.1)
}
// Conservative broad phase only. Same dimensionless normalization slack as
// the existing immutable road cap index. It does not alter edge/width math.
const SIGN_CAP_PAD: f64 = 2.0e-6;
#[derive(Clone, Copy)]
struct SignCap {
    center: DVec3,
    reach: f64,
    width_sine: f64,
    width_chord: f64,
    end: DVec3,
    end_tangent: DVec3,
}

fn sign_caps(routes: &[Route], basis: PatchBasis) -> Option<Vec<SignCap>> {
    // All nonfinite, long/degenerate arcs, non-orthonormal charts and larger
    // route sets retain the original full exact min path. The current native
    // selection has at most 64 roads; no cap is imposed on the old algorithm.
    let unit = |v:DVec3| v.is_finite() && (v.length_squared()-1.).abs() <= 1e-10;
    if routes.is_empty() || routes.len()>64 || !(1.0..=1_000_000.0).contains(&basis.radius_m)
        || ![basis.up,basis.east,basis.south].into_iter().all(unit)
        || basis.up.dot(basis.east).abs()>1e-10 || basis.up.dot(basis.south).abs()>1e-10
        || basis.east.dot(basis.south).abs()>1e-10 {
        return None;
    }
    routes.iter().map(|r| {
        let w = r.road.half_width_m / basis.radius_m;
        if !unit(r.road.start) || !unit(r.road.end) || !unit(r.tangent) || !unit(r.axis)
            || r.tangent.dot(r.road.start).abs()>1e-10
            || r.axis.dot(r.road.start).abs()>1e-10 || r.axis.dot(r.tangent).abs()>1e-10
            || !(1e-8..=1.5).contains(&r.length) || !w.is_finite() || !(0. ..=1.).contains(&w)
        { return None; }
        // The exact station is between the start and end of this minor arc.
        // On the ideal unit arc its maximum chord to this halfway direction
        // is 2*sin(length/4). The verified near-unit/orthogonal input and
        // explicit slack also cover the original foot-vector roundoff.
        let center=(r.road.start*(r.length*0.5).cos()+r.tangent*(r.length*0.5).sin()).try_normalize()?;
        // Width is an angular range; chord <= angle. Triangle inequality
        // safely includes every point that could have a non-positive edge.
        // These exact endpoint expressions are the same ones used by
        // edge_station when the winning station is clamped at length.
        let end=r.road.start*r.length.cos()+r.tangent*r.length.sin();
        let end_tangent=r.tangent*r.length.cos()-r.road.start*r.length.sin();
        Some(SignCap{center,reach:2.*(r.length*0.25).sin()+w+SIGN_CAP_PAD,
            width_sine:w.sin(),width_chord:2.*(w*0.5).sin(),end,end_tangent})
    }).collect()
}

fn crossing_sign_mask(caps: &[SignCap], a: DVec2, b: DVec2, basis: PatchBasis) -> Option<u64> {
    let center=basis.direction((a+b)*0.5)?;
    // The inverse gnomonic chart's angular derivative is <=1/R in an
    // orthonormal chart (already verified); use the FULL edge length, i.e.
    // twice the farthest coordinate distance to the midpoint, plus slack.
    // This contains all 14 bisections, not merely their two endpoints.
    let extra=a.distance(b)/basis.radius_m+SIGN_CAP_PAD;
    if !extra.is_finite() || caps.len()>64 {return None;}
    Some(caps.iter().enumerate().fold(0u64,|mask,(i,c)| {
        if center.distance_squared(c.center) <= (c.reach+extra).powi(2) {mask|(1u64<<i)}else{mask}
    }))
}

// Only classify when the sign is separated from both the width boundary
// and the station endpoints. For an ideal orthonormal minor-arc basis, a
// point with positive start projection is before/start, interior, or after/end
// according to the two tangent signs. Interior distance is asin(|q·axis|),
// endpoint distance is 2*asin(chord/2). Each is monotonic on the admitted
// ranges (width <= 1 radian, arc <= 1.5 radian). The actual basis and query
// unit/orthogonality errors are <=1e-10. This 2e-8 absolute sine/chord slack
// exceeds their sum and the original station reconstruction error by over
// an order of magnitude; ambiguous values use the exact original trig math.
// No winning edge value, station, UV, intersection step or rounding changes.
const SIGN_DECISION_PAD: f64=2.0e-8;
fn bounded_route_sign(r:Route, cap:SignCap, q:DVec3)->Option<bool>{
    let a=q.dot(r.road.start);
    if a<=SIGN_DECISION_PAD {return None;}
    let b=q.dot(r.tangent);
    let after=q.dot(cap.end_tangent);
    let (distance,width)=if b < -SIGN_DECISION_PAD {
        // The original clamped zero station is exactly road.start.
        (q.distance(r.road.start),cap.width_chord)
    }else if after>SIGN_DECISION_PAD {
        (q.distance(cap.end),cap.width_chord)
    }else if b>SIGN_DECISION_PAD && after < -SIGN_DECISION_PAD {
        (q.dot(r.axis).abs(),cap.width_sine)
    }else{return None;};
    if !distance.is_finite() {return None;}
    if distance+SIGN_DECISION_PAD<width {Some(true)}
    else if distance>SIGN_DECISION_PAD+width {Some(false)}
    else{None}
}

fn inside_edge(routes: &[Route], p: DVec2, basis: PatchBasis, mask: Option<u64>, caps:Option<&[SignCap]>) -> Option<bool> {
    let Some(mask) = mask else { return Some(nearest_edge(routes,p,basis)?<=0.); };
    let q=basis.direction(p)?;
    if !q.is_finite() || (q.length_squared()-1.).abs()>1e-10 || routes.is_empty() || routes.len()>64 {
        return Some(nearest_edge(routes,p,basis)?<=0.);
    }
    // In the validated finite domain all exact edges are finite. Testing
    // whether ANY is <=0 is exactly the original minimum's sign (including
    // both signed zeros). No winner, station or UV changes; these are still
    // calculated by nearest() using the original total_cmp/tie order.
    Some(routes.iter().enumerate().any(|(i,r)|mask&(1u64<<i)!=0 &&
        caps.and_then(|caps|caps.get(i)).and_then(|cap|bounded_route_sign(*r,*cap,q))
            .unwrap_or_else(||r.edge_station(q,basis.radius_m).0<=0.)))
}

fn xy(g: Grid) -> DVec2 {
    DVec2::new(g.0 as f64, g.1 as f64) * GRID_M
}

#[derive(Default)]
pub struct RoadGeometry {
    /// Canonical body-space positions/normal retained until projection to f32.
    pub positions: Vec<DVec3>,
    pub normals: Vec<DVec3>,
    pub directions: Vec<DVec3>,
    pub uv: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub sampled_cells: usize,
    /// Should be zero for an accepted layout. Never place a road over lake or
    /// wetland even if the layout's coarser clearance check missed a tiny inlet.
    pub rejected_wet_triangles: usize,
}

// The old BTreeSet imposed lexicographic (x,z) traversal, which determines
// index allocation and triangle order. Membership can be unordered, but the
// final unique grid MUST retain that exact traversal, independent of hash seed.
trait SparseKeys: Default {
    fn insert(&mut self, key: Grid);
    fn len(&self) -> usize;
    fn into_sorted(self) -> Vec<Grid>;
}
impl SparseKeys for HashSet<Grid> {
    fn insert(&mut self, key: Grid) { HashSet::insert(self, key); }
    fn len(&self) -> usize { HashSet::len(self) }
    fn into_sorted(self) -> Vec<Grid> {
        let mut keys: Vec<_> = self.into_iter().collect();
        keys.sort_unstable();
        keys
    }
}
#[cfg(test)]
impl SparseKeys for BTreeSet<Grid> {
    fn insert(&mut self, key: Grid) { BTreeSet::insert(self, key); }
    fn len(&self) -> usize { BTreeSet::len(self) }
    fn into_sorted(self) -> Vec<Grid> { self.into_iter().collect() }
}
fn sparse_grid_with<S: SparseKeys>(local: &LocalLayout) -> Option<Vec<Grid>> {
    let mut keys = S::default();
    let radius = local.basis.radius_m;
    let far = local.bounds.min.abs().max(local.bounds.max.abs()).length();
    let scale = 1. + (far / radius).powi(2);
    for road in &local.roads {
        let pad = road.half_width_m * scale + GRID_M * 2.;
        for pair in road.points.windows(2) {
            let a = DVec2::new(pair[0].x, pair[0].z);
            let b = DVec2::new(pair[1].x, pair[1].z);
            let lo = (a.min(b) - DVec2::splat(pad)).max(local.bounds.min - DVec2::splat(pad));
            let hi = (a.max(b) + DVec2::splat(pad)).min(local.bounds.max + DVec2::splat(pad));
            if !lo.is_finite() || !hi.is_finite() {
                return None;
            }
            if lo.x > hi.x || lo.y > hi.y {
                continue;
            }
            let i0 = (lo.x / GRID_M).floor() as i32;
            let i1 = (hi.x / GRID_M).ceil() as i32;
            let j0 = (lo.y / GRID_M).floor() as i32;
            let j1 = (hi.y / GRID_M).ceil() as i32;
            if (i1 as i64 - i0 as i64 + 1) * (j1 as i64 - j0 as i64 + 1) > MAX_CELLS as i64 {
                return None;
            }
            for z in j0..j1 {
                for x in i0..i1 {
                    keys.insert((x, z));
                    if keys.len() > MAX_CELLS {
                        return None;
                    }
                }
            }
        }
    }
    Some(keys.into_sorted())
}

#[cfg(test)]
fn sparse_grid(local: &LocalLayout) -> Option<Vec<Grid>> {
    sparse_grid_with::<HashSet<Grid>>(local)
}

// These two memo tables only perform keyed reads and writes; no iteration,
// ordering, hashing or allocation order enters the exact geometry output.
// Keep a test-only old ordered-map implementation for direct parity.
trait RoadMemo<K, V>: Default {
    fn get(&self, key: &K) -> Option<&V>;
    fn insert(&mut self, key: K, value: V);
}
impl<K: Eq + std::hash::Hash, V> RoadMemo<K, V> for HashMap<K, V> {
    fn get(&self, key: &K) -> Option<&V> { HashMap::get(self, key) }
    fn insert(&mut self, key: K, value: V) { HashMap::insert(self, key, value); }
}
#[cfg(test)]
impl<K: Ord, V> RoadMemo<K, V> for BTreeMap<K, V> {
    fn get(&self, key: &K) -> Option<&V> { BTreeMap::get(self, key) }
    fn insert(&mut self, key: K, value: V) { BTreeMap::insert(self, key, value); }
}

struct Builder<'a, S, V> {
    terrain: &'a ForestTerrain,
    basis: PatchBasis,
    routes: Vec<Route>,
    sign_caps: Option<Vec<SignCap>>,
    samples: S,
    vertices: V,
    out: RoadGeometry,
}
impl<S: RoadMemo<Grid, RoadPoint>, V: RoadMemo<VertexKey, Option<u32>>> Builder<'_, S, V> {
    fn sample(&mut self, g: Grid) -> Option<RoadPoint> {
        if let Some(&v) = self.samples.get(&g) {
            return Some(v);
        }
        let v = nearest_bounded(&self.routes,xy(g),self.basis,self.sign_caps.as_deref())?;
        self.samples.insert(g, v);
        Some(v)
    }
    fn crossing(&self, a: Grid, b: Grid) -> Option<DVec2> {
        // Canonical endpoint order: adjacent triangles always use bit-identical
        // projected intersections on their shared edge.
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        let (mut lo, mut hi) = (xy(a), xy(b));
        let mask=self.sign_caps.as_deref().and_then(|caps|crossing_sign_mask(caps,lo,hi,self.basis));
        // This endpoint was already sampled by the calling triangle. Its
        // retained RoadPoint has exactly the same distance/sign as a new query.
        let inside = self
            .samples
            .get(&a)
            .map(|p| p.edge)
            .or_else(|| nearest_edge(&self.routes, lo, self.basis))?
            <= 0.;
        for _ in 0..CONTOUR_STEPS {
            let mid = (lo + hi) * 0.5;
            if inside_edge(&self.routes,mid,self.basis,mask,self.sign_caps.as_deref())? == inside {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        // Select the certified inside side, never make a road wider than its
        // exact spherical capsule by rounding the edge outward.
        Some(if inside { lo } else { hi })
    }
    fn vertex(&mut self, key: VertexKey) -> Option<Option<u32>> {
        if let Some(&v) = self.vertices.get(&key) {
            return Some(v);
        }
        let p = match key {
            VertexKey::Corner(g) => xy(g),
            VertexKey::Crossing(a, b) => self.crossing(a, b)?,
        };
        let q = self.basis.direction(p)?;
        let s = self.terrain.sample(q)?;
        if s.water != WaterKind::Dry {
            self.vertices.insert(key, None);
            return Some(None);
        }
        if self.out.positions.len() >= MAX_VERTICES {
            return None;
        }
        // Grid corners were sampled while classifying their triangle. Reuse
        // the same winning UV/edge; crossing vertices still evaluate their
        // own exact certified-inside point after the unchanged 14 bisections.
        let rp = match key {
            VertexKey::Corner(g) => self
                .samples
                .get(&g)
                .copied()
                .or_else(||nearest_bounded(&self.routes,p,self.basis,self.sign_caps.as_deref()))?,
            VertexKey::Crossing(_, _) => nearest_bounded(&self.routes,p,self.basis,self.sign_caps.as_deref())?,
        };
        let i = self.out.positions.len() as u32;
        self.out
            .positions
            .push(s.ground_position() + s.normal * ROAD_BIAS_M);
        self.out.normals.push(s.normal);
        self.out.directions.push(q);
        self.out.uv.push([rp.u as f32, rp.v as f32]);
        self.vertices.insert(key, Some(i));
        Some(Some(i))
    }
    fn triangle(&mut self, g: [Grid; 3]) -> Option<()> {
        let inside = g.map(|q| self.sample(q).is_some_and(|s| s.edge <= 0.));
        if !inside.iter().any(|&v| v) {
            return Some(());
        }
        // Clipping one triangle against three binary corner classifications
        // yields at most four ordered vertices. Keep the two tiny buffers on
        // the stack (formerly two heap allocations per covered triangle).
        let mut polygon = [VertexKey::Corner(g[0]); 4];
        let mut len = 0;
        for j in 0..3 {
            let i = (j + 2) % 3;
            if inside[i] != inside[j] {
                let (a, b) = if g[i] <= g[j] {
                    (g[i], g[j])
                } else {
                    (g[j], g[i])
                };
                polygon[len] = VertexKey::Crossing(a, b);
                len += 1;
            }
            if inside[j] {
                polygon[len] = VertexKey::Corner(g[j]);
                len += 1;
            }
        }
        let mut ids = [0; 4];
        for (i, &v) in polygon[..len].iter().enumerate() {
            let Some(id) = self.vertex(v)? else {
                self.out.rejected_wet_triangles += 1;
                return Some(());
            };
            ids[i] = id;
        }
        for i in 1..len - 1 {
            let mut t = [ids[0], ids[i], ids[i + 1]];
            let [a, b, c] = t.map(|v| self.out.positions[v as usize]);
            let cross = (b - a).cross(c - a);
            if cross.length_squared() < 1e-14 {
                continue;
            }
            let normal = self.out.normals[t[0] as usize];
            if cross.dot(normal) < 0. {
                t.swap(1, 2);
            }
            // Verify the exact canonical dry support also at the triangle's
            // interior; route generation only sampled at coarser intervals.
            let center = (self.out.directions[t[0] as usize]
                + self.out.directions[t[1] as usize]
                + self.out.directions[t[2] as usize])
                .normalize();
            if self.terrain.water_kind(center)? != WaterKind::Dry {
                self.out.rejected_wet_triangles += 1;
                continue;
            }
            self.out.indices.extend(t);
        }
        Some(())
    }
}

/// The graph owns the original road IDs, widths, endpoints and direction. The
/// local view owns only selection; e.g. recentering will not restart UV phase.
pub fn build_roads(
    terrain: &ForestTerrain,
    layout: &ForestLayout,
    local: &LocalLayout,
) -> Option<RoadGeometry> {
    build_roads_with::<HashSet<Grid>, HashMap<Grid, RoadPoint>, HashMap<VertexKey, Option<u32>>>(terrain, layout, local)
}

fn build_roads_with<G, S, V>(
    terrain: &ForestTerrain,
    layout: &ForestLayout,
    local: &LocalLayout,
) -> Option<RoadGeometry>
where
    G: SparseKeys,
    S: RoadMemo<Grid, RoadPoint>,
    V: RoadMemo<VertexKey, Option<u32>>,
{
    if !layout.matches_terrain(terrain) || !local.matches_layout(layout) {
        return None;
    }
    let selected: BTreeSet<_> = local.roads.iter().map(|r| r.id).collect();
    let routes: Vec<Route> = layout
        .roads()
        .iter()
        .filter(|r| selected.contains(&r.id))
        .copied()
        .map(Route::new)
        .collect::<Option<_>>()?;
    if routes.len() != selected.len() || selected.len() != local.roads.len() {
        return None;
    }
    // The local projection is a cache, not authority to change road widths or
    // introduce another centerline. Fail closed if a stale/corrupt LocalRoad
    // record cannot be resolved to the exact selected spherical segment.
    for r in &local.roads {
        let source = layout.road_by_id(r.id)?;
        if r.kind != source.kind
            || r.half_width_m.to_bits() != source.half_width_m.to_bits()
            || r.points.len() < 2
            || r.points.iter().any(|point| {
                let p = DVec2::new(point.x, point.z);
                local
                    .basis
                    .direction(p)
                    .and_then(|d| layout.road_proximity(r.id, d))
                    .is_none_or(|near| !point.is_finite() || near.centerline_distance_m > 1e-6)
            })
        {
            return None;
        }
    }
    let grid = sparse_grid_with::<G>(local)?;
    let mut b = Builder {
        terrain,
        basis: local.basis,
        sign_caps: sign_caps(&routes,local.basis),
        routes,
        samples: S::default(),
        vertices: V::default(),
        out: RoadGeometry {
            sampled_cells: grid.len(),
            ..Default::default()
        },
    };
    for (x, z) in grid {
        let (a, c, d, e) = ((x, z), (x, z + 1), (x + 1, z), (x + 1, z + 1));
        b.triangle([a, c, d])?;
        b.triangle([d, c, e])?;
    }
    Some(b.out)
}

pub fn road_mesh(
    terrain: &ForestTerrain,
    layout: &ForestLayout,
    local: &LocalLayout,
    frame: LocalFrame,
) -> Option<Mesh> {
    let g = build_roads(terrain, layout, local)?;
    if g.indices.is_empty() {
        return None;
    }
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            g.positions
                .into_iter()
                .map(|p| frame.body_to_local(p).as_vec3().to_array())
                .collect::<Vec<_>>(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            g.normals
                .into_iter()
                .map(|n| frame.vector_to_local(n).as_vec3().to_array())
                .collect::<Vec<_>>(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, g.uv)
        .with_inserted_indices(Indices::U32(g.indices)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        layout::ForestLayoutSettings,
        preview_global_layout::{PatchBounds, project_patch},
    };
    #[test]
    fn unordered_road_memos_and_grid_preserve_original_geometry_bits() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap().direction;
        let road = layout.roads().iter().find(|r| face(r.start) != face(r.end)).unwrap();
        let seam = (road.start + road.end).normalize();
        for (dir, half) in [(home,140.), (seam,18.)] {
            let basis = PatchBasis::new(dir, terrain.radius_m()).unwrap();
            let local = project_patch(&layout, &terrain, basis, PatchBounds::symmetric(half).unwrap()).unwrap();
            assert_eq!(sparse_grid(&local), sparse_grid_with::<BTreeSet<Grid>>(&local));
            let original = build_roads_with::<BTreeSet<Grid>, BTreeMap<Grid, RoadPoint>, BTreeMap<VertexKey, Option<u32>>>(&terrain, &layout, &local).unwrap();
            assert!(!original.indices.is_empty());
            // Two independent randomized hash seeds must yield the same
            // complete ordered output, including signed zeros and index IDs.
            for _ in 0..2 {
                let actual = build_roads(&terrain, &layout, &local).unwrap();
                assert_eq!(actual.sampled_cells, original.sampled_cells);
                assert_eq!(actual.rejected_wet_triangles, original.rejected_wet_triangles);
                assert_eq!(actual.indices, original.indices);
                for (a,b) in [(&actual.positions, &original.positions),
                              (&actual.normals, &original.normals),
                              (&actual.directions, &original.directions)] {
                    assert_eq!(a.len(), b.len());
                    assert!(a.iter().zip(b).all(|(a,b)|a.to_array().map(f64::to_bits)==b.to_array().map(f64::to_bits)));
                }
                assert_eq!(actual.uv.len(), original.uv.len());
                assert!(actual.uv.iter().zip(&original.uv).all(|(a,b)|a.map(f32::to_bits)==b.map(f32::to_bits)));
            }
        }
    }

    #[test]
    fn nearest_edge_and_winning_uv_equal_original_expression() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = layout
            .villages()
            .iter()
            .find(|v| v.is_homebase)
            .unwrap()
            .direction;
        let basis = PatchBasis::new(home, terrain.radius_m()).unwrap();
        let routes: Vec<_> = layout
            .roads()
            .iter()
            .copied()
            .filter_map(Route::new)
            .collect();
        let original = |r: Route, q: DVec3| {
            let radius = basis.radius_m;
            let along = q.dot(r.tangent).atan2(q.dot(r.road.start));
            let station = along.clamp(0., r.length);
            let foot = r.road.start * station.cos() + r.tangent * station.sin();
            let distance = q.cross(foot).length().atan2(q.dot(foot)) * radius;
            let across = q.dot(r.axis).clamp(-1., 1.).asin() * radius;
            RoadPoint {
                edge: distance - r.road.half_width_m,
                u: (0.5 + across / (2. * r.road.half_width_m)).clamp(0., 1.),
                v: station * radius / UV_REPEAT_M,
            }
        };
        for i in -12..=12 {
            for j in -12..=12 {
                let p = DVec2::new(i as f64 * 2.75, j as f64 * 2.75);
                let d = basis.direction(p).unwrap();
                let expected = routes
                    .iter()
                    .map(|&r| original(r, d))
                    .min_by(|a, b| a.edge.total_cmp(&b.edge))
                    .unwrap();
                let actual = nearest(&routes, p, basis).unwrap();
                assert_eq!(
                    [
                        actual.edge.to_bits(),
                        actual.u.to_bits(),
                        actual.v.to_bits()
                    ],
                    [
                        expected.edge.to_bits(),
                        expected.u.to_bits(),
                        expected.v.to_bits()
                    ]
                );
                assert_eq!(
                    nearest_edge(&routes, p, basis).unwrap().to_bits(),
                    expected.edge.to_bits()
                );
            }
        }
    }
    #[test]
    fn exact_crossing_cap_sign_matches_full_min_for_real_route_edges() {
        let terrain=ForestTerrain::new(42,2000.).unwrap();
        let layout=ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap();
        let home=layout.villages().iter().find(|v|v.is_homebase).unwrap().direction;
        let basis=PatchBasis::new(home,terrain.radius_m()).unwrap();
        let patch=project_patch(&layout,&terrain,basis,PatchBounds::symmetric(180.).unwrap()).unwrap();
        let routes:Vec<_>=patch.roads.iter().map(|r|Route::new(*layout.road_by_id(r.id).unwrap()).unwrap()).collect();
        let caps=sign_caps(&routes,basis).expect("real bounded road arcs");
        assert!(!caps.is_empty());
        for (x,z) in sparse_grid(&patch).unwrap() {
            for (a,b) in [((x,z),(x+1,z)),((x,z),(x,z+1)),((x+1,z),(x,z+1))] {
                let (a,b)=(xy(a),xy(b));
                let mask=crossing_sign_mask(&caps,a,b,basis);
                for i in [0.,0.125,0.5,0.875,1.] {
                    let p=a.lerp(b,i);
                    assert_eq!(inside_edge(&routes,p,basis,mask,Some(&caps)),nearest_edge(&routes,p,basis).map(|v|v<=0.));
                    let old=nearest(&routes,p,basis).unwrap();
                    let fast=nearest_bounded(&routes,p,basis,Some(&caps)).unwrap();
                    assert_eq!([old.edge.to_bits(),old.u.to_bits(),old.v.to_bits()],
                        [fast.edge.to_bits(),fast.u.to_bits(),fast.v.to_bits()]);
                }
            }
        }
        let mut bad=basis;bad.east*=0.5;
        assert!(sign_caps(&routes,bad).is_none());
        assert_eq!(inside_edge(&routes,DVec2::ZERO,bad,None,None),nearest_edge(&routes,DVec2::ZERO,bad).map(|v|v<=0.));
        assert_eq!(inside_edge(&routes,DVec2::splat(f64::NAN),basis,Some(0),Some(&caps)),None);
    }

    #[test]
    fn bounded_sign_agrees_with_exact_station_near_real_arc_ends_and_width() {
        let terrain=ForestTerrain::new(42,2000.).unwrap();
        let layout=ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap();
        let mut fast=0usize;
        let mut fallback=0usize;
        for r in layout.roads().iter().copied().filter_map(Route::new) {
            for radius in [1.,1000.,2000.,6000.,1_000_000.] {
                let mut route=r;
                route.road.half_width_m=radius*0.0007;
                let basis=PatchBasis::new(route.road.start,radius).unwrap();
                let Some(caps)=sign_caps(&[route],basis) else{continue;};
                let cap=caps[0];
                for along in [-0.002,-1e-8,0.,1e-8,route.length*0.25,route.length*0.5,
                    route.length-1e-8,route.length,route.length+1e-8,route.length+0.002] {
                    let foot=route.road.start*along.cos()+route.tangent*along.sin();
                    for across in [-0.001,-0.00070005,-0.0007000001,-0.0007,-0.0006999999,-0.00069995,
                        -0.0005,0.,0.0005,0.00069995,0.0006999999,0.0007,0.0007000001,0.00070005,0.001] {
                        let across:f64=across;
                        let q=(foot*across.cos()+route.axis*across.sin()).normalize();
                        let exact=route.edge_station(q,radius).0<=0.;
                        match bounded_route_sign(route,cap,q){Some(v)=>{assert_eq!(v,exact);fast+=1;},None=>fallback+=1}
                    }
                }
            }
        }
        assert!(fast>0&&fallback>0,"exercise both certified shortcut and uncertain fallback");
    }

    #[test]
    fn triangle_center_water_rejects_despite_three_actual_dry_corners() {
        // Construct an isolated real-terrain triangle around a natural local
        // low spot. This is intentionally not a new permitted road/route; it
        // exercises the interior guard that a coarse route proof can miss.
        let radius = 2000.;
        let initial = ForestTerrain::new(42, radius).unwrap();
        let g = [(-40, -24), (40, -24), (0, 48)];
        let (basis, corners, center, center_h, corner_h) = (0..4096)
            .find_map(|i| {
                let y = 1. - 2. * (i as f64 + 0.5) / 4096.;
                let angle = i as f64 * 2.399_963_229_728_653;
                let r = (1. - y * y).sqrt();
                let basis =
                    PatchBasis::new(DVec3::new(r * angle.cos(), y, r * angle.sin()), radius)?;
                let corners = g.map(|p| basis.direction(xy(p)).unwrap());
                let center = (corners[0] + corners[1] + corners[2]).normalize();
                let center_h = initial.sample(center)?.elevation_m;
                let corner_h = corners
                    .iter()
                    .map(|&q| initial.sample(q).unwrap().elevation_m)
                    .min_by(f64::total_cmp)?;
                (corner_h > center_h + 0.05).then_some((basis, corners, center, center_h, corner_h))
            })
            .expect("real center lower than all three corners");
        let middle = (center_h + corner_h) * 0.5;
        for (lake, wetland, expected) in [
            (middle, 0., WaterKind::Lake),
            (center_h - 1., middle - (center_h - 1.), WaterKind::Wetland),
            (center_h - 1., 0., WaterKind::Dry),
        ] {
            let mut settings = initial.settings();
            settings.lake_level_m = lake;
            settings.wetland_height_m = wetland;
            settings.wetland_min_moisture = 0.;
            let terrain = ForestTerrain::with_settings(42, radius, settings).unwrap();
            assert_eq!(terrain.sample(center).unwrap().water, expected);
            let mut builder = Builder {
                terrain: &terrain,
                basis,
                routes: Vec::new(),
                sign_caps: None,
                samples: BTreeMap::new(),
                vertices: BTreeMap::new(),
                out: RoadGeometry::default(),
            };
            for (i, (&key, &q)) in g.iter().zip(&corners).enumerate() {
                let original = terrain.sample(q).unwrap();
                assert_eq!(original.water, WaterKind::Dry);
                builder.samples.insert(
                    key,
                    RoadPoint {
                        edge: -1.,
                        u: 0.5,
                        v: 0.,
                    },
                );
                builder
                    .vertices
                    .insert(VertexKey::Corner(key), Some(i as u32));
                builder
                    .out
                    .positions
                    .push(original.ground_position() + original.normal * ROAD_BIAS_M);
                builder.out.normals.push(original.normal);
                builder.out.directions.push(q);
                builder.out.uv.push([0.5, 0.]);
            }
            builder.triangle(g).unwrap();
            assert_eq!(
                builder.out.rejected_wet_triangles,
                usize::from(expected != WaterKind::Dry)
            );
            assert_eq!(
                builder.out.indices.len(),
                if expected == WaterKind::Dry { 3 } else { 0 }
            );
        }
    }
    fn test_patch(
        terrain: &ForestTerrain,
        layout: &ForestLayout,
        dir: DVec3,
        half: f64,
    ) -> (LocalLayout, RoadGeometry) {
        let basis = PatchBasis::new(dir, terrain.radius_m()).unwrap();
        let local = project_patch(
            layout,
            terrain,
            basis,
            PatchBounds::symmetric(half).unwrap(),
        )
        .unwrap();
        let g = build_roads(terrain, layout, &local).unwrap();
        assert!(!g.indices.is_empty());
        (local, g)
    }
    // Geometry certificate derived from the exact published triangles, not a
    // second centerline renderer. Query real centerline and inner shoulders
    // at sub-metre intervals in the production patch (including junctions).
    fn verify_corridors(
        terrain: &ForestTerrain,
        layout: &ForestLayout,
        local: &LocalLayout,
        g: &RoadGeometry,
    ) -> usize {
        let chart: Vec<_> = g
            .positions
            .iter()
            .map(|p| local.basis.project(*p).unwrap())
            .collect();
        let bin = |q: DVec2| ((q.x.floor() as i32), (q.y.floor() as i32));
        let mut spatial = BTreeMap::<Grid, Vec<[usize; 3]>>::new();
        for t in g.indices.chunks_exact(3) {
            let tri = [t[0] as usize, t[1] as usize, t[2] as usize];
            let [a, b, c] = tri.map(|i| chart[i]);
            let (x0, y0) = bin(a.min(b).min(c) - DVec2::splat(1e-8));
            let (x1, y1) = bin(a.max(b).max(c) + DVec2::splat(1e-8));
            for z in y0..=y1 {
                for x in x0..=x1 {
                    spatial.entry((x, z)).or_default().push(tri);
                }
            }
        }
        let covered = |p: DVec2| {
            spatial.get(&bin(p)).into_iter().flatten().any(|&tri| {
                let [a, b, c] = tri.map(|i| chart[i]);
                let edges = [
                    (b - a).perp_dot(p - a),
                    (c - b).perp_dot(p - b),
                    (a - c).perp_dot(p - c),
                ];
                edges.iter().all(|&e| e >= -1e-8) || edges.iter().all(|&e| e <= 1e-8)
            })
        };
        let min = local.bounds.min + DVec2::splat(1.);
        let max = local.bounds.max - DVec2::splat(1.);
        let mut samples = 0;
        for lr in &local.roads {
            let source = layout.road_by_id(lr.id).unwrap();
            let axis = source.start.cross(source.end).normalize();
            for pair in lr.points.windows(2) {
                let a = DVec2::new(pair[0].x, pair[0].z);
                let b = DVec2::new(pair[1].x, pair[1].z);
                let n = (a.distance(b) / 0.75).ceil().max(1.) as usize;
                for i in 0..=n {
                    let center = local
                        .basis
                        .direction(a.lerp(b, i as f64 / n as f64))
                        .unwrap();
                    for across in [0., -0.7 * lr.half_width_m, 0.7 * lr.half_width_m] {
                        let phi = across / terrain.radius_m();
                        let d = (center * phi.cos() + axis * phi.sin()).normalize();
                        let p = local.basis.project(d).unwrap();
                        if p.x < min.x || p.y < min.y || p.x > max.x || p.y > max.y {
                            continue;
                        }
                        let sample = terrain.sample(d).unwrap();
                        assert_eq!(sample.water, WaterKind::Dry, "road corridor {:?}", lr.id);
                        assert!(
                            sample.slope_radians().to_degrees()
                                <= layout.settings().max_road_surface_slope_deg,
                            "road corridor slope {:?}: {}",
                            lr.id,
                            sample.slope_radians().to_degrees()
                        );
                        assert!(
                            covered(p),
                            "open hole in rendered road corridor {:?} at {p:?}, lateral {across:.3}",
                            lr.id
                        );
                        samples += 1;
                    }
                }
            }
        }
        samples
    }
    fn verify(
        terrain: &ForestTerrain,
        layout: &ForestLayout,
        local: &LocalLayout,
        g: &RoadGeometry,
    ) {
        let routes: Vec<_> = layout
            .roads()
            .iter()
            .filter(|r| local.roads.iter().any(|q| q.id == r.id))
            .copied()
            .map(|r| Route::new(r).unwrap())
            .collect();
        assert_eq!(g.rejected_wet_triangles, 0);
        let mut edges: BTreeMap<(u32, u32), u8> = BTreeMap::new();
        let mut min_height = f64::INFINITY;
        let mut max_height = f64::NEG_INFINITY;
        let mut max_slope: f64 = 0.;
        for (i, &p) in g.positions.iter().enumerate() {
            let s = terrain.sample(g.directions[i]).unwrap();
            assert_eq!(s.water, WaterKind::Dry);
            max_slope = max_slope.max(s.slope_radians().to_degrees());
            assert!((p - s.ground_position() - s.normal * ROAD_BIAS_M).length() < 1e-10);
            assert!(s.normal.dot(g.normals[i]) > 1. - 1e-10);
            let near = routes
                .iter()
                .map(|r| r.near(g.directions[i], terrain.radius_m()).edge)
                .fold(f64::INFINITY, f64::min);
            assert!(near <= 1e-8, "road exceeds width by {near}");
        }
        for t in g.indices.chunks_exact(3) {
            let p = [
                g.positions[t[0] as usize],
                g.positions[t[1] as usize],
                g.positions[t[2] as usize],
            ];
            let center = (p[0] + p[1] + p[2]) / 3.;
            let s = terrain.sample(center.normalize()).unwrap();
            assert_eq!(s.water, WaterKind::Dry);
            max_slope = max_slope.max(s.slope_radians().to_degrees());
            let offset = (center - s.ground_position()).dot(s.normal);
            min_height = min_height.min(offset);
            max_height = max_height.max(offset);
            assert!((p[1] - p[0]).cross(p[2] - p[0]).dot(s.normal) > 0.);
            for j in 0..3 {
                let (a, b) = (t[j], t[(j + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        assert!(
            edges.values().all(|&n| n <= 2),
            "overlapping triangle topology"
        );
        // Away from the streaming cut, every open edge is the outer exact
        // road contour, never a disconnected gap between segments/junctions.
        for (&(a, b), &count) in &edges {
            if count != 1 {
                continue;
            }
            for k in [a, b] {
                let d = g.directions[k as usize];
                let p = local.basis.project(d).unwrap();
                if p.x.abs() < local.bounds.max.x - 1. && p.y.abs() < local.bounds.max.y - 1. {
                    let edge = routes
                        .iter()
                        .map(|r| r.near(d, terrain.radius_m()).edge)
                        .fold(f64::INFINITY, f64::min);
                    assert!(edge.abs() < 0.001, "interior disconnected edge {edge}");
                }
            }
        }
        let corridor_samples = verify_corridors(terrain, layout, local, g);
        println!(
            "native road cells={} vertices={} triangles={} min_support_bias={min_height:.5} max_support_bias={max_height:.5} max_surface_slope={max_slope:.5} corridor_samples={corridor_samples}",
            g.sampled_cells,
            g.positions.len(),
            g.indices.len() / 3
        );
        assert!(
            max_slope <= layout.settings().max_road_surface_slope_deg,
            "rendered road cap crossed the validated surface slope {max_slope:.6}"
        );
        assert!(corridor_samples > 0);
        // Verify actual positive clearance and less than 6cm at triangle centers;
        // the sampler uses metre-scale normals, so denser triangles alone do not
        // eliminate the small difference between normal bias and radial query.
        assert!(
            min_height > 0.004 && max_height < 0.060,
            "road intersects or floats over fixed earth: {min_height:.6}..{max_height:.6}"
        );
        assert!(g.sampled_cells < MAX_CELLS && g.positions.len() < MAX_VERTICES);
    }

    #[test]
    fn actual_seed_join_width_support_and_mesh() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        // Select a real multibranch node, rather than a synthetic straight road.
        let mut nodes: BTreeMap<_, (usize, DVec3)> = BTreeMap::new();
        for r in layout.roads() {
            nodes.entry(r.from).or_insert((0, r.start)).0 += 1;
            nodes.entry(r.to).or_insert((0, r.end)).0 += 1;
        }
        let (_, (_, dir)) = nodes.into_iter().max_by_key(|(_, v)| v.0).unwrap();
        let (local, g) = test_patch(&terrain, &layout, dir, 25.);
        assert!(local.roads.len() >= 3);
        verify(&terrain, &layout, &local, &g);
        let frame = LocalFrame::from_radial(terrain.ground_position(dir).unwrap(), dir).unwrap();
        let mesh = road_mesh(&terrain, &layout, &local, frame).unwrap();
        assert_eq!(mesh.count_vertices(), g.positions.len());
        // Match the native decoration radius and actual starting village.
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let (wide, full) = test_patch(&terrain, &layout, home.direction, 140.);
        verify(&terrain, &layout, &wide, &full);
        let mut foreign_settings = terrain.settings();
        foreign_settings.moisture_wavelength_m *= 1.1;
        let foreign = ForestTerrain::with_settings(42, 2000., foreign_settings).unwrap();
        assert!(build_roads(&foreign, &layout, &wide).is_none());
        let mut stale = wide.clone();
        stale.roads[0].half_width_m *= 2.;
        assert!(build_roads(&terrain, &layout, &stale).is_none());
        stale = wide.clone();
        stale.roads[0].points[0].x += 6.;
        assert!(build_roads(&terrain, &layout, &stale).is_none());
        stale = wide.clone();
        stale.roads.push(stale.roads[0].clone());
        assert!(build_roads(&terrain, &layout, &stale).is_none());
    }

    fn face(d: DVec3) -> usize {
        let a = d.abs();
        if a.x >= a.y && a.x >= a.z {
            if d.x >= 0. { 0 } else { 1 }
        } else if a.y >= a.z {
            if d.y >= 0. { 2 } else { 3 }
        } else if d.z >= 0. {
            4
        } else {
            5
        }
    }
    #[test]
    fn actual_other_seeds_geometry_home_seam_and_antipodes() {
        for seed in [95, 237] {
            let terrain = ForestTerrain::new(seed, 2000.).unwrap();
            let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
            let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
            let (local, g) = test_patch(&terrain, &layout, home.direction, 70.);
            verify(&terrain, &layout, &local, &g);
            let road = layout
                .roads()
                .iter()
                .find(|r| face(r.start) != face(r.end))
                .unwrap();
            let seam = (road.start + road.end).normalize();
            let (local, g) = test_patch(&terrain, &layout, seam, 18.);
            assert!(local.roads.iter().any(|r| r.id == road.id));
            verify(&terrain, &layout, &local, &g);
            let basis = PatchBasis::new(-seam, 2000.).unwrap();
            let other = project_patch(
                &layout,
                &terrain,
                basis,
                PatchBounds::symmetric(18.).unwrap(),
            )
            .unwrap();
            assert!(other.roads.iter().all(|r| r.id != road.id));
            let g = build_roads(&terrain, &layout, &other).unwrap();
            if !g.indices.is_empty() {
                verify(&terrain, &layout, &other, &g);
            }
        }
    }
    #[test]
    fn actual_cube_seam_and_recenter_preserve_corridor() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let r = layout
            .roads()
            .iter()
            .find(|r| face(r.start) != face(r.end))
            .unwrap();
        let route = Route::new(*r).unwrap();
        let dir = (r.start + r.end).normalize();
        let (a, g) = test_patch(&terrain, &layout, dir, 18.);
        verify(&terrain, &layout, &a, &g);
        let moved = (dir + (route.axis.cross(dir)).normalize() * 0.004).normalize();
        let (b, h) = test_patch(&terrain, &layout, moved, 18.);
        verify(&terrain, &layout, &b, &h);
        // Original road station/width and UV phase are independent of chart.
        let at = (dir * (r.half_width_m / terrain.radius_m()).cos()
            + route.axis * (r.half_width_m / terrain.radius_m()).sin())
        .normalize();
        let x = route.near(at, terrain.radius_m());
        assert!(x.edge.abs() < 1e-7);
        let qa = a.basis.direction(a.basis.project(at).unwrap()).unwrap();
        let qb = b.basis.direction(b.basis.project(at).unwrap()).unwrap();
        assert!(qa.distance(qb) < 1e-12);
        assert!(
            (route.near(qa, terrain.radius_m()).v - route.near(qb, terrain.radius_m()).v).abs()
                < 1e-9
        );
    }
}
