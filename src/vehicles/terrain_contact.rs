//! E109: bounded, deterministic contact in the authoritative volume world.
//! Legacy surface-mode kinematics remain unchanged. The existing mover first
//! proposes its pose; this module accepts only the traversable part of it.
use crate::{
    balancing::strata::WorldProfile,
    planet::{grid::PlanetGrid, ice::IceWorld, volume_round::VolumeRound},
    vehicles::fleet::{Vehicle, VehicleKind},
};
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Actual model contact points, x=-left/+right, z=positive forward. Values
/// are frozen from balancing.toml with all other generation/equipment rules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactSpec {
    pub aufstand_m: Vec<[f64; 2]>,
    pub stufe_m: f64,
    pub neigung_grad: f64,
    pub unebenheit_m: f64,
    pub waten_m: f64,
    pub schwebend: bool,
    pub abstand_m: f64,
    /// Baseline model scale; wheels of upgraded robot visual scale with
    /// configurable width, vehicle wheelbase does not scale with burner width.
    pub modell_breite_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainContactSettings {
    pub absinken_m_pro_s: f64,
    pub umweg_m: f64,
    pub leitungsauflager_m: f64,
    pub fahrzeuge: BTreeMap<String, ContactSpec>,
    pub roboter: BTreeMap<String, ContactSpec>,
    pub fundamente: BTreeMap<String, ContactSpec>,
}

impl ContactSpec {
    fn validate(&self, key: &str) -> Result<(), String> {
        let values = [
            self.stufe_m,
            self.unebenheit_m,
            self.waten_m,
            self.abstand_m,
            self.modell_breite_m,
        ];
        if values.iter().any(|v| !v.is_finite() || *v < 0.0)
            || self.stufe_m <= 0.0
            || self.unebenheit_m <= 0.0
            || self.modell_breite_m <= 0.0
            || !self.neigung_grad.is_finite()
            || !(0.0..89.0).contains(&self.neigung_grad)
            || self.neigung_grad <= 0.0
        {
            return Err(format!(
                "{key}: ungültige Stufen-, Neigungs-, Aufstands- oder Wassergrenze"
            ));
        }
        if !(3..=16).contains(&self.aufstand_m.len())
            || self
                .aufstand_m
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || v.abs() > 100.0)
        {
            return Err(format!("{key}: 3–16 endliche Aufstandspunkte erforderlich"));
        }
        let [a, b] = point_spread(&self.aufstand_m);
        if a * b <= 1e-12 || plane_determinant(&self.aufstand_m) <= 1e-12 {
            return Err(format!(
                "{key}: Aufstandspunkte bilden keine tragende Fläche"
            ));
        }
        Ok(())
    }
    pub fn scaled(&self, actual_width: f64) -> Self {
        let mut out = self.clone();
        let scale = actual_width / self.modell_breite_m;
        for p in &mut out.aufstand_m {
            p[0] *= scale;
            p[1] *= scale;
        }
        out
    }
    pub fn half_extent(&self) -> f64 {
        self.aufstand_m
            .iter()
            .map(|p| p[0].hypot(p[1]))
            .fold(0., f64::max)
    }
}
fn point_spread(points: &[[f64; 2]]) -> [f64; 2] {
    std::array::from_fn(|i| {
        points
            .iter()
            .map(|p| p[i])
            .fold(f64::NEG_INFINITY, f64::max)
            - points.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min)
    })
}
fn plane_determinant(points: &[[f64; 2]]) -> f64 {
    let n = points.len() as f64;
    let mx = points.iter().map(|p| p[0]).sum::<f64>() / n;
    let mz = points.iter().map(|p| p[1]).sum::<f64>() / n;
    let (a, b, c) = points.iter().fold((0., 0., 0.), |(a, b, c), p| {
        let x = p[0] - mx;
        let z = p[1] - mz;
        (a + x * x, b + x * z, c + z * z)
    });
    a * c - b * b
}
impl TerrainContactSettings {
    pub fn validate(&self) -> Result<(), String> {
        for (key, value) in [
            ("absinken_m_pro_s", self.absinken_m_pro_s),
            ("umweg_m", self.umweg_m),
            ("leitungsauflager_m", self.leitungsauflager_m),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(format!("{key}: muss endlich und positiv sein"));
            }
        }
        for (group, map, keys) in [
            (
                "fahrzeuge",
                &self.fahrzeuge,
                &["g_klasse", "unimog", "cessna", "hovercraft", "raumschiff"][..],
            ),
            (
                "roboter",
                &self.roboter,
                &["kleiner_roboter", "grosser_roboter"][..],
            ),
            (
                "fundamente",
                &self.fundamente,
                &["gasanschluss", "pipeline", "speicher", "solarzelle"][..],
            ),
        ] {
            if map.len() != keys.len() || keys.iter().any(|key| !map.contains_key(*key)) {
                return Err(format!(
                    "{group}: genau die existierenden Katalog-IDs konfigurieren"
                ));
            }
            for (key, spec) in map {
                spec.validate(&format!("{group}.{key}"))?;
            }
        }
        Ok(())
    }
    pub fn vehicle(&self, kind: VehicleKind) -> &ContactSpec {
        &self.fahrzeuge[kind.key()]
    }
    pub fn robot(&self, key: &str, width: f64) -> Option<ContactSpec> {
        self.roboter.get(key).map(|p| p.scaled(width))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GroundSample {
    pub terrain_radius_m: f64,
    pub water_radius_m: Option<f64>,
    pub cleared: bool,
}
impl GroundSample {
    fn valid(self) -> bool {
        self.terrain_radius_m.is_finite()
            && self.terrain_radius_m > 0.0
            && self
                .water_radius_m
                .is_none_or(|r| r.is_finite() && r >= self.terrain_radius_m)
    }
    fn water_depth(self) -> f64 {
        self.water_radius_m
            .map_or(0.0, |r| r - self.terrain_radius_m)
    }
    fn radius(self, float: bool) -> f64 {
        if float {
            self.water_radius_m.unwrap_or(self.terrain_radius_m)
        } else {
            self.terrain_radius_m
        }
    }
}

/// Finite ground/sea support samples independent of camera or mesh LOD.
pub trait ContactSurface {
    fn reference_radius_m(&self) -> f64;
    fn sample_step_m(&self) -> f64;
    fn sample(&self, dir: DVec3) -> Option<GroundSample>;
    fn step_assist_m(&self, _class_step_m: f64) -> f64 {
        0.
    }
    /// The existing solver supplies each actual accepted support reference to
    /// layered station platforms. Ordinary terrain is unchanged.
    fn set_contact_reference(&self,_pos:DVec3,_normal:DVec3,_spec:&ContactSpec){}
    fn pose_clear(&self,_pos:DVec3,_forward:DVec3,_normal:DVec3)->bool{true}

    /// A positive answer is an exact proof of an untouched uniform starter
    /// surface over the ENTIRE queried disk, not a few equal point samples.
    /// Unknown surfaces conservatively require the full contact solver.
    fn uniform_flat_radius(&self, _direction: DVec3, _extent_m: f64) -> Option<f64> {
        None
    }
}
/// Existing volume contract, with cheap outer-radius query in the dry hot
/// path; the E108 hydrology predicate is the only water decision.
pub struct VolumeContact<'a> {
    pub grid: &'a PlanetGrid,
    pub volume: &'a VolumeRound,
}
impl<'a> VolumeContact<'a> {
    pub fn new(grid: &'a PlanetGrid, ice: Option<&'a IceWorld>) -> Option<Self> {
        Some(Self {
            grid,
            volume: ice?.volume()?,
        })
    }
    pub fn profile(&self) -> &WorldProfile {
        &self.volume.profile
    }
    /// Legacy exact-column adapter, explicit for pure trace regressions.
    pub(crate) fn sample_exact(&self, dir: DVec3) -> Option<GroundSample> {
        let dir = dir.try_normalize()?;
        let outer = self.volume.outer_radius(self.grid, dir)?;
        let sea = self.grid.radius() + self.volume.profile.strata.relief.kueste_hoehe_m;
        // E108 water exists only on actually cleared bed; no inferred water
        // under remaining ice, including cases with low ice surface.
        if outer < sea {
            let surface = self.volume.sample(self.grid, dir).ok()?;
            let water = crate::planet::coast::water_sample(
                &self.volume.profile,
                self.volume.relief.start_direction(),
                dir,
                &surface,
            );
            Some(GroundSample {
                terrain_radius_m: outer,
                water_radius_m: water.map(|s| s.water_radius_m),
                cleared: surface.remaining_m <= 0.0,
            })
        } else {
            let bed = self.volume.relief.ground_radius(dir)?;
            Some(GroundSample {
                terrain_radius_m: outer,
                water_radius_m: None,
                cleared: (outer - bed).abs() < 0.0001,
            })
        }
    }
    /// Explicit pure E227 test/adapter, same actual radius used by DepthSurface.
    pub(crate) fn sample_continuous(&self, dir: DVec3) -> Option<GroundSample> {
        self.sample_continuous_with_edit(dir, false)
    }
    pub(crate) fn sample_continuous_with_edit(
        &self,
        dir: DVec3,
        edit: bool,
    ) -> Option<GroundSample> {
        // The shared operator owns the one normalization used by DepthSurface.
        // Do not pre-normalize here: on a steep fan, a few direction ulps
        // otherwise become hundreds of radial ulps between the two adapters.
        // Same physical radius as the visible fan and DepthSurface. The
        // exact material identity, not a min-height ramp's geometric
        // zero, determines whether real bed/water has been uncovered.
        let shape = crate::planet::smooth_surface::reconstruct_with_edit(
            self.grid,
            self.volume,
            dir,
            edit,
        )?;
        let cleared = shape.material.is_none();
        let sea = self.grid.radius() + self.volume.profile.strata.relief.kueste_hoehe_m;
        let water = if cleared && shape.outer_radius_m < sea {
            let dir = dir.try_normalize()?;
            let surface = self.volume.sample(self.grid, dir).ok()?;
            crate::planet::coast::water_sample(
                &self.volume.profile,
                self.volume.relief.start_direction(),
                dir,
                &surface,
            )
            .map(|s| s.water_radius_m)
        } else {
            None
        };
        Some(GroundSample {
            terrain_radius_m: shape.outer_radius_m,
            water_radius_m: water,
            cleared,
        })
    }
}
impl ContactSurface for VolumeContact<'_> {
    fn reference_radius_m(&self) -> f64 {
        self.grid.radius()
    }
    fn sample_step_m(&self) -> f64 {
        crate::planet::patch::CELL_M * 0.49
    }
    fn step_assist_m(&self, class_step_m: f64) -> f64 {
        if crate::planet::smooth_surface::enabled() {
            crate::planet::smooth_surface::step_assist_m(class_step_m)
        } else {
            0.
        }
    }
    fn uniform_flat_radius(&self, direction: DVec3, extent_m: f64) -> Option<f64> {
        use crate::planet::patch::{CELL_M, PATCH_M, PatchKey};
        let dir = direction.try_normalize()?;
        let r = self.grid.radius();
        if !extent_m.is_finite() || extent_m < 0. || !r.is_finite() || r <= 0. {
            return None;
        }
        // Include cell centers and a margin for the chart conversion. Both
        // ReliefWorld and StrataWorld use this exact chord-bound starter cap.
        let extent = extent_m + 4.0 * CELL_M;
        if dir.distance(self.volume.relief.start_direction()) * r + extent
            >= self.volume.relief.start_radius_m()
        {
            return None;
        }
        let hex = self.grid.hex_at(dir);
        if self.volume.excavation.is_complete(hex) {
            return None;
        }
        let center = self.grid.center(hex);
        let angle = extent / r;
        // The spherical Voronoi field is the intersection of great-circle
        // bisectors with neighbors. A disk entirely inside all half-spaces
        // cannot sample an adjacent field (including its depth edits).
        if angle >= std::f64::consts::FRAC_PI_2 || self.grid.neighbors(hex).is_empty() {
            return None;
        }
        let margin = angle.sin() + 1e-10;
        for &other in self.grid.neighbors(hex) {
            let normal = (center - self.grid.center(other)).try_normalize()?;
            if dir.dot(normal) <= margin {
                return None;
            }
        }
        // Lambert equal-area chart has local metric stretch <= sqrt(2)
        // when theta <= pi/2. Bound its entire queried disk by 2x extent.
        // The rectangle includes every patch/cell that could be sampled;
        // any sparse change (even heat-only) forces the genuine full shell.
        if dir.angle_between(center) + angle >= std::f64::consts::FRAC_PI_2 {
            return None;
        }
        let depth = self.volume.excavation.depth();
        if depth.changed_keys_in_hex(hex).next().is_some() {
            let p = self.grid.to_local(hex, dir);
            // The R9 preview can geometrically lower a pristine support
            // cell due to an actual edit within its wider bounded halo.
            // Legacy and explicit R8 certification retain their old bounds.
            let shoulder = if crate::planet::smooth_surface::enabled()
                && crate::planet::smooth_edit::enabled()
            {
                crate::planet::smooth_edit::SUPPORT_DEPENDENCY_M
            } else {
                0.
            };
            let bound = 2.0 * extent + CELL_M + shoulder;
            let lo_x = ((p.x - bound) / PATCH_M).floor();
            let hi_x = ((p.x + bound) / PATCH_M).floor();
            let lo_y = ((p.y - bound) / PATCH_M).floor();
            let hi_y = ((p.y + bound) / PATCH_M).floor();
            if [lo_x, hi_x, lo_y, hi_y]
                .iter()
                .any(|a| !a.is_finite() || *a < i16::MIN as f64 || *a > i16::MAX as f64)
                || (hi_x - lo_x + 1.) * (hi_y - lo_y + 1.) > 1024.
            {
                return None;
            }
            for x in lo_x as i16..=hi_x as i16 {
                for y in lo_y as i16..=hi_y as i16 {
                    if depth.patch_has_changes(PatchKey { hex, x, y }) {
                        return None;
                    }
                }
            }
        }
        let bed = self.volume.relief.ground_radius(dir)?;
        Some(bed + f64::from(self.volume.profile.starter_total_mm()) / 1000.0)
    }
    fn sample(&self, dir: DVec3) -> Option<GroundSample> {
        if crate::planet::smooth_surface::enabled() {
            return self.sample_continuous_with_edit(dir, crate::planet::smooth_edit::enabled());
        }
        self.sample_exact(dir)
    }
}

