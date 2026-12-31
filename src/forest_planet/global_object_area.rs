//! Opt-in E342 canonical rest-surface area. NOT a second heat or wallet system.
//! Instances use immutable seed placement IDs. Sample areas come from real one-sided
//! triangles, never shell thickness, projected ground, render LOD or hit counts.
//! Canonical subdivision + rounding are part of the selected new-product recipe.
use super::{
    DecorId, GlobalObjectMarks, MarkRows, ObjectFrostError as Error, ObjectFrostSite,
    ObjectSurface, object_frost_marks, valid_id, valid_point,
};
use bevy::prelude::Vec3;
use std::collections::BTreeMap;
use std::sync::Arc;

// Reuse the production shell's exact room/door/material selection. No copy of
// the filtering logic, no collider-box area and no second mesh generator.
#[path = "global_object_area_assets.rs"]
pub mod assets;
#[allow(dead_code)]
#[path = "ice_shell/exterior.rs"]
mod exterior;

const MM2: f64 = 1_000_000.0;
// Geometric integration tolerance, not balance: longest edge of an area cell.
// BVH/implicit subdivision visits only intersected triangles; no point cloud
// for untouched trees and no per-instance copy of the canonical triangle bank.
const CELL_EDGE_M: f32 = 0.035;
const MAX_INPUT_FACES: usize = 262_144;
const MAX_VISITED_NODES: usize = 1_048_576;
const MAX_DIAMETER_M: f32 = 512.;
pub const OBJECT_AREA_VERSION: u16 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ObjectAreaBinding {
    pub world_epoch: u64,
    pub world_profile: u64,
    /// Identifies the frozen source geometry, roster and integration recipe;
    /// not a render mesh revision or the time of a GPU upload.
    pub surface_revision: u64,
}

