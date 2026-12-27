//! E178: visual snow impressions. The owner supplies authoritative contacts,
//! heading, continuity and support queries. No terrain, physics, or networking.
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

pub const MAX_CAPACITY: usize = 8192;
pub const MAX_VERTICES: usize = 256;
pub const MAX_INDICES: usize = 768;

/// Metres in the caller's current world/render coordinate frame. `surface`
/// identifies support (e.g. a chunk/cell ID); never an independent snow mask.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub position: Vec3,
    pub normal: Vec3,
    pub surface: u64,
}
impl Contact {
    fn unit(self) -> Option<Self> {
        if !self.position.is_finite()
            || !self.normal.is_finite()
            || self.normal.length_squared() < 1e-8
        {
            return None;
        }
        Some(Self {
            normal: self.normal.normalize(),
            ..self
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    BootLeft,
    BootRight,
    Tire,
}

/// Authored presentation dimensions, not gameplay prices/handling values.
#[derive(Clone, Copy, Debug)]
pub struct MarkStyle {
    pub pattern: Pattern,
    pub width: f32,
    pub length: f32,
    /// Raise the patch a few mm above authoritative surface to avoid z-fight.
    pub lift: f32,
    /// Reject support samples farther from the tangent prediction than this.
    pub projection_tolerance: f32,
    pub tint: [f32; 3], // linear pigment multiplied with the PBR illumination
}
impl MarkStyle {
    pub fn boot(left: bool) -> Self {
        Self {
            pattern: if left {
                Pattern::BootLeft
            } else {
                Pattern::BootRight
            },
            width: 0.18,
            length: 0.33,
            lift: 0.009,
            projection_tolerance: 0.08,
            tint: [0.13, 0.26, 0.38],
        }
    }
    pub fn tire(width: f32) -> Self {
        Self {
            pattern: Pattern::Tire,
            width,
            length: 0.31,
            lift: 0.009,
            projection_tolerance: 0.08,
            tint: [0.14, 0.28, 0.36],
        }
    }
    fn valid(self) -> bool {
        self.width.is_finite()
            && self.length.is_finite()
            && self.lift.is_finite()
            && self.projection_tolerance.is_finite()
            && (0.03..=2.).contains(&self.width)
            && (0.03..=2.).contains(&self.length)
            && (0.001..=0.035).contains(&self.lift)
            && (0.005..=0.5).contains(&self.projection_tolerance)
            && self
                .tint
                .iter()
                .all(|v| v.is_finite() && (0. ..=1.).contains(v))
    }
}
#[derive(Clone, Copy, Debug)]
struct Vertex {
    support: Contact,
    position: Vec3,
    shading_normal: Vec3,
    color: [f32; 4],
}
#[derive(Debug)]
struct Stamp {
    serial: u64,
    center: Contact,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    probes: Vec<Contact>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PoolStats {
    pub active: usize,
    pub capacity: usize,
    pub vertices: usize,
    pub triangles: usize,
    pub accepted: u64,
    pub rejected: u64,
    pub overwritten: u64,
    pub invalidated: u64,
    /// Exact tracked Vec capacities * element sizes, excluding allocator metadata
    /// and temporary/output meshes. Does not grow with elapsed time.
    pub retained_bytes: usize,
}

/// Fixed slot ring shared by all emitters. Stamps are immutable until evicted.
/// No trail entities. The renderer can update a single Mesh asset on revision change.
#[derive(Resource, Debug)]
pub struct TrackPool {
    slots: Vec<Option<Stamp>>,
    next: usize,
    serial: u64,
    revision: u64,
    accepted: u64,
    rejected: u64,
    overwritten: u64,
    invalidated: u64,
}
impl TrackPool {
    pub fn new(capacity: usize) -> Result<Self, &'static str> {
        if !(1..=MAX_CAPACITY).contains(&capacity) {
            return Err("track capacity outside 1..=8192");
        }
        Ok(Self {
            slots: (0..capacity).map(|_| None).collect(),
            next: 0,
            serial: 0,
            revision: 1,
            accepted: 0,
            rejected: 0,
            overwritten: 0,
            invalidated: 0,
        })
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
    /// A stamp is atomic: all the vertices and internal coverage probes must be
    /// supported by the same external snow query. Missing/steep/distant support
    /// means no mark, rather than a floating fragment bridging a hole.
    /// `project` must return only renderable snow support near the query, along
    /// the supplied approximate normal. It can cross neighboring chunk IDs.
    pub fn stamp(
        &mut self,
        contact: Contact,
        heading: Vec3,
        style: MarkStyle,
        project: &mut impl FnMut(Vec3, Vec3) -> Option<Contact>,
    ) -> bool {
        let built = make_stamp(contact, heading, style, project);
        let Some(mut stamp) = built else {
            self.rejected = self.rejected.saturating_add(1);
            return false;
        };
        self.serial = self.serial.wrapping_add(1);
        stamp.serial = self.serial;
        if self.slots[self.next].is_some() {
            self.overwritten += 1;
        }
        self.slots[self.next] = Some(stamp);
        self.next = (self.next + 1) % self.slots.len();
        self.accepted += 1;
        self.changed();
        true
    }
    /// Invalidate a changed support ID (including multi-chunk stamps). A finer
    /// external predicate can reject any covered support point via `retain`.
    pub fn invalidate_surface(&mut self, id: u64) -> usize {
        self.retain(|c| c.surface != id)
    }
    /// Remove entire stamps with lost/changed snow support. Invoke on relevant
    /// melt/unload notifications, not a second independent terrain simulation.
    pub fn retain(&mut self, mut keep: impl FnMut(Contact) -> bool) -> usize {
        let mut removed = 0;
        for slot in &mut self.slots {
            if slot.as_ref().is_some_and(|s| {
                !keep(s.center)
                    || s.vertices.iter().any(|v| !keep(v.support))
                    || s.probes.iter().any(|&p| !keep(p))
            }) {
                *slot = None;
                removed += 1;
            }
        }
        if removed > 0 {
            self.invalidated += removed as u64;
            self.changed();
        }
        removed
    }
    /// Conservative invalidation of an authoritative changed volume (e.g.
    /// the world reports a melted voxel/chunk bounding box). A footprint whose
    /// bounds intersect it is discarded even when no vertex/probe lay inside
    /// that tiny affected volume. Bounds are caller world-frame metres.
    pub fn invalidate_aabb(&mut self, min: Vec3, max: Vec3) -> Result<usize, &'static str> {
        if !min.is_finite() || !max.is_finite() || !min.cmple(max).all() {
            return Err("invalid melt bounds");
        }
        let mut removed = 0;
        for slot in &mut self.slots {
            if let Some(s) = slot.as_ref() {
                let (lo, hi) = s
                    .vertices
                    .iter()
                    .map(|v| v.support.position)
                    .chain(s.probes.iter().map(|p| p.position))
                    .fold((s.center.position, s.center.position), |(lo, hi), p| {
                        (lo.min(p), hi.max(p))
                    });
                if lo.cmple(max).all() && min.cmple(hi).all() {
                    *slot = None;
                    removed += 1;
                }
            }
        }
        if removed > 0 {
            self.invalidated += removed as u64;
            self.changed();
        }
        Ok(removed)
    }
    /// Shift render coordinates alongside the host's origin rebasing. The host
    /// must keep the support IDs and authoritative query consistent.
    pub fn rebase(&mut self, delta: Vec3) -> Result<(), &'static str> {
        if !delta.is_finite()
            || self.slots.iter().flatten().any(|s| {
                !(s.center.position + delta).is_finite()
                    || s.vertices.iter().any(|v| {
                        !(v.position + delta).is_finite()
                            || !(v.support.position + delta).is_finite()
                    })
                    || s.probes.iter().any(|c| !(c.position + delta).is_finite())
            })
        {
            return Err("invalid origin shift");
        }
        for s in self.slots.iter_mut().flatten() {
            s.center.position += delta;
            for v in &mut s.vertices {
                v.position += delta;
                v.support.position += delta;
            }
            for p in &mut s.probes {
                p.position += delta;
            }
        }
        self.changed();
        Ok(())
    }
    pub fn stats(&self) -> PoolStats {
        let mut s = PoolStats {
            capacity: self.slots.len(),
            accepted: self.accepted,
            rejected: self.rejected,
            overwritten: self.overwritten,
            invalidated: self.invalidated,
            retained_bytes: self.slots.capacity() * std::mem::size_of::<Option<Stamp>>(),
            ..default()
        };
        for slot in self.slots.iter().flatten() {
            s.active += 1;
            s.vertices += slot.vertices.len();
            s.triangles += slot.indices.len() / 3;
            s.retained_bytes += slot.vertices.capacity() * std::mem::size_of::<Vertex>()
                + slot.indices.capacity() * std::mem::size_of::<u32>()
                + slot.probes.capacity() * std::mem::size_of::<Contact>();
        }
        s
    }
    pub fn centers(&self) -> impl Iterator<Item = (u64, Contact)> + '_ {
        (0..self.slots.len())
            .filter_map(|i| self.slots[(self.next + i) % self.slots.len()].as_ref())
            .map(|s| (s.serial, s.center))
    }
    /// Oldest -> newest index order; use alpha blending, no shadow casting or
    /// depth writing. Crossing tracks blend, rather than coplanar opaque z-fight.
    pub fn mesh(&self) -> Mesh {
        let stats = self.stats();
        let mut pos = Vec::with_capacity(stats.vertices);
        let mut nrm = Vec::with_capacity(stats.vertices);
        let mut col = Vec::with_capacity(stats.vertices);
        let mut idx = Vec::with_capacity(stats.triangles * 3);
        for i in 0..self.slots.len() {
            let Some(s) = &self.slots[(self.next + i) % self.slots.len()] else {
                continue;
            };
            let base = pos.len() as u32;
            for v in &s.vertices {
                pos.push(v.position.to_array());
                nrm.push(v.shading_normal.to_array());
                col.push(v.color);
            }
            idx.extend(s.indices.iter().map(|j| base + j));
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
    }
}
pub fn material() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.96,
        reflectance: 0.10,
        alpha_mode: AlphaMode::Blend,
        ..default()
    }
}

