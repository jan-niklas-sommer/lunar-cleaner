//! E98: deterministic, camera-independent queries of the radial terrain
//! surface. The solid region is all radii at or below the current outer
//! radius for a direction. A cliff between neighboring columns is a wall,
//! even if the ray never crosses either column's horizontal top.
//!
//! The surface provider owns sampling resolution and conservative global
//! bounds. No render mesh, screen LOD, camera, or GPU state is involved.
use super::{grid::PlanetGrid, ice::IceWorld, patch::CELL_M, volume_round::VolumeRound};
use crate::balancing::strata::{DEPTH_UNITS_PER_M, quantize_depth_mm};
use bevy::math::DVec3;

/// Fixed numerical/work limits, not game-tuning values.
const MAX_QUERY_SAMPLES: usize = 65_536;
const MAX_REFINE: usize = 48;
const RADIAL_EPSILON_M: f64 = 1e-7;
const FOOT_SAMPLES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadialBounds {
    pub min_m: f64,
    pub max_m: f64,
}
impl RadialBounds {
    fn valid(self) -> bool {
        self.min_m.is_finite()
            && self.max_m.is_finite()
            && self.min_m > 0.0
            && self.max_m >= self.min_m
            && self.max_m.powi(2).is_finite()
    }
    fn tolerance(self) -> f64 {
        // Scale machine epsilon at large planet radii, but retain sub-mm
        // contact precision on the actual kilometer-scale game planets.
        RADIAL_EPSILON_M + self.max_m * 16.0 * f64::EPSILON
    }
    fn uniform(self) -> bool {
        self.min_m == self.max_m
    }
}

/// A snapshot of authoritative generated/changed columns, not visible mesh
/// vertices. The same provider should be used by host physics and guest aim
/// after applying the latest host deltas. A missing/bad sample is an error,
/// never silently replaced by the reference sphere.
pub trait RadialSurface {
    fn reference_radius_m(&self) -> f64;
    fn radial_bounds(&self) -> RadialBounds;
    /// Maximum spacing along the *reference surface*, chosen from the
    /// authoritative finest gameplay cell resolution (e.g. half a cell).
    /// It must not be derived from camera/render LOD. Exact sphere adapters
    /// bypass sampling. For other providers, ray/foot collision is resolved
    /// to this spacing; arbitrary grazing sub-step corner contacts would
    /// require the provider's exact cell-boundary traversal.
    fn sample_step_m(&self) -> f64;
    /// Current outer radius, including exposed bed when fully thawed.
    fn outer_radius_m(&self, direction: DVec3) -> Option<f64>;
    /// A reconstruction may have small subcell seams; ordinary providers
    /// keep the exact preexisting authored step limit.
    fn step_assist_m(&self, _class_step_m: f64) -> f64 {
        0.
    }
}

/// Uniform sphere: exact analytic intersections for the unchanged old mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SphereSurface {
    pub radius_m: f64,
}
impl SphereSurface {
    pub const fn new(radius_m: f64) -> Self {
        Self { radius_m }
    }
}
impl RadialSurface for SphereSurface {
    fn reference_radius_m(&self) -> f64 {
        self.radius_m
    }
    fn radial_bounds(&self) -> RadialBounds {
        RadialBounds {
            min_m: self.radius_m,
            max_m: self.radius_m,
        }
    }
    fn sample_step_m(&self) -> f64 {
        self.radius_m // not used for the analytic uniform case
    }
    fn outer_radius_m(&self, _: DVec3) -> Option<f64> {
        Some(self.radius_m)
    }
}

