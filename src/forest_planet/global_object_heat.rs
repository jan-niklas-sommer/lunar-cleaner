//! E245 single consumed-pulse routing for the real globe. Actual canonical
//! ground and existing visible scene geometry share one first-contact decision.
//! No cadence clock here: the accepted host runtime consumes its sole
//! ForestEconomy HeatPulse and passes it exactly once to dispatch.
use crate::{
    global_heat::{
        GlobalHeatReceipt, GroundContact, GroundReachWitness, first_ground_contact,
        standing_ground_reach,
    },
    global_object_frost::{
        GlobalObjectMarks, GroundWitness, ObjectContactOutcome, ObjectFrostContact,
        ObjectFrostError, ObjectMarkResult, resolve_object_contact,
    },
    preview_aim::AimRay,
    preview_economy::{ForestEconomy, ForestHeatEffect, ForestTool, HeatPulse},
    preview_scene_contact::SceneContactQuery,
    preview_streaming_mesh::LocalFrame,
    terrain::ForestTerrain,
    thaw::FrostSurface,
};
use bevy::{math::DVec3, prelude::*};

#[derive(Clone, Copy, Debug)]
pub struct BodyHeatAim {
    pub frame: LocalFrame,
    pub origin: DVec3,
    pub forward: DVec3,
    pub eye_height_m: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeatTarget {
    Ground(GroundContact),
    ExposedGround(GroundContact),
    Object(ObjectFrostContact),
    /// A solid OR visible object beyond the base tool range. A long standing
    /// floor scan may detect it but never grants longer object reach.
    Blocked {
        distance_m: f64,
    },
    Miss,
}
impl HeatTarget {
    pub fn eligible(self) -> bool {
        matches!(self, Self::Ground(_) | Self::Object(_))
    }
    pub fn ground_blocker_m(self) -> Option<f64> {
        match self {
            Self::Object(o) => Some(f64::from(o.distance_m)),
            Self::Blocked { distance_m } => Some(distance_m),
            _ => None,
        }
    }
}
#[derive(Debug)]
pub enum ObjectHeatError {
    InvalidAim,
    InvalidPulse,
    InvalidGround,
    Object(ObjectFrostError),
    Ground(String),
}
#[derive(Debug)]
pub enum PulseOutcome {
    Ground(GlobalHeatReceipt),
    Object(ObjectMarkResult),
    NoChange(HeatTarget),
}
impl PulseOutcome {
    pub fn newly_thawed_m2(&self) -> f64 {
        match self {
            Self::Ground(r) => r.delta.newly_thawed_m2,
            _ => 0.,
        }
    }
    pub fn visual_changed(&self) -> bool {
        match self {
            Self::Ground(r) => r.delta.newly_thawed_m2 > 0.,
            Self::Object(r) => r.changed,
            Self::NoChange(_) => false,
        }
    }
}
fn unit(v: DVec3) -> Option<DVec3> {
    if !v.is_finite() {
        return None;
    }
    v.try_normalize()
}
fn ray_for(aim: BodyHeatAim, reach: f64) -> Result<AimRay, ObjectHeatError> {
    if !reach.is_finite() || reach <= 0. || reach > 60. {
        return Err(ObjectHeatError::InvalidAim);
    }
    let body = unit(aim.forward).ok_or(ObjectHeatError::InvalidAim)?;
    let mut r = reach as f32;
    // The full canonical double-precision range must fit the shared f32 ray;
    // permit one representable outward step, not an actual extra reach.
    if f64::from(r) < reach {
        r = f32::from_bits(r.to_bits() + 1);
    }
    AimRay::new(
        aim.frame.body_to_local(aim.origin).as_vec3(),
        aim.frame.vector_to_local(body).as_vec3(),
        r,
    )
    .ok_or(ObjectHeatError::InvalidAim)
}
/// Compute canonical ground witness, not a caller-declared miss. The existing
/// ground picker returns None both on invalid and genuine miss, so validate
/// its preconditions here before treating a missing crossing as clear space.
fn canonical_ground(
    terrain: &ForestTerrain,
    frost: &FrostSurface,
    thickness: f64,
    aim: BodyHeatAim,
    reach: f64,
) -> Result<Option<GroundContact>, ObjectHeatError> {
    if terrain.radius_m().to_bits() != frost.radius_m().to_bits()
        || !thickness.is_finite()
        || thickness < 0.
        || !aim.eye_height_m.is_finite()
        || aim.eye_height_m < 0.
        || !aim.origin.is_finite()
        || !reach.is_finite()
        || reach <= 0.
        || reach > 60.
    {
        return Err(ObjectHeatError::InvalidGround);
    }
    let up = unit(aim.origin).ok_or(ObjectHeatError::InvalidGround)?;
    let ray = unit(aim.forward).ok_or(ObjectHeatError::InvalidAim)?;
    let ground = terrain
        .ground_radius_m(up)
        .ok_or(ObjectHeatError::InvalidGround)?;
    let snow =
        thickness * f64::from(frost.frost_at(up).ok_or(ObjectHeatError::InvalidGround)?) / 255.;
    let radius = aim.origin.length();
    if !radius.is_finite() || radius <= ground + snow || radius <= reach {
        return Err(ObjectHeatError::InvalidGround);
    }
    if !(aim.origin + ray * reach).is_finite() {
        return Err(ObjectHeatError::InvalidGround);
    }
    Ok(first_ground_contact(
        terrain, frost, thickness, aim.origin, ray, reach, None,
    ))
}
#[derive(Clone, Copy)]
struct Resolved {
    target: HeatTarget,
    ground: Option<GroundContact>,
}
fn resolve(
    world: &World,
    scene: &SceneContactQuery<'_, '_>,
    terrain: &ForestTerrain,
    frost: &FrostSurface,
    tool: &ForestTool,
    aim: BodyHeatAim,
    thickness: f64,
) -> Result<Resolved, ObjectHeatError> {
    let base = f64::from(tool.reach_m);
    if !tool.supported || !base.is_finite() || base <= 0. {
        return Err(ObjectHeatError::InvalidPulse);
    }
    let reach = standing_ground_reach(&tool.id, base, aim.eye_height_m, aim.origin, aim.forward);
    let ray = ray_for(aim, reach)?;
    let ground = canonical_ground(terrain, frost, thickness, aim, reach)?;
    let witness = ground.map_or(GroundWitness::Miss, |g| GroundWitness::Hit {
        distance_m: g.distance_m,
        body_point: g.point,
    });
    let outcome = resolve_object_contact(world, scene, aim.frame, ray, witness)
        .map_err(ObjectHeatError::Object)?;
    let target = match outcome {
        ObjectContactOutcome::GroundFirst => {
            let g = ground.ok_or(ObjectHeatError::InvalidGround)?;
            if frost
                .frost_at(g.direction)
                .ok_or(ObjectHeatError::InvalidGround)?
                > 0
            {
                HeatTarget::Ground(g)
            } else {
                HeatTarget::ExposedGround(g)
            }
        }
        ObjectContactOutcome::Miss => HeatTarget::Miss,
        ObjectContactOutcome::SolidBlocked { distance_m } => HeatTarget::Blocked {
            distance_m: f64::from(distance_m),
        },
        ObjectContactOutcome::Object(o) if f64::from(o.distance_m) <= base => HeatTarget::Object(o),
        ObjectContactOutcome::Object(o) => HeatTarget::Blocked {
            distance_m: f64::from(o.distance_m),
        },
    };
    Ok(Resolved { target, ground })
}
/// Read-only hint for the caller's single cadence decision. Never consume a
/// pulse from an unknown/blocked/exposed/missed surface. On Err fail closed.
pub fn resolve_heat_target(
    world: &World,
    scene: &SceneContactQuery<'_, '_>,
    terrain: &ForestTerrain,
    frost: &FrostSurface,
    tool: &ForestTool,
    aim: BodyHeatAim,
    thickness: f64,
) -> Result<HeatTarget, ObjectHeatError> {
    Ok(resolve(world, scene, terrain, frost, tool, aim, thickness)?.target)
}
fn pulse_matches(tool: &ForestTool, pulse: HeatPulse) -> bool {
    // The configured f64 cadence is stored privately in the economy; its
    // public f32 pulse_s may round. Validate within f32 conversion tolerance.
    let expected = tool.area_per_s * f64::from(tool.pulse_s);
    let radius = (pulse.budget_m2 / std::f64::consts::PI).sqrt() as f32;
    let expected_radius = tool.width_m.map_or(radius, |w| (w * 0.5).max(radius));
    tool.supported
        && matches!(&tool.effect, ForestHeatEffect::Direct)
        && pulse.reach_m.to_bits() == tool.reach_m.to_bits()
        && pulse.budget_m2.is_finite()
        && pulse.budget_m2 > 0.
        && expected.is_finite()
        && expected > 0.
        && (pulse.budget_m2 - expected).abs() <= expected * 1e-6
        && pulse.radius_m.is_finite()
        && pulse.radius_m > 0.
        && (pulse.radius_m - expected_radius).abs() <= expected_radius * 1e-6
}
/// The trusted host has consumed this exact offer once from `economy.tick_heat`.
/// It is not a guest command, receipt replay, or second clock. Re-resolve the
/// current surface each time; only a ground outcome can write canonical area
/// or wallet, and only an actual reachable object can write visual marks.
pub fn dispatch_consumed_pulse(
    world: &World,
    scene: &SceneContactQuery<'_, '_>,
    terrain: &ForestTerrain,
    frost: &mut FrostSurface,
    economy: &mut ForestEconomy,
    marks: &mut GlobalObjectMarks,
    aim: BodyHeatAim,
    thickness: f64,
    pulse: HeatPulse,
) -> Result<PulseOutcome, ObjectHeatError> {
    dispatch_validated_pulse(world,scene,terrain,frost,economy,marks,aim,thickness,pulse,None)
}

/// Only the actual session owner may call after removing a one-shot due
/// configured snow effect token and rechecking its current ownership/epoch.
/// No direct route or old cached contact authorizes configured heat.
pub(crate) fn dispatch_due_configured_heat(
    world: &World,
    scene: &SceneContactQuery<'_, '_>,
    terrain: &ForestTerrain,
    frost: &mut FrostSurface,
    economy: &mut ForestEconomy,
    marks: &mut GlobalObjectMarks,
    aim: BodyHeatAim,
    thickness: f64,
    pulse: HeatPulse,
    observed_effect_path_m: f64,
) -> Result<PulseOutcome, ObjectHeatError> {
    dispatch_validated_pulse(world,scene,terrain,frost,economy,marks,aim,thickness,pulse,Some(observed_effect_path_m))
}

fn dispatch_validated_pulse(
    world: &World,
    scene: &SceneContactQuery<'_, '_>,
    terrain: &ForestTerrain,
    frost: &mut FrostSurface,
    economy: &mut ForestEconomy,
    marks: &mut GlobalObjectMarks,
    aim: BodyHeatAim,
    thickness: f64,
    pulse: HeatPulse,
    observed_effect_path_m: Option<f64>,
) -> Result<PulseOutcome, ObjectHeatError> {
    let tool = economy.selected();
    let valid = if observed_effect_path_m.is_some() {
        tool.supported && tool.configured_heat_terms().is_some_and(|(p,_)|
            p.budget_m2.to_bits()==pulse.budget_m2.to_bits()
                && p.reach_m.to_bits()==pulse.reach_m.to_bits()
                && p.radius_m.to_bits()==pulse.radius_m.to_bits())
    } else { pulse_matches(tool,pulse) };
    if !valid { return Err(ObjectHeatError::InvalidPulse); }
    let resolved = resolve(world, scene, terrain, frost, tool, aim, thickness)?;
    if let Some(path) = observed_effect_path_m {
        if !path.is_finite() || path<=0. || path>f64::from(pulse.reach_m) {
            return Err(ObjectHeatError::InvalidPulse);
        }
        // This is a new first-contact query, not the pre-event hint. No
        // geometry beyond the accepted fictional visual path may receive heat.
        let distance = match resolved.target {
            HeatTarget::Ground(g) => g.distance_m,
            HeatTarget::Object(o) => f64::from(o.distance_m),
            other => return Ok(PulseOutcome::NoChange(other)),
        };
        if !distance.is_finite() || distance<=0. || distance>path+0.001 {
            return Ok(PulseOutcome::NoChange(HeatTarget::Miss));
        }
    }
    match resolved.target {
        HeatTarget::Ground(contact) => {
            let ground_reach = GroundReachWitness::for_contact(
                &tool.id,
                pulse,
                contact,
                Some(aim.eye_height_m),
                aim.origin,
                aim.forward,
            )
            .ok_or(ObjectHeatError::InvalidGround)?;
            let (delta, before) = frost
                .apply_budgeted_disc_with_before(
                    contact.direction,
                    f64::from(pulse.radius_m),
                    pulse.budget_m2,
                )
                .map_err(ObjectHeatError::Ground)?;
            let before_balance=economy.balance();
            economy.record_area(delta.newly_thawed_m2);
            Ok(PulseOutcome::Ground(GlobalHeatReceipt {
                contact,
                pulse,
                ground_reach,
                delta,
                before,
                tool_index:economy.selected_index(),
                paid_after_m2:economy.area(),
                credited_euros:economy.balance()-before_balance,
            }))
        }
        HeatTarget::Object(_) => {
            // Revalidate with a STRICT base-reach scene ray. A farther ground
            // hit cannot create a tie inside this shorter envelope.
            let base = f64::from(pulse.reach_m);
            let ray = ray_for(aim, base)?;
            let witness =
                resolved
                    .ground
                    .filter(|g| g.distance_m <= base)
                    .map_or(GroundWitness::Miss, |g| GroundWitness::Hit {
                        distance_m: g.distance_m,
                        body_point: g.point,
                    });
            let result = marks
                .confirm_reachable(
                    world,
                    scene,
                    aim.frame,
                    ray,
                    witness,
                    pulse.radius_m,
                    pulse.budget_m2,
                )
                .map_err(ObjectHeatError::Object)?;
            Ok(PulseOutcome::Object(result))
        }
        other => Ok(PulseOutcome::NoChange(other)),
    }
}