/// Outward-rounded transformed primitive bounds of all three actual E226
/// authored GLB LODs, conservatively expanded for existing animated trim/steer
/// envelopes. Root orientation is identical to VehicleVisual. No collision
/// dimensions are inferred from the old coarse boarding radius.
#[derive(Clone,Copy,Debug)]
pub(crate) struct StationHull{pub min:DVec3,pub max:DVec3}
impl StationHull{
    pub(crate) fn vehicle(kind:VehicleKind)->Self{
        let (min,max)=match kind{
            VehicleKind::GKlasse=>([-1.45,-0.002,-2.70],[1.45,3.00,2.70]),
            VehicleKind::Unimog=>([-2.75,-0.004,-3.75],[2.75,3.52,3.25]),
            VehicleKind::Cessna=>([-5.495,0.002,-3.531],[5.495,3.066,4.950]),
            VehicleKind::Hovercraft=>([-5.10,-0.41,-5.27],[5.10,3.72,4.15]),
            VehicleKind::Raumschiff=>([-10.96,-0.66,-9.66],[10.96,5.35,9.63]),
        };
        Self{min:DVec3::from_array(min),max:DVec3::from_array(max)}
    }
    pub(crate) fn robot(key:&str,width:f64)->Option<Self>{
        use crate::game::base_hangar::{SMALL_ROBOT_BOUNDS,LARGE_ROBOT_BOUNDS};
        let b=match key{
            "kleiner_roboter"=>SMALL_ROBOT_BOUNDS*width,
            "grosser_roboter"=>LARGE_ROBOT_BOUNDS*(width/3.),
            _=>return None,
        };
        (width.is_finite()&&width>0.).then_some(Self{min:DVec3::new(-b.x,0.,-b.z),max:b})
    }
    fn extent(self)->f64{
        self.min.x.abs().max(self.max.x.abs()).hypot(self.min.z.abs().max(self.max.z.abs()))
    }
}
#[derive(Clone,Copy)]
struct StationReference{pos:DVec3,normal:DVec3,offset:f64,step:f64}
/// One E109 adapter; no second movement controller, no copied ice field,
/// no virtual access surfaces. With no paid geometry all operations delegate.
pub(crate) struct StationContact<'a>{
    terrain:&'a VolumeContact<'a>,
    home:Option<&'a crate::game::home_base::HomeBase>,
    hull:StationHull,
    extent:Option<f64>,
    prior:std::cell::Cell<StationReference>,
}
impl<'a> StationContact<'a>{
    pub(crate) fn new(terrain:&'a VolumeContact<'a>,home:Option<&'a crate::game::home_base::HomeBase>,
        pos:DVec3,spec:&ContactSpec,hull:StationHull)->Self{
        let extent=home.and_then(|h|h.station_collision_extent_m()).map(|r|r+hull.extent()+2.);
        Self{terrain,home,hull,extent,prior:std::cell::Cell::new(StationReference{pos,normal:pos.normalize_or_zero(),offset:spec.abstand_m,step:spec.stufe_m})}
    }
    /// Travel support on a solid paid platform is not an exposed ice-work
    /// surface. Query the actual E109 perimeter, not a zone label or altitude guess.
    pub(crate) fn has_platform_support(&self,pos:DVec3,forward:DVec3,spec:&ContactSpec)->bool{
        if !self.near(pos,spec.half_extent()){return false;}
        let Some(up)=pos.try_normalize()else{return false;};
        let Some(f)=tangent(up,forward)else{return false;};
        let right=f.cross(up);let r=self.reference_radius_m();
        let elevated=|d:DVec3|self.sample(d).zip(self.terrain.sample(d)).is_some_and(|(p,t)|p.terrain_radius_m>t.terrain_radius_m+1e-7);
        elevated(up)||spec.aufstand_m.iter().any(|p|elevated((up*r+right*p[0]+f*p[1]).normalize()))
    }
    pub(crate) fn near(&self,pos:DVec3,extra:f64)->bool{
        self.extent.zip(self.home).is_some_and(|(extent,base)|pos.try_normalize().is_some_and(|d|
            d.distance(base.anchor)*self.terrain.reference_radius_m()<=extent+extra))
    }
}
pub(crate) fn station_robot_contact<'a>(terrain:&'a VolumeContact<'a>,home:Option<&'a crate::game::home_base::HomeBase>,
    pos:DVec3,spec:&ContactSpec,hull:StationHull)->StationContact<'a>{
    StationContact::new(terrain,home,pos,spec,hull)
}
impl ContactSurface for StationContact<'_>{
    fn reference_radius_m(&self)->f64{self.terrain.reference_radius_m()}
    fn sample_step_m(&self)->f64{self.terrain.sample_step_m()}
    fn step_assist_m(&self,class_step_m:f64)->f64{self.terrain.step_assist_m(class_step_m)}
    fn uniform_flat_radius(&self,direction:DVec3,extent_m:f64)->Option<f64>{
        if self.near(direction,extent_m){None}else{self.terrain.uniform_flat_radius(direction,extent_m)}
    }
    fn sample(&self,dir:DVec3)->Option<GroundSample>{
        let mut ground=self.terrain.sample(dir)?;
        if !self.near(dir,0.){return Some(ground);}
        let base=self.home?;
        let p=self.prior.get();let d=dir.try_normalize()?;
        // Same prior physical support plane across all wheel/tread probes.
        let denom=p.normal.dot(d);if denom<=0.05{return Some(ground);}
        let old_floor=(p.pos-p.normal*p.offset).dot(p.normal)/denom;
        let r=self.reference_radius_m();
        let top=r+base.station_vehicle_floor(d,old_floor-r,ground.terrain_radius_m-r,p.step);
        if top>ground.terrain_radius_m+1e-8{
            ground.terrain_radius_m=top;ground.water_radius_m=None;
            // Do not claim underlying ice actually melted merely because a
            // solid deck supports a wheel.
        }
        Some(ground)
    }
    fn set_contact_reference(&self,pos:DVec3,normal:DVec3,spec:&ContactSpec){
        self.prior.set(StationReference{pos,normal,offset:spec.abstand_m,step:spec.stufe_m});
    }
    fn pose_clear(&self,pos:DVec3,forward:DVec3,normal:DVec3)->bool{
        !self.near(pos,0.)||self.home.is_some_and(|h|h.station_model_clearance(pos,forward,normal,self.hull.min,self.hull.max))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BlockReason {
    Invalid,
    Station,
    Step,
    Slope,
    Rough,
    Water,
    Settling,
}
#[derive(Clone, Copy, Debug)]
pub struct ContactFrame {
    pub radius_m: f64,
    pub normal: DVec3,
    pub slope_deg: f64,
    pub roughness_m: f64,
    pub water_depth_m: f64,
    pub all_cleared: bool,
}
impl ContactFrame {
    pub fn obstruction(self, spec: &ContactSpec) -> Option<BlockReason> {
        if !spec.schwebend && self.water_depth_m > spec.waten_m {
            return Some(BlockReason::Water);
        }
        if self.slope_deg > spec.neigung_grad {
            return Some(BlockReason::Slope);
        }
        if self.roughness_m > spec.unebenheit_m {
            return Some(BlockReason::Rough);
        }
        None
    }
    fn violation(self, spec: &ContactSpec) -> f64 {
        let water = if spec.schwebend {
            0.0
        } else {
            (self.water_depth_m - spec.waten_m).max(0.0)
        };
        (self.slope_deg / spec.neigung_grad - 1.0).max(0.0)
            + (self.roughness_m / spec.unebenheit_m - 1.0).max(0.0)
            + water
    }
}

fn tangent(direction: DVec3, wish: DVec3) -> Option<DVec3> {
    (wish - direction * wish.dot(direction)).try_normalize()
}
fn arc(a: DVec3, b: DVec3, r: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * r
}

/// Fit support plane to the model's real load points, including a central
/// clearance sample. Placing the plane at its highest sampled residual
/// ensures no sampled contact penetrates ice. The local normal is derived
/// from the same authoritative heights, never from triangles.
pub fn support_frame(
    surface: &impl ContactSurface,
    spec: &ContactSpec,
    direction: DVec3,
    forward: DVec3,
) -> Option<ContactFrame> {
    support_frame_mode(surface, spec, direction, forward, spec.schwebend)
}
fn support_frame_mode(
    surface: &impl ContactSurface,
    spec: &ContactSpec,
    direction: DVec3,
    forward: DVec3,
    floating: bool,
) -> Option<ContactFrame> {
    let up = direction.try_normalize()?;
    let forward = tangent(up, forward)?;
    let right = forward.cross(up);
    let r = surface.reference_radius_m();
    if !r.is_finite() || r <= 0.0 || spec.aufstand_m.len() < 3 {
        return None;
    }
    let center = surface.sample(up)?;
    if !center.valid() {
        return None;
    }
    let mut heights = [0.0; 16];
    let mut cleared = center.cleared;
    let mut water = center.water_depth();
    let base = center.radius(floating);
    if spec.aufstand_m.len() > heights.len() {
        return None;
    }
    let n = spec.aufstand_m.len();
    let mut mx = 0.;
    let mut mz = 0.;
    let mut mh = 0.;
    for (i, p) in spec.aufstand_m.iter().enumerate() {
        let dir = (up * r + right * p[0] + forward * p[1]).try_normalize()?;
        let sample = surface.sample(dir)?;
        if !sample.valid() {
            return None;
        }
        let h = sample.radius(floating) - base;
        heights[i] = h;
        mx += p[0];
        mz += p[1];
        mh += h;
        water = water.max(sample.water_depth());
        cleared &= sample.cleared;
    }
    let count = n as f64;
    mx /= count;
    mz /= count;
    mh /= count;
    let (mut xx, mut xz, mut zz, mut xh, mut zh) = (0., 0., 0., 0., 0.);
    for (p, h) in spec.aufstand_m.iter().zip(heights) {
        let x = p[0] - mx;
        let z = p[1] - mz;
        let y = h - mh;
        xx += x * x;
        xz += x * z;
        zz += z * z;
        xh += x * y;
        zh += z * y;
    }
    let determinant = xx * zz - xz * xz;
    if !determinant.is_finite() || determinant <= 1e-12 {
        return None;
    }
    let gx = (xh * zz - zh * xz) / determinant;
    let gz = (zh * xx - xh * xz) / determinant;
    let intercept = mh - gx * mx - gz * mz;
    let mut min_residual = -intercept;
    let mut max_residual = -intercept;
    let mut absolute_top = 0.0f64;
    for (p, h) in spec.aufstand_m.iter().zip(heights) {
        let residual = h - intercept - gx * p[0] - gz * p[1];
        min_residual = min_residual.min(residual);
        max_residual = max_residual.max(residual);
        absolute_top = absolute_top.max(h);
    }
    let slope = gx.hypot(gz).atan().to_degrees();
    let normal = if floating {
        up
    } else {
        (up - right * gx - forward * gz).try_normalize()?
    };
    let radius_m = base
        + if floating {
            absolute_top
        } else {
            intercept + max_residual
        };
    let roughness = max_residual - min_residual;
    if !radius_m.is_finite() || radius_m <= 0.0 || !slope.is_finite() || !roughness.is_finite() {
        return None;
    }
    Some(ContactFrame {
        radius_m,
        normal,
        slope_deg: slope,
        roughness_m: roughness,
        water_depth_m: water,
        all_cleared: cleared,
    })
}

/// Dimensions are geometry, not balancing: measured from the exact authored
/// GLB tire meshes and wheel anchors (both detailed and LOD variants).
/// At a depth discontinuity the tire occupies a real cylindrical volume,
/// not a mathematical point at its axle center. Positive z is forward.
fn tire_dimensions(kind: VehicleKind, p: [f64; 2]) -> Option<(f64, f64, bool)> {
    match kind {
        VehicleKind::GKlasse => Some((0.43, 0.14, p[1] > 0.0)),
        VehicleKind::Unimog => Some((0.62, 0.20, p[1] > 0.0)),
        VehicleKind::Cessna if p[1] > 0.0 => Some((0.23, 0.075, true)),
        VehicleKind::Cessna => Some((0.26, 0.09, false)),
        _ => None,
    }
}
const TIRE_PROBES: [(f64, f64); 11] = [
    (-1., -0.7),
    (-1., 0.),
    (-1., 0.7),
    (0., -0.7),
    (0., 0.),
    (0., 0.7),
    (1., -0.7),
    (1., 0.),
    (1., 0.7),
    (0., -0.97),
    (0., 0.97),
];

/// Lower cylindrical tire shell transformed exactly as the rendered rigid
/// vehicle root. Include both lateral tread edges, center and fore/aft arcs;
/// the circular cross-section raises probes away from its contact patch.
/// No extra suspension, clipping mask, or model scaling is introduced.
fn tire_shell_penetration(
    surface: &impl ContactSurface,
    spec: &ContactSpec,
    kind: VehicleKind,
    up: DVec3,
    forward: DVec3,
    frame: &ContactFrame,
    steer: f64,
) -> Option<(f64, f64, bool)> {
    let normal = frame.normal;
    let f = tangent(normal, forward)?;
    let right = f.cross(normal);
    let origin = up * (frame.radius_m + spec.abstand_m);
    let mut lift = 0.0f64;
    let mut water = frame.water_depth_m;
    let mut cleared = frame.all_cleared;
    for &p in &spec.aufstand_m {
        let Some((radius, half_width, steering)) = tire_dimensions(kind, p) else {
            continue;
        };
        // Match authored wheel-steer joints. The front axle's cylinder
        // turns with its steering input while the chassis plane stays rigid.
        let max_angle = match kind {
            VehicleKind::Unimog => 0.42,
            VehicleKind::GKlasse => 0.42,
            VehicleKind::Cessna => 0.42,
            _ => 0.,
        };
        let angle = if steering {
            steer.clamp(-1., 1.) * max_angle
        } else {
            0.
        };
        let (sin, cos) = angle.sin_cos();
        let tire_right = right * cos - f * sin;
        let tire_forward = f * cos + right * sin;
        let foot = origin + right * p[0] + f * p[1];
        // Nine lower tread samples plus two axial near-rim points per tire.
        // This bounded shell is resolved on every authoritative swept step.
        for (x, z) in TIRE_PROBES {
            let y = radius * (1.0 - (1.0_f64 - z * z).max(0.0_f64).sqrt());
            let p = foot + tire_right * (x * half_width) + tire_forward * (z * radius) + normal * y;
            let dir = p.try_normalize()?;
            let sample = surface.sample(dir)?;
            if !sample.valid() {
                return None;
            }
            // Radius correction along the authoritative radial axis, not a
            // local visual-only translation. Re-evaluated after a correction.
            let projection = up.dot(dir).max(0.5);
            lift = lift.max((sample.terrain_radius_m - p.length()) / projection);
            water = water.max(sample.water_depth());
            cleared &= sample.cleared;
        }
    }
    Some((lift.max(0.), water, cleared))
}
/// Native-review-only diagnostic of the same real wheel geometry used by
/// the authoritative solver. Basis can be the resolved contact frame or
/// actual rendered root quaternion; points are not collision responses.
pub(crate) fn review_tire_points(
    spec: &ContactSpec,
    kind: VehicleKind,
    origin: DVec3,
    right: DVec3,
    forward: DVec3,
    normal: DVec3,
    steer: f64,
) -> Vec<(usize, DVec3)> {
    let mut result = Vec::with_capacity(spec.aufstand_m.len() * TIRE_PROBES.len());
    for (wheel, &p) in spec.aufstand_m.iter().enumerate() {
        let Some((radius, width, steering)) = tire_dimensions(kind, p) else {
            continue;
        };
        let angle = if steering {
            steer.clamp(-1., 1.) * 0.42
        } else {
            0.
        };
        let (sin, cos) = angle.sin_cos();
        let tire_right = right * cos - forward * sin;
        let tire_forward = forward * cos + right * sin;
        let foot = origin + right * p[0] + forward * p[1];
        for (x, z) in TIRE_PROBES {
            let y = radius * (1.0 - (1.0_f64 - z * z).max(0.).sqrt());
            let point = foot + tire_right * (x * width) + tire_forward * (z * radius) + normal * y;
            result.push((wheel, point));
        }
    }
    result
}

fn tire_footprint_extent(spec: &ContactSpec, kind: VehicleKind) -> Option<f64> {
    let mut extent = 0.0f64;
    for &p in &spec.aufstand_m {
        let (radius, width, _) = tire_dimensions(kind, p)?;
        // Covers any allowed steering rotation and the complete wheel disc.
        extent = extent.max(p[0].hypot(p[1]) + radius.hypot(width));
    }
    (extent > 0.0).then_some(extent + spec.abstand_m)
}
fn uniform_frame(direction: DVec3, radius_m: f64) -> Option<ContactFrame> {
    Some(ContactFrame {
        radius_m,
        normal: direction.try_normalize()?,
        slope_deg: 0.,
        roughness_m: 0.,
        water_depth_m: 0.,
        all_cleared: false,
    })
}

/// Contact plane PLUS actual tire shell. A small adjacent rim may support
/// the tire edge, but a large correction exceeds the configured roughness
/// and blocks traversal. The same authoritative frame drives rendering,
/// work readiness, parking, fuel and movement; no cosmetic lift is applied.
pub fn vehicle_support_frame(
    surface: &impl ContactSurface,
    spec: &ContactSpec,
    kind: VehicleKind,
    direction: DVec3,
    forward: DVec3,
    steer: f64,
) -> Option<ContactFrame> {
    let up = direction.try_normalize()?;
    tangent(up, forward)?;
    if let Some(extent) = tire_footprint_extent(spec, kind) {
        if let Some(radius) = surface.uniform_flat_radius(up, extent) {
            return uniform_frame(direction, radius);
        }
    } else {
        return support_frame(surface, spec, direction, forward);
    }
    let mut frame = support_frame(surface, spec, direction, forward)?;
    let mut correction = 0.;
    // Most flat/gradual contacts need no correction. A rim can move a probe
    // onto an adjacent cell after raising the root; bound deterministic
    // refinement without allowing a hidden collision to become a safe pose.
    for _ in 0..3 {
        let (lift, water, cleared) =
            tire_shell_penetration(surface, spec, kind, up, forward, &frame, steer)?;
        frame.water_depth_m = water;
        frame.all_cleared = cleared;
        if lift <= 1e-5 {
            frame.roughness_m += correction;
            return Some(frame);
        }
        let amount = lift + 1e-5;
        frame.radius_m += amount;
        correction += amount;
        if correction > spec.unebenheit_m {
            // Report the excessive true support discontinuity before any
            // move accepts it. The proposed pose is not teleported onto it.
            frame.roughness_m += correction;
            return Some(frame);
        }
    }
    let (left, _, _) = tire_shell_penetration(surface, spec, kind, up, forward, &frame, steer)?;
    if left > 1e-5 {
        frame.roughness_m = spec.unebenheit_m + left + 1e-5;
    } else {
        frame.roughness_m += correction;
    }
    Some(frame)
}

#[derive(Clone, Copy, Debug)]
pub struct Traversal {
    pub pos: DVec3,
    pub forward: DVec3,
    pub normal: DVec3,
    pub fraction: f64,
    pub blocked: Option<BlockReason>,
    pub supported: bool,
}
const MAX_STEPS: usize = 8192; // numerical safety bound, not gameplay range/button
const EPS: f64 = 1e-7;
fn stopped(pos: DVec3, forward: DVec3, reason: BlockReason) -> Traversal {
    Traversal {
        pos,
        forward,
        normal: pos.normalize_or(DVec3::Y),
        fraction: 0.,
        blocked: Some(reason),
        supported: false,
    }
}
fn lerp_direction(a: DVec3, b: DVec3, t: f64) -> DVec3 {
    a.lerp(b, t).normalize_or(a)
}

/// Ground/hover move is a short swept path, with sampling at authoritative
/// gameplay resolution. No destination-only tunnel or hidden extra lane.
/// In-place rotation is swept across the load-point extent as well.
pub fn traverse_ground(
    surface: &impl ContactSurface,
    spec: &ContactSpec,
    before: DVec3,
    old_forward: DVec3,
    wanted: DVec3,
    wanted_forward: DVec3,
    dt: f64,
    settle_m_s: f64,
) -> Traversal {
    traverse_ground_impl(
        surface,
        spec,
        before,
        old_forward,
        wanted,
        wanted_forward,
        dt,
        settle_m_s,
        None,
    )
}
pub(crate) fn traverse_vehicle_ground(
    surface: &impl ContactSurface,
    spec: &ContactSpec,
    kind: VehicleKind,
    steer: f64,
    before: DVec3,
    old_forward: DVec3,
    wanted: DVec3,
    wanted_forward: DVec3,
    dt: f64,
    settle_m_s: f64,
) -> Traversal {
    traverse_ground_impl(
        surface,
        spec,
        before,
        old_forward,
        wanted,
        wanted_forward,
        dt,
        settle_m_s,
        Some((kind, steer)),
    )
}

fn traverse_ground_impl(
    surface: &impl ContactSurface,
    spec: &ContactSpec,
    before: DVec3,
    old_forward: DVec3,
    wanted: DVec3,
    wanted_forward: DVec3,
    dt: f64,
    settle_m_s: f64,
    vehicle: Option<(VehicleKind, f64)>,
) -> Traversal {
    let (Some(a), Some(b)) = (before.try_normalize(), wanted.try_normalize()) else {
        return stopped(before, old_forward, BlockReason::Invalid);
    };
    let r = surface.reference_radius_m();
    let step = surface.sample_step_m();
    if !dt.is_finite() || dt <= 0.0 || !step.is_finite() || step <= 0.0 {
        return stopped(before, old_forward, BlockReason::Invalid);
    }
    // One exact proof for the complete swept footprint (including any
    // possible steering orientation), reused ONLY inside this unchanged
    // authoritative move. No persisted cache or stale decision across ticks.
    let flat = vehicle
        .and_then(|(kind, _)| tire_footprint_extent(spec, kind))
        .and_then(|extent| surface.uniform_flat_radius(a, extent + arc(a, b, r)));
    let frame_at = |dir, heading| {
        if let Some(radius) = flat {
            tangent(dir, heading)?;
            return uniform_frame(dir, radius);
        }
        match vehicle {
            Some((kind, steer)) => vehicle_support_frame(surface, spec, kind, dir, heading, steer),
            None => support_frame(surface, spec, dir, heading),
        }
    };
    surface.set_contact_reference(before,a,spec);
    let Some(mut old) = frame_at(a, old_forward) else {
        return stopped(before, old_forward, BlockReason::Invalid);
    };
    let target_radius = old.radius_m + spec.abstand_m;
    if !surface.pose_clear(a*target_radius,old_forward,old.normal){
        return stopped(before,old_forward,BlockReason::Station);
    }
    // Partner's excavation under a parked vehicle is a genuine descent,
    // never a horizontal teleport. During settling it cannot emit work.
    let gap = before.length() - target_radius;
    // A newly measured unsafe rim cannot teleport a rigid vehicle up
    // onto a high edge, even if its raw height lies under the step limit.
    if gap < 0.0 && old.obstruction(spec).is_some() && vehicle.is_some() {
        return stopped(before, old_forward, old.obstruction(spec).unwrap());
    }
    // Tiny, class-bounded seam tolerance; accepted poses still use the
    // measured support radius and the original slope/roughness/water gates.
    let step_limit = spec.stufe_m + surface.step_assist_m(spec.stufe_m);
    if gap.abs() > step_limit {
        let y = if gap > 0.0 {
            (before.length() - settle_m_s * dt).max(target_radius)
        } else {
            target_radius
        };
        if !surface.pose_clear(a*y,old_forward,old.normal){
            return stopped(before,old_forward,BlockReason::Station);
        }
        return Traversal {
            pos: a * y,
            forward: old_forward,
            normal: old.normal,
            fraction: 0.0,
            blocked: Some(BlockReason::Settling),
            supported: (y - target_radius).abs() <= EPS && old.obstruction(spec).is_none(),
        };
    }
    let length = arc(a, b, r);
    let yaw = old_forward.angle_between(wanted_forward).abs() * spec.half_extent();
    let count = ((length.max(yaw) / step).ceil().max(1.0)) as usize;
    if count > MAX_STEPS {
        return stopped(before, old_forward, BlockReason::Invalid);
    }
    let mut result = Traversal {
        pos: a * target_radius,
        forward: old_forward,
        normal: old.normal,
        fraction: 0.,
        blocked: None,
        supported: old.obstruction(spec).is_none(),
    };
    for i in 1..=count {
        let t = i as f64 / count as f64;
        let dir = lerp_direction(a, b, t);
        let Some(heading) = tangent(dir, old_forward.lerp(wanted_forward, t)) else {
            result.blocked = Some(BlockReason::Invalid);
            break;
        };
        surface.set_contact_reference(result.pos,old.normal,spec);
        let Some(frame) = frame_at(dir, heading) else {
            result.blocked = Some(BlockReason::Invalid);
            break;
        };
        // A trapped machine may reverse towards improving support, but cannot
        // enter a new hazard or deepen its existing violation.
        if let Some(reason) = frame.obstruction(spec) {
            if old.obstruction(spec).is_none() || frame.violation(spec) >= old.violation(spec) - EPS
            {
                result.blocked = Some(reason);
                break;
            }
        }
        if (frame.radius_m - old.radius_m).abs() > step_limit {
            result.blocked = Some(BlockReason::Step);
            break;
        }
        if !surface.pose_clear(dir*(frame.radius_m+spec.abstand_m),heading,frame.normal){
            result.blocked=Some(BlockReason::Station);break;
        }
        old = frame;
        result = Traversal {
            pos: dir * (frame.radius_m + spec.abstand_m),
            forward: heading,
            normal: frame.normal,
            fraction: t,
            blocked: None,
            supported: frame.obstruction(spec).is_none(),
        };
    }
    if result.fraction < 1.0 && result.blocked.is_none() {
        result.blocked = Some(BlockReason::Invalid);
    }
    result
}

/// Apply the accepted portion to the authoritative actual vehicle. Legacy
/// movement calls this only when a VolumeContact was constructed.
pub fn constrain_ground(
    contact: &VolumeContact<'_>,
    before: &Vehicle,
    vehicle: &mut Vehicle,
    dt: f64,
) -> Traversal {
    constrain_ground_surface(contact,contact,before,vehicle,dt)
}
pub(crate) fn constrain_ground_station(
    contact:&VolumeContact<'_>,home:Option<&crate::game::home_base::HomeBase>,before:&Vehicle,vehicle:&mut Vehicle,dt:f64
)->Traversal{
    let spec=contact.profile().strata.fahrwerk.vehicle(vehicle.kind);
    let surface=StationContact::new(contact,home,before.pos,spec,StationHull::vehicle(vehicle.kind));
    if !surface.near(before.pos,before.pos.distance(vehicle.pos)) && !surface.near(vehicle.pos,0.){
        return constrain_ground(contact,before,vehicle,dt);
    }
    constrain_ground_surface(contact,&surface,before,vehicle,dt)
}
fn constrain_ground_surface(
    contact:&VolumeContact<'_>,surface:&impl ContactSurface,before:&Vehicle,vehicle:&mut Vehicle,dt:f64
)->Traversal{
    let settings = &contact.profile().strata.fahrwerk;
    let spec = settings.vehicle(vehicle.kind);
    let result = traverse_vehicle_ground(
        surface,
        spec,
        vehicle.kind,
        f64::from(vehicle.intent.steer),
        before.pos,
        before.forward,
        vehicle.pos,
        vehicle.forward,
        dt,
        settings.absinken_m_pro_s,
    );
    vehicle.pos = result.pos;
    vehicle.forward = result.forward;
    if result.blocked.is_some() || !result.supported {
        vehicle.speed = 0.;
        vehicle.working = false;
    }
    result
}

pub(crate) fn station_vehicle_frame(
    contact:&VolumeContact<'_>,home:Option<&crate::game::home_base::HomeBase>,v:&Vehicle,
)->Option<ContactFrame>{
    let spec=contact.profile().strata.fahrwerk.vehicle(v.kind);
    let surface=StationContact::new(contact,home,v.pos,spec,StationHull::vehicle(v.kind));
    vehicle_support_frame(&surface,spec,v.kind,v.pos,v.forward,f64::from(v.intent.steer))
}
pub(crate) fn station_flight_floor(
    contact:&VolumeContact<'_>,home:Option<&crate::game::home_base::HomeBase>,v:&Vehicle,
)->Option<f64>{
    let spec=contact.profile().strata.fahrwerk.vehicle(v.kind);
    let surface=StationContact::new(contact,home,v.pos,spec,StationHull::vehicle(v.kind));
    flight_floor(&surface,spec,v.pos,v.forward)
}
pub(crate) fn near_paid_station(contact:&VolumeContact<'_>,home:Option<&crate::game::home_base::HomeBase>,v:&Vehicle)->bool{
    let spec=contact.profile().strata.fahrwerk.vehicle(v.kind);
    StationContact::new(contact,home,v.pos,spec,StationHull::vehicle(v.kind)).near(v.pos,0.)
}

/// Actual valid resting support; work/supply must not treat a settling or
/// embedded body as a fully supported machine.
pub fn work_ready(contact: &VolumeContact<'_>, vehicle: &Vehicle) -> bool {
    let spec = contact.profile().strata.fahrwerk.vehicle(vehicle.kind);
    vehicle_support_frame(
        contact,
        spec,
        vehicle.kind,
        vehicle.pos,
        vehicle.forward,
        f64::from(vehicle.intent.steer),
    )
    .is_some_and(|frame| {
        frame.obstruction(spec).is_none()
            && (vehicle.pos.length() - (frame.radius_m + spec.abstand_m)).abs() <= 1e-4
    })
}

/// E191 visual-only actual tyre tread center. No new support simulation.
/// Geometry is the same measured tire cylinder and rigid fitted frame used by
/// E109. An unsupported centre (e.g. wheel bridging a recess on its edge),
/// airborne/cushion/water/settling vehicle cannot issue a snow stamp.
#[derive(Clone, Copy, Debug)]
pub struct TreadContact {
    pub index: usize,
    pub position: DVec3,
    pub normal: DVec3,
    pub heading: DVec3,
    pub width_m: f32,
}
pub fn confirmed_treads(contact: &VolumeContact<'_>, vehicle: &Vehicle) -> Vec<TreadContact> {
    let spec = contact.profile().strata.fahrwerk.vehicle(vehicle.kind);
    if vehicle.flying
        || spec.schwebend
        || !matches!(
            vehicle.kind,
            VehicleKind::GKlasse | VehicleKind::Unimog | VehicleKind::Cessna
        )
    {
        return Vec::new();
    }
    let Some(frame) = vehicle_support_frame(
        contact,
        spec,
        vehicle.kind,
        vehicle.pos,
        vehicle.forward,
        f64::from(vehicle.intent.steer),
    ) else {
        return Vec::new();
    };
    if frame.obstruction(spec).is_some()
        || (vehicle.pos.length() - (frame.radius_m + spec.abstand_m)).abs() > 1e-4
    {
        return Vec::new();
    }
    let normal = frame.normal;
    let Some(f) = tangent(normal, vehicle.forward) else {
        return Vec::new();
    };
    let right = f.cross(normal);
    let mut result = Vec::with_capacity(spec.aufstand_m.len());
    for (index, &p) in spec.aufstand_m.iter().enumerate() {
        let Some((_, half_width, steering)) = tire_dimensions(vehicle.kind, p) else {
            continue;
        };
        let foot = vehicle.pos + right * p[0] + f * p[1];
        let Some(dir) = foot.try_normalize() else {
            continue;
        };
        let Some(sample) = contact.sample(dir) else {
            continue;
        };
        // A physically raised rigid tire may still be supported at its side,
        // but do not paint the unsupported tread centre over a hole. 2.5cm is
        // the authoritative raster step; tolerance accommodates curvature.
        if sample.water_depth() > 0.
            || sample.cleared
            || (foot.length() - sample.terrain_radius_m).abs() > 0.035
        {
            continue;
        }
        let angle = if steering {
            f64::from(vehicle.intent.steer).clamp(-1., 1.) * 0.42
        } else {
            0.
        };
        let (sin, cos) = angle.sin_cos();
        result.push(TreadContact {
            index,
            position: dir * sample.terrain_radius_m,
            normal,
            heading: f * cos + right * sin,
            width_m: (2. * half_width) as f32,
        });
    }
    result
}
/// Maximum actual terrain or sea level under the aircraft/hover footprint,
/// suitable for comparing absolute airborne altitude without claiming a safe landing.
pub fn flight_floor(
    surface: &impl ContactSurface,
    spec: &ContactSpec,
    direction: DVec3,
    forward: DVec3,
) -> Option<f64> {
    support_frame_mode(surface, spec, direction, forward, true).map(|f| f.radius_m)
}

/// Airborne proposal checked along the complete finite path. A safe intended
/// landing is allowed only on a dry/within-ford, gentle, supported footprint;
/// terrain rises are not silently teleported through or used to create heat.
pub fn constrain_flight(
    contact: &VolumeContact<'_>,
    before: &Vehicle,
    vehicle: &mut Vehicle,
    landing: bool,
) -> bool {
    constrain_flight_surface(contact,contact,before,vehicle,landing)
}
pub(crate) fn constrain_flight_station(
    contact:&VolumeContact<'_>,home:Option<&crate::game::home_base::HomeBase>,before:&Vehicle,vehicle:&mut Vehicle,landing:bool
)->bool{
    let spec=contact.profile().strata.fahrwerk.vehicle(vehicle.kind);
    let surface=StationContact::new(contact,home,before.pos,spec,StationHull::vehicle(vehicle.kind));
    if !surface.near(before.pos,before.pos.distance(vehicle.pos)) && !surface.near(vehicle.pos,0.){
        return constrain_flight(contact,before,vehicle,landing);
    }
    constrain_flight_surface(contact,&surface,before,vehicle,landing)
}
fn constrain_flight_surface(
    contact:&VolumeContact<'_>,surface:&impl ContactSurface,before:&Vehicle,vehicle:&mut Vehicle,landing:bool
)->bool{
    let spec = contact.profile().strata.fahrwerk.vehicle(vehicle.kind);
    let (Some(a), Some(b)) = (before.pos.try_normalize(), vehicle.pos.try_normalize()) else {
        *vehicle = before.clone();
        vehicle.speed = 0.;
        return false;
    };
    let count = (arc(a, b, contact.reference_radius_m()) / contact.sample_step_m())
        .ceil()
        .max(1.) as usize;
    if count > MAX_STEPS {
        *vehicle = before.clone();
        vehicle.speed = 0.;
        return false;
    }
    let mut last_pos = before.pos;
    let mut last_heading = before.forward;
    for i in 1..=count {
        let t = i as f64 / count as f64;
        let dir = lerp_direction(a, b, t);
        let Some(heading) = tangent(dir, before.forward.lerp(vehicle.forward, t)) else {
            break;
        };
        surface.set_contact_reference(last_pos,last_pos.normalize(),spec);
        let Some(mut floor) = flight_floor(surface, spec, dir, heading) else {
            break;
        };
        let altitude = before.pos.length() + (vehicle.pos.length() - before.pos.length()) * t;
        if vehicle.kind == VehicleKind::Cessna && altitude - floor < 2.0 {
            let Some(frame) = vehicle_support_frame(surface, spec, vehicle.kind, dir, heading, 0.0)
            else {
                break;
            };
            floor = floor.max(frame.radius_m);
        }
        if altitude < floor + spec.abstand_m - EPS {
            if landing && !spec.schwebend && vehicle.pos.length() <= before.pos.length() {
                if let Some(frame) = vehicle_support_frame(
                    surface,
                    spec,
                    vehicle.kind,
                    dir,
                    heading,
                    f64::from(vehicle.intent.steer),
                )
                .filter(|frame| frame.obstruction(spec).is_none())
                {
                    if !surface.pose_clear(dir*(frame.radius_m+spec.abstand_m),heading,frame.normal){break;}
                    vehicle.pos = dir * (frame.radius_m + spec.abstand_m);
                    vehicle.forward = heading;
                    vehicle.flying = false;
                    return true;
                }
            }
            break;
        }
        if !surface.pose_clear(dir*altitude,heading,dir){break;}
        last_pos = dir * altitude;
        last_heading = heading;
        if i == count {
            vehicle.pos = last_pos;
            vehicle.forward = last_heading;
            if vehicle.kind == VehicleKind::Cessna {
                // A former sphere-relative landing request over a lower valley
                // must not label a still-airborne plane landed.
                let landed = landing
                    && vehicle_support_frame(
                        surface,
                        spec,
                        vehicle.kind,
                        dir,
                        heading,
                        f64::from(vehicle.intent.steer),
                    )
                    .is_some_and(|frame| {
                        frame.obstruction(spec).is_none()
                            && (altitude - (frame.radius_m + spec.abstand_m)).abs() <= 1e-4
                    });
                vehicle.flying = !landed;
            }
            return true;
        }
    }
    vehicle.pos = last_pos;
    vehicle.forward = last_heading;
    vehicle.speed = 0.;
    vehicle.working = false;
    vehicle.flying = before.flying;
    false
}

/// Small deterministic bypass following local support. This isn't teleportation:
/// route pilots must physically reach the selected point with work off. Called
/// only after a blocked real move, not for every terrain cell each tick.
/// A low-speed start or pending gear change is not a terrain collision.
/// Read-only probe of the actual road kinematics in the requested direction;
/// ordinary starts continue when the swept footprint is clear. Settling and
/// invalid samples are handled by ordinary stopping/retry rather than an
/// unproved emergency reverse.
pub(crate) fn road_command_blocked(contact: &VolumeContact<'_>, vehicle: &Vehicle) -> bool {
    let candidate =
        crate::vehicles::drive::probe_road_motion(vehicle, contact.reference_radius_m());
    let settings = &contact.profile().strata.fahrwerk;
    let result = traverse_ground_impl(
        contact,
        settings.vehicle(vehicle.kind),
        vehicle.pos,
        vehicle.forward,
        candidate.pos,
        candidate.forward,
        0.25,
        settings.absinken_m_pro_s,
        Some((vehicle.kind, f64::from(vehicle.intent.steer))),
    );
    matches!(
        result.blocked,
        Some(BlockReason::Step | BlockReason::Slope | BlockReason::Rough | BlockReason::Water)
    )
}

pub(crate) fn road_command_blocked_station(contact:&VolumeContact<'_>,home:Option<&crate::game::home_base::HomeBase>,v:&Vehicle)->bool{
    if !near_paid_station(contact,home,v){return road_command_blocked(contact,v);}
    let mut candidate=crate::vehicles::drive::probe_road_motion(v,contact.reference_radius_m());
    let result=constrain_ground_station(contact,home,v,&mut candidate,0.25);
    matches!(result.blocked,Some(BlockReason::Step|BlockReason::Slope|BlockReason::Rough|BlockReason::Water|BlockReason::Station))
}
/// A road vehicle cannot instantaneously turn into a geometric bypass.
/// Prove a straight backward segment with the *existing forward heading*,
/// which is realizable by negative pedal and zero steer. Keep a little short
/// of the last clear sample if the rear has its own obstacle.
pub fn reverse_escape(
    contact: &VolumeContact<'_>,
    spec: &ContactSpec,
    pos: DVec3,
    forward: DVec3,
) -> Option<DVec3> {
    reverse_escape_surface(contact,contact,spec,pos,forward)
}
pub(crate) fn reverse_escape_station(contact:&VolumeContact<'_>,home:Option<&crate::game::home_base::HomeBase>,v:&Vehicle)->Option<DVec3>{
    let spec=contact.profile().strata.fahrwerk.vehicle(v.kind);
    let surface=StationContact::new(contact,home,v.pos,spec,StationHull::vehicle(v.kind));
    reverse_escape_surface(contact,&surface,spec,v.pos,v.forward)
}
fn reverse_escape_surface(contact:&VolumeContact<'_>,surface:&impl ContactSurface,spec:&ContactSpec,pos:DVec3,forward:DVec3)->Option<DVec3>{
    let up = pos.try_normalize()?;
    let heading = tangent(up, forward)?;
    let settings = &contact.profile().strata.fahrwerk;
    let distance = settings.umweg_m.max(spec.half_extent() * 1.25);
    let r = contact.reference_radius_m();
    let (sin, cos) = (distance / r).sin_cos();
    let wanted = (up * cos - heading * sin).normalize() * pos.length();
    // Parallel-transport the heading along the backward arc. Do not rotate
    // the whole vehicle by 180 degrees just to ask whether it can reverse.
    let wanted_forward = (heading * cos + up * sin).normalize();
    let result = traverse_ground_impl(
        surface,
        spec,
        pos,
        heading,
        wanted,
        wanted_forward,
        1.0,
        settings.absinken_m_pro_s,
        Some((VehicleKind::Unimog, 0.0)),
    );
    let accepted = arc(up, result.pos.normalize(), r);
    if !result.supported || accepted < spec.half_extent().max(1.0) {
        return None;
    }
    let usable = if result.blocked.is_some() {
        accepted - 0.18
    } else {
        accepted
    };
    if usable < 1.0 {
        return None;
    }
    let (sin, cos) = (usable / r).sin_cos();
    Some((up * cos - heading * sin).normalize())
}

pub fn detour(
    contact: &VolumeContact<'_>,
    spec: &ContactSpec,
    pos: DVec3,
    forward: DVec3,
    goal: DVec3,
) -> Option<DVec3> {
    detour_surface(contact,contact,spec,pos,forward,goal)
}
pub(crate) fn vehicle_detour_station(contact:&VolumeContact<'_>,home:Option<&crate::game::home_base::HomeBase>,v:&Vehicle,goal:DVec3)->Option<DVec3>{
    let spec=contact.profile().strata.fahrwerk.vehicle(v.kind);
    let surface=StationContact::new(contact,home,v.pos,spec,StationHull::vehicle(v.kind));
    detour_surface(contact,&surface,spec,v.pos,v.forward,goal)
}
pub(crate) fn detour_surface(contact:&VolumeContact<'_>,surface:&impl ContactSurface,spec:&ContactSpec,pos:DVec3,forward:DVec3,goal:DVec3)->Option<DVec3>{
    let up = pos.try_normalize()?;
    let desired = tangent(up, goal).or_else(|| tangent(up, forward))?;
    let right = desired.cross(up);
    let distance = contact
        .profile()
        .strata
        .fahrwerk
        .umweg_m
        .max(spec.half_extent() * 1.25);
    let r = contact.reference_radius_m();
    let (sin, cos) = (distance / r).sin_cos();
    let settle = contact.profile().strata.fahrwerk.absinken_m_pro_s;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    let mut best: Option<(f64, DVec3)> = None;
    for turn in [
        FRAC_PI_4,
        -FRAC_PI_4,
        FRAC_PI_2,
        -FRAC_PI_2,
        3. * FRAC_PI_4,
        -3. * FRAC_PI_4,
        PI,
    ] {
        let heading = desired * turn.cos() + right * turn.sin();
        let wanted = (up * cos + heading * sin).normalize() * pos.length();
        let move_result =
            traverse_ground(surface, spec, pos, forward, wanted, heading, 1.0, settle);
        if move_result.blocked.is_some() || !move_result.supported || move_result.fraction < 1.0 {
            continue;
        }
        let score = arc(wanted.normalize(), goal.normalize_or(up), r);
        if best.as_ref().is_none_or(|(old, _)| score < *old) {
            best = Some((score, wanted.normalize()));
        }
    }
    best.map(|(_, dir)| dir)
}

/// On a parking/build preview, actual support is determined before booking.
/// Never buy an object that would initialize inside water/terrain.
pub fn parking_pose(
    contact: &VolumeContact<'_>,
    spec: &ContactSpec,
    direction: DVec3,
    forward: DVec3,
) -> Option<DVec3> {
    let frame = support_frame(contact, spec, direction, forward)?;
    frame
        .obstruction(spec)
        .is_none()
        .then(|| direction.normalize() * (frame.radius_m + spec.abstand_m))
}

pub fn vehicle_parking_pose(
    contact: &VolumeContact<'_>,
    kind: VehicleKind,
    direction: DVec3,
    forward: DVec3,
) -> Option<DVec3> {
    let spec = contact.profile().strata.fahrwerk.vehicle(kind);
    let frame = vehicle_support_frame(contact, spec, kind, direction, forward, 0.0)?;
    frame
        .obstruction(spec)
        .is_none()
        .then(|| direction.normalize() * (frame.radius_m + spec.abstand_m))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Cliff {
        height: f64,
        water: bool,
    }
    impl ContactSurface for Cliff {
        fn reference_radius_m(&self) -> f64 {
            1000.0
        }
        fn sample_step_m(&self) -> f64 {
            0.0125
        }
        fn sample(&self, dir: DVec3) -> Option<GroundSample> {
            let high = dir.x >= 0.0;
            let terrain_radius_m = 1000.0 + if high { self.height } else { 0. };
            Some(GroundSample {
                terrain_radius_m,
                water_radius_m: if self.water && !high {
                    Some(1000.8)
                } else {
                    None
                },
                cleared: true,
            })
        }
    }
    fn spec() -> ContactSpec {
        ContactSpec {
            aufstand_m: vec![[-0.5, -0.5], [-0.5, 0.5], [0.5, -0.5], [0.5, 0.5]],
            stufe_m: 0.25,
            neigung_grad: 20.,
            unebenheit_m: 0.25,
            waten_m: 0.2,
            schwebend: false,
            abstand_m: 0.,
            modell_breite_m: 1.,
        }
    }
    fn point(m: f64, r: f64) -> DVec3 {
        let (sin, cos) = (m / 1000.).sin_cos();
        DVec3::new(sin, cos, 0.) * r
    }
    #[test]
    fn tall_wall_blocks_real_swept_path_and_shallow_step_passes() {
        let s = spec();
        let a = point(-1.5, 1000.);
        let b = point(1.5, 1000.);
        let f = DVec3::X;
        let wall = traverse_ground(
            &Cliff {
                height: 2.0,
                water: false,
            },
            &s,
            a,
            f,
            b,
            f,
            1.,
            2.,
        );
        assert!(wall.blocked.is_some());
        assert!(wall.fraction < 1.);
        assert!(wall.pos.x < 0.);
        let shallow = traverse_ground(
            &Cliff {
                height: 0.06,
                water: false,
            },
            &s,
            a,
            f,
            b,
            f,
            1.,
            2.,
        );
        assert!(shallow.blocked.is_none());
        assert_eq!(shallow.fraction, 1.);
        assert!((shallow.pos.length() - 1000.06).abs() < 0.001);
    }
    #[test]
    fn water_is_not_a_road_but_floating_support_uses_actual_surface() {
        let mut s = spec();
        let world = Cliff {
            height: 0.,
            water: true,
        };
        let dir = point(-2., 1000.);
        let frame = support_frame(&world, &s, dir, DVec3::X).unwrap();
        assert_eq!(frame.obstruction(&s), Some(BlockReason::Water));
        s.schwebend = true;
        s.abstand_m = 0.5;
        let frame = support_frame(&world, &s, dir, DVec3::X).unwrap();
        assert!(frame.obstruction(&s).is_none());
        assert!((frame.radius_m - 1000.8).abs() < 1e-8);
    }
    #[test]
    fn parked_machine_settles_without_invented_horizontal_work() {
        let s = spec();
        let pos = point(-2., 1002.);
        let result = traverse_ground(
            &Cliff {
                height: 0.,
                water: false,
            },
            &s,
            pos,
            DVec3::X,
            pos,
            DVec3::X,
            0.25,
            2.,
        );
        assert_eq!(result.blocked, Some(BlockReason::Settling));
        assert_eq!(result.fraction, 0.);
        assert!((result.pos.length() - 1001.5).abs() < 1e-8);
        assert!(!result.supported);
    }

    struct SideTireRim {
        height: f64,
    }
    impl ContactSurface for SideTireRim {
        fn reference_radius_m(&self) -> f64 {
            1000.
        }
        fn sample_step_m(&self) -> f64 {
            0.0125
        }
        fn sample(&self, dir: DVec3) -> Option<GroundSample> {
            // Vehicle faces +Z, up +Y, local right -X. Rim lies under the
            // OUTER tread of the right rear tire, not its center point.
            let x = -dir.x * 1000.;
            let z = dir.z * 1000.;
            let raised = (x - 1.49).abs() < 0.065 && (z + 1.55).abs() < 0.16;
            Some(GroundSample {
                terrain_radius_m: 1000. + if raised { self.height } else { 0. },
                water_radius_m: None,
                cleared: true,
            })
        }
    }
    #[test]
    fn finite_unimog_tire_shell_checks_lateral_rim_missed_by_four_center_points() {
        let mut spec = spec();
        spec.aufstand_m = vec![[-1.29, -1.55], [1.29, -1.55], [-1.29, 1.55], [1.29, 1.55]];
        spec.stufe_m = 0.42;
        spec.unebenheit_m = 0.32;
        spec.neigung_grad = 34.;
        spec.modell_breite_m = 2.58;
        let shallow = SideTireRim { height: 0.06 };
        let center = support_frame(&shallow, &spec, DVec3::Y, DVec3::Z).unwrap();
        assert_eq!(center.radius_m, 1000.0);
        assert!(center.obstruction(&spec).is_none());
        let corrected =
            vehicle_support_frame(&shallow, &spec, VehicleKind::Unimog, DVec3::Y, DVec3::Z, 0.)
                .unwrap();
        assert!(corrected.obstruction(&spec).is_none());
        assert!(
            corrected.radius_m > 1000.055 && corrected.radius_m < 1000.07,
            "actual tread edge supports safe small rigid rise, not visual clipping"
        );
        let (remaining, _, _) = tire_shell_penetration(
            &shallow,
            &spec,
            VehicleKind::Unimog,
            DVec3::Y,
            DVec3::Z,
            &corrected,
            0.,
        )
        .unwrap();
        assert!(
            remaining <= 1e-5,
            "shell points must be no deeper than actual ground"
        );
        let tall = SideTireRim { height: 0.6 };
        let unsafe_frame =
            vehicle_support_frame(&tall, &spec, VehicleKind::Unimog, DVec3::Y, DVec3::Z, 0.)
                .unwrap();
        assert_eq!(
            unsafe_frame.obstruction(&spec),
            Some(BlockReason::Rough),
            "high adjacent rim is not teleportable"
        );
        let before = DVec3::Y * 1000.;
        let rejected = traverse_vehicle_ground(
            &tall,
            &spec,
            VehicleKind::Unimog,
            0.,
            before,
            DVec3::Z,
            before,
            DVec3::Z,
            1. / 30.,
            2.,
        );
        assert!(rejected.blocked.is_some());
        assert_eq!(
            rejected.pos, before,
            "unsafe initial rim must not teleport vehicle up"
        );
    }

    #[test]
    fn actual_partner_groove_four_axle_centers_clear_but_finite_tires_block() {
        use crate::{
            balancing::Balancing,
            economy::ledger::Ledger,
            planet::{excavation::VolumeHit, volume_round::VolumeRound},
            session::types::*,
            tools::{thermal, use_tool::travel},
            vehicles::fleet::vehicle_supply_tests::vehicle,
        };
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let r = grid.radius();
        let mut ice = thermal::fixture_volume_ice(&values, &grid);
        let mut profile = ice.volume().unwrap().profile.clone();
        profile.strata.relief.start_korridor_radius_m = 100.;
        profile.strata.start[1].dicke_m = 0.8;
        let home = crate::game::home_base::HomeBase::preview(&grid, &values.homebase);
        ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
        let up = {
            let c = VolumeContact::new(&grid, Some(&ice)).unwrap();
            let spec = c.profile().strata.fahrwerk.vehicle(VehicleKind::Unimog);
            let extent = tire_footprint_extent(spec, VehicleKind::Unimog).unwrap();
            let up = uniform_fixture_site(&c, extent)
                .expect("must start in provably untouched uniform starter disk");
            let f = up.any_orthonormal_vector();
            let fast = vehicle_support_frame(&c, spec, VehicleKind::Unimog, up, f, 0.).unwrap();
            let forced = Counted {
                surface: &c,
                calls: std::cell::Cell::new(0),
                proofs: std::cell::Cell::new(0),
                allow_uniform: false,
            };
            let slow =
                vehicle_support_frame(&forced, spec, VehicleKind::Unimog, up, f, 0.).unwrap();
            assert!(
                (fast.radius_m - slow.radius_m).abs() < 1e-9
                    && fast.normal.distance(slow.normal) < 1e-10
            );
            assert_eq!(fast.all_cleared, slow.all_cleared);
            assert_eq!(fast.obstruction(spec), slow.obstruction(spec));
            assert!(forced.calls.get() > 40);
            up
        };
        let forward = up.any_orthonormal_vector();
        let mut ledger = Ledger::default();
        let v = ice.volume_mut().unwrap();
        let thermal = thermal::vehicle_hit(&v.profile, "raumschiff", 8.0 * 2.7 * 20.).unwrap();
        let hit = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::GUEST),
                shape: HitShape::Lane {
                    from: travel(up, forward, -4., r),
                    to: travel(up, forward, 4., r),
                    width_m: 2.7,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            },
            thermal,
        };
        let (report, _) = v.process(&grid, &values, &mut ledger, &[hit]).unwrap();
        assert!(!report.deltas.is_empty());
        let contact = VolumeContact::new(&grid, Some(&ice)).unwrap();
        let spec = contact
            .profile()
            .strata
            .fahrwerk
            .vehicle(VehicleKind::Unimog);
        let extent = tire_footprint_extent(spec, VehicleKind::Unimog).unwrap();
        assert!(
            contact.uniform_flat_radius(up, extent).is_none(),
            "actual changed groove must disable the entire-footprint shortcut"
        );
        assert!(
            uniform_fixture_site(&contact, extent).is_some(),
            "unrelated untouched areas still have exact shortcut"
        );
        let old = support_frame(&contact, spec, up, forward).unwrap();
        assert!(
            old.all_cleared && old.obstruction(spec).is_none(),
            "all four point-only supports are actually excavated"
        );
        let frame =
            vehicle_support_frame(&contact, spec, VehicleKind::Unimog, up, forward, 0.).unwrap();
        assert_eq!(
            frame.obstruction(spec),
            Some(BlockReason::Rough),
            "real unexcavated rim intersects finite tires"
        );
        assert!(frame.radius_m - old.radius_m > 0.5);
        assert!(vehicle_parking_pose(&contact, VehicleKind::Unimog, up, forward).is_none());
        let mut car = vehicle(VehicleKind::Unimog, up * old.radius_m);
        car.forward = forward;
        assert!(!work_ready(&contact, &car));
        let initial_money = ledger.money;
        let before = car.clone();
        constrain_ground(&contact, &before, &mut car, 1. / 30.);
        assert_eq!(
            car.pos, before.pos,
            "old embedded pose must not teleport through rim"
        );
        assert_eq!(ledger.money, initial_money);
    }

    fn uniform_fixture_site(contact: &VolumeContact<'_>, extent: f64) -> Option<DVec3> {
        let anchor = contact.volume.relief.start_direction();
        let right = anchor.any_orthonormal_vector();
        let f = anchor.cross(right);
        let r = contact.grid.radius();
        for meters in [20., 24., 30., 40., 55., 70.] {
            for k in 0..16 {
                let a = k as f64 * std::f64::consts::TAU / 16.;
                let heading = right * a.cos() + f * a.sin();
                let d = crate::tools::use_tool::travel(anchor, heading, meters, r);
                if contact.uniform_flat_radius(d, extent).is_some() {
                    return Some(d);
                }
            }
        }
        None
    }

    /// Count actual authoritative surface queries without mocking any height
    /// or bypassing the real E97 generated column provider.
    struct Counted<'a, S> {
        surface: &'a S,
        calls: std::cell::Cell<u64>,
        proofs: std::cell::Cell<u64>,
        allow_uniform: bool,
    }
    impl<S: ContactSurface> ContactSurface for Counted<'_, S> {
        fn reference_radius_m(&self) -> f64 {
            self.surface.reference_radius_m()
        }
        fn sample_step_m(&self) -> f64 {
            self.surface.sample_step_m()
        }
        fn sample(&self, dir: DVec3) -> Option<GroundSample> {
            self.calls.set(self.calls.get() + 1);
            self.surface.sample(dir)
        }
        fn uniform_flat_radius(&self, dir: DVec3, extent: f64) -> Option<f64> {
            if !self.allow_uniform {
                return None;
            }
            self.proofs.set(self.proofs.get() + 1);
            self.surface.uniform_flat_radius(dir, extent)
        }
    }
    #[test]
    fn actual_flat_30hz_vehicle_shell_workload_has_bounded_queries_and_same_travel() {
        use crate::{
            balancing::Balancing,
            planet::volume_round::VolumeRound,
            tools::{thermal, use_tool::travel},
            vehicles::fleet::vehicle_supply_tests::vehicle,
        };
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let r = grid.radius();
        let mut ice = thermal::fixture_volume_ice(&values, &grid);
        // Controlled wider flat starter avoids a natural field transition in
        // this like-for-like query measurement; unchanged ordinary strata,
        // movement distances, actual model geometry and fixed 30-Hz time.
        let mut profile = ice.volume().unwrap().profile.clone();
        profile.strata.relief.start_korridor_radius_m = 250.;
        let home = crate::game::home_base::HomeBase::preview(&grid, &values.homebase);
        ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
        let contact = VolumeContact::new(&grid, Some(&ice)).unwrap();
        let start = thermal::fixture_work_direction(&ice, &grid, 24.);
        let heading = start.any_orthonormal_vector();
        let mut baseline_total = 0u64;
        let mut shell_total = 0u64;
        let mut baseline_ns = 0u128;
        let mut shell_ns = 0u128;
        let mut fast_total = 0u64;
        let mut fast_ns = 0u128;
        let mut proofs_total = 0u64;
        for kind in [
            VehicleKind::GKlasse,
            VehicleKind::Unimog,
            VehicleKind::Cessna,
        ] {
            let spec = contact.profile().strata.fahrwerk.vehicle(kind);
            let speed = vehicle(kind, start * r).max_speed(&values);
            let dt = 1. / 30.;
            let ds = speed * dt;
            let run = |shell: bool, fast: bool| {
                let counted = Counted {
                    surface: &contact,
                    calls: std::cell::Cell::new(0),
                    proofs: std::cell::Cell::new(0),
                    allow_uniform: fast,
                };
                let now = std::time::Instant::now();
                let mut pos = start * r;
                let mut f = heading;
                for _ in 0..90 {
                    let to = travel(pos.normalize(), f, ds, r);
                    let ff = tangent(to, f).unwrap();
                    let got = if shell {
                        traverse_vehicle_ground(
                            &counted,
                            spec,
                            kind,
                            0.,
                            pos,
                            f,
                            to * r,
                            ff,
                            dt,
                            2.,
                        )
                    } else {
                        traverse_ground(&counted, spec, pos, f, to * r, ff, dt, 2.)
                    };
                    assert!(
                        got.blocked.is_none() && got.supported && got.fraction == 1.0,
                        "normal flat road must remain traversable: {:?}",
                        got.blocked
                    );
                    pos = got.pos;
                    f = got.forward;
                }
                (
                    pos,
                    counted.calls.get(),
                    now.elapsed().as_nanos(),
                    counted.proofs.get(),
                )
            };
            let (old, q0, ns0, _) = run(false, false);
            let (new, q1, ns1, _) = run(true, false);
            let (fast, q2, ns2, proofs) = run(true, true);
            assert!(
                new.distance(fast) < 0.0001,
                "proof shortcut matches the complete shell exactly on ordinary flat movement"
            );
            assert!(
                q2 < q1 && proofs > 0,
                "proven uniform region actually skips expensive shell queries: {q2} vs {q1}, proofs={proofs}"
            );
            assert!(
                old.distance(new) < 0.0001,
                "flat movement geometry unchanged"
            );
            assert!((arc(start, new.normalize(), r) - ds * 90.).abs() < 0.01);
            // Flat no-correction frame = existing 5 point queries + at most
            // 4 x 11 finite tire shell probes. Bounded refinement is only
            // used at actual uneven contact and is separately tested.
            assert!(
                q1 <= q0 * 10,
                "ordinary flat shell query budget bounded {q1} vs {q0}"
            );
            baseline_total += q0;
            shell_total += q1;
            baseline_ns += ns0;
            shell_ns += ns1;
            fast_total += q2;
            fast_ns += ns2;
            proofs_total += proofs;
            println!(
                "E109 actual flat 30Hz {:?}: 90 ticks {:.3}m, point queries={} {:.3}ms, full tire queries={} {:.3}ms, proof-fast queries={} proofs={} {:.3}ms",
                kind,
                ds * 90.,
                q0,
                ns0 as f64 / 1e6,
                q1,
                ns1 as f64 / 1e6,
                q2,
                proofs,
                ns2 as f64 / 1e6
            );
        }
        println!(
            "E109 actual flat 270 fixed vehicle ticks: point queries={} {:.3}ms; full tire queries={} {:.3}ms; proof-fast queries={} proofs={} {:.3}ms. CPU-only measured, no FPS claim.",
            baseline_total,
            baseline_ns as f64 / 1e6,
            shell_total,
            shell_ns as f64 / 1e6,
            fast_total,
            proofs_total,
            fast_ns as f64 / 1e6
        );
    }
}