/// Adapter shared by authoritative walking, tool aiming, projectiles and
/// replicated guest presentation. Only validated frozen profiles are installed
/// in IceWorld. Bounds include both starter bed and natural bed, plus the
/// exact quantized maximum column thickness.
pub struct DepthSurface<'a> {
    grid: &'a PlanetGrid,
    volume: &'a VolumeRound,
    bounds: RadialBounds,
    smooth: bool,
    edit_shoulder: bool,
}
impl<'a> DepthSurface<'a> {
    pub fn new(grid: &'a PlanetGrid, volume: &'a VolumeRound) -> Self {
        let mut s = Self::with_smoothing(grid, volume, super::smooth_surface::enabled());
        s.edit_shoulder = s.smooth && super::smooth_edit::enabled();
        s
    }
    /// Explicit R9 policy for the real shared query regression, never global
    /// environment mutation. Existing with_smoothing remains exactly R8.
    pub(crate) fn with_edit_shoulder(grid: &'a PlanetGrid, volume: &'a VolumeRound) -> Self {
        let mut s = Self::with_smoothing(grid, volume, true);
        s.edit_shoulder = true;
        s
    }
    /// Explicit pure test/review policy, independent of process environment.
    pub fn with_smoothing(grid: &'a PlanetGrid, volume: &'a VolumeRound, smooth: bool) -> Self {
        let r = grid.radius();
        let starter_bed =
            -(volume.profile.starter_total_mm() as f64) / f64::from(DEPTH_UNITS_PER_M);
        let max_depth = f64::from(
            quantize_depth_mm(volume.profile.strata.verteilung.max_saeule_m)
                .expect("validated volume column limit"),
        ) / f64::from(DEPTH_UNITS_PER_M);
        let relief = &volume.profile.strata.relief;
        Self {
            grid,
            volume,
            smooth,
            edit_shoulder: false,
            bounds: RadialBounds {
                min_m: r + relief.hoehe_min_m.min(starter_bed),
                max_m: r + relief.hoehe_max_m.max(starter_bed) + max_depth,
            },
        }
    }
}
impl RadialSurface for DepthSurface<'_> {
    fn reference_radius_m(&self) -> f64 {
        self.grid.radius()
    }
    fn radial_bounds(&self) -> RadialBounds {
        self.bounds
    }
    fn sample_step_m(&self) -> f64 {
        // Slightly below half the finest projected gameplay cell width to
        // allow for local Lambert chart distortion. Never the visible LOD.
        // Fan triangles subdivide the original cell. Tighter bound is
        // preview-only; legacy rays retain their exact prior sampling step.
        if self.smooth {
            CELL_M * 0.24
        } else {
            CELL_M * 0.49
        }
    }
    fn step_assist_m(&self, class_step_m: f64) -> f64 {
        if self.smooth {
            super::smooth_surface::step_assist_m(class_step_m)
        } else {
            0.
        }
    }
    fn outer_radius_m(&self, direction: DVec3) -> Option<f64> {
        if self.smooth {
            super::smooth_surface::reconstruct_with_edit(
                self.grid,
                self.volume,
                direction,
                self.edit_shoulder,
            )
            .map(|p| p.outer_radius_m)
        } else {
            self.volume.outer_radius(self.grid, direction)
        }
    }
}

/// Actual column top for static placements/markers. If a volume sample
/// fails, do not pretend an unmodified legacy sphere exists there.
pub fn outer_radius_world(
    grid: &PlanetGrid,
    ice: Option<&IceWorld>,
    direction: DVec3,
) -> Option<f64> {
    let dir = unit(direction, QueryError::InvalidSample).ok()?;
    match ice.and_then(IceWorld::volume) {
        Some(volume) => {
            let surface = DepthSurface::new(grid, volume);
            checked_radius(&surface, SurfaceContext::of(&surface).ok()?, dir).ok()
        }
        None => Some(grid.radius()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryError {
    InvalidBounds,
    InvalidRay,
    InvalidSample,
    InvalidSupport,
    SampleBudgetExceeded,
}
impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidBounds => "Ungültige radiale Oberflächengrenzen oder Abtastweite",
            Self::InvalidRay => "Ungültiger Zielstrahl oder Abschnitt",
            Self::InvalidSample => "Fehlende oder ungültige autoritative Oberflächenprobe",
            Self::InvalidSupport => "Ungültiger Schritt oder Bodenkontakt",
            Self::SampleBudgetExceeded => "Oberflächenabfrage überschreitet das feste Probebudget",
        })
    }
}
impl std::error::Error for QueryError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactKind {
    Surface,
    /// The ray entered a discontinuity between a deeper and higher column.
    Wall,
    /// Initial point is already below the actual terrain surface; no flight
    /// through solid ice. Caller decides whether to repair an invalid spawn.
    StartsInside,
}

/// Point lies on the actual finite ray, not projected back onto the legacy
/// sphere or onto the top of a higher neighboring column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceHit {
    pub point: DVec3,
    pub direction: DVec3,
    pub distance_m: f64,
    pub outer_radius_m: f64,
    pub kind: ContactKind,
}
#[derive(Clone, Copy)]
struct SurfaceContext {
    bounds: RadialBounds,
    reference_m: f64,
    step_m: f64,
}
impl SurfaceContext {
    fn of(surface: &(impl RadialSurface + ?Sized)) -> Result<Self, QueryError> {
        let bounds = surface.radial_bounds();
        let reference_m = surface.reference_radius_m();
        let step_m = surface.sample_step_m();
        if !bounds.valid()
            || !reference_m.is_finite()
            || reference_m <= 0.0
            || (!bounds.uniform() && (!step_m.is_finite() || step_m <= 0.0))
        {
            return Err(QueryError::InvalidBounds);
        }
        Ok(Self {
            bounds,
            reference_m,
            step_m,
        })
    }
}

fn unit(direction: DVec3, error: QueryError) -> Result<DVec3, QueryError> {
    if !direction.is_finite() {
        return Err(error);
    }
    let normalized = direction.try_normalize().ok_or(error)?;
    normalized.is_finite().then_some(normalized).ok_or(error)
}