#[derive(Debug)]
pub struct ObjectAreaReceipt {
    binding: ObjectAreaBinding,
    id: DecorId,
    previous: u64,
    next: u64,
    delta: u64,
}
impl ObjectAreaReceipt {
    pub fn binding(&self) -> ObjectAreaBinding {
        self.binding
    }
    pub fn id(&self) -> DecorId {
        self.id
    }
    pub fn previous_revision(&self) -> u64 {
        self.previous
    }
    pub fn revision(&self) -> u64 {
        self.next
    }
    pub fn newly_thawed_units(&self) -> u64 {
        self.delta
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SurfaceFamily {
    Building,
    Vegetation,
}
impl SurfaceFamily {
    fn matches(self, id: DecorId) -> bool {
        matches!(
            (self, id),
            (Self::Building, DecorId::Building(_)) | (Self::Vegetation, DecorId::Vegetation(_))
        )
    }
}

type Tri = [Vec3; 3];
#[derive(Clone, Copy)]
struct Bounds {
    lo: Vec3,
    hi: Vec3,
}
impl Bounds {
    fn tri([a, b, c]: Tri) -> Self {
        Self {
            lo: a.min(b).min(c),
            hi: a.max(b).max(c),
        }
    }
    fn join(self, other: Self) -> Self {
        Self {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }
    fn touches(self, other: Self) -> bool {
        !self.lo.cmpgt(other.hi).any() && !self.hi.cmplt(other.lo).any()
    }
    fn mask(p: Vec3, r: f32) -> Self {
        let e = object_frost_marks::coat_radius(r) + Vec3::splat(1e-5);
        Self {
            lo: p - e,
            hi: p + e,
        }
    }
}
/// Paired position on one physical frost skin, not two paid layers. For
/// ordinary mantle sites the same point occupies both anchors.
#[derive(Clone, Copy)]
struct AnchorPoint {
    base: Vec3,
    rest: Vec3,
}
impl AnchorPoint {
    fn weight_bounds(v: [Self; 3]) -> Bounds {
        Bounds::tri(v.map(|p| p.base)).join(Bounds::tri(v.map(|p| p.rest)))
    }
    fn scaled(self, s: f32) -> Self {
        Self {
            base: self.base * s,
            rest: self.rest * s,
        }
    }
    fn midpoint(self, other: Self) -> Self {
        Self {
            base: (self.base + other.base) * 0.5,
            rest: (self.rest + other.rest) * 0.5,
        }
    }
    fn edge_sq(self, other: Self) -> f32 {
        self.base
            .distance_squared(other.base)
            .max(self.rest.distance_squared(other.rest))
    }
    fn inside(self, q: Bounds) -> bool {
        let inside = |p: Vec3| p.cmpge(q.lo).all() && p.cmple(q.hi).all();
        inside(self.base) || inside(self.rest)
    }
    fn coverage(self, rows: &MarkRows) -> f32 {
        rows.coverage(self.base).min(rows.coverage(self.rest))
    }
    fn single(self, p: Vec3, r: f32) -> f32 {
        let m = [(p, r)];
        object_frost_marks::coverage(&m, self.base).min(object_frost_marks::coverage(&m, self.rest))
    }
}
struct Face {
    v: [AnchorPoint; 3],
    start: u64,
    weight: u64,
    bounds: Bounds,
}
enum Branch {
    Leaf(Vec<Face>),
    Pair(Box<Node>, Box<Node>),
}
struct Node {
    bounds: Bounds,
    inner: Branch,
}
impl Node {
    fn build(mut faces: Vec<Face>) -> Self {
        let bounds = faces
            .iter()
            .map(|f| f.bounds)
            .reduce(Bounds::join)
            .expect("nonempty surface node");
        let inner = if faces.len() <= 12 {
            Branch::Leaf(faces)
        } else {
            let d = bounds.hi - bounds.lo;
            let axis = if d.x >= d.y && d.x >= d.z {
                0
            } else if d.y >= d.z {
                1
            } else {
                2
            };
            let mid = faces.len() / 2;
            faces.select_nth_unstable_by(mid, |a, b| {
                (a.bounds.lo[axis] + a.bounds.hi[axis])
                    .total_cmp(&(b.bounds.lo[axis] + b.bounds.hi[axis]))
            });
            let right = faces.split_off(mid);
            Branch::Pair(Box::new(Self::build(faces)), Box::new(Self::build(right)))
        };
        Self { bounds, inner }
    }
    fn visit(
        &self,
        q: Bounds,
        scale: f32,
        budget: &mut usize,
        f: &mut impl FnMut(AnchorPoint, u64) -> Result<(), Error>,
    ) -> Result<(), Error> {
        if !self.bounds.touches(q) {
            return Ok(());
        }
        match &self.inner {
            Branch::Pair(l, r) => {
                l.visit(q, scale, budget, f)?;
                r.visit(q, scale, budget, f)
            }
            Branch::Leaf(faces) => {
                for face in faces {
                    if face.bounds.touches(q) {
                        let w = scaled_units(face.start + face.weight, scale)?
                            - scaled_units(face.start, scale)?;
                        walk(face.v, w, q, scale, budget, f)?;
                    }
                }
                Ok(())
            }
        }
    }
}
fn walk(
    v: [AnchorPoint; 3],
    weight: u64,
    q: Bounds,
    scale: f32,
    budget: &mut usize,
    f: &mut impl FnMut(AnchorPoint, u64) -> Result<(), Error>,
) -> Result<(), Error> {
    if weight == 0 || !AnchorPoint::weight_bounds(v).touches(q) {
        return Ok(());
    }
    *budget = budget.checked_sub(1).ok_or(Error::WorkLimit)?;
    let [a, b, c] = v;
    let edges = [a.edge_sq(b), b.edge_sq(c), c.edge_sq(a)];
    let i = if edges[0] >= edges[1] && edges[0] >= edges[2] {
        0
    } else if edges[1] >= edges[2] {
        1
    } else {
        2
    };
    if edges[i] * scale * scale <= CELL_EDGE_M * CELL_EDGE_M || weight == 1 {
        let p = AnchorPoint {
            base: (a.base + b.base + c.base) / 3.,
            rest: (a.rest + b.rest + c.rest) / 3.,
        };
        if p.inside(q) {
            f(p.scaled(scale), weight)?
        }
        return Ok(());
    }
    let a = v[i];
    let b = v[(i + 1) % 3];
    let c = v[(i + 2) % 3];
    let m = a.midpoint(b);
    let half = weight / 2;
    walk([a, m, c], half, q, scale, budget, f)?;
    walk([m, b, c], weight - half, q, scale, budget, f)
}
type PointKey = [u32; 3];
fn point_key(p: Vec3) -> PointKey {
    p.to_array().map(|v| if v == 0. { 0 } else { v.to_bits() })
}
pub struct CanonicalFrostSurface {
    family: SurfaceFamily,
    root: Node,
    total: u64,
    /// None means a scale-covariant authored template. Some means these
    /// metres are already measured for this exact placement and scale.
    placed: Option<(DecorId, u32)>,
}
impl CanonicalFrostSurface {
    fn bake(family: SurfaceFamily, faces: impl IntoIterator<Item = Tri>) -> Result<Self, Error> {
        Self::bake_pairs(family, None, faces.into_iter().map(|t| (t, t)))
    }
    fn bake_pairs(
        family: SurfaceFamily,
        placed: Option<(DecorId, u32)>,
        faces: impl IntoIterator<Item = (Tri, Tri)>,
    ) -> Result<Self, Error> {
        // One measured exterior; duplicate faces count once regardless of
        // winding. Conflicting support anchors for identical top geometry
        // are ambiguous and cannot silently choose one.
        let mut unique = BTreeMap::<[PointKey; 3], [AnchorPoint; 3]>::new();
        for (i, (base, rest)) in faces.into_iter().enumerate() {
            if i >= MAX_INPUT_FACES {
                return Err(Error::WorkLimit);
            }
            if base.iter().chain(&rest).any(|&v| !valid_point(v)) {
                return Err(Error::InvalidGeometry);
            }
            let mut tri = [0, 1, 2].map(|i| AnchorPoint {
                base: base[i],
                rest: rest[i],
            });
            tri.sort_unstable_by_key(|p| point_key(p.rest));
            let bounds = AnchorPoint::weight_bounds(tri);
            if (bounds.hi - bounds.lo).length() > MAX_DIAMETER_M {
                return Err(Error::WorkLimit);
            }
            let key = tri.map(|p| point_key(p.rest));
            if let Some(previous) = unique.get(&key) {
                if previous.map(|p| point_key(p.base)) != tri.map(|p| point_key(p.base)) {
                    return Err(Error::InvalidGeometry);
                }
            } else {
                unique.insert(key, tri);
            }
        }
        let mut baked = Vec::new();
        let mut cumulative = 0.0_f64;
        let mut total = 0_u64;
        for v in unique.into_values() {
            let [a, b, c] = v.map(|p| p.rest.as_dvec3());
            let m2 = (b - a).cross(c - a).length() * 0.5;
            if !m2.is_finite() {
                return Err(Error::InvalidGeometry);
            }
            if m2 <= 0.5e-9 {
                continue;
            } // production shell drops degenerate/vanishing triangles
            cumulative += m2 * MM2;
            // Keep the unit-boundary prefix exact as a representable integer.
            if cumulative >= (1u64 << 53) as f64 {
                return Err(Error::WorkLimit);
            }
            let next = cumulative.floor() as u64;
            if next > total {
                baked.push(Face {
                    v,
                    start: total,
                    weight: next - total,
                    bounds: AnchorPoint::weight_bounds(v),
                })
            }
            total = next;
        }
        if baked.is_empty() {
            return Err(Error::MissingContactGeometry);
        }
        Ok(Self {
            family,
            root: Node::build(baked),
            total,
            placed,
        })
    }
    /// Input must be the pinned original LOD0 Base GLB, with root-relative
    /// transforms and winding applied exactly as the production shell does.
    /// Require the real mesh/material, not planes generated from collision boxes.
    pub fn from_original_cabin<'a>(
        model: &str,
        scale: Vec3,
        rows: impl IntoIterator<Item = (&'a str, &'a str, Tri)>,
    ) -> Result<Self, Error> {
        let filter = exterior::Exterior::for_model(model).ok_or(Error::MissingContactGeometry)?;
        if !scale.is_finite() || scale.min_element() <= 0. {
            return Err(Error::InvalidPose);
        }
        let mut out = Vec::new();
        for (i, (mesh, material, tri)) in rows.into_iter().enumerate() {
            if i >= MAX_INPUT_FACES {
                return Err(Error::WorkLimit);
            }
            if tri.iter().any(|&p| !valid_point(p)) {
                return Err(Error::InvalidGeometry);
            }
            if mesh != "Root" || !filter.accepts_material(material) {
                continue;
            }
            // Exterior::emit may clip a source triangle into true exposed strips.
            filter.emit(material, tri, |piece| out.push(piece.map(|v| v * scale)));
            if out.len() > MAX_INPUT_FACES {
                return Err(Error::WorkLimit);
            }
        }
        Self::bake(SurfaceFamily::Building, out)
    }
    /// Trust boundary for data generated from pinned LOD0 exterior frost caps
    /// or exposed icicle skins. NEVER feed a whole leaf mesh, volume shell
    /// backfaces, temporary camera-selected LOD, or a projected ground sample.
    /// Provide the unscaled original authored rest metre template for
    /// vegetation: the domain applies the frozen placement scale exactly
    /// once. A placement-specific pre-scaled skin (e.g. scale-dependent caps)
    /// is NOT interchangeable with a scalable template. House templates
    /// are in the canonical placed-model metre frame (identity scale).
    pub fn from_validated_frost_skin(
        family: SurfaceFamily,
        faces: impl IntoIterator<Item = Tri>,
    ) -> Result<Self, Error> {
        Self::bake(family, faces)
    }
    /// Complete, verified one-sided skin for a single frozen placement.
    /// Both base and full-rest vertices are already scaled to actual metres.
    /// Use for real paired cap coverage min(base,rest); never add this to a
    /// shared template or count the base surface separately. Unknown/missing
    /// mantle/cap/icicle union must still fail closed at the source verifier.
    pub fn from_placement_paired_metre_skin(
        id: DecorId,
        actual_scale: f32,
        family: SurfaceFamily,
        faces: impl IntoIterator<Item = (Tri, Tri)>,
    ) -> Result<Self, Error> {
        if !actual_scale.is_finite() || actual_scale <= 0. || !family.matches(id) {
            return Err(Error::InvalidPose);
        }
        Self::bake_pairs(family, Some((id, actual_scale.to_bits())), faces)
    }
    fn effective_scale(&self, id: DecorId, actual: f32) -> Result<f32, Error> {
        match self.placed {
            None => Ok(actual),
            Some((bound, bits)) if bound == id && actual.to_bits() == bits => Ok(1.),
            Some(_) => Err(Error::AuthorityChanged),
        }
    }
    pub fn total_units(&self) -> u64 {
        self.total
    }
}

/// Every original placement in the frozen roster must be classified. Unknown
/// is an error, not dry. A dry E340 starter neither contributes nor earns.
pub enum PlacementFrost {
    Dry,
    Cold(u32),
    Unverified,
}
pub enum FrozenPlacement<'a> {
    Building(&'a crate::preview_world_placements::WorldBuilding),
    Vegetation(&'a crate::layout::VegetationAnchor),
}
fn scaled_units(units: u64, s: f32) -> Result<u64, Error> {
    let x = units as f64 * f64::from(s) * f64::from(s);
    if !s.is_finite() || s <= 0. || !x.is_finite() || x >= (1u64 << 53) as f64 {
        return Err(Error::InvalidPose);
    }
    Ok(x.floor() as u64)
}
struct PlacedSurface<'a> {
    shape: &'a CanonicalFrostSurface,
    scale: f32,
}
impl PlacedSurface<'_> {
    fn visit(
        &self,
        q: Bounds,
        work: &mut usize,
        f: &mut impl FnMut(AnchorPoint, u64) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let s = self.scale;
        self.shape.root.visit(
            Bounds {
                lo: q.lo / s,
                hi: q.hi / s,
            },
            s,
            work,
            f,
        )
    }
}
pub struct ObjectAreaDomain {
    binding: ObjectAreaBinding,
    shapes: BTreeMap<u32, Arc<CanonicalFrostSurface>>,
    /// Indexed immutable placement catalogue, built once (never per frame).
    /// Only a small shape key per object, not its vertices or edited rows.
    roster: Vec<(DecorId, Option<(u32, f32)>)>,
    total: u64,
}
/// Cooperatively resumable, detached bake. Holds the immutable recipe for all
/// steps; never borrow the live ECS world or expose its partial denominator.
pub struct ObjectAreaBake<'a, F> {
    layout: &'a super::ForestLayout,
    terrain: &'a super::ForestTerrain,
    classify: F,
    domain: ObjectAreaDomain,
    villages: Vec<super::VillageId>,
    cells: usize,
    next: usize,
    steps: usize,
    max_rows: usize,
    failed: bool,
}
impl<'a, F> ObjectAreaBake<'a, F>
where
    F: for<'p> FnMut(FrozenPlacement<'p>) -> Result<PlacementFrost, Error>,
{
    /// max_roster_bytes is an explicit caller memory budget; failure can
    /// request a different budget/cache, never publish a truncated denominator.
    pub fn new(
        binding: ObjectAreaBinding,
        layout: &'a super::ForestLayout,
        terrain: &'a super::ForestTerrain,
        shapes: BTreeMap<u32, Arc<CanonicalFrostSurface>>,
        max_roster_bytes: usize,
        classify: F,
    ) -> Result<Self, Error> {
        if binding.surface_revision == 0 || !layout.matches_terrain(terrain) {
            return Err(Error::AuthorityChanged);
        }
        let cells = layout.coarse_cell_count();
        u32::try_from(cells).map_err(|_| Error::WorkLimit)?;
        let mut villages: Vec<_> = layout.villages().iter().map(|v| v.id).collect();
        villages.sort_unstable();
        if villages.windows(2).any(|p| p[0] >= p[1]) {
            return Err(Error::InvalidGeometry);
        }
        let steps = cells.checked_add(villages.len()).ok_or(Error::WorkLimit)?;
        let max_rows = max_roster_bytes / std::mem::size_of::<(DecorId, Option<(u32, f32)>)>();
        if steps == 0 || max_rows == 0 {
            return Err(Error::WorkLimit);
        }
        Ok(Self {
            layout,
            terrain,
            classify,
            domain: ObjectAreaDomain {
                binding,
                shapes,
                roster: Vec::new(),
                total: 0,
            },
            villages,
            cells,
            next: 0,
            steps,
            max_rows,
            failed: false,
        })
    }
    /// Completed real coarse cells + villages; not a guessed percentage of m².
    pub fn progress(&self) -> (usize, usize) {
        (self.next, self.steps)
    }
    /// Deliberately processes ONE existing source batch, then yields. May run
    /// in an offline bake or on a cancellable loading worker, never in Update.
    pub fn advance_one(&mut self) -> Result<bool, Error> {
        if self.failed {
            return Err(Error::AuthorityChanged);
        }
        if self.next == self.steps {
            return Ok(true);
        }
        // A failed batch poisons this builder rather than resuming half a cell.
        self.failed = true;
        if self.next < self.cells {
            let mut plants = self
                .layout
                .vegetation_for_cell(self.terrain, super::NodeId(self.next as u32));
            plants.sort_unstable_by_key(|v| v.id);
            for p in plants {
                let state = (self.classify)(FrozenPlacement::Vegetation(&p))?;
                let scale = if matches!(&state, PlacementFrost::Cold(_)) {
                    super::DecorBodyPose::plant(&p, self.terrain)
                        .map_err(|_| Error::InvalidPose)?
                        .scale
                } else {
                    Vec3::ONE
                };
                if scale.x != scale.y || scale.y != scale.z {
                    return Err(Error::InvalidPose);
                }
                self.domain.insert(
                    super::DecorId::Vegetation(p.id),
                    state,
                    scale.x,
                    self.max_rows,
                )?;
            }
        } else {
            let mut village = super::place_village(
                self.layout,
                self.terrain,
                self.villages[self.next - self.cells],
            )
            .map_err(|_| Error::MissingContactGeometry)?;
            village.buildings.sort_unstable_by_key(|h| h.id);
            for h in village.buildings {
                let state = (self.classify)(FrozenPlacement::Building(&h))?;
                self.domain
                    .insert(super::DecorId::Building(h.id), state, 1., self.max_rows)?;
            }
        }
        self.next += 1;
        self.failed = false;
        Ok(self.next == self.steps)
    }
    pub fn finish(self) -> Result<ObjectAreaDomain, Error> {
        if self.failed || self.next != self.steps || self.domain.roster.is_empty() {
            return Err(Error::MissingContactGeometry);
        }
        Ok(self.domain)
    }
}
impl ObjectAreaDomain {
    fn insert(
        &mut self,
        id: DecorId,
        state: PlacementFrost,
        scale: f32,
        max_rows: usize,
    ) -> Result<(), Error> {
        if !valid_id(id) || self.roster.last().is_some_and(|(prev, _)| *prev >= id) {
            return Err(Error::InvalidGeometry);
        }
        if self.roster.len() >= max_rows {
            return Err(Error::WorkLimit);
        }
        let shape = match state {
            PlacementFrost::Dry => None,
            PlacementFrost::Unverified => return Err(Error::MissingContactGeometry),
            PlacementFrost::Cold(k) => {
                let a = self.shapes.get(&k).ok_or(Error::MissingContactGeometry)?;
                if !a.family.matches(id) {
                    return Err(Error::InvalidGeometry);
                }
                let scale = a.effective_scale(id, scale)?;
                self.total = self
                    .total
                    .checked_add(scaled_units(a.total, scale)?)
                    .ok_or(Error::WorkLimit)?;
                Some((k, scale))
            }
        };
        if self.roster.len() == self.roster.capacity() {
            let additional = (max_rows - self.roster.len()).min(self.roster.len().max(64));
            self.roster
                .try_reserve_exact(additional)
                .map_err(|_| Error::WorkLimit)?;
        }
        self.roster.push((id, shape));
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn from_complete_roster(
        binding: ObjectAreaBinding,
        expected: u64,
        shapes: BTreeMap<u32, Arc<CanonicalFrostSurface>>,
        placements: impl IntoIterator<Item = (DecorId, PlacementFrost, f32)>,
    ) -> Result<Self, Error> {
        let mut d = Self {
            binding,
            shapes,
            roster: Vec::new(),
            total: 0,
        };
        for (id, state, scale) in placements {
            d.insert(
                id,
                state,
                scale,
                usize::try_from(expected).map_err(|_| Error::WorkLimit)?,
            )?;
        }
        if d.roster.len() as u64 != expected {
            return Err(Error::InvalidGeometry);
        }
        Ok(d)
    }
    pub fn binding(&self) -> ObjectAreaBinding {
        self.binding
    }
    pub fn total_units(&self) -> u64 {
        self.total
    }
    fn surface(&self, id: DecorId) -> Result<Option<PlacedSurface<'_>>, Error> {
        let i = self
            .roster
            .binary_search_by_key(&id, |x| x.0)
            .map_err(|_| Error::UnregisteredGeometry)?;
        self.roster[i]
            .1
            .map(|(k, scale)| {
                self.shapes
                    .get(&k)
                    .map(|a| PlacedSurface {
                        shape: a.as_ref(),
                        scale,
                    })
                    .ok_or(Error::MissingContactGeometry)
            })
            .transpose()
    }
    /// Restore/rejoin validation only. Recomputes exactly the same aggregate
    /// from sparse confirmed canonical marks; never transfers money. Ignore
    /// neither missing placement/source data nor marks on an initially dry ID.
    pub fn recovered_units(&self, marks: &GlobalObjectMarks) -> Result<u64, Error> {
        let mut total = 0_u64;
        let mut last = None;
        for row in marks.marks.rows_after(None) {
            if last == Some(row.id) {
                continue;
            }
            last = Some(row.id);
            let shape = self.surface(row.id)?.ok_or(Error::InvalidMark)?;
            let rows = marks.marks.get(&row.id).ok_or(Error::InvalidMark)?;
            // Visit each actually edited support; a thin line of distant marks
            // cannot turn into a scan of all intervening cold geometry. At
            // every canonical sample max(mask_i) is order-independent.
            let mut prefix = MarkRows::default();
            for (_, &(center, r)) in rows.iter_from(0) {
                let mut work = MAX_VISITED_NODES;
                shape.visit(Bounds::mask(center, r), &mut work, &mut |p, w| {
                    let before = cleared(w, p.coverage(&prefix));
                    let after = cleared(w, p.single(center, r));
                    total = total
                        .checked_add(after.saturating_sub(before))
                        .ok_or(Error::WorkLimit)?;
                    Ok(())
                })?;
                prefix.push(center, r);
            }
        }
        if total > self.total {
            return Err(Error::InvalidMark);
        }
        Ok(total)
    }
}