/// One cursor for each continuously grounded rolling wheel (or sliding foot).
/// For a true footfall animation, use direct `stamp` on measured touchdown, with
/// one cursor over the body path if the host drives gait by travelled distance.
/// No advance on idle/time alone. Lift/teleport/external discontinuity resets
/// interpolation. A normal change > 60 degrees also breaks the segment.
#[derive(Debug)]
pub struct TrackCursor {
    spacing: f32,
    max_segment: f32,
    last: Option<Contact>,
    carry: f32,
}
impl TrackCursor {
    pub fn new(spacing: f32, max_segment: f32) -> Result<Self, &'static str> {
        if !spacing.is_finite()
            || !max_segment.is_finite()
            || !(0.025..=10.).contains(&spacing)
            || max_segment < spacing
            || max_segment / spacing > 64.
        {
            return Err("invalid track spacing/segment limit");
        }
        Ok(Self {
            spacing,
            max_segment,
            last: None,
            carry: 0.,
        })
    }
    pub fn reset(&mut self) {
        self.last = None;
        self.carry = 0.;
    }
    pub fn rebase(&mut self, delta: Vec3) -> Result<(), &'static str> {
        if !delta.is_finite() || self.last.is_some_and(|c| !(c.position + delta).is_finite()) {
            return Err("invalid origin shift");
        }
        if let Some(c) = self.last.as_mut() {
            c.position += delta;
        }
        Ok(())
    }
    /// `continuous` must confirm actual ground contact over the full interval;
    /// false across flight, gaps, resets or teleports, even when both endpoint
    /// contacts happen to be snow. Interpolation never attempts to infer physics.
    /// Returns number of accepted marks. Stamp orientation uses interpolated
    /// path tangent; first contact takes the supplied heading.
    pub fn advance(
        &mut self,
        contact: Option<Contact>,
        heading: Vec3,
        continuous: bool,
        style: MarkStyle,
        pool: &mut TrackPool,
        project: &mut impl FnMut(Vec3, Vec3) -> Option<Contact>,
    ) -> usize {
        if !heading.is_finite() || !style.valid() {
            self.reset();
            return 0;
        }
        let Some(c) = contact.and_then(Contact::unit) else {
            self.reset();
            return 0;
        };
        let last = self.last;
        self.last = Some(c);
        let Some(a) = last.filter(|a| {
            continuous
                && a.normal.dot(c.normal) > 0.5
                && a.position.distance(c.position) <= self.max_segment
        }) else {
            self.carry = 0.;
            return pool.stamp(c, heading, style, project) as usize;
        };
        let travel = c.position - a.position;
        let distance = travel.length();
        if distance < 1e-6 {
            return 0;
        }
        let mut count = 0;
        let mut offset = self.spacing - self.carry;
        while offset <= distance + 1e-6 {
            let f = (offset / distance).clamp(0., 1.);
            let p = a.position.lerp(c.position, f);
            let n = a.normal.lerp(c.normal, f).normalize();
            if let Some(s) = checked_support(p, n, style.projection_tolerance, project) {
                // Prefer physical steering/heading (e.g. a skid) supplied by
                // host. Fallback to path tangent if the heading degenerates.
                let h = if (heading - n * n.dot(heading)).length_squared() > 1e-6 {
                    heading
                } else {
                    travel
                };
                count += pool.stamp(s, h, style, project) as usize;
            } else {
                pool.rejected += 1;
            }
            offset += self.spacing;
        }
        self.carry = (self.carry + distance).rem_euclid(self.spacing);
        if self.carry > self.spacing - 1e-6 {
            self.carry = 0.;
        }
        count
    }
}