fn checked_radius(
    surface: &(impl RadialSurface + ?Sized),
    context: SurfaceContext,
    direction: DVec3,
) -> Result<f64, QueryError> {
    let radius = surface
        .outer_radius_m(direction)
        .ok_or(QueryError::InvalidSample)?;
    let eps = context.bounds.tolerance();
    if !radius.is_finite()
        || radius <= 0.0
        || radius < context.bounds.min_m - eps
        || radius > context.bounds.max_m + eps
    {
        return Err(QueryError::InvalidSample);
    }
    Ok(radius)
}

/// Numerically stable two intersections of an infinite line and a sphere.
/// Uses the perpendicular distance to avoid cancellation of the
/// discriminant, then the stable quadratic root for a near-surface ray.
fn sphere_interval(
    origin: DVec3,
    axis: DVec3,
    radius: f64,
) -> Result<Option<(f64, f64)>, QueryError> {
    let b = origin.dot(axis);
    let cross_sq = origin.cross(axis).length_squared();
    let radius_sq = radius * radius;
    let disc = radius_sq - cross_sq;
    if !b.is_finite() || !disc.is_finite() {
        return Err(QueryError::InvalidRay);
    }
    let eps = 32.0 * f64::EPSILON * radius_sq.max(cross_sq);
    if disc < -eps {
        return Ok(None);
    }
    let root = disc.max(0.0).sqrt();
    if root == 0.0 {
        return Ok(Some((-b, -b)));
    }
    let q = -b - root.copysign(b);
    // Difference of squares factored to preserve very small altitudes.
    let len = origin.length();
    let c = (len - radius) * (len + radius);
    let other = if q == 0.0 { -b + root } else { c / q };
    if !q.is_finite() || !other.is_finite() {
        return Err(QueryError::InvalidRay);
    }
    Ok(Some((q.min(other), q.max(other))))
}

#[derive(Clone, Copy)]
struct Sample {
    point: DVec3,
    direction: DVec3,
    point_radius: f64,
    outer_radius: f64,
}
impl Sample {
    fn gap(self) -> f64 {
        self.point_radius - self.outer_radius
    }
    fn hit(self, distance_m: f64, kind: ContactKind) -> SurfaceHit {
        SurfaceHit {
            point: self.point,
            direction: self.direction,
            distance_m,
            outer_radius_m: self.outer_radius,
            kind,
        }
    }
    fn contact(self, distance_m: f64, epsilon: f64) -> SurfaceHit {
        let kind = if self.gap() < -epsilon * 4.0 {
            ContactKind::Wall
        } else {
            ContactKind::Surface
        };
        self.hit(distance_m, kind)
    }
}
fn sample(
    surface: &(impl RadialSurface + ?Sized),
    context: SurfaceContext,
    point: DVec3,
) -> Result<Sample, QueryError> {
    let direction = unit(point, QueryError::InvalidRay)?;
    let point_radius = point.length();
    if !point_radius.is_finite() {
        return Err(QueryError::InvalidRay);
    }
    let outer_radius = checked_radius(surface, context, direction)?;
    Ok(Sample {
        point,
        direction,
        point_radius,
        outer_radius,
    })
}

fn sample_count(distance: f64, step: f64, probes_per_step: usize) -> Result<usize, QueryError> {
    let count = (distance / step).ceil().max(1.0);
    if !count.is_finite() || count > (MAX_QUERY_SAMPLES / probes_per_step) as f64 {
        return Err(QueryError::SampleBudgetExceeded);
    }
    Ok(count as usize)
}