/// Detached transport/save decoder for the NEW bound area contract. No I/O,
/// no wire-format selection and no wallet mutation. Historical readers keep
/// their 10 cm legacy lower bound. E249 supplies and validates the outer
/// version, binding, mark revision/count and paid checkpoint atomically.
pub struct AccountedObjectCutBuilder<'a> {
    domain: &'a ObjectAreaDomain,
    inner: super::PagedObjectBuilder,
}
impl<'a> AccountedObjectCutBuilder<'a> {
    pub fn new(
        domain: &'a ObjectAreaDomain,
        version: u16,
        binding: ObjectAreaBinding,
        revision: u64,
        count: u64,
    ) -> Result<Self, Error> {
        if version != OBJECT_AREA_VERSION || binding != domain.binding() {
            return Err(Error::AuthorityChanged);
        }
        Ok(Self {
            domain,
            inner: super::PagedObjectBuilder::new(revision, count)?,
        })
    }
    pub fn append(&mut self, row: super::PagedObjectMark) -> Result<(), Error> {
        if self.inner.failed {
            return Err(Error::InvalidMark);
        }
        let domain = self.domain;
        let result =
            self.inner
                .append_inner(row, |id| matches!(domain.surface(id), Ok(Some(_))), true);
        if result.is_err() {
            self.inner.failed = true;
        }
        result
    }
    pub fn finish(self, expected_thawed_units: u64) -> Result<GlobalObjectMarks, Error> {
        let mut marks = self.inner.finish()?;
        if self.domain.recovered_units(&marks)? != expected_thawed_units {
            return Err(Error::InvalidMark);
        }
        marks.accounted_cut = Some(VerifiedAreaFrontier {
            binding: self.domain.binding(),
            revision: marks.revision,
            units: expected_thawed_units,
            total: self.domain.total_units(),
        });
        Ok(marks)
    }
}

