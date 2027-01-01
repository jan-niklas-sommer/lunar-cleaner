//! E247 body-space first-person controller for the immutable spherical earth.
//! Streamed meshes never determine collision, heading, or player position.
use crate::{
    preview_world_support::WorldSupport,
    terrain::{ForestTerrain, ForestTerrainSettings, WaterKind},
};
use bevy::math::DVec3;
// One optional Forest pack core, nested so existing narrow standalone module
// roots do not require new declarations. No default capability or owner.
#[path="global_jetpack.rs"]
pub(crate) mod jetpack;
use jetpack::JetpackStep;

// Numeric safety ceiling, not a gameplay speed or cadence.
const MAX_SUBSTEPS: usize = 4096;
const EPS: f64 = 1e-8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovementSettings {
    pub walk_speed_m_s: f64,
    pub sprint_speed_m_s: f64,
    pub crouch_speed_m_s: f64,
    pub stand_eye_m: f64,
    pub crouch_eye_m: f64,
    pub stand_body_m: f64,
    pub crouch_body_m: f64,
    pub gravity_m_s2: f64,
    pub jump_speed_m_s: f64,
    pub step_height_m: f64,
    pub max_dt_s: f64,
    pub max_substep_s: f64,
    pub max_substep_distance_m: f64,
    pub max_pitch_rad: f64,
    /// None keeps every body of water a closed shore. Some lets feet wade and
    /// the buoyancy ring carry the body once the bed is deeper than it floats.
    pub swim: Option<SwimMovement>,
}
/// Values of the shared `[schwimmen]` balance section that decide where a
/// body is. Presentation-only values never enter the authoritative step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwimMovement {
    /// Feet below the water surface while the ring carries the body.
    pub float_depth_m: f64,
    pub speed_m_s: f64,
    pub sprint_speed_m_s: f64,
    /// Restoring acceleration per metre below the floating depth.
    pub buoyancy_s2: f64,
    pub damping_s: f64,
}
impl SwimMovement {
    fn valid(self, body_m: f64) -> bool {
        [
            self.float_depth_m,
            self.speed_m_s,
            self.sprint_speed_m_s,
            self.buoyancy_s2,
            self.damping_s,
        ]
        .into_iter()
        .all(|v| v.is_finite() && v > 0.)
            && self.float_depth_m < body_m
            && self.speed_m_s <= self.sprint_speed_m_s
    }
}
impl MovementSettings {
    pub fn validate(self) -> Result<(), &'static str> {
        for v in [
            self.walk_speed_m_s,
            self.sprint_speed_m_s,
            self.crouch_speed_m_s,
            self.stand_eye_m,
            self.crouch_eye_m,
            self.stand_body_m,
            self.crouch_body_m,
            self.gravity_m_s2,
            self.jump_speed_m_s,
            self.max_dt_s,
            self.max_substep_s,
            self.max_substep_distance_m,
            self.max_pitch_rad,
        ] {
            if !v.is_finite() || v <= 0. {
                return Err("invalid movement settings");
            }
        }
        if !self.step_height_m.is_finite()
            || self.step_height_m < 0.
            || self.crouch_eye_m > self.stand_eye_m
            || self.stand_eye_m > self.stand_body_m
            || self.crouch_eye_m > self.crouch_body_m
            || self.crouch_body_m > self.stand_body_m
            || self.max_pitch_rad >= std::f64::consts::FRAC_PI_2
            || self.swim.is_some_and(|s| {
                !s.valid(self.stand_eye_m)
                    // The spring must stay stable within one bounded substep.
                    || s.buoyancy_s2 * self.max_substep_s * self.max_substep_s > 0.25
                    || s.damping_s * self.max_substep_s > 0.5
            })
            || self.max_dt_s / self.max_substep_s > MAX_SUBSTEPS as f64
        {
            return Err("invalid movement geometry or simulation bound");
        }
        Ok(())
    }
    pub fn eye(self, crouched: bool) -> f64 {
        if crouched {
            self.crouch_eye_m
        } else {
            self.stand_eye_m
        }
    }
    pub fn body(self, crouched: bool) -> f64 {
        if crouched {
            self.crouch_body_m
        } else {
            self.stand_body_m
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MovementInput {
    pub forward: f64,
    pub right: f64,
    pub sprint: bool,
    pub crouch: bool,
    pub jump_pressed: bool,
    /// Positive yaw turns towards camera-right; positive pitch looks up.
    pub yaw_rad: f64,
    pub pitch_rad: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPose {
    pub origin_body: DVec3,
    pub forward: DVec3,
    /// Radial camera-up for look_to and horizon preservation.
    pub up: DVec3,
    pub right: DVec3,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MovementStep {
    pub advanced_m: f64,
    pub simulated_dt_s: f64,
    pub blocked: bool,
    pub jumped: bool,
    pub landed: bool,
    /// The ring took over the body in this step.
    pub entered_water: bool,
    pub substeps: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlobalMovement {
    radius_m: f64,
    seed: u64,
    terrain_settings: ForestTerrainSettings,
    direction: DVec3,
    heading: DVec3,
    pitch: f64,
    foot_radius_m: f64,
    vertical_speed_m_s: f64,
    grounded: bool,
    crouched: bool,
    swimming: bool,
    distance_m: f64,
}
/// Bed depth beyond the floating depth before feet leave the ground. Avoids
/// alternating between both states exactly at the floating depth.
const FLOAT_OFF_M: f64 = 0.03;
fn unit(v: DVec3) -> Option<DVec3> {
    let m = v.abs().max_element();
    (v.is_finite() && m > 0.).then(|| (v / m).normalize())
}
fn tangent(v: DVec3, up: DVec3) -> Option<DVec3> {
    unit(v - up * v.dot(up))
}
fn dry_support(terrain:&ForestTerrain,support:&WorldSupport,dir:DVec3,foot_radius:f64,max_step_m:f64)->Option<f64>{
    // Movement needs the exact water classification, not the four extra
    // elevation probes in a complete terrain normal.
    if terrain.water_kind(dir)? != WaterKind::Dry {
        return None;
    }
    support
        .support_radius_for_foot(terrain,dir,foot_radius,max_step_m)
        .filter(|r| r.is_finite() && *r > 0.)
}

/// Walkable support and, over a lake, the surface radius of its water.
/// Without swimming only dry ground exists, exactly as before.
fn ground(
    terrain: &ForestTerrain,
    support: &WorldSupport,
    settings: &MovementSettings,
    dir: DVec3,
    foot_radius: f64,
    max_step_m: f64,
) -> Option<(f64, Option<f64>)> {
    if settings.swim.is_none() {
        return Some((dry_support(terrain, support, dir, foot_radius, max_step_m)?, None));
    }
    // Same classification and lake-surface expression as TerrainSample;
    // keep the actual floor and the strict above-floor water test unchanged.
    let water = (terrain.water_kind(dir)? == WaterKind::Lake)
        .then_some(terrain.radius_m() + terrain.settings().lake_level_m);
    let floor = support
        .support_radius_for_foot(terrain, dir, foot_radius, max_step_m)
        .filter(|r| r.is_finite() && *r > 0.)?;
    Some((floor, water.filter(|w| *w > floor)))
}

/// Exact great-circle advance, with heading parallel-transported through the
/// same rotation. Unlike a longitude or projected compass, no seam/pole reset.
fn advance(dir: DVec3, heading: DVec3, motion: DVec3, angle: f64) -> (DVec3, DVec3) {
    let (sin, cos) = angle.sin_cos();
    let next = (dir * cos + motion * sin).normalize();
    let next_motion = motion * cos - dir * sin;
    let binormal = dir.cross(motion);
    let next_heading = next_motion * heading.dot(motion) + binormal * heading.dot(binormal);
    (next, tangent(next_heading, next).unwrap())
}
impl GlobalMovement {
    pub fn new(
        terrain: &ForestTerrain,
        support: &WorldSupport,
        direction: DVec3,
        heading: DVec3,
        pitch: f64,
        settings: &MovementSettings,
    ) -> Result<Self, &'static str> {
        settings.validate()?;
        let direction = unit(direction).ok_or("invalid player direction")?;
        let heading = tangent(heading, direction).ok_or("invalid tangent heading")?;
        if !pitch.is_finite() {
            return Err("invalid pitch");
        }
        let foot = support
            .walkable_ground(terrain, direction)
            .ok_or("spawn not on dry walkable support")?;
        Ok(Self {
            radius_m: terrain.radius_m(),
            seed: terrain.seed(),
            terrain_settings: terrain.settings(),
            direction,
            heading,
            pitch: pitch.clamp(-settings.max_pitch_rad, settings.max_pitch_rad),
            foot_radius_m: foot.length(),
            vertical_speed_m_s: 0.,
            grounded: true,
            crouched: false,
            swimming: false,
            distance_m: 0.,
        })
    }
    /// Restore a host-retained, already authenticated grounded checkpoint.
    /// The exact nearby support must still exist at the old radial height.
    /// Unlike a fresh spawn, explicitly allow a paid deck/arch floor above
    /// the original terrain without snapping through it or to the ground.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_at_retained_support(
        terrain: &ForestTerrain,
        support: &WorldSupport,
        direction: DVec3,
        heading: DVec3,
        pitch: f64,
        retained_radius_m: f64,
        tolerance_m: f64,
        settings: &MovementSettings,
    ) -> Result<Self, &'static str> {
        settings.validate()?;
        let direction = unit(direction).ok_or("invalid retained direction")?;
        let heading = tangent(heading, direction).ok_or("invalid retained heading")?;
        if !pitch.is_finite() || !retained_radius_m.is_finite()
            || retained_radius_m <= 0. || !tolerance_m.is_finite()
            || tolerance_m < 0. || tolerance_m > 0.35
            || terrain.water_kind(direction) != Some(WaterKind::Dry) {
            return Err("invalid retained grounded checkpoint");
        }
        let foot_radius_m = support
            .support_radius_for_foot(terrain, direction, retained_radius_m, tolerance_m)
            .filter(|&r| r.is_finite() && r > 0.
                && (r-retained_radius_m).abs() <= tolerance_m)
            .ok_or("retained checkpoint support no longer exists")?;
        let foot = direction * foot_radius_m;
        // A retained checkpoint has no serialized crouch/air state. Require
        // actual standing clearance; do not silently restore into a low roof.
        if support.movement_blocked(foot, foot, settings.stand_body_m, 0.) {
            return Err("retained checkpoint body is obstructed");
        }
        Ok(Self {
            radius_m: terrain.radius_m(),
            seed: terrain.seed(),
            terrain_settings: terrain.settings(),
            direction,
            heading,
            pitch: pitch.clamp(-settings.max_pitch_rad, settings.max_pitch_rad),
            foot_radius_m,
            vertical_speed_m_s: 0.,
            grounded: true,
            crouched: false,
            swimming: false,
            distance_m: 0.,
        })
    }

    pub fn direction(self) -> DVec3 {
        self.direction
    }
    pub fn heading(self) -> DVec3 {
        self.heading
    }
    pub fn pitch(self) -> f64 {
        self.pitch
    }
    pub fn foot_body(self) -> DVec3 {
        self.direction * self.foot_radius_m
    }
    pub fn distance_m(self) -> f64 {
        self.distance_m
    }
    pub fn grounded(self) -> bool {
        self.grounded
    }
    pub fn crouched(self) -> bool {
        self.crouched
    }
    /// The buoyancy ring carries the body; feet have no ground.
    pub fn swimming(self) -> bool {
        self.swimming
    }
    pub fn vertical_speed_m_s(self) -> f64 {
        self.vertical_speed_m_s
    }
    pub fn camera_pose(self, settings: &MovementSettings) -> CameraPose {
        CameraPose {
            origin_body: self.direction * (self.foot_radius_m + settings.eye(self.crouched)),
            forward: self.heading * self.pitch.cos() + self.direction * self.pitch.sin(),
            up: self.direction,
            right: self.heading.cross(self.direction).normalize(),
        }
    }

    /// The caller provides a native decoration/body-collision callback for
    /// trunks and other non-building obstacles. True means blocked. Cabin
    /// collision is always WorldSupport's actual conservative authored
    /// standing envelope; crouch lowers eye/body for additional obstacles,
    /// never grants permission to pass through an authored cabin wall.
    pub fn step(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        settings: &MovementSettings,
        input: MovementInput,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, f64) -> bool,
    ) -> Result<MovementStep, &'static str> {
        // Legacy adapter: preserve the exact queried endpoint, call order,
        // body height and authored-support short circuit.
        self.step_with_sweep(terrain,support,settings,input,dt_s,|_,to,h|obstacle(to,h))
    }

    /// The one actual movement integrator with explicit trusted candidate
    /// start/end body feet. Static stance/current-pose reads use from == to.
    /// The caller must test the actual capsule across this segment (including
    /// its radial orientation), not infer motion from preceding callback
    /// invocations: rejected candidates do not advance the start.
    pub(crate) fn step_with_sweep(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        settings: &MovementSettings,
        input: MovementInput,
        dt_s: f64,
        obstacle: impl FnMut(DVec3, DVec3, f64) -> bool,
    ) -> Result<MovementStep, &'static str> {
        // Every existing caller retains the exact historical None branch.
        self.step_with_sweep_jetpack(terrain,support,settings,input,dt_s,obstacle,None)
    }

    /// Optional paid-owner seam for the single existing movement integrator.
    /// A future owner must prove purchased entitlement, current held lease,
    /// actor and actual scene before supplying the checked pack. The regular
    /// jump input alone never creates thrust, reserve or ownership.
    pub(crate) fn step_with_sweep_jetpack(
        &mut self,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        settings: &MovementSettings,
        input: MovementInput,
        dt_s: f64,
        mut obstacle: impl FnMut(DVec3, DVec3, f64) -> bool,
        mut jetpack:Option<JetpackStep<'_>>,
    ) -> Result<MovementStep, &'static str> {
        settings.validate()?;
        if let Some(pack)=jetpack.as_ref(){pack.validate(settings)?;}
        if terrain.radius_m().to_bits() != self.radius_m.to_bits()
            || terrain.seed() != self.seed
            || terrain.settings() != self.terrain_settings
        {
            return Err("foreign movement terrain profile");
        }
        if !dt_s.is_finite()
            || dt_s < 0.
            || !input.forward.is_finite()
            || !input.right.is_finite()
            || !input.yaw_rad.is_finite()
            || !input.pitch_rad.is_finite()
        {
            return Err("invalid movement input");
        }
        let dt = dt_s.min(settings.max_dt_s);
        let depth = settings
            .swim
            .and_then(|_| ground(terrain, support, settings, self.direction, self.foot_radius_m, settings.step_height_m + EPS)?.1)
            .map_or(0., |water| (water - self.foot_radius_m).max(0.));
        // Nobody crouches with the head under water.
        let crouch = input.crouch && !self.swimming && depth < settings.crouch_eye_m * 0.5;
        // Decide timestep bound before mutating state. Both radial and
        // horizontal movement are included, even on a large falling frame.
        let dry_speed = if crouch {
            settings.crouch_speed_m_s
        } else if input.sprint {
            settings.sprint_speed_m_s
        } else {
            settings.walk_speed_m_s
        };
        // Water slows feet gradually down to the paddling speed.
        let speed = settings.swim.map_or(dry_speed, |s| {
            let paddle = if input.sprint { s.sprint_speed_m_s } else { s.speed_m_s };
            let wet = if self.swimming { 1. } else { (depth / s.float_depth_m).min(1.) };
            dry_speed + (paddle - dry_speed) * wet
        });
        // The optional selected air-speed/vertical cap participate in the
        // same exact existing step-distance bound. None keeps the old
        // arithmetic; validated net boost acceleration cannot exceed g.
        let vertical_speed_bound=self.vertical_speed_m_s.abs().max(settings.jump_speed_m_s);
        let vertical_speed_bound=jetpack.as_ref().map_or(vertical_speed_bound,|p|vertical_speed_bound.max(p.vertical_bound()));
        let vertical_bound=(vertical_speed_bound+settings.gravity_m_s2*dt)*dt;
        let horizontal_bound=jetpack.as_ref().map_or(speed,|p|p.horizontal_bound(speed));
        let n = (dt / settings.max_substep_s)
            .max(horizontal_bound * dt / settings.max_substep_distance_m)
            .max(vertical_bound / settings.max_substep_distance_m)
            .ceil() as usize;
        if n > MAX_SUBSTEPS || horizontal_bound * dt / self.radius_m >= std::f64::consts::PI {
            return Err("movement step exceeds bounded simulation");
        }
        let right = self.heading.cross(self.direction).normalize();
        self.heading = tangent(
            self.heading * input.yaw_rad.cos() + right * input.yaw_rad.sin(),
            self.direction,
        )
        .unwrap();
        self.pitch =
            (self.pitch + input.pitch_rad).clamp(-settings.max_pitch_rad, settings.max_pitch_rad);
        // Standing up into extra native geometry is not allowed.
        let standing_foot = self.foot_body();
        if crouch || !support.movement_blocked(
            standing_foot, standing_foot, settings.stand_body_m, 0.,
        ) && !obstacle(standing_foot, standing_foot, settings.stand_body_m)
        {
            self.crouched = crouch;
        }
        let body = settings.body(self.crouched);
        let speed = if self.crouched {
            settings.crouch_speed_m_s
        } else {
            speed
        };
        let f = input.forward.clamp(-1., 1.);
        let r = input.right.clamp(-1., 1.);
        let strength = f.hypot(r).min(1.);
        let mut result = MovementStep {
            simulated_dt_s: dt,
            substeps: n,
            ..Default::default()
        };
        if n == 0 {
            if let Some(pack)=jetpack.as_mut(){pack.stop();}
            return Ok(result);
        }
        let h = dt / n as f64;
        let blocked=|from:DVec3,to:DVec3,step_cap:f64,obstacle:&mut dyn FnMut(DVec3,DVec3,f64)->bool|{
            // Existing cabin/base endpoint/standing checks remain exact.
            // Paid stations alone have a real height-aware solid sweep with
            // a grounded step tolerance and absolutely no airborne step.
            support.movement_blocked(from,to,body,step_cap)||obstacle(from,to,body)
        };
        for i in 0..n {
            let current_cap = if self.grounded { settings.step_height_m + EPS } else { EPS };
            let Some((current_support, water)) =
                ground(terrain, support, settings, self.direction, self.foot_radius_m, current_cap)
            else {
                result.blocked = true;
                if let Some(pack)=jetpack.as_mut(){pack.stop();}
                break;
            };
            if let (true, Some(swim), Some(water)) = (self.grounded, settings.swim, water)
                && water - current_support > swim.float_depth_m + FLOAT_OFF_M
                && water - self.foot_radius_m > swim.float_depth_m - settings.step_height_m
            {
                self.grounded = false;
                self.swimming = true;
                self.vertical_speed_m_s = 0.;
                result.entered_water = true;
            }
            // Support can be reloaded by streaming, but cannot teleport the
            // player through a newly arrived wall or high floor.
            if self.grounded {
                let dr = current_support - self.foot_radius_m;
                if dr.abs() <= settings.step_height_m + EPS
                    && !blocked(self.foot_body(),self.direction*current_support,settings.step_height_m,&mut obstacle)
                {
                    self.foot_radius_m = current_support;
                } else if dr < -settings.step_height_m {
                    self.grounded = false;
                    self.vertical_speed_m_s = 0.;
                }else if dr>settings.step_height_m||blocked(self.foot_body(),self.foot_body(),0.,&mut obstacle){
                    result.blocked = true;
                    if let Some(pack)=jetpack.as_mut(){pack.stop();}
                    break;
                }
            }
            // Exactly once per real checked substep. Regeneration is on
            // actual dry supported ground, not on submerged feet/swim; the
            // original jump starts separately and hold delay is airborne.
            let (mut boost,substep_speed)=if let Some(pack)=jetpack.as_mut(){
                let dry=!self.swimming&&water.is_none_or(|w|self.foot_radius_m>=w);
                let output=pack.substep(self.grounded,dry,!self.crouched,self.vertical_speed_m_s,settings.gravity_m_s2,speed,h)?;
                (output.boost_m_s2,output.horizontal_m_s)
            }else{(0.,speed)};
            if i == 0 && input.jump_pressed && self.grounded {
                self.grounded = false;
                self.vertical_speed_m_s = settings.jump_speed_m_s;
                result.jumped = true;
            }
            if strength > 0. {
                let motion = tangent(
                    self.heading * f + self.heading.cross(self.direction) * r,
                    self.direction,
                )
                .unwrap();
                let metres = substep_speed * h * strength;
                let (next, next_heading) =
                    advance(self.direction, self.heading, motion, metres / self.radius_m);
                // A swimmer climbs the shore with the same step as a walker.
                let target_cap = if self.grounded || self.swimming { settings.step_height_m + EPS } else { EPS };
                if let Some((target_support, _)) =
                    ground(terrain, support, settings, next, self.foot_radius_m, target_cap)
                {
                    let rise = target_support - self.foot_radius_m;
                    let (target_foot, stays_grounded) =
                        if self.grounded && rise.abs() <= settings.step_height_m + EPS {
                            (target_support, true)
                        } else {
                            (self.foot_radius_m, false)
                        };
                    let too_high = if self.grounded {
                        rise > settings.step_height_m + EPS
                    } else if self.swimming {
                        // A swimmer puts a foot on the rising bed.
                        rise > settings.step_height_m + EPS
                    } else {
                        rise > EPS
                    };
                    let (target_foot, stays_grounded) =
                        if self.swimming && rise > 0. && !too_high {
                            (target_support, true)
                        } else {
                            (target_foot, stays_grounded)
                        };
                    let collision_step = if (self.grounded || self.swimming) && stays_grounded { settings.step_height_m } else { 0. };
                    if !too_high && !blocked(self.foot_body(), next * target_foot, collision_step, &mut obstacle) {
                        self.direction = next;
                        self.heading = next_heading;
                        self.foot_radius_m = target_foot;
                        self.grounded = stays_grounded;
                        if stays_grounded {
                            self.swimming = false;
                            self.vertical_speed_m_s = 0.;
                        }
                        self.distance_m += metres;
                        result.advanced_m += metres;
                    } else {
                        result.blocked = true;
                    }
                } else {
                    result.blocked = true;
                }
            }
            if !self.grounded {
                // Resolve only the floor below the actual previous foot.
                // An overhead deck is not a landing plane for a player
                // jumping or falling underneath it. True underside solid
                // collision is checked against the radial movement below.
                let Some((floor, water)) =
                    ground(terrain, support, settings, self.direction, self.foot_radius_m, EPS)
                else {
                    result.blocked = true;
                    if let Some(pack)=jetpack.as_mut(){pack.stop();}
                    break;
                };
                let old = self.foot_radius_m;
                // The horizontal candidate may have reached water in this
                // very substep. No upward pack boost or continuing thrust
                // is shown from a submerged/immersed actual body. A prior
                // valid dry attempted substep may have burned reserve.
                if jetpack.is_some()&&(self.swimming||water.is_some_and(|w|old<w)){
                    boost=0.;if let Some(pack)=jetpack.as_mut(){pack.stop();}
                }
                let v = self.vertical_speed_m_s;
                let buoyant = settings
                    .swim
                    .zip(water)
                    .filter(|(s, w)| *w - floor > s.float_depth_m && old < *w);
                let (target, next_v) = if let Some((s, water)) = buoyant {
                    // Partly immersed bodies only lose weight; below the
                    // floating depth the ring pushes back up.
                    let over = old - (water - s.float_depth_m);
                    let lift = if over >= 0. {
                        -settings.gravity_m_s2 * (over / s.float_depth_m).min(1.)
                    } else {
                        -s.buoyancy_s2 * over
                    };
                    let next_v = (v + lift * h) / (1. + s.damping_s * h);
                    if over < settings.step_height_m && !self.swimming {
                        self.swimming = true;
                        // This step's actual collision capsule still uses
                        // the current stance. Never expand it merely because
                        // buoyancy started: the next movement step requests
                        // standing and proves real clearance before doing so.
                        result.entered_water = true;
                    }
                    if over.abs() < 1e-4 && next_v.abs() < 1e-3 {
                        (water - s.float_depth_m, 0.)
                    } else {
                        (old + next_v * h, next_v)
                    }
                } else {
                    self.swimming = false;
                    if boost>0.{
                        let acceleration=boost-settings.gravity_m_s2;
                        (old+v*h+0.5*acceleration*h*h,v+acceleration*h)
                    }else{
                        // Deliberately keep the previous exact None/zero
                        // arithmetic and its accepted endpoint order.
                        (
                            old + v * h - 0.5 * settings.gravity_m_s2 * h * h,
                            v - settings.gravity_m_s2 * h,
                        )
                    }
                };
                let landing = next_v <= 0. && target <= floor;
                let new_r = if landing { floor } else { target };
                if blocked(self.foot_body(),self.direction*new_r,0.,&mut obstacle){
                    result.blocked = true;
                    // Any rejected vertical sweep stops momentum at the last
                    // accepted body, including a downward hit on a solid that
                    // is not a walkable floor. Do not accumulate hypothetical
                    // fall velocity while the foot is physically blocked.
                    // Grounded remains false without the real floor landing.
                    self.vertical_speed_m_s = 0.;
                } else {
                    self.foot_radius_m = new_r;
                    self.vertical_speed_m_s = if landing { 0. } else { next_v };
                    if landing {
                        self.grounded = true;
                        self.swimming = false;
                        result.landed = true;
                        if let Some(pack)=jetpack.as_mut(){pack.stop();}
                    }
                }
            }else if let Some(pack)=jetpack.as_mut(){
                // A step from a swimming body onto actual dry support is a
                // landing too; release stale thrust immediately.
                pack.stop();
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        layout::{ForestLayout, ForestLayoutSettings},
        preview_world_placements::place_village,
    };
    fn settings() -> MovementSettings {
        MovementSettings {
            walk_speed_m_s: 3.5,
            sprint_speed_m_s: 6.,
            crouch_speed_m_s: 1.5,
            stand_eye_m: 1.68,
            crouch_eye_m: 0.43,
            stand_body_m: 1.74,
            crouch_body_m: 0.65,
            gravity_m_s2: 9.81,
            jump_speed_m_s: 4.5,
            step_height_m: 0.25,
            max_dt_s: 0.2,
            max_substep_s: 0.025,
            max_substep_distance_m: 0.1,
            max_pitch_rad: 1.35,
            swim: None,
        }
    }
    fn flat() -> ForestTerrain {
        ForestTerrain::with_settings(
            42,
            2000.,
            ForestTerrainSettings {
                broad_amplitude_m: 0.,
                hill_amplitude_m: 0.,
                detail_amplitude_m: 0.,
                mean_elevation_m: 8.,
                ..Default::default()
            },
        )
        .unwrap()
    }
    fn arc(a: DVec3, b: DVec3, r: f64) -> f64 {
        a.cross(b).length().atan2(a.dot(b)) * r
    }
    #[test]
    fn selected_original_jetpack_uses_existing_actual_sweep_and_reserve() {
        use jetpack::{FrozenJetpackProfile,ConfirmedJetpackReserve,JetpackReserveRecord,JetpackStep};
        let t=flat();let support=WorldSupport::default();let cfg=settings();
        let profile=FrozenJetpackProfile::from_toml(include_str!("../../assets/balancing.toml"),&cfg).unwrap();
        assert!(ConfirmedJetpackReserve::from_confirmed_record(&profile,JetpackReserveRecord{reserve_bits:f64::NAN.to_bits(),ignition_sequence:0}).is_err());
        let initial=JetpackReserveRecord{reserve_bits:profile.reserve_capacity_s().to_bits(),ignition_sequence:0};
        let mut reserve=ConfirmedJetpackReserve::from_confirmed_record(&profile,initial).unwrap();
        let mut pack=GlobalMovement::new(&t,&support,DVec3::X,DVec3::Z,0.,&cfg).unwrap();
        let mut old=pack;let mut swept=0;
        let jump=MovementInput{jump_pressed:true,..Default::default()};
        pack.step_with_sweep_jetpack(&t,&support,&cfg,jump,0.1,|_,_,_|{swept+=1;false},
            Some(JetpackStep::from_confirmed_owner(&profile,&mut reserve,true))).unwrap();
        old.step_with_sweep(&t,&support,&cfg,jump,0.1,|_,_,_|false).unwrap();
        assert_eq!(reserve.record(),initial);assert_eq!(reserve.thrust(),0.);
        for _ in 0..3{
            pack.step_with_sweep_jetpack(&t,&support,&cfg,MovementInput::default(),0.1,|_,_,_|{swept+=1;false},
                Some(JetpackStep::from_confirmed_owner(&profile,&mut reserve,true))).unwrap();
            old.step_with_sweep(&t,&support,&cfg,MovementInput::default(),0.1,|_,_,_|false).unwrap();
        }
        assert!(swept>0);assert!(pack.foot_body().length()>old.foot_body().length());
        assert!(reserve.reserve_fraction(&profile)<1.&&reserve.thrust()>0.&&reserve.record().ignition_sequence==1);
        let retained=reserve.record();
        pack.step_with_sweep_jetpack(&t,&support,&cfg,MovementInput::default(),0.,|_,_,_|false,
            Some(JetpackStep::from_confirmed_owner(&profile,&mut reserve,false))).unwrap();
        assert_eq!(reserve.record(),retained);assert_eq!(reserve.thrust(),0.);
        let mut grounded=GlobalMovement::new(&t,&support,DVec3::X,DVec3::Z,0.,&cfg).unwrap();
        grounded.step_with_sweep_jetpack(&t,&support,&cfg,MovementInput::default(),0.1,|_,_,_|false,
            Some(JetpackStep::from_confirmed_owner(&profile,&mut reserve,false))).unwrap();
        assert!(f64::from_bits(reserve.record().reserve_bits)>f64::from_bits(retained.reserve_bits));
        // Restoring actual consumed reserve never restores a held plume.
        let cold=ConfirmedJetpackReserve::from_confirmed_record(&profile,reserve.record()).unwrap();
        assert_eq!(cold.record(),reserve.record());assert_eq!(cold.thrust(),0.);
    }
    #[test]
    fn legacy_endpoint_adapter_preserves_queries_and_state() {
        let t=flat();let support=WorldSupport::default();let cfg=settings();
        let mut endpoint=GlobalMovement::new(&t,&support,DVec3::X,DVec3::Z,0.,&cfg).unwrap();
        let mut swept=endpoint;
        for input in [
            MovementInput{forward:1.,..Default::default()},
            MovementInput{forward:1.,crouch:true,..Default::default()},
            MovementInput{jump_pressed:true,forward:1.,..Default::default()},
            MovementInput::default(),
        ] {
            let (mut old_calls,mut new_calls)=(Vec::new(),Vec::new());
            let old=endpoint.step(&t,&support,&cfg,input,0.1,|to,h|{
                old_calls.push((to,h));to.z>0.28
            }).unwrap();
            let new=swept.step_with_sweep(&t,&support,&cfg,input,0.1,|_,to,h|{
                new_calls.push((to,h));to.z>0.28
            }).unwrap();
            assert_eq!(old_calls,new_calls);assert_eq!(old,new);assert_eq!(endpoint,swept);
        }
    }

    #[test]
    fn actual_sweep_candidates_never_inherit_rejected_endpoints() {
        let t=flat();let support=WorldSupport::default();let mut cfg=settings();
        cfg.max_substep_distance_m=1.;cfg.max_substep_s=0.025;
        let mut p=GlobalMovement::new(&t,&support,DVec3::X,DVec3::Z,0.,&cfg).unwrap();
        let before=p.foot_body();
        let input=MovementInput{forward:1.,..Default::default()};
        let mut old=p;
        let mut checked=0;
        // A thin barrier at z=.03 lies between actual clear endpoints.
        let old_step=old.step(&t,&support,&cfg,input,0.02,|to,_|(0.029..=0.031).contains(&to.z)).unwrap();
        assert!(old_step.advanced_m>0.&&old.foot_body().z>0.031);
        for _ in 0..2 {
            let step=p.step_with_sweep(&t,&support,&cfg,input,0.02,|from,to,h|{
                assert_eq!(from,before);assert_eq!(h,cfg.stand_body_m);
                if from!=to {checked+=1;}
                from.z<0.03&&to.z>0.03
            }).unwrap();
            assert!(step.blocked&&step.advanced_m==0.);
            assert_eq!(p.foot_body(),before);
        }
        assert_eq!(checked,2);
        // Vertical movement also passes a real start, not only landing
        // endpoints. Rejecting the rise preserves the last safe foot.
        let step=p.step_with_sweep(&t,&support,&cfg,MovementInput{jump_pressed:true,..Default::default()},0.02,|from,to,_|{
            assert_eq!(from,before);to.length()>from.length()+0.01
        }).unwrap();
        assert!(step.jumped&&step.blocked);assert_eq!(p.foot_body(),before);
        assert!(p.step_with_sweep(&t,&support,&cfg,MovementInput::default(),0.02,|_,_,_|false).unwrap().landed);
        assert!(p.grounded());
    }

    #[test]
    fn blocked_downward_non_support_sweep_cannot_accumulate_fall_velocity() {
        let t = flat();
        let support = WorldSupport::default();
        let cfg = settings();
        let mut p = GlobalMovement::new(&t, &support, DVec3::X, DVec3::Z, 0., &cfg).unwrap();
        let ground = p.foot_body().length();
        p.step_with_sweep(&t, &support, &cfg,
            MovementInput { jump_pressed:true, ..Default::default() }, 0.20, |_,_,_| false).unwrap();
        assert!(!p.grounded() && p.foot_body().length() > ground+0.3);
        // Solid obstacle deliberately absent from the floor/support registry.
        // The rejected real descending sweep must not land or advance.
        let mut held = None;
        for _ in 0..250 { // 50s against the same physical blocker
            let tick = p.step_with_sweep(&t, &support, &cfg, MovementInput::default(),
                0.20, |from,to,_| to.length() < from.length()).unwrap();
            if tick.blocked {
                let previous = held.get_or_insert(p.foot_body());
                assert_eq!(*previous, p.foot_body());
                assert_eq!(p.vertical_speed_m_s(), 0.);
                assert!(!p.grounded());
            }
        }
        let prior = held.expect("jump actually reached blocked descent");
        let tick = p.step_with_sweep(&t, &support, &cfg, MovementInput::default(),
            0.02, |_,_,_| false).unwrap();
        assert!(!tick.landed && !p.grounded());
        assert!((prior.length()-p.foot_body().length()) < 0.005);
        assert!(p.vertical_speed_m_s() > -0.21);
    }

    #[test]
    fn actual_spherical_720m_seam_and_pole_walk_parallel_transport() {
        let t = flat();
        let support = WorldSupport::default();
        let cfg = settings();
        let start = DVec3::new(0.82, 0., 0.57).normalize();
        let heading = tangent(DVec3::Z, start).unwrap();
        let mut a = GlobalMovement::new(&t, &support, start, heading, 0., &cfg).unwrap();
        let mut b = a;
        let input = MovementInput {
            forward: 1.,
            sprint: true,
            ..Default::default()
        };
        for _ in 0..1200 {
            a.step(&t, &support, &cfg, input, 0.1, |_, _| false)
                .unwrap();
        }
        for _ in 0..4800 {
            b.step(&t, &support, &cfg, input, 0.025, |_, _| false)
                .unwrap();
        }
        let expected = advance(start, heading, heading, 720. / t.radius_m());
        assert!(a.direction().distance(expected.0) < 1e-10);
        assert!(a.heading().distance(expected.1) < 1e-10);
        assert!((a.distance_m() - 720.).abs() < 1e-8);
        assert!((arc(start, a.direction(), t.radius_m()) - 720.).abs() < 1e-7);
        assert!(a.direction().z > a.direction().x);
        assert!(a.foot_body().distance(b.foot_body()) < 1e-7);
        assert!(a.heading().distance(b.heading()) < 1e-9);
        let start = DVec3::new(0.08, 1., 0.).normalize();
        let heading = tangent(DVec3::Y, start).unwrap();
        let mut pole = GlobalMovement::new(&t, &support, start, heading, 0., &cfg).unwrap();
        for _ in 0..400 {
            pole.step(&t, &support, &cfg, input, 0.1, |_, _| false)
                .unwrap();
        }
        assert!(pole.direction().x < 0.);
        assert!(pole.heading().dot(pole.direction()).abs() < 1e-12);
        assert!(
            pole.heading()
                .distance(advance(start, heading, heading, 240. / t.radius_m()).1)
                < 1e-10
        );
        assert!(pole.grounded());
        println!(
            "GLOBAL_MOVEMENT_ROUTE seam_distance_m={:.8} pole_distance_m={:.8}",
            a.distance_m(),
            pole.distance_m()
        );
    }

    #[test]
    fn obstacle_stance_jump_landing_and_dt_bounds() {
        let t = flat();
        let support = WorldSupport::default();
        let cfg = settings();
        let mut p = GlobalMovement::new(&t, &support, DVec3::X, DVec3::Z, 0., &cfg).unwrap();
        let input = MovementInput {
            forward: 1.,
            ..Default::default()
        };
        let mut hit = false;
        for _ in 0..25 {
            let r = p
                .step(&t, &support, &cfg, input, 0.1, |body, _| body.z > 3.)
                .unwrap();
            hit |= r.blocked;
        }
        assert!(hit && p.foot_body().z <= 3. && p.foot_body().z > 2.8);
        let old = p.foot_body();
        p.step(
            &t,
            &support,
            &cfg,
            MovementInput {
                crouch: true,
                ..Default::default()
            },
            0.1,
            |_, _| false,
        )
        .unwrap();
        assert!(p.crouched());
        assert!((p.camera_pose(&cfg).origin_body.distance(old) - cfg.crouch_eye_m).abs() < 1e-8);
        p.step(&t, &support, &cfg, MovementInput::default(), 0.1, |_, h| {
            h > cfg.crouch_body_m
        })
        .unwrap();
        assert!(p.crouched());
        p.step(&t, &support, &cfg, MovementInput::default(), 0.1, |_, _| {
            false
        })
        .unwrap();
        assert!(!p.crouched());
        let start = p.foot_body().length();
        let mut q = p;
        let jump = MovementInput {
            jump_pressed: true,
            ..Default::default()
        };
        assert!(
            p.step(&t, &support, &cfg, jump, 0.1, |_, _| false)
                .unwrap()
                .jumped
        );
        assert!(
            q.step(&t, &support, &cfg, jump, 0.025, |_, _| false)
                .unwrap()
                .jumped
        );
        for _ in 0..3 {
            q.step(
                &t,
                &support,
                &cfg,
                MovementInput::default(),
                0.025,
                |_, _| false,
            )
            .unwrap();
        }
        assert!((p.foot_body().length() - q.foot_body().length()).abs() < 1e-9);
        assert!(p.foot_body().length() > start);
        let mut landed = false;
        for _ in 0..15 {
            landed |= p
                .step(&t, &support, &cfg, MovementInput::default(), 0.1, |_, _| {
                    false
                })
                .unwrap()
                .landed;
        }
        assert!(landed && p.grounded() && (p.foot_body().length() - start).abs() < 1e-9);
        let res = p
            .step(&t, &support, &cfg, input, 50., |_, _| false)
            .unwrap();
        assert_eq!(res.simulated_dt_s, cfg.max_dt_s);
        assert!(res.advanced_m <= cfg.walk_speed_m_s * cfg.max_dt_s + EPS);
        let old = p;
        assert!(
            p.step(&t, &support, &cfg, input, f64::NAN, |_, _| false)
                .is_err()
        );
        assert_eq!(old, p);
        let t2 = ForestTerrain::new(43, 2000.).unwrap();
        assert!(
            p.step(&t2, &support, &cfg, input, 0.1, |_, _| false)
                .is_err()
        );
        assert_eq!(old, p);
    }

    #[test]
    fn actual_authored_stair_step_limit_and_drop_gravity() {
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let mut support = WorldSupport::default();
        let mut pair = None;
        for village in layout.villages().iter().take(6) {
            let v = place_village(&layout, &t, village.id).unwrap();
            support.load(&t, &v).unwrap();
            'building: for b in support.buildings() {
                for route in b.route.windows(2) {
                    let n = (arc(route[0], route[1], t.radius_m()) / 0.04)
                        .ceil()
                        .max(1.) as usize;
                    let dirs = (0..=n)
                        .map(|i| route[0].lerp(route[1], i as f64 / n as f64).normalize())
                        .collect::<Vec<_>>();
                    for w in dirs.windows(2) {
                        let Some(a) = support.walkable_ground(&t, w[0]) else {
                            continue;
                        };
                        let Some(b) = support.walkable_ground(&t, w[1]) else {
                            continue;
                        };
                        let diff = b.length() - a.length();
                        if diff.abs() > 0.10 && diff.abs() < 0.23 {
                            pair = Some(if diff > 0. {
                                (w[0], w[1])
                            } else {
                                (w[1], w[0])
                            });
                            break 'building;
                        }
                    }
                }
            }
            if pair.is_some() {
                break;
            }
        }
        let (low, high) = pair.expect("actual authored stair transition");
        let d = arc(low, high, t.radius_m());
        let mut cfg = settings();
        cfg.max_substep_distance_m = 0.1;
        cfg.walk_speed_m_s = 1.;
        let mut fail = cfg;
        fail.step_height_m = 0.02;
        let mut p =
            GlobalMovement::new(&t, &support, low, tangent(high, low).unwrap(), 0., &cfg).unwrap();
        let mut q = p;
        let input = MovementInput {
            forward: 1.,
            ..Default::default()
        };
        let accepted = p.step(&t, &support, &cfg, input, d, |_, _| false).unwrap();
        assert!(!accepted.blocked && p.grounded());
        assert!(p.direction().distance(high) < 1e-9);
        assert!(p.foot_body().length() > q.foot_body().length() + 0.1);
        let denied = q.step(&t, &support, &fail, input, d, |_, _| false).unwrap();
        assert!(denied.blocked);
        assert!(q.direction().distance(high) > 1e-8);
        let mut fall =
            GlobalMovement::new(&t, &support, high, tangent(low, high).unwrap(), 0., &fail)
                .unwrap();
        let rose = fall.foot_body().length();
        fall.step(&t, &support, &fail, input, d, |_, _| false)
            .unwrap();
        assert!(!fall.grounded() && fall.foot_body().length() < rose);
        let mut landed = false;
        for _ in 0..8 {
            landed |= fall
                .step(
                    &t,
                    &support,
                    &fail,
                    MovementInput::default(),
                    0.05,
                    |_, _| false,
                )
                .unwrap()
                .landed;
        }
        assert!(landed && fall.grounded());
        assert!(
            (fall.foot_body().length() - support.support_radius(&t, low).unwrap()).abs() < 1e-7
        );
        println!(
            "GLOBAL_MOVEMENT_AUTHORED_STEP height_m={:.6} drop_m={:.6}",
            p.foot_body().length() - q.foot_body().length(),
            rose - fall.foot_body().length()
        );
    }

    fn swim_settings() -> MovementSettings {
        MovementSettings {
            swim: Some(SwimMovement {
                float_depth_m: 0.96,
                speed_m_s: 1.3,
                sprint_speed_m_s: 2.1,
                buoyancy_s2: 36.,
                damping_s: 6.,
            }),
            ..settings()
        }
    }
    // Keep the old full-sample classification in this independent reference,
    // while continuing to query precisely the same stepped physical support.
    fn full_sample_ground_reference(
        terrain: &ForestTerrain,
        support: &WorldSupport,
        cfg: &MovementSettings,
        dir: DVec3,
        foot_radius: f64,
        max_step_m: f64,
    ) -> Option<(u64, Option<u64>)> {
        let sample = terrain.sample(dir)?;
        if cfg.swim.is_none() && sample.water != WaterKind::Dry {
            return None;
        }
        let floor = support
            .support_radius_for_foot(terrain, dir, foot_radius, max_step_m)
            .filter(|r| r.is_finite() && *r > 0.)?;
        let water = if cfg.swim.is_some() {
            sample.water_surface_radius_m.filter(|w| *w > floor)
        } else {
            None
        };
        Some((floor.to_bits(), water.map(f64::to_bits)))
    }

    fn assert_ground_reference(
        terrain: &ForestTerrain,
        support: &WorldSupport,
        dir: DVec3,
        foot_radius: f64,
    ) {
        for cfg in [settings(), swim_settings()] {
            for max_step_m in [0., EPS, cfg.step_height_m] {
                let actual = ground(terrain, support, &cfg, dir, foot_radius, max_step_m)
                    .map(|(floor, water)| (floor.to_bits(), water.map(f64::to_bits)));
                let expected = full_sample_ground_reference(
                    terrain, support, &cfg, dir, foot_radius, max_step_m,
                );
                assert_eq!(
                    actual, expected,
                    "seed={} radius={} dir={dir:?} swim={} cap={max_step_m}",
                    terrain.seed(), terrain.radius_m(), cfg.swim.is_some(),
                );
            }
        }
    }

    #[test]
    fn lightweight_movement_ground_has_bit_exact_full_sample_parity() {
        use crate::terrain::{biome::BIOME_RECIPE_VERSION, SelectedPlanetRecipe};
        let support = WorldSupport::default();
        for (size_id, radius, face_resolution, side, villages, links, subdivisions) in [
            (0, 1000., 131_072, 28, 6, 2, 8),
            (1, 2000., 262_144, 56, 24, 5, 8),
            (2, 6250., 1_048_576, 128, 120, 16, 11),
        ] {
            for (seed, version) in [(42, 0), (95, 1), (237, 2)] {
                let cfg = ForestTerrainSettings::default();
                let terrain = if version == 0 {
                    ForestTerrain::with_settings(seed, radius, cfg)
                } else {
                    ForestTerrain::with_selected_recipe(seed, radius, cfg, SelectedPlanetRecipe {
                        size_id, version, face_resolution, graph_face_side: side,
                        village_count: villages, additional_links: links,
                        vegetation_subdivisions: subdivisions, biome_version: BIOME_RECIPE_VERSION,
                    })
                }.unwrap();
                // Include cube seams, poles, a real range of globe positions,
                // non-unit inputs and invalid directions, not only flat earth.
                for dir in (0..32).map(|i| {
                    let y = 1. - 2. * (f64::from(i) + 0.5) / 32.;
                    let angle = f64::from(i) * 2.399_963_229_728_653;
                    let r = (1. - y * y).sqrt();
                    DVec3::new(r * angle.cos(), y, r * angle.sin())
                }).chain([
                    DVec3::X, DVec3::Y, -DVec3::Y,
                    DVec3::new(1., 1., 0.), DVec3::new(-1., 1., 1.),
                    DVec3::new(3., -4., 5.), DVec3::ZERO,
                    DVec3::new(f64::NAN, 1., 2.), DVec3::new(1., f64::INFINITY, 2.),
                ]) {
                    assert_ground_reference(&terrain, &support, dir, radius);
                }
            }
        }
    }

    #[test]
    fn lightweight_movement_ground_keeps_exact_water_boundaries_and_retention() {
        let support = WorldSupport::default();
        for (elevation, expected_kind) in [
            (-0.01, WaterKind::Lake),
            (0., WaterKind::Wetland),
            (2.4, WaterKind::Wetland),
            (2.4_f64.next_up(), WaterKind::Dry),
            (8., WaterKind::Dry),
        ] {
            let terrain = ForestTerrain::with_settings(42, 2000., ForestTerrainSettings {
                broad_amplitude_m: 0., hill_amplitude_m: 0., detail_amplitude_m: 0.,
                mean_elevation_m: elevation, lake_level_m: 0., wetland_height_m: 2.4,
                wetland_min_moisture: 0., ..Default::default()
            }).unwrap();
            let dir = DVec3::Y;
            let sample = terrain.sample(dir).unwrap();
            assert_eq!(sample.water, expected_kind);
            assert_ground_reference(&terrain, &support, dir, sample.ground_radius_m);
            let restored = GlobalMovement::new_at_retained_support(
                &terrain, &support, dir, DVec3::Z, 0., sample.ground_radius_m, 0.01, &settings(),
            );
            assert_eq!(restored.is_ok(), expected_kind == WaterKind::Dry);
            if let Ok(restored) = restored {
                assert_eq!(restored.foot_radius_m.to_bits(), sample.ground_radius_m.to_bits());
            }
        }
    }

    /// A real shore of the seeded planet: dry start, straight way into depth.
    fn shore(t: &ForestTerrain) -> (DVec3, DVec3) {
        let depth = |d: DVec3| {
            let s = t.sample(d).unwrap();
            s.water_surface_radius_m.map_or(0., |w| w - s.ground_radius_m)
        };
        for i in 0..40_000 {
            let y = 1. - 2. * (i as f64 + 0.5) / 40_000.;
            let a = i as f64 * 2.399_963_229_728_653;
            let r = (1. - y * y).sqrt();
            let start = DVec3::new(r * a.cos(), y, r * a.sin());
            if t.sample(start).unwrap().water != WaterKind::Dry {
                continue;
            }
            for k in 0..8 {
                let side = tangent(start.any_orthonormal_vector(), start).unwrap();
                let (sin, cos) = (k as f64 * std::f64::consts::FRAC_PI_4).sin_cos();
                let heading = side * cos + start.cross(side) * sin;
                let at = |m: f64| advance(start, heading, heading, m / t.radius_m()).0;
                if depth(at(14.)) > 2. && depth(at(22.)) > 2. {
                    return (start, heading);
                }
            }
        }
        panic!("no actual lake shore found");
    }

    #[test]
    fn actual_water_entry_never_expands_a_crouched_capsule_through_overhead() {
        let t=ForestTerrain::new(42,2000.).unwrap();
        let support=WorldSupport::default();
        let cfg=swim_settings();
        let (start,heading)=shore(&t);
        let mut p=GlobalMovement::new(&t,&support,start,heading,0.,&cfg).unwrap();
        // Actual deep water from the same shore fixture, at the ring height.
        // Seed the accepted crouched/sinking pose just before buoyancy.
        let (water_dir,water_heading)=advance(start,heading,heading,14./t.radius_m());
        let sample=t.sample(water_dir).unwrap();
        let level=sample.water_surface_radius_m.unwrap();
        assert!(level-sample.ground_radius_m>2.);
        p.direction=water_dir;p.heading=water_heading;
        p.foot_radius_m=level-cfg.swim.unwrap().float_depth_m;
        p.grounded=false;p.swimming=false;p.crouched=true;
        let mut standing_checks=0;
        let tick=p.step_with_sweep(&t,&support,&cfg,MovementInput::default(),0.05,|_,_,height|{
            if height>cfg.crouch_body_m{standing_checks+=1;true}else{false}
        }).unwrap();
        assert!(tick.entered_water&&p.swimming());
        assert!(standing_checks>0 && p.crouched(),
            "a rejected standing capsule must remain crouched after water entry");
        p.step_with_sweep(&t,&support,&cfg,MovementInput::default(),0.05,|_,_,_|false).unwrap();
        assert!(p.swimming()&&!p.crouched(),"standing resumes only after actual clearance");
    }

    #[test]
    fn actual_shore_wade_float_and_walk_back_out() {
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let support = WorldSupport::default();
        let cfg = swim_settings();
        let (start, heading) = shore(&t);
        println!("SWIM_SHORE start={start:?} heading={heading:?}");
        let walk = MovementInput { forward: 1., ..Default::default() };
        // Without a ring profile the shore stays closed, as before.
        let mut dry = GlobalMovement::new(&t, &support, start, heading, 0., &settings()).unwrap();
        for _ in 0..200 {
            dry.step(&t, &support, &settings(), walk, 0.05, |_, _| false).unwrap();
        }
        assert!(t.sample(dry.direction()).unwrap().water == WaterKind::Dry && !dry.swimming());

        let mut p = GlobalMovement::new(&t, &support, start, heading, 0., &cfg).unwrap();
        let (mut entered, mut waded, mut last) = (0, false, p.foot_body().length());
        for _ in 0..500 {
            let s = p.step(&t, &support, &cfg, walk, 0.02, |_, _| false).unwrap();
            entered += usize::from(s.entered_water);
            let sample = t.sample(p.direction()).unwrap();
            waded |= p.grounded() && sample.water == WaterKind::Lake;
            assert!(!s.blocked && (p.foot_body().length() - last).abs() < 0.10);
            last = p.foot_body().length();
            if p.distance_m() > 18. {
                break;
            }
        }
        let float = |p: GlobalMovement| {
            t.sample(p.direction()).unwrap().water_surface_radius_m.unwrap()
                - p.foot_body().length()
        };
        assert!(waded && entered == 1 && p.swimming() && !p.grounded(), "{entered}");
        for _ in 0..200 {
            p.step(&t, &support, &cfg, MovementInput::default(), 0.02, |_, _| false).unwrap();
        }
        assert!((float(p) - 0.96).abs() < 0.002, "{}", float(p));
        // Paddling pace, crouch and jump without ground under the feet.
        let far = p.distance_m();
        for _ in 0..50 {
            let s = p.step(&t, &support, &cfg, MovementInput { crouch: true, jump_pressed: true, ..walk }, 0.02, |_, _| false).unwrap();
            assert!(!s.jumped && !p.crouched());
        }
        assert!((p.distance_m() - far - 1.3).abs() < 1e-6 && p.swimming());
        // Turn round and leave on foot.
        p.step(&t, &support, &cfg, MovementInput { yaw_rad: std::f64::consts::PI, ..Default::default() }, 0.02, |_, _| false).unwrap();
        for _ in 0..2500 {
            assert!(!p.step(&t, &support, &cfg, walk, 0.02, |_, _| false).unwrap().blocked);
            if t.sample(p.direction()).unwrap().water == WaterKind::Dry {
                break;
            }
        }
        assert!(p.grounded() && !p.swimming());
        assert_eq!(t.sample(p.direction()).unwrap().water, WaterKind::Dry);
    }

    #[test]
    fn a_high_fall_is_caught_by_the_ring_independent_of_frame_rate() {
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let support = WorldSupport::default();
        let cfg = swim_settings();
        let (start, heading) = shore(&t);
        let deep = advance(start, heading, heading, 18. / t.radius_m());
        let water = t.sample(deep.0).unwrap().water_surface_radius_m.unwrap();
        let mut ends = vec![];
        for dt in [0.2, 0.05, 1. / 60., 1. / 144.] {
            let mut p = GlobalMovement::new(&t, &support, start, heading, 0., &cfg).unwrap();
            (p.direction, p.heading) = deep;
            p.foot_radius_m = water + 3.;
            p.grounded = false;
            let (mut entered, mut lowest) = (0, f64::MAX);
            for _ in 0..(8. / dt) as usize {
                let s = p.step(&t, &support, &cfg, MovementInput::default(), dt, |_, _| false).unwrap();
                entered += usize::from(s.entered_water);
                lowest = lowest.min(p.foot_body().length());
            }
            assert!(entered == 1 && p.swimming());
            // The eyes stay above the surface even after a three metre fall.
            assert!(water - lowest < cfg.stand_eye_m, "{dt}: {}", water - lowest);
            ends.push(p.foot_body().length());
        }
        assert!(ends.iter().all(|r| (r - water + 0.96).abs() < 0.002), "{ends:?}");
    }
}