/// Finite ray (length measured from origin). Broadphase uses an exact outer
/// sphere interval. Within it, scan in provider-fixed steps, then bisect the
/// *first* outside/inside bracket to numeric precision even for a vertical
/// discontinuity. Never create a hit from an unverified/missing sample.
/// A uniform sphere always uses exact analytic intersection, no stepping.
pub fn raycast(
    surface: &(impl RadialSurface + ?Sized),
    origin: DVec3,
    aim: DVec3,
    max_distance_m: f64,
) -> Result<Option<SurfaceHit>, QueryError> {
    let context = SurfaceContext::of(surface)?;
    let bounds = context.bounds;
    let epsilon = bounds.tolerance();
    let axis = unit(aim, QueryError::InvalidRay)?;
    if !origin.is_finite()
        || !origin.length_squared().is_finite()
        || origin.length_squared() <= 0.0
        || !max_distance_m.is_finite()
        || max_distance_m < 0.0
    {
        return Err(QueryError::InvalidRay);
    }

    // Only query actual terrain at origin if it could be inside the shell.
    if origin.length() <= bounds.max_m + epsilon {
        let initial = sample(surface, context, origin)?;
        if initial.gap() <= epsilon {
            let kind = if initial.gap() < -epsilon {
                ContactKind::StartsInside
            } else {
                ContactKind::Surface
            };
            return Ok(Some(initial.hit(0.0, kind)));
        }
    }
    let Some((near, far)) = sphere_interval(origin, axis, bounds.max_m)? else {
        return Ok(None);
    };
    let start = near.max(0.0);
    let mut end = far.min(max_distance_m);
    if end < start || end < 0.0 {
        return Ok(None);
    }
    // A hit on an exact sphere has no dependence on the adaptive sample step.
    if bounds.uniform() {
        let hit = sample(surface, context, origin + axis * start)?;
        return Ok(Some(hit.hit(start, ContactKind::Surface)));
    }

    // Once the ray reaches the *inner* sphere it must already have contacted
    // terrain. Ending the scan there avoids looking through the solid core.
    if let Some((inner, _)) = sphere_interval(origin, axis, bounds.min_m)?
        && inner >= start
    {
        end = end.min(inner);
    }
    let first = sample(surface, context, origin + axis * start)?;
    if first.gap() <= epsilon {
        return Ok(Some(first.contact(start, epsilon)));
    }
    if end <= start {
        return Ok(None);
    }

    // Angle swept per meter of ray is bounded by 1/r_min while in the
    // shell. Scale to reference-surface spacing when r_min < r_reference.
    let step = context.step_m * (bounds.min_m / context.reference_m).min(1.0);
    let count = sample_count(end - start, step, 1)?;
    let mut previous = start;
    for i in 1..=count {
        let t = if i == count {
            end
        } else {
            start + (end - start) * i as f64 / count as f64
        };
        let current = sample(surface, context, origin + axis * t)?;
        if current.gap() <= epsilon {
            let (mut lo, mut hi, mut inside) = (previous, t, current);
            for _ in 0..MAX_REFINE {
                if hi - lo <= epsilon {
                    break;
                }
                let mid = lo + (hi - lo) * 0.5;
                let candidate = sample(surface, context, origin + axis * mid)?;
                if candidate.gap() <= epsilon {
                    hi = mid;
                    inside = candidate;
                } else {
                    lo = mid;
                }
            }
            return Ok(Some(inside.contact(hi, epsilon)));
        }
        previous = t;
    }
    Ok(None)
}

/// Swept segment used for finite flight/rapid radial movements. An empty
/// path is no movement and cannot generate a hit event.
pub fn segment_cast(
    surface: &(impl RadialSurface + ?Sized),
    from: DVec3,
    to: DVec3,
) -> Result<Option<SurfaceHit>, QueryError> {
    let delta = to - from;
    let length = delta.length();
    if !from.is_finite() || !to.is_finite() || !length.is_finite() {
        return Err(QueryError::InvalidRay);
    }
    if length <= 0.0 {
        return Ok(None);
    }
    raycast(surface, from, delta / length, length)
}

/// Preserve the established old hand-tool sphere behavior for the
/// legacy-mode branch, including its outward/inside rejection semantics.
/// Existing caller supplies a normalized aim.
pub fn legacy_ray_ground(from: DVec3, aim: DVec3, radius_m: f64) -> Option<DVec3> {
    if !from.is_finite() || !aim.is_finite() || !radius_m.is_finite() || radius_m <= 0.0 {
        return None;
    }
    let b = from.dot(aim);
    let c = from.length_squared() - radius_m * radius_m;
    let disc = b * b - c;
    if b >= 0.0 || c <= 0.0 || disc < 0.0 || !disc.is_finite() {
        return None;
    }
    (from + aim * (-b - disc.sqrt())).try_normalize()
}

/// Terrain support over an approximate circular footprint (center and
/// eight fixed compass samples). It refuses to put the entire sole inside a
/// very narrow hole while the visible feet remain on intact surrounding ice.
/// A zero footprint queries just the exact center.
pub fn support_radius(
    surface: &(impl RadialSurface + ?Sized),
    direction: DVec3,
    footprint_m: f64,
) -> Result<f64, QueryError> {
    let context = SurfaceContext::of(surface)?;
    let direction = unit(direction, QueryError::InvalidSupport)?;
    support_at(surface, context, direction, footprint_m)
}

fn support_at(
    surface: &(impl RadialSurface + ?Sized),
    context: SurfaceContext,
    direction: DVec3,
    footprint_m: f64,
) -> Result<f64, QueryError> {
    if !footprint_m.is_finite()
        || footprint_m < 0.0
        || footprint_m / context.reference_m >= std::f64::consts::FRAC_PI_2
    {
        return Err(QueryError::InvalidSupport);
    }
    let mut support = checked_radius(surface, context, direction)?;
    if context.bounds.uniform() || footprint_m == 0.0 {
        return Ok(support);
    }
    let tangent = direction.any_orthonormal_vector();
    let sideways = direction.cross(tangent);
    let (sin, cos) = (footprint_m / context.reference_m).sin_cos();
    for i in 0..FOOT_SAMPLES {
        let (a, b) = (std::f64::consts::TAU * i as f64 / FOOT_SAMPLES as f64).sin_cos();
        let sample_dir = unit(
            direction * cos + (tangent * b + sideways * a) * sin,
            QueryError::InvalidSupport,
        )?;
        support = support.max(checked_radius(surface, context, sample_dir)?);
    }
    Ok(support)
}

