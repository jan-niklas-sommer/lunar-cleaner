//! E245 single consumed-pulse routing for the real globe. Actual canonical
//! ground and existing visible scene geometry share one first-contact decision.
//! No cadence clock here: the accepted host runtime consumes its sole
//! ForestEconomy HeatPulse and passes it exactly once to dispatch.
use crate::{
    global_heat::{
        GlobalHeatReceipt, GroundContact, GroundReachWitness, first_ground_contact_checked,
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
#[path="configured_heat_reach.rs"]
mod reach_contract;

// E353: narrow Chrome Trace CPU spans distinguish exact terrain traversal,
// scene arbitration and canonical receipt writes. Ordinary builds have no
// instrumentation; no timing clock, cache or authority/readiness changes.
macro_rules! heat_trace {
    ($label:literal,$work:expr)=>{{
        #[cfg(feature="perf-chrome-trace")]
        let _span=bevy::log::info_span!($label).entered();
        $work
    }};
}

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
    /// A solid or visible object beyond the permitted contact range.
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
pub(crate) fn ray_for(aim: BodyHeatAim, reach: f64) -> Result<AimRay, ObjectHeatError> {
    if !reach.is_finite() || reach <= 0. || reach > f64::from(reach_contract::MAX_CONFIGURED_REACH_M) {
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
        || reach > f64::from(reach_contract::MAX_CONFIGURED_REACH_M)
    {
        return Err(ObjectHeatError::InvalidGround);
    }
    let up = unit(aim.origin).ok_or(ObjectHeatError::InvalidGround)?;
    let ray = unit(aim.forward).ok_or(ObjectHeatError::InvalidAim)?;
    let ground = terrain
        .frost_support_radius_m(up)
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
    first_ground_contact_checked(terrain,frost,thickness,aim.origin,ray,reach,None)
        .map_err(ObjectHeatError::Ground)
}
#[derive(Clone, Copy)]
struct Resolved {
    target: HeatTarget,
    ground: Option<GroundContact>,
}
/// E245/E278: compensate the standing eye height only for an actual visible
/// low frost contact within the configured horizontal footprint. This is not
/// an increase to horizontal reach, radius or pulse budget. The immutable
/// first-contact decision still applies to intervening solid geometry.
pub use crate::global_heat::object_reach_for_contact;
fn object_within_reach(tool:&ForestTool,aim:BodyHeatAim,hit:ObjectFrostContact,base:f64,_scan:f64)->bool{
    object_reach_for_contact(&tool.id,aim.eye_height_m,aim.origin,aim.forward,hit.live_body_point,base).is_some()
}
fn resolve(
    world: &World,
    scene: &SceneContactQuery<'_, '_>,
    terrain: &ForestTerrain,
    frost: &FrostSurface,
    tool: &ForestTool,
    aim: BodyHeatAim,
    thickness: f64,
    footprint_m:f64,
) -> Result<Resolved, ObjectHeatError> {
    let base = f64::from(tool.reach_m);
    let limit=match &tool.effect{
        ForestHeatEffect::Direct=>Some(reach_contract::DIRECT_REACH_M),
        ForestHeatEffect::Configured(_)=>reach_contract::configured_reach_cap(&tool.id),
    }.ok_or(ObjectHeatError::InvalidPulse)?;
    if !tool.supported||!base.is_finite()||base<=0.||base>f64::from(limit){
        return Err(ObjectHeatError::InvalidPulse);
    }
    let reach = standing_ground_reach(&tool.id, base, aim.eye_height_m, aim.origin, aim.forward);
    let ray=heat_trace!("forest_heat_ray_setup",ray_for(aim,reach))?;
    if !heat_trace!("forest_heat_origin_clear",crate::global_heat::heat_origin_clear(terrain,frost,thickness,aim.origin)).map_err(ObjectHeatError::Ground)?{
        return Ok(Resolved{target:HeatTarget::Blocked{distance_m:0.},ground:None})
    }
    let ground = heat_trace!("forest_heat_canonical_ground",canonical_ground(terrain, frost, thickness, aim, reach))?;
    let witness = ground.map_or(GroundWitness::Miss, |g| GroundWitness::Hit {
        distance_m: g.distance_m,
        body_point: g.point,
    });
    let outcome = heat_trace!("forest_heat_object_arbitration",resolve_object_contact(world, scene, aim.frame, ray, witness))
        .map_err(ObjectHeatError::Object)?;
    let target = match outcome {
        ObjectContactOutcome::GroundFirst => {
            let g = ground.ok_or(ObjectHeatError::InvalidGround)?;
            if heat_trace!("forest_heat_cap_probe",frost.cap_has_thawable(g.direction,footprint_m)).map_err(ObjectHeatError::Ground)?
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
        ObjectContactOutcome::Object(o) if object_within_reach(tool, aim, o, base, reach) => HeatTarget::Object(o),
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
    // Existing legacy/read-only callers use catalog base terms. Actual
    // authoritative Solo/Host callers use the exact consumed/effective pulse.
    let radius=if let Some((p,_))=tool.configured_heat_terms(){p.radius_m}
        else {let equiv=(tool.area_per_s*f64::from(tool.pulse_s)/std::f64::consts::PI).sqrt() as f32;
            tool.width_m.map_or(equiv,|w|(w*0.5).max(equiv))};
    resolve_heat_target_with_radius(world,scene,terrain,frost,tool,aim,thickness,radius)
}
pub fn resolve_heat_target_with_radius(world:&World,scene:&SceneContactQuery<'_,'_>,terrain:&ForestTerrain,
    frost:&FrostSurface,tool:&ForestTool,aim:BodyHeatAim,thickness:f64,radius:f32)->Result<HeatTarget,ObjectHeatError>{
    if !radius.is_finite()||radius<=0.{return Err(ObjectHeatError::InvalidPulse)}
    Ok(heat_trace!("forest_heat_hint_resolve",resolve(world,scene,terrain,frost,tool,aim,thickness,f64::from(radius)))?.target)
}
fn pulse_matches(economy:&ForestEconomy,pulse:HeatPulse)->bool {
    // The actual accepted direct cadence used the exact same effective
    // profile (paid rank or identity). Validate, do NOT multiply again.
    let Some((expected,_))=economy.server_pulse_profile(economy.selected_index())else{return false;};
    pulse.reach_m.to_bits()==expected.reach_m.to_bits()
        &&pulse.budget_m2.is_finite()&&pulse.budget_m2>0.0
        &&(pulse.budget_m2-expected.budget_m2).abs()<=expected.budget_m2*1e-6
        &&pulse.radius_m.is_finite()&&pulse.radius_m>0.0
        &&(pulse.radius_m-expected.radius_m).abs()<=expected.radius_m*1e-6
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
    #[cfg(feature="perf-chrome-trace")]
    let _dispatch_span=bevy::log::info_span!("forest_heat_dispatch_validated").entered();
    let tool = economy.selected();
    let valid = heat_trace!("forest_heat_validate_pulse",if observed_effect_path_m.is_some() {
        economy.server_configured_profile(economy.selected_index()).is_some_and(|(p,_)|
            p.budget_m2.to_bits()==pulse.budget_m2.to_bits()
                && p.reach_m.to_bits()==pulse.reach_m.to_bits()
                && p.radius_m.to_bits()==pulse.radius_m.to_bits())
    } else { pulse_matches(economy,pulse) });
    if !valid { return Err(ObjectHeatError::InvalidPulse); }
    let resolved = heat_trace!("forest_heat_dispatch_resolve",resolve(world, scene, terrain, frost, tool, aim, thickness,f64::from(pulse.radius_m)))?;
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
            let ground_reach = heat_trace!("forest_heat_ground_reach_witness",GroundReachWitness::for_contact(
                &tool.id,
                pulse,
                contact,
                Some(aim.eye_height_m),
                aim.origin,
                aim.forward,
            ))
            .ok_or(ObjectHeatError::InvalidGround)?;
            let (delta, before) = heat_trace!("forest_heat_apply_budgeted_disc",frost
                .apply_budgeted_disc_with_before(
                    contact.direction,
                    f64::from(pulse.radius_m),
                    pulse.budget_m2,
                ))
                .map_err(ObjectHeatError::Ground)?;
            let before_balance=economy.balance();
            heat_trace!("forest_heat_credit_area",economy.record_area(delta.newly_thawed_m2));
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
        HeatTarget::Object(hit) => {
            // Revalidate the actual selected contact with the same permitted
            // sweep. A nominal contact still uses strict base reach.
            let base = f64::from(pulse.reach_m);
            let Some(reach)=object_reach_for_contact(&tool.id,aim.eye_height_m,aim.origin,aim.forward,hit.live_body_point,base)
                else{return Ok(PulseOutcome::NoChange(HeatTarget::Blocked{distance_m:f64::from(hit.distance_m)}));};
            let ray = ray_for(aim, reach)?;
            let witness =
                resolved
                    .ground
                    .filter(|g| g.distance_m <= reach)
                    .map_or(GroundWitness::Miss, |g| GroundWitness::Hit {
                        distance_m: g.distance_m,
                        body_point: g.point,
                    });
            let result = heat_trace!("forest_heat_confirm_object",marks
                .confirm_reachable(
                    world,
                    scene,
                    aim.frame,
                    ray,
                    witness,
                    pulse.radius_m,
                    pulse.budget_m2,
                ))
                .map_err(ObjectHeatError::Object)?;
            Ok(PulseOutcome::Object(result))
        }
        other => Ok(PulseOutcome::NoChange(other)),
    }
}