fn checked_support(
    p: Vec3,
    n: Vec3,
    tolerance: f32,
    project: &mut impl FnMut(Vec3, Vec3) -> Option<Contact>,
) -> Option<Contact> {
    let c = project(p, n)?.unit()?;
    (c.position.distance(p) <= tolerance && c.normal.dot(n) > 0.5).then_some(c)
}
struct Painter<'a, P> {
    origin: Contact,
    forward: Vec3,
    right: Vec3,
    style: MarkStyle,
    project: &'a mut P,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    probes: Vec<Contact>,
}
impl<P: FnMut(Vec3, Vec3) -> Option<Contact>> Painter<'_, P> {
    fn at(&mut self, p: Vec2, pigment: [f32; 4], layer: f32) -> Option<u32> {
        let guess = self.origin.position
            + self.right * p.x * self.style.width
            + self.forward * p.y * self.style.length;
        let c = checked_support(
            guess,
            self.origin.normal,
            self.style.projection_tolerance,
            self.project,
        )?;
        if self.vertices.len() >= MAX_VERTICES {
            return None;
        }
        let idx = self.vertices.len() as u32;
        self.vertices.push(Vertex {
            support: c,
            position: c.position + c.normal * (self.style.lift + layer),
            shading_normal: c.normal,
            color: pigment,
        });
        Some(idx)
    }
    fn tri(&mut self, a: u32, b: u32, c: u32) -> Option<()> {
        if self.indices.len() + 3 > MAX_INDICES {
            return None;
        }
        // Test internal triangle coverage as well as boundary vertices. The
        // retained per-vertex support and external invalidation own lifetime.
        let pa = self.vertices[a as usize].support.position;
        let pb = self.vertices[b as usize].support.position;
        let pc = self.vertices[c as usize].support.position;
        for p in [
            (pa + pb + pc) / 3.,
            (pa + pb) * 0.5,
            (pb + pc) * 0.5,
            (pc + pa) * 0.5,
        ] {
            self.probes.push(checked_support(
                p,
                self.origin.normal,
                self.style.projection_tolerance,
                self.project,
            )?);
        }
        self.indices.extend([a, b, c]);
        Some(())
    }
    fn ink(&self, light: f32, alpha: f32) -> [f32; 4] {
        let t = self.style.tint;
        [t[0] * light, t[1] * light, t[2] * light, alpha]
    }
    /// Authored silhouette, feathered rim and compressed center. Rings share
    /// topology; no opaque stacked surfaces. Layer lift is identical; alpha
    /// blending (no depth writes) prevents crossing-track z-fighting.
    fn shape(
        &mut self,
        outline: &[Vec2],
        center: Vec2,
        feather: f32,
        pigment: [f32; 4],
        rim: [f32; 4],
        layer: f32,
    ) -> Option<()> {
        let n = outline.len();
        let mut outer = Vec::with_capacity(n);
        let mut inner = Vec::with_capacity(n);
        let clear = [rim[0], rim[1], rim[2], 0.];
        for &p in outline {
            outer.push(self.at(center + (p - center) * feather, clear, layer)?);
        }
        for &p in outline {
            let vertex = self.at(p, rim, layer)?;
            // Concave compressed lip: shade normals gently point toward the
            // sole center; actual contact normal/position stay authoritative.
            let radial = (self.right * (p.x - center.x) * self.style.width
                + self.forward * (p.y - center.y) * self.style.length)
                .normalize_or_zero();
            let v = &mut self.vertices[vertex as usize];
            let tangent =
                (radial - v.support.normal * radial.dot(v.support.normal)).normalize_or_zero();
            v.shading_normal = (v.support.normal - tangent * 0.32).normalize();
            inner.push(vertex);
        }
        let c = self.at(center, pigment, layer)?;
        for i in 0..n {
            let j = (i + 1) % n;
            self.tri(outer[i], outer[j], inner[j])?;
            self.tri(outer[i], inner[j], inner[i])?;
            self.tri(inner[i], inner[j], c)?;
        }
        Some(())
    }
    fn polygon(
        &mut self,
        shape: &[(f32, f32)],
        center: Vec2,
        feather: f32,
        core: [f32; 4],
        rim: [f32; 4],
        layer: f32,
    ) -> Option<()> {
        let points: Vec<_> = shape.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
        self.shape(&points, center, feather, core, rim, layer)
    }
    fn boot(&mut self) -> Option<()> {
        // Toe, narrowed instep and round heel, with handed toe offset. All
        // loops are counter-clockwise in right/forward tangent coordinates.
        let side = if self.style.pattern == Pattern::BootLeft {
            -1.
        } else {
            1.
        };
        let outline = [
            (-0.30, -0.46),
            (0.23, -0.46),
            (0.39, -0.34),
            (0.36, -0.17),
            (0.29, -0.06),
            (0.42, 0.12),
            (0.45, 0.32),
            (0.31, 0.44),
            (0.07, 0.49),
            (-0.28, 0.45),
            (-0.43, 0.32),
            (-0.43, 0.12),
            (-0.31, -0.06),
            (-0.40, -0.22),
            (-0.41, -0.35),
        ];
        let pts: Vec<_> = outline
            .iter()
            .map(|&(x, y)| Vec2::new(x + side * 0.07 * (y + 0.5), y))
            .collect();
        self.shape(
            &pts,
            Vec2::ZERO,
            1.10,
            self.ink(1.17, 0.46),
            self.ink(1.13, 0.37),
            0.,
        )?;
        // Four recognizable separated toe lugs and two heel blocks. Darker
        // compressed snow, not a solid branded shoe sticker.
        for (x, y, w, h, ang) in [
            (-0.15, 0.32, 0.18, 0.065, -0.23),
            (0.15, 0.31, 0.18, 0.065, 0.23),
            (-0.15, 0.12, 0.18, 0.055, -0.22),
            (0.15, 0.12, 0.18, 0.055, 0.22),
            (0., -0.31, 0.26, 0.075, 0.),
            (0., -0.17, 0.23, 0.045, 0.),
        ] {
            let center = Vec2::new(x + side * 0.07 * (y + 0.5), y);
            self.lug(
                center,
                w,
                h,
                ang,
                self.ink(0.75, 0.70),
                self.ink(0.92, 0.50),
            )?;
        }
        Some(())
    }
    fn lug(
        &mut self,
        center: Vec2,
        w: f32,
        h: f32,
        slant: f32,
        core: [f32; 4],
        rim: [f32; 4],
    ) -> Option<()> {
        let outline = [
            (-w + 0.03, -h),
            (w - 0.03, -h),
            (w, -h + 0.018),
            (w, h - 0.018),
            (w - 0.03, h),
            (-w + 0.03, h),
            (-w, h - 0.018),
            (-w, -h + 0.018),
        ];
        let pts: Vec<_> = outline
            .iter()
            .map(|&(x, y)| center + Vec2::new(x, y + x * slant))
            .collect();
        self.shape(&pts, center, 1.13, core, rim, 0.)
    }
    fn tire(&mut self) -> Option<()> {
        // Rounded shoulder compression, center channel, staggered herringbone
        // lugs. The narrower transparent gaps reveal real snow underneath.
        self.polygon(
            &[
                (-0.38, -0.50),
                (0.38, -0.50),
                (0.47, -0.37),
                (0.47, 0.37),
                (0.38, 0.50),
                (-0.38, 0.50),
                (-0.47, 0.37),
                (-0.47, -0.37),
            ],
            Vec2::ZERO,
            1.08,
            self.ink(1.25, 0.34),
            self.ink(1.25, 0.26),
            0.,
        )?;
        for (x, y, slant) in [
            (-0.24, -0.24, 0.60),
            (0.24, -0.19, -0.60),
            (-0.24, 0.19, 0.60),
            (0.24, 0.24, -0.60),
        ] {
            self.lug(
                Vec2::new(x, y),
                0.16,
                0.075,
                slant,
                self.ink(0.80, 0.68),
                self.ink(0.98, 0.46),
            )?;
        }
        Some(())
    }
}
fn make_stamp(
    c: Contact,
    heading: Vec3,
    style: MarkStyle,
    project: &mut impl FnMut(Vec3, Vec3) -> Option<Contact>,
) -> Option<Stamp> {
    if !style.valid() || !heading.is_finite() {
        return None;
    }
    let c = c.unit()?;
    let c = checked_support(c.position, c.normal, style.projection_tolerance, project)?;
    let f = (heading - c.normal * heading.dot(c.normal)).try_normalize()?;
    let right = f.cross(c.normal).try_normalize()?;
    let mut p = Painter {
        origin: c,
        forward: f,
        right,
        style,
        project,
        vertices: Vec::with_capacity(150),
        indices: Vec::with_capacity(MAX_INDICES),
        probes: Vec::with_capacity(MAX_INDICES / 3 * 4),
    };
    match style.pattern {
        Pattern::BootLeft | Pattern::BootRight => p.boot()?,
        Pattern::Tire => p.tire()?,
    }
    p.vertices.shrink_to_fit();
    p.indices.shrink_to_fit();
    p.probes.shrink_to_fit();
    Some(Stamp {
        serial: 0,
        center: c,
        vertices: p.vertices,
        indices: p.indices,
        probes: p.probes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plane(p: Vec3, _: Vec3) -> Option<Contact> {
        Some(Contact {
            position: Vec3::new(p.x, 0., p.z),
            normal: Vec3::Y,
            surface: if p.x < 0. { 1 } else { 2 },
        })
    }
    fn hit(x: f32, z: f32) -> Contact {
        plane(Vec3::new(x, 0., z), Vec3::Y).unwrap()
    }
    #[test]
    fn spacing_independent_of_sample_step_and_idle() {
        let simulate = |step: f32| {
            let mut cursor = TrackCursor::new(0.25, 2.).unwrap();
            let mut pool = TrackPool::new(80).unwrap();
            for i in 0..=(4. / step).round() as usize {
                cursor.advance(
                    Some(hit(0., i as f32 * step)),
                    Vec3::Z,
                    true,
                    MarkStyle::tire(0.3),
                    &mut pool,
                    &mut plane,
                );
            }
            for _ in 0..200 {
                cursor.advance(
                    Some(hit(0., 4.)),
                    Vec3::Z,
                    true,
                    MarkStyle::tire(0.3),
                    &mut pool,
                    &mut plane,
                );
            }
            pool.centers()
                .map(|(_, c)| c.position.z)
                .collect::<Vec<_>>()
        };
        let a = simulate(0.05);
        let b = simulate(0.2);
        assert_eq!(a.len(), 17);
        assert_eq!(a.len(), b.len());
        assert!(
            a.iter()
                .zip(b)
                .enumerate()
                .all(|(i, (a, b))| (a - b).abs() < 2e-5 && (*a - i as f32 * 0.25).abs() < 2e-5)
        );
    }
    #[test]
    fn air_gap_discontinuity_and_bad_input() {
        let mut pool = TrackPool::new(32).unwrap();
        let mut c = TrackCursor::new(0.25, 2.).unwrap();
        let mut gap = |p: Vec3, n: Vec3| {
            if (0.25..0.75).contains(&p.z) {
                None
            } else {
                plane(p, n)
            }
        };
        let s = MarkStyle::tire(0.3);
        assert_eq!(
            c.advance(Some(hit(0., 0.)), Vec3::Z, true, s, &mut pool, &mut gap),
            1
        );
        assert_eq!(c.advance(None, Vec3::Z, true, s, &mut pool, &mut gap), 0);
        assert_eq!(
            c.advance(Some(hit(0., 1.)), Vec3::Z, false, s, &mut pool, &mut gap),
            1
        );
        assert_eq!(
            c.advance(Some(hit(0., 6.)), Vec3::Z, true, s, &mut pool, &mut gap),
            1
        );
        assert_eq!(pool.stats().active, 3);
        assert_eq!(
            c.advance(Some(hit(0., 6.3)), Vec3::NAN, true, s, &mut pool, &mut gap),
            0
        );
        assert!(!pool.stamp(hit(0., 0.6), Vec3::Z, s, &mut gap));
        assert!(!pool.stamp(hit(0., 0.22), Vec3::Z, s, &mut gap)); // edge over hole
        assert!(!pool.stamp(hit(0., 0.), Vec3::Y, s, &mut gap));
        assert!(!pool.stamp(
            Contact {
                position: Vec3::NAN,
                ..hit(0., 0.)
            },
            Vec3::Z,
            s,
            &mut gap
        ));
    }
    #[test]
    fn ring_and_invalidation_are_bounded_and_cover_seams() {
        let mut pool = TrackPool::new(4).unwrap();
        for i in 0..100 {
            assert!(pool.stamp(
                hit(1., i as f32),
                Vec3::Z,
                MarkStyle::boot(true),
                &mut plane
            ));
        }
        assert_eq!(pool.stats().active, 4);
        assert_eq!(pool.stats().overwritten, 96);
        assert_eq!(
            pool.centers()
                .map(|(_, c)| c.position.z)
                .collect::<Vec<_>>(),
            [96., 97., 98., 99.]
        );
        assert!(pool.stamp(hit(-0.02, 0.), Vec3::Z, MarkStyle::boot(false), &mut plane));
        assert_eq!(pool.invalidate_surface(1), 1);
        assert_eq!(pool.stats().active, 3);
        assert_eq!(pool.retain(|c| c.position.z < 98.5), 1);
        assert_eq!(pool.stats().active, 2);
        assert!(pool.stats().vertices <= pool.stats().capacity * MAX_VERTICES);
        assert!(pool.stats().triangles * 3 <= pool.stats().capacity * MAX_INDICES);
        let before = pool.centers().next().unwrap().1.position;
        pool.rebase(Vec3::new(4., -2., 1.)).unwrap();
        assert_eq!(
            pool.centers().next().unwrap().1.position,
            before + Vec3::new(4., -2., 1.)
        );
        assert!(pool.rebase(Vec3::NAN).is_err());
    }
    #[test]
    fn radial_tangent_and_invalid_support() {
        let r = 30.;
        let mut sphere = |p: Vec3, _: Vec3| {
            let n = p.try_normalize()?;
            Some(Contact {
                position: n * r,
                normal: n,
                surface: 7,
            })
        };
        let c = sphere(Vec3::X * r, Vec3::X).unwrap();
        let mut pool = TrackPool::new(8).unwrap();
        assert!(pool.stamp(c, Vec3::Y, MarkStyle::boot(false), &mut sphere));
        assert!(pool.stamp(c, Vec3::Z, MarkStyle::tire(0.28), &mut sphere));
        for v in pool.slots.iter().flatten().flat_map(|s| &s.vertices) {
            assert!((v.position.length() - r - 0.009).abs() < 1e-4);
            assert!((v.support.normal.length() - 1.).abs() < 1e-5);
        }
        assert!(
            !pool.stamp(c, Vec3::Y, MarkStyle::boot(false), &mut |p, n| Some(
                Contact {
                    position: p + n,
                    normal: n,
                    surface: 8
                }
            ))
        );
        let rev = pool.revision();
        assert_eq!(pool.invalidate_surface(42), 0);
        assert_eq!(pool.revision(), rev);
        assert_eq!(pool.invalidate_surface(7), 2);
    }
    #[test]
    fn retain_queries_interior_not_only_outline() {
        let mut p = TrackPool::new(2).unwrap();
        assert!(p.stamp(hit(0., 0.), Vec3::Z, MarkStyle::boot(true), &mut plane));
        let probe = p.slots.iter().flatten().next().unwrap().probes[0].position;
        assert_eq!(p.retain(|c| c.position.distance(probe) > 1e-5), 1);
    }
    #[test]
    fn tiny_melt_volume_intersects_whole_footprint() {
        let mut p = TrackPool::new(4).unwrap();
        assert!(p.stamp(hit(0., 0.), Vec3::Z, MarkStyle::boot(true), &mut plane));
        assert!(p.stamp(hit(1., 0.), Vec3::Z, MarkStyle::boot(true), &mut plane));
        let lo = Vec3::new(0.01, -0.002, 0.013);
        assert_eq!(p.invalidate_aabb(lo, lo + Vec3::splat(0.004)), Ok(1));
        assert_eq!(p.stats().active, 1);
        assert!(p.invalidate_aabb(Vec3::ONE, Vec3::ZERO).is_err());
    }
}