/// Absolute radial support from solid terrain plus an *eligible* platform
/// selected by the HomeBase rules. No default floor at radius=reference:
/// excavated terrain can be below it. A None platform is truly absent.
pub fn combine_support(
    terrain_radius_m: f64,
    eligible_platform_radius_m: Option<f64>,
) -> Result<f64, QueryError> {
    if !terrain_radius_m.is_finite()
        || terrain_radius_m <= 0.0
        || eligible_platform_radius_m.is_some_and(|p| !p.is_finite() || p <= 0.0)
    {
        return Err(QueryError::InvalidSupport);
    }
    Ok(eligible_platform_radius_m.map_or(terrain_radius_m, |p| terrain_radius_m.max(p)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkSupport {
    /// Accepted direction (old direction when a wall blocks movement).
    pub direction: DVec3,
    pub floor_radius_m: f64,
    /// Absolute foot radius to use before radial jump integration.
    pub feet_radius_m: f64,
    pub grounded: bool,
    pub blocked: bool,
}

/// Resolve a horizontal proposed foot move before vertical integration.
/// Sample along the short great-circle path (not just at the endpoint).
/// Grounded players can step up within the configured maximum; a higher
/// wall blocks the move and an excavated/dropped floor starts a fall. The
/// total step height is measured from the initial foot radius, not granted
/// afresh for each sample of a single move. A stationary melted floor is
/// never snapped downward ("standing" becomes airborne).
pub fn walk_support(
    surface: &(impl RadialSurface + ?Sized),
    from_feet: DVec3,
    to_direction: DVec3,
    grounded: bool,
    max_step_up_m: f64,
    footprint_m: f64,
    max_snap_down_m: f64,
) -> Result<WalkSupport, QueryError> {
    let context = SurfaceContext::of(surface)?;
    let eps = context.bounds.tolerance();
    let start_dir = unit(from_feet, QueryError::InvalidSupport)?;
    let end_dir = unit(to_direction, QueryError::InvalidSupport)?;
    let initial_radius = from_feet.length();
    if !initial_radius.is_finite()
        || !max_step_up_m.is_finite()
        || max_step_up_m < 0.0
        || !max_snap_down_m.is_finite()
        || max_snap_down_m < 0.0
    {
        return Err(QueryError::InvalidSupport);
    }
    let old_footprint_floor = support_at(surface, context, start_dir, footprint_m)?;
    let old_center_floor = checked_radius(surface, context, start_dir)?;
    // An old valid crater-center pose may overlap the footprint at a rim
    // (e.g. after a rejoin). A high wall at its side is not permission to
    // teleport the player to the plateau. Keep the low center support and
    // allow retreat without increasing the existing overlap.
    let rim_overlap =
        old_footprint_floor > initial_radius + eps && old_center_floor <= initial_radius + eps;
    let old_floor = if rim_overlap {
        old_center_floor
    } else {
        old_footprint_floor
    };
    // Only actual penetration of the terrain center requires upward repair.
    let start_radius = initial_radius.max(old_floor);
    let initially_supported = grounded && initial_radius <= old_floor + eps;
    let can_step = initially_supported || initial_radius < old_floor - eps;
    let angle = start_dir
        .cross(end_dir)
        .length()
        .atan2(start_dir.dot(end_dir));
    let distance = angle * context.reference_m;
    if !distance.is_finite() {
        return Err(QueryError::InvalidSupport);
    }
    let moving = distance > eps;
    if !moving {
        return Ok(WalkSupport {
            direction: start_dir,
            floor_radius_m: old_floor,
            feet_radius_m: start_radius,
            grounded: start_radius <= old_floor + eps
                && (grounded || initial_radius < old_floor - eps),
            blocked: false,
        });
    }

    let max_rise = if can_step {
        max_step_up_m + surface.step_assist_m(max_step_up_m)
    } else {
        0.0
    };
    let count = if context.bounds.uniform() {
        1
    } else {
        sample_count(
            distance,
            context.step_m,
            if footprint_m == 0.0 {
                1
            } else {
                FOOT_SAMPLES + 1 + usize::from(rim_overlap)
            },
        )?
    };
    let heading = (end_dir - start_dir * start_dir.dot(end_dir))
        .try_normalize()
        .unwrap_or_else(|| start_dir.any_orthonormal_vector());
    let mut floor = old_floor;
    for i in 1..=count {
        let direction = if i == count {
            end_dir
        } else {
            let (sin, cos) = (angle * i as f64 / count as f64).sin_cos();
            unit(start_dir * cos + heading * sin, QueryError::InvalidSupport)?
        };
        let footprint_floor = support_at(surface, context, direction, footprint_m)?;
        floor = footprint_floor;
        if rim_overlap
            && footprint_floor <= old_footprint_floor + eps
            && footprint_floor > start_radius + max_rise + eps
        {
            let center_floor = checked_radius(surface, context, direction)?;
            if center_floor <= start_radius + max_rise + eps {
                // Still overlapping the old rim: allow retreat without granting elevation.
                floor = center_floor;
            }
        }
        if floor > start_radius + max_rise + eps {
            return Ok(WalkSupport {
                direction: start_dir,
                floor_radius_m: old_floor,
                feet_radius_m: start_radius,
                grounded: can_step && start_radius <= old_floor + eps,
                blocked: true,
            });
        }
    }

    // Snap only while walking on a small descendable terrain step; the
    // old absolute height persists if a walking player leaves an edge.
    let settle = can_step && floor >= start_radius - max_snap_down_m - eps;
    Ok(WalkSupport {
        direction: end_dir,
        floor_radius_m: floor,
        feet_radius_m: if settle { floor } else { start_radius },
        grounded: settle,
        blocked: false,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloorContact {
    pub feet_radius_m: f64,
    pub vertical_m_s: f64,
    pub grounded: bool,
    pub landed: bool,
}

/// Swept radial endpoint clamp for fast falling/jetpack descent. Use the
/// analytic jump integrator for gravity and impact speed; this pure helper
/// prevents stepping through the current terrain/platform floor and reports
/// whether the interval crossed it instead of already resting there.
pub fn resolve_floor(
    previous_radius_m: f64,
    proposed_radius_m: f64,
    floor_radius_m: f64,
    vertical_m_s: f64,
) -> Result<FloorContact, QueryError> {
    if !previous_radius_m.is_finite()
        || previous_radius_m <= 0.0
        || !proposed_radius_m.is_finite()
        || !floor_radius_m.is_finite()
        || floor_radius_m <= 0.0
        || !vertical_m_s.is_finite()
    {
        return Err(QueryError::InvalidSupport);
    }
    let eps = RADIAL_EPSILON_M + floor_radius_m * 16.0 * f64::EPSILON;
    if proposed_radius_m <= floor_radius_m + eps {
        Ok(FloorContact {
            feet_radius_m: floor_radius_m,
            vertical_m_s: 0.0,
            grounded: true,
            landed: previous_radius_m > floor_radius_m + eps
                && proposed_radius_m < previous_radius_m,
        })
    } else {
        Ok(FloorContact {
            feet_radius_m: proposed_radius_m,
            vertical_m_s,
            grounded: false,
            landed: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const R: f64 = 2000.0;
    fn direction(x_m: f64) -> DVec3 {
        let (s, c) = (x_m / R).sin_cos();
        DVec3::new(s, c, 0.0)
    }

    // An actual discontinuous radial column field. x < 0 is the crater
    // bottom, x >= 0 still has a tall column. Nothing depends on rendering.
    struct Cliff {
        depth: f64,
        step: f64,
    }
    impl RadialSurface for Cliff {
        fn reference_radius_m(&self) -> f64 {
            R
        }
        fn radial_bounds(&self) -> RadialBounds {
            RadialBounds {
                min_m: R - self.depth,
                max_m: R,
            }
        }
        fn sample_step_m(&self) -> f64 {
            self.step
        }
        fn outer_radius_m(&self, direction: DVec3) -> Option<f64> {
            Some(if direction.x < 0.0 { R - self.depth } else { R })
        }
    }

    #[test]
    fn exact_old_sphere_ray_at_nadir_tangent_and_finite_range() {
        let sphere = SphereSurface::new(R);
        let from = DVec3::Y * (R + 1.7);
        let down = -DVec3::Y;
        let hit = raycast(&sphere, from, down, 2.0).unwrap().unwrap();
        assert!((hit.distance_m - 1.7).abs() < 1e-9);
        assert!(hit.point.distance(DVec3::Y * R) < 1e-9);
        assert_eq!(hit.kind, ContactKind::Surface);
        assert_eq!(legacy_ray_ground(from, down, R), Some(DVec3::Y));
        assert!(raycast(&sphere, from, down, 1.6).unwrap().is_none());
        assert!(raycast(&sphere, from, DVec3::Y, 20.0).unwrap().is_none());
        let tangent = DVec3::new(1.0, -(from.y.powi(2) - R * R).sqrt() / R, 0.0).normalize();
        let hit = raycast(&sphere, from, tangent, 1_000.0).unwrap().unwrap();
        assert!((hit.point.length() - R).abs() < 1e-6);
    }

    #[test]
    fn first_cliff_contact_is_wall_not_projected_horizontal_top() {
        let terrain = Cliff {
            depth: 2.0,
            step: 0.0125,
        };
        let start = direction(-1.0) * (R - 1.0);
        let target = direction(1.0) * (R - 1.0);
        let hit = segment_cast(&terrain, start, target).unwrap().unwrap();
        assert_eq!(hit.kind, ContactKind::Wall);
        assert!(hit.point.x.abs() < 1e-5, "{hit:?}");
        assert!(hit.point.length() < R - 0.9);
        assert!((hit.outer_radius_m - R).abs() < 1e-9);
        assert!(hit.direction.x >= -1e-9);
        // Same start/ray with a truncated segment cannot hit the wall.
        let miss = segment_cast(&terrain, start, start.lerp(target, 0.4)).unwrap();
        assert!(miss.is_none());
        // Deterministic host and guest query of precisely the same columns.
        assert_eq!(Some(hit), segment_cast(&terrain, start, target).unwrap());
    }

    #[test]
    fn swept_downward_crossing_does_not_skip_excavated_floor() {
        let terrain = Cliff {
            depth: 2.0,
            step: 0.0125,
        };
        let dir = direction(-1.0);
        let hit = segment_cast(&terrain, dir * (R + 3.0), dir * (R - 7.0))
            .unwrap()
            .unwrap();
        assert_eq!(hit.kind, ContactKind::Surface);
        assert!((hit.point.length() - (R - 2.0)).abs() < 1e-6);
        let contact = resolve_floor(R + 3.0, R - 7.0, R - 2.0, -50.0).unwrap();
        assert!(contact.grounded && contact.landed);
        assert_eq!(contact.feet_radius_m, R - 2.0);
        assert_eq!(contact.vertical_m_s, 0.0);
        // A deck remains eligible even above an excavated floor. Its absence
        // does NOT magically reinstate the old reference radius.
        assert_eq!(combine_support(R - 2.0, Some(R + 2.8)).unwrap(), R + 2.8);
        assert_eq!(combine_support(R - 2.0, None).unwrap(), R - 2.0);
    }

    #[test]
    fn wall_blocks_walk_but_thin_start_crater_is_escapable() {
        let deep = Cliff {
            depth: 2.0,
            step: 0.0125,
        };
        let shallow = Cliff {
            depth: 0.06,
            step: 0.0125,
        };
        let dir = direction(-0.15);
        let target = direction(0.15);
        let blocked = walk_support(&deep, dir * (R - 2.0), target, true, 0.35, 0.0, 0.05).unwrap();
        assert!(blocked.blocked && blocked.grounded);
        assert!(blocked.direction.distance(dir) < 1e-9);
        let escaped =
            walk_support(&shallow, dir * (R - 0.06), target, true, 0.35, 0.0, 0.05).unwrap();
        assert!(!escaped.blocked && escaped.grounded);
        assert_eq!(escaped.feet_radius_m, R);
        // Moving down from a high edge into a deep crater preserves absolute
        // height on this tick, then the actual gravity integration starts.
        let fall = walk_support(&deep, target * R, dir, true, 0.35, 0.0, 0.05).unwrap();
        assert!(!fall.blocked && !fall.grounded);
        assert!((fall.feet_radius_m - R).abs() < 1e-9);
        assert_eq!(fall.floor_radius_m, R - 2.0);
    }

    #[test]
    fn e227_r4_step_assist_is_class_bounded_and_uses_actual_floor() {
        struct Assisted(Cliff);
        impl RadialSurface for Assisted {
            fn reference_radius_m(&self) -> f64 {
                self.0.reference_radius_m()
            }
            fn radial_bounds(&self) -> RadialBounds {
                self.0.radial_bounds()
            }
            fn sample_step_m(&self) -> f64 {
                self.0.sample_step_m()
            }
            fn outer_radius_m(&self, d: DVec3) -> Option<f64> {
                self.0.outer_radius_m(d)
            }
            fn step_assist_m(&self, m: f64) -> f64 {
                super::super::smooth_surface::step_assist_m(m)
            }
        }
        let step = 0.05;
        let assist = super::super::smooth_surface::step_assist_m(step);
        assert!(assist > 0. && assist <= 0.00625);
        let depth = step + assist * 0.5;
        let legacy = Cliff {
            depth,
            step: 0.0125,
        };
        let smoothed = Assisted(Cliff {
            depth,
            step: 0.0125,
        });
        let from = direction(-0.15) * (R - depth);
        let to = direction(0.15);
        assert!(
            walk_support(&legacy, from, to, true, step, 0., 0.02)
                .unwrap()
                .blocked
        );
        let actual = walk_support(&smoothed, from, to, true, step, 0., 0.02).unwrap();
        assert!(!actual.blocked && actual.grounded);
        assert_eq!(actual.feet_radius_m, R);
        assert_eq!(actual.floor_radius_m, R);
        assert!(
            walk_support(&smoothed, from, to, true, 0., 0., 0.02)
                .unwrap()
                .blocked,
            "class with no step cannot get assist"
        );
        let tall = Assisted(Cliff {
            depth: 2.,
            step: 0.0125,
        });
        assert!(
            walk_support(&tall, direction(-0.15) * (R - 2.), to, true, step, 0., 0.02)
                .unwrap()
                .blocked
        );
        println!(
            "E227-R4 class step {step:.4}m, assist {assist:.6}m; measured {depth:.6}m seam passed exact floor, 2m cliff remains blocked"
        );
    }

    #[test]
    fn stationary_melt_under_feet_starts_fall_not_snap() {
        let terrain = Cliff {
            depth: 2.0,
            step: 0.0125,
        };
        let dir = direction(-1.0);
        let fall = walk_support(&terrain, dir * R, dir, true, 0.35, 0.0, 0.35).unwrap();
        assert!(!fall.grounded && !fall.blocked);
        assert!((fall.feet_radius_m - R).abs() < 1e-9);
        assert_eq!(fall.floor_radius_m, R - 2.0);
        // A support footprint straddling a tiny edge can still stand on it.
        assert_eq!(support_radius(&terrain, direction(-0.1), 0.25).unwrap(), R);
    }

    #[test]
    fn valid_low_center_near_rim_never_becomes_high_platform() {
        let terrain = Cliff {
            depth: 2.0,
            step: 0.0125,
        };
        let dir = direction(-0.1);
        let low = dir * (R - 2.0);
        let still = walk_support(&terrain, low, dir, true, 0.35, 0.25, 0.05).unwrap();
        assert_eq!(still.floor_radius_m, R - 2.0);
        assert!((still.feet_radius_m - (R - 2.0)).abs() < 1e-9);
        let retreat = walk_support(&terrain, low, direction(-0.5), true, 0.35, 0.25, 0.05).unwrap();
        assert!(!retreat.blocked && retreat.grounded);
        assert_eq!(retreat.floor_radius_m, R - 2.0);
        let toward_wall =
            walk_support(&terrain, low, direction(0.1), true, 0.35, 0.25, 0.05).unwrap();
        assert!(toward_wall.blocked);
        assert!((toward_wall.feet_radius_m - (R - 2.0)).abs() < 1e-9);
    }

    #[test]
    fn narrower_wall_between_clear_endpoints_is_not_tunneled() {
        struct Ridge;
        impl RadialSurface for Ridge {
            fn reference_radius_m(&self) -> f64 {
                R
            }
            fn radial_bounds(&self) -> RadialBounds {
                RadialBounds {
                    min_m: R - 1.0,
                    max_m: R,
                }
            }
            fn sample_step_m(&self) -> f64 {
                0.0125
            }
            fn outer_radius_m(&self, direction: DVec3) -> Option<f64> {
                Some(if direction.x.abs() * R < 0.035 {
                    R
                } else {
                    R - 1.0
                })
            }
        }
        let terrain = Ridge;
        let start = direction(-0.12) * (R - 1.0);
        let start_ray = direction(-0.12) * (R - 0.7);
        let end_ray = direction(0.12) * (R - 0.7);
        assert_eq!(
            support_radius(&terrain, direction(0.12), 0.0).unwrap(),
            R - 1.0
        );
        assert_eq!(
            segment_cast(&terrain, start_ray, end_ray)
                .unwrap()
                .unwrap()
                .kind,
            ContactKind::Wall
        );
        assert!(
            walk_support(&terrain, start, direction(0.12), true, 0.3, 0.0, 0.05)
                .unwrap()
                .blocked
        );
    }

    #[test]
    fn invalid_inputs_and_sampling_budget_never_fabricate_hits() {
        let sphere = SphereSurface::new(R);
        let from = DVec3::Y * (R + 1.0);
        assert_eq!(
            raycast(&sphere, from, DVec3::ZERO, 4.0),
            Err(QueryError::InvalidRay)
        );
        assert_eq!(
            raycast(&sphere, from, -DVec3::Y, f64::NAN),
            Err(QueryError::InvalidRay)
        );
        assert_eq!(
            raycast(&SphereSurface::new(-1.0), from, -DVec3::Y, 4.0),
            Err(QueryError::InvalidBounds)
        );
        let cliff = Cliff {
            depth: 2.0,
            step: 1e-10,
        };
        assert_eq!(
            segment_cast(
                &cliff,
                direction(-1.0) * (R - 1.0),
                direction(1.0) * (R - 1.0)
            ),
            Err(QueryError::SampleBudgetExceeded)
        );
        let inside = raycast(&sphere, DVec3::Y * (R - 0.1), DVec3::Y, 2.0)
            .unwrap()
            .unwrap();
        assert_eq!(inside.kind, ContactKind::StartsInside);
        assert_eq!(inside.distance_m, 0.0);
        assert!(legacy_ray_ground(DVec3::Y * (R - 0.1), DVec3::Y, R).is_none());
    }
}