/// Evidence derives ONLY from a validated complete cut or a successful
/// incremental extension of that exact cut, never from untrusted wire totals.
/// The session/ground/story cut and socket authentication remain outer gates.
#[derive(Clone, Copy)]
pub(super) struct VerifiedAreaFrontier {
    binding: ObjectAreaBinding,
    revision: u64,
    units: u64,
    total: u64,
}
/// The installed guest-side measured frontier, absent for historical marks.
pub fn accounted_replica_frontier(
    marks: &GlobalObjectMarks,
    domain: &ObjectAreaDomain,
) -> Option<(u64, u64, u64)> {
    let f = marks.accounted_cut?;
    (marks.paged
        && f.binding == domain.binding()
        && f.revision == marks.revision
        && f.total == domain.total_units())
    .then_some((f.revision, f.units, f.total))
}

/// New-version-only receiver path. The already-authenticated outer transport
/// passes this accepted ground/world-bound object's exact next frontier and
/// actual row edits. No wallet mutation, receipt payout, source negotiation
/// or presentation publish occurs here. The prior unit count must agree
/// with the locally verified full cut/incremental chain, not a received guess.
#[allow(clippy::too_many_arguments)]
pub fn apply_accounted_deltas(
    marks: &mut GlobalObjectMarks,
    domain: &ObjectAreaDomain,
    version: u16,
    binding: ObjectAreaBinding,
    base_revision: u64,
    next_revision: u64,
    changes: &[super::PagedObjectChange],
    previous_units: u64,
    next_units: u64,
) -> Result<(), Error> {
    if version != OBJECT_AREA_VERSION
        || binding != domain.binding()
        || accounted_replica_frontier(marks, domain)
            != Some((base_revision, previous_units, domain.total_units()))
    {
        return Err(Error::AuthorityChanged);
    }
    if changes.len() > super::PAGED_OBJECT_RECENT_CHANGES
        || base_revision.checked_add(changes.len() as u64) != Some(next_revision)
        || next_revision == u64::MAX
        || next_units < previous_units
        || next_units > domain.total_units()
    {
        return Err(Error::InvalidMark);
    }
    // A ground-only source advance can contain no object changes; never pay
    // or mutate a mark from an empty object batch.
    if changes.is_empty() {
        return if previous_units == next_units {
            Ok(())
        } else {
            Err(Error::InvalidMark)
        };
    }
    let mut next = GlobalObjectMarks {
        marks: marks.marks.clone(),
        count: marks.count,
        revision: base_revision,
        paged: true,
        ..Default::default()
    };
    let mut wet = BTreeMap::<(DecorId, usize), f32>::new();
    let mut units = previous_units;
    // Whole authenticated batch has a finite work ceiling, not a ceiling on
    // earned progress. A rejected oversized round requires controlled packet
    // splitting/recovery and cannot publish a shortened delta.
    let mut work = MAX_VISITED_NODES;
    for change in changes {
        let row = change.row;
        let index = usize::try_from(row.index).map_err(|_| Error::MarkLimit)?;
        if next.revision.checked_add(1) != Some(change.revision)
            || !valid_id(row.id)
            || !valid_point(row.point_m)
            || !super::valid_radius(row.radius_m)
            || !change.previous_radius_m.is_finite()
            || change.previous_radius_m < 0.
            || row.radius_m <= change.previous_radius_m
        {
            return Err(Error::InvalidMark);
        }
        let shape = domain.surface(row.id)?.ok_or(Error::InvalidMark)?;
        let empty = MarkRows::default();
        let existing = next.marks.get(&row.id).unwrap_or(&empty);
        if let Some(&(point, old)) = existing.get(index) {
            if point.to_array().map(f32::to_bits) != row.point_m.to_array().map(f32::to_bits)
                || old.to_bits() != change.previous_radius_m.to_bits()
            {
                return Err(Error::InvalidMark);
            }
        } else if index != existing.len()
            || change.previous_radius_m.to_bits() != 0f32.to_bits()
            || existing.same(row.point_m).is_some()
        {
            return Err(Error::InvalidMark);
        }
        // Same immutable cells/union quantisation as Host measured_growth.
        // Re-evaluate only the newly grown row's support. No live mesh, no
        // full mark snapshot, no iteration over other placements.
        shape.visit(
            Bounds::mask(row.point_m, row.radius_m),
            &mut work,
            &mut |p, w| {
                let before = cleared(w, p.coverage(existing));
                let new = cleared(w, p.single(row.point_m, row.radius_m));
                units = units
                    .checked_add(new.saturating_sub(before))
                    .ok_or(Error::WorkLimit)?;
                if units > next_units {
                    return Err(Error::InvalidMark);
                }
                Ok(())
            },
        )?;
        let edited = next.marks.get_mut_or_insert(row.id);
        if index < edited.len() {
            edited.grow(index, row.radius_m)
        } else {
            next.count = next.count.checked_add(1).ok_or(Error::MarkLimit)?;
            edited.push(row.point_m, row.radius_m)
        }
        wet.entry((row.id, index))
            .or_insert(change.previous_radius_m);
        next.revision = change.revision;
    }
    if units != next_units || next.revision != next_revision {
        return Err(Error::InvalidMark);
    }
    // No prior mutable journal or live page touched before the entire measured
    // cut passed. The retained row suffix is real, not reconstructed film FX.
    if marks
        .recent_changes
        .back()
        .is_some_and(|c| c.revision == base_revision)
    {
        next.recent_changes = marks.recent_changes.clone()
    }
    for change in changes.iter().copied() {
        if next.recent_changes.len() >= super::PAGED_OBJECT_RECENT_CHANGES {
            next.recent_changes.pop_front();
        }
        next.recent_changes.push_back(change);
    }
    let wet_rows = (wet.len() <= super::MAX_OBJECT_WET_CHANGES).then(|| {
        wet.into_iter()
            .map(|((id, index), old_radius_m)| super::ObjectWetRowChange {
                id,
                index,
                old_radius_m,
            })
            .collect::<Vec<_>>()
    });
    next.retain_replica_wetness(marks, wet_rows.as_deref());
    next.accounted_cut = Some(VerifiedAreaFrontier {
        binding,
        revision: next_revision,
        units,
        total: domain.total_units(),
    });
    *marks = next;
    Ok(())
}

fn cleared(weight: u64, remaining: f32) -> u64 {
    ((1. - f64::from(remaining.clamp(0., 1.))) * weight as f64).floor() as u64
}
struct SiteSample {
    p: AnchorPoint,
    w: u64,
    old: u64,
}
fn delta(samples: &[SiteSample], p: Vec3, r: f32) -> u64 {
    if r <= 0. {
        return 0;
    }
    samples
        .iter()
        .map(|s| cleared(s.w, s.p.single(p, r)).saturating_sub(s.old))
        .sum()
}
#[allow(clippy::too_many_arguments)]
pub(super) fn measured_growth(
    domain: &ObjectAreaDomain,
    site: &ObjectFrostSite,
    rows: &MarkRows,
    p: Vec3,
    old: f32,
    candidate: f32,
    budget_m2: f64,
    previous: u64,
    next: u64,
) -> Result<Option<(f32, ObjectAreaReceipt)>, Error> {
    let Some(shape) = domain.surface(site.id)? else {
        return Ok(None);
    };
    let valid = matches!(
        (shape.shape.family, site.surface),
        (SurfaceFamily::Building, ObjectSurface::BuildingShell)
            | (SurfaceFamily::Vegetation, ObjectSurface::VegetationSnow)
    );
    if !valid {
        return Err(Error::UnregisteredGeometry);
    }
    let cap = (budget_m2 * MM2).floor() as u64;
    if cap == 0 {
        return Ok(None);
    }
    let mut samples = Vec::new();
    let mut work = MAX_VISITED_NODES;
    shape.visit(Bounds::mask(p, candidate), &mut work, &mut |p, w| {
        let old = cleared(w, p.coverage(rows));
        if old < w {
            samples.push(SiteSample { p, w, old })
        }
        Ok(())
    })?;
    let offered = delta(&samples, p, candidate);
    let (radius, paid) = if offered <= cap {
        (candidate, offered)
    } else {
        // Ordered bits of positive finite f32 are monotone. Find the largest
        // representable radius within the actual consumed tool budget, not πr².
        let (mut lo, mut hi) = (old.to_bits(), candidate.to_bits());
        while hi - lo > 1 {
            let m = lo + (hi - lo) / 2;
            if delta(&samples, p, f32::from_bits(m)) <= cap {
                lo = m
            } else {
                hi = m
            }
        }
        let r = f32::from_bits(lo);
        (r, delta(&samples, p, r))
    };
    if radius <= old {
        return Ok(None);
    }
    Ok(Some((
        radius,
        ObjectAreaReceipt {
            binding: domain.binding,
            id: site.id,
            previous,
            next,
            delta: paid,
        },
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::VegetationId;
    use bevy::math::DVec3;
    fn binding() -> ObjectAreaBinding {
        ObjectAreaBinding {
            world_epoch: 42,
            world_profile: 19,
            surface_revision: 123,
        }
    }
    fn tree(i: u64) -> DecorId {
        DecorId::Vegetation(VegetationId(i))
    }
    fn triangle() -> Tri {
        [Vec3::ZERO, Vec3::X, Vec3::Z]
    }
    fn shape() -> Arc<CanonicalFrostSurface> {
        Arc::new(
            CanonicalFrostSurface::from_validated_frost_skin(
                SurfaceFamily::Vegetation,
                [triangle()],
            )
            .unwrap(),
        )
    }
    fn domain(scale: f32) -> ObjectAreaDomain {
        ObjectAreaDomain::from_complete_roster(
            binding(),
            2,
            [(9, shape())].into_iter().collect(),
            [
                (tree(1), PlacementFrost::Cold(9), scale),
                (tree(2), PlacementFrost::Dry, 1.),
            ],
        )
        .unwrap()
    }
    fn site(id: DecorId, p: Vec3) -> ObjectFrostSite {
        ObjectFrostSite {
            id,
            surface: ObjectSurface::VegetationSnow,
            model_point: p.as_dvec3(),
            object_point_m: p,
            body_point: DVec3::ZERO,
        }
    }
    fn apply(
        d: &ObjectAreaDomain,
        m: &mut GlobalObjectMarks,
        id: DecorId,
        p: Vec3,
        old: f32,
        r: f32,
        budget: f64,
    ) -> u64 {
        let empty = MarkRows::default();
        let rows = m.marks.get(&id).unwrap_or(&empty);
        let Some((accepted, rec)) = measured_growth(
            d,
            &site(id, p),
            rows,
            p,
            old,
            r,
            budget,
            m.revision,
            m.revision + 1,
        )
        .unwrap() else {
            return 0;
        };
        assert_eq!(rec.previous_revision(), m.revision);
        assert_eq!(rec.binding(), d.binding());
        let index = rows.same(p);
        let target = m.marks.get_mut_or_insert(id);
        if let Some(i) = index {
            target.grow(i, accepted)
        } else {
            target.push(p, accepted);
            m.count += 1
        }
        m.revision = rec.revision();
        rec.newly_thawed_units()
    }
    #[test]
    fn actual_one_sided_triangles_scale_and_dry_denominator() {
        let [a, b, c] = triangle();
        let s = CanonicalFrostSurface::from_validated_frost_skin(
            SurfaceFamily::Vegetation,
            [[a, b, c], [c, b, a], [a, c, b]],
        )
        .unwrap();
        assert_eq!(s.total_units(), 500_000);
        assert_eq!(domain(2.).total_units(), 2_000_000);
        assert!(domain(1.).surface(tree(2)).unwrap().is_none());
        assert!(domain(1.).surface(tree(3)).is_err());
    }
    #[test]
    fn refuses_unknown_incomplete_or_duplicate_placement_and_unweighted_shapes() {
        let go = |rows: Vec<(DecorId, PlacementFrost, f32)>| {
            ObjectAreaDomain::from_complete_roster(
                binding(),
                2,
                [(9, shape())].into_iter().collect(),
                rows,
            )
        };
        assert!(go(vec![(tree(1), PlacementFrost::Cold(9), 1.)]).is_err());
        assert!(
            go(vec![
                (tree(1), PlacementFrost::Dry, 1.),
                (tree(2), PlacementFrost::Unverified, 1.)
            ])
            .is_err()
        );
        assert!(
            go(vec![
                (tree(1), PlacementFrost::Cold(9), 1.),
                (tree(1), PlacementFrost::Dry, 1.)
            ])
            .is_err()
        );
        assert!(
            go(vec![
                (tree(1), PlacementFrost::Cold(8), 1.),
                (tree(2), PlacementFrost::Dry, 1.)
            ])
            .is_err()
        );
        assert!(
            CanonicalFrostSurface::from_validated_frost_skin(SurfaceFamily::Building, []).is_err()
        );
    }
    #[test]
    fn partial_intersection_overlap_replay_and_full_thaw_share_one_measure() {
        let d = domain(1.);
        let id = tree(1);
        let mut m = GlobalObjectMarks::default();
        let center = Vec3::new(0.23, 0., 0.22);
        let other = center + Vec3::X * 0.16;
        let a = apply(&d, &mut m, id, center, 0., 0.21, 1.);
        assert!(a > 0 && a < d.total_units());
        assert_eq!(d.recovered_units(&m).unwrap(), a);
        let b = apply(&d, &mut m, id, other, 0., 0.21, 1.);
        assert!(b > 0 && b < a);
        assert_eq!(d.recovered_units(&m).unwrap(), a + b);
        let restored = GlobalObjectMarks::from_snapshot(m.snapshot(), |x| x == id).unwrap();
        assert_eq!(d.recovered_units(&restored).unwrap(), a + b);
        let clear = apply(&d, &mut m, id, center, 0.21, 2.0, 2.);
        assert_eq!(a + b + clear, d.total_units());
        assert_eq!(d.recovered_units(&m).unwrap(), d.total_units());
        assert_eq!(apply(&d, &mut m, id, other, 0.21, 0.4, 1.), 0);
    }
    #[test]
    fn one_breath_cannot_pay_the_legacy_visual_radius_floor_or_another_surface() {
        let d = domain(1.);
        let id = tree(1);
        let p = Vec3::new(0.3, 0., 0.3);
        let mut m = GlobalObjectMarks::default();
        let units = apply(&d, &mut m, id, p, 0., 0.1, 0.0007);
        assert!(units > 0 && units <= 700);
        assert_eq!(d.recovered_units(&m).unwrap(), units);
        assert!(m.marks.get(&id).unwrap().get(0).unwrap().1 < 0.10);
        let mut s = site(id, p);
        s.surface = ObjectSurface::VegetationSource;
        assert!(measured_growth(&d, &s, &MarkRows::default(), p, 0., 0.1, 0.1, 0, 1).is_err());
        assert_eq!(apply(&d, &mut m, tree(2), p, 0., 0.5, 2.), 0);
    }
    #[test]
    fn new_cut_accepts_fractional_breath_but_rejects_bad_binding_dry_and_false_wallet() {
        let d = domain(1.);
        let id = tree(1);
        let p = Vec3::new(0.3, 0., 0.3);
        let mut m = GlobalObjectMarks::default();
        let units = apply(&d, &mut m, id, p, 0., 0.10, 0.0007);
        let row = m.marks.rows_after(None).next().unwrap();
        assert!(row.radius_m < 0.10);
        let start =
            || AccountedObjectCutBuilder::new(&d, OBJECT_AREA_VERSION, binding(), 1, 1).unwrap();
        let mut a = start();
        a.append(row).unwrap();
        assert_eq!(d.recovered_units(&a.finish(units).unwrap()).unwrap(), units);
        let mut b = start();
        b.append(row).unwrap();
        assert!(b.finish(units + 1).is_err());
        let mut c = start();
        assert!(
            c.append(super::super::PagedObjectMark { id: tree(2), ..row })
                .is_err()
        );
        assert!(c.finish(0).is_err());
        assert!(
            AccountedObjectCutBuilder::new(
                &d,
                OBJECT_AREA_VERSION,
                ObjectAreaBinding {
                    surface_revision: 124,
                    ..binding()
                },
                1,
                1
            )
            .is_err()
        );
        assert!(
            super::super::PagedObjectBuilder::new(1, 1)
                .unwrap()
                .append(row, |_| true)
                .is_err()
        );
    }
    #[test]
    fn accounted_live_delta_checks_verified_small_radius_and_rejects_replay_transactionally() {
        use super::super::{ConfirmedObjectFrostRead, PagedObjectChange, PagedObjectMark};
        let d = domain(1.7);
        let point = Vec3::new(0.35, 0., 0.4);
        let id = tree(1);
        let mut authority = GlobalObjectMarks::new_paged();
        let delta0 = apply(&d, &mut authority, id, point, 0., 0.10, 0.0007);
        let row0 = authority.marks.rows_after(None).next().unwrap();
        assert!(delta0 > 0 && row0.radius_m < 0.10);
        let edit0 = PagedObjectChange {
            revision: 1,
            row: row0,
            previous_radius_m: 0.,
        };
        let empty_verified = || {
            AccountedObjectCutBuilder::new(&d, OBJECT_AREA_VERSION, binding(), 0, 0)
                .unwrap()
                .finish(0)
                .unwrap()
        };
        let mut g = empty_verified();
        assert!(
            apply_accounted_deltas(
                &mut g,
                &d,
                OBJECT_AREA_VERSION,
                binding(),
                0,
                1,
                &[edit0],
                0,
                delta0 + 1
            )
            .is_err()
        );
        assert_eq!(
            accounted_replica_frontier(&g, &d),
            Some((0, 0, d.total_units()))
        );
        assert!(
            apply_accounted_deltas(
                &mut g,
                &d,
                OBJECT_AREA_VERSION,
                binding(),
                0,
                1,
                &[edit0],
                0,
                delta0
            )
            .is_ok()
        );
        assert_eq!(d.recovered_units(&g).unwrap(), delta0);
        let old = g.snapshot();
        assert_eq!(
            g.visit_mark_deltas_since(0, &mut |i, r| {
                assert_eq!(i, 0);
                assert_eq!(r.radius_m, row0.radius_m)
            }),
            Some(1)
        );
        assert!(
            apply_accounted_deltas(
                &mut g,
                &d,
                OBJECT_AREA_VERSION,
                binding(),
                0,
                1,
                &[edit0],
                0,
                delta0
            )
            .is_err()
        );
        assert_eq!(g.snapshot(), old);
        // Same immutable center grows once. A different center/body ID or
        // old radius is rejected, even when its transmitted total looks right.
        let delta1 = apply(&d, &mut authority, id, point, row0.radius_m, 0.2, 0.01);
        let row1 = authority.marks.rows_after(None).next().unwrap();
        let edit1 = PagedObjectChange {
            revision: 2,
            row: row1,
            previous_radius_m: row0.radius_m,
        };
        let total = delta0 + delta1;
        let mut false_center = edit1;
        false_center.row.point_m += Vec3::X * 0.001;
        let mut dry = edit1;
        dry.row = PagedObjectMark {
            id: tree(2),
            ..row1
        };
        for edit in [
            false_center,
            dry,
            PagedObjectChange {
                previous_radius_m: 0.,
                ..edit1
            },
        ] {
            assert!(
                apply_accounted_deltas(
                    &mut g,
                    &d,
                    OBJECT_AREA_VERSION,
                    binding(),
                    1,
                    2,
                    &[edit],
                    delta0,
                    total
                )
                .is_err()
            );
            assert_eq!(g.snapshot(), old);
        }
        let wrong = ObjectAreaBinding {
            surface_revision: 124,
            ..binding()
        };
        assert!(
            apply_accounted_deltas(
                &mut g,
                &d,
                OBJECT_AREA_VERSION,
                wrong,
                1,
                2,
                &[edit1],
                delta0,
                total
            )
            .is_err()
        );
        assert!(
            apply_accounted_deltas(
                &mut g,
                &d,
                OBJECT_AREA_VERSION,
                binding(),
                1,
                2,
                &[edit1],
                delta0,
                total
            )
            .is_ok()
        );
        assert_eq!(g.snapshot(), authority.snapshot());
        assert_eq!(
            accounted_replica_frontier(&g, &d),
            Some((2, total, d.total_units()))
        );
        assert_eq!(d.recovered_units(&g).unwrap(), total);
        // A genuine old/legacy paged store is not an accounted base, even
        // though its revision/units would happen to equal the empty cut.
        let mut legacy = GlobalObjectMarks::new_paged();
        assert!(
            apply_accounted_deltas(
                &mut legacy,
                &d,
                OBJECT_AREA_VERSION,
                binding(),
                0,
                1,
                &[edit0],
                0,
                delta0
            )
            .is_err()
        );
    }
    #[test]
    fn pre_scaled_paired_vegetation_is_bound_to_exact_placement_and_counted_once() {
        let id = tree(1);
        let b = triangle().map(|p| p * 2.);
        let rest = b.map(|p| p + Vec3::Y * 0.6);
        let skin = || {
            CanonicalFrostSurface::from_placement_paired_metre_skin(
                id,
                2.,
                SurfaceFamily::Vegetation,
                [(b, rest)],
            )
            .unwrap()
        };
        let domain_for = |target, scale| {
            ObjectAreaDomain::from_complete_roster(
                binding(),
                1,
                [(9, Arc::new(skin()))].into_iter().collect(),
                [(target, PlacementFrost::Cold(9), scale)],
            )
        };
        let d = domain_for(id, 2.).unwrap();
        assert_eq!(d.total_units(), 2_000_000); // NOT another x4
        assert!(domain_for(id, 1.).is_err());
        assert!(domain_for(tree(2), 2.).is_err());
        let p = Vec3::new(0.5, 0., 0.5);
        let mut a = GlobalObjectMarks::new_paged();
        let mut b = GlobalObjectMarks::new_paged();
        let at_base = apply(&d, &mut a, id, p, 0., 0.18, 1.);
        let at_top = apply(&d, &mut b, id, p + Vec3::Y * 0.6, 0., 0.18, 1.);
        assert!(at_base > 0 && at_base == at_top);
        assert_eq!(apply(&d, &mut a, id, p + Vec3::Y * 0.6, 0., 0.18, 1.), 0); // same physical cells
        assert_eq!(d.recovered_units(&a).unwrap(), at_base);
        assert_eq!(d.recovered_units(&b).unwrap(), at_top);
    }
    #[test]
    fn real_foresters_hut_exterior_clips_room_and_scales_surface_area() {
        let model = "villages/haeuser/huette_foerster";
        // Actual room-spanning original hut strip from the production exterior tests.
        let tri = [
            [0.823, 4.641, -4.708],
            [1.234, 4.251, -4.708],
            [1.234, 4.251, 3.178],
        ]
        .map(Vec3::from_array);
        let inputs = [
            ("Root", "Wood", tri),
            ("Door", "Wood", tri),
            ("Root", "not_frost", tri),
        ];
        let full = (tri[1] - tri[0]).cross(tri[2] - tri[0]).length() as f64 * 0.5 * MM2;
        let a = CanonicalFrostSurface::from_original_cabin(model, Vec3::ONE, inputs).unwrap();
        assert!(a.total_units() > 0 && (a.total_units() as f64) < full);
        let b = CanonicalFrostSurface::from_original_cabin(model, Vec3::splat(2.), inputs).unwrap();
        assert!(b.total_units().abs_diff(a.total_units() * 4) <= 3);
    }
}
