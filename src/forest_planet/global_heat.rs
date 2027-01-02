//! Host-only adaptation of actual spherical woodland terrain, the selected
//! catalog interaction and the single canonical frost/economy authorities.
//! Body-space coordinates are independent of streaming LOD/render origin.
use crate::{
    preview_economy::{ForestEconomy, HeatPulse},
    terrain::ForestTerrain,
    thaw::{BeforeTiles, FrostSurface, ThawDelta},
};
use bevy::math::DVec3;

// Numerical sampling, not game balancing. Same 12 mm step as local terrain
// picking; refinement returns the first sampled outside-to-inside crossing.
const TERRAIN_STEP_M: f64 = 0.012;
const MAX_THERMAL_TRACE_M:f64=160.; // actual longest frozen vehicle profile plus hull
const REFINEMENT_STEPS: usize = 16;
const CONTACT_TIE_M: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundContact {
    pub point: DVec3,
    pub direction: DVec3,
    pub distance_m: f64,
}

/// Local-only evidence for a canonical ground contact. The catalog pulse is
/// unchanged; only the trusted standing camera may extend the floor sweep.
/// Private evidence prevents other consumers from supplying an arbitrary reach.
#[derive(Clone, Copy, Debug)]
pub struct GroundReachWitness(ReachProof);

#[derive(Clone, Copy, Debug)]
enum ReachProof {
    Nominal,
    Standing {
        id: &'static str,
        nominal_m: f32,
        eye_height_m: f64,
        origin: DVec3,
        forward: DVec3,
    },
}

impl GroundReachWitness {
    pub(crate) const fn nominal() -> Self {
        Self(ReachProof::Nominal)
    }

    /// Only call after the authoritative first-contact/blocker query. The
    /// derivation accepts no caller-supplied effective distance. It cannot
    /// provide an object contact or be serialized into transport commands.
    pub(crate) fn for_contact(
        selected_id: &str,
        pulse: HeatPulse,
        contact: GroundContact,
        eye_height_m: Option<f64>,
        origin: DVec3,
        forward: DVec3,
    ) -> Option<Self> {
        if contact.distance_m <= f64::from(pulse.reach_m) {
            let nominal = Self::nominal();
            return nominal.validates(pulse, contact).then_some(nominal);
        }
        let id = match selected_id {
            "atem" => "atem",
            "feuerstock" => "feuerstock",
            _ => return None,
        };
        let witness = Self(ReachProof::Standing {
            id,
            nominal_m: pulse.reach_m,
            eye_height_m: eye_height_m?,
            origin,
            forward,
        });
        witness.validates(pulse, contact).then_some(witness)
    }

    /// Recompute the checked effective ground envelope, and ensure the
    /// reported contact lies on the same downward camera ray. The receipt
    /// still carries the original nominal tool budget/reach/cadence.
    pub fn validates(self, pulse: HeatPulse, contact: GroundContact) -> bool {
        let base = f64::from(pulse.reach_m);
        if !base.is_finite()
            || base <= 0.
            || !contact.distance_m.is_finite()
            || contact.distance_m < 0.
            || !contact.point.is_finite()
            || !contact.direction.is_finite()
        {
            return false;
        }
        match self.0 {
            ReachProof::Nominal => contact.distance_m <= base,
            ReachProof::Standing {
                id,
                nominal_m,
                eye_height_m,
                origin,
                forward,
            } => {
                if nominal_m.to_bits() != pulse.reach_m.to_bits()
                    || !matches!(id, "atem" | "feuerstock")
                    || !eye_height_m.is_finite()
                    || eye_height_m < 0.
                    || contact.distance_m <= base
                {
                    return false;
                }
                let (Some(up), Some(ray), Some(radial)) =
                    (unit(origin), unit(forward), unit(contact.point))
                else {
                    return false;
                };
                if -up.dot(ray) <= 0. {
                    return false;
                }
                let reach = standing_ground_reach(id, base, eye_height_m, origin, forward);
                contact.distance_m <= reach
                    && (origin + ray * contact.distance_m - contact.point).length() <= 1e-8
                    && (radial - contact.direction).length() <= 1e-8
            }
        }
    }
}

/// Local server/runtime output, not a guest command or serialized receipt.
#[derive(Debug)]
pub struct GlobalHeatReceipt {
    pub contact: GroundContact,
    pub pulse: HeatPulse,
    pub ground_reach: GroundReachWitness,
    pub delta: ThawDelta,
    pub before: BeforeTiles,
    /// Actual selected immutable catalog index and exact live wallet evidence
    /// captured at the single payout, not reconstructed from a budget or rate.
    pub tool_index: usize,
    pub paid_after_m2: f64,
    pub credited_euros: f64,
}

#[derive(Debug, Default)]
pub struct GlobalHeatTick {
    pub contact: Option<GroundContact>,
    pub receipts: Vec<GlobalHeatReceipt>,
    /// If one pulse is rejected by the canonical frost work cap, retain all
    /// prior successful receipts. The rejected offer cannot be replayed.
    pub rejected: Option<String>,
}

impl GlobalHeatTick {
    pub fn newly_thawed_m2(&self) -> f64 {
        self.receipts.iter().map(|r| r.delta.newly_thawed_m2).sum()
    }
}

fn unit(p: DVec3) -> Option<DVec3> {
    let scale = p.abs().max_element();
    if !p.is_finite() || !(scale > 0.) {
        return None;
    }
    Some((p / scale).normalize())
}

fn clearance(terrain:&ForestTerrain,thickness_m:f64,p:DVec3,scalar:u8)->Option<f64>{
    let d=p.length()-(terrain.frost_support_radius_m(p)?+thickness_m*f64::from(scalar)/255.);
    d.is_finite().then_some(d)
}
/// Conservative spherical bound from the actual profile, not four samples
/// or a rendered mesh. Every terrain noise term and the selected dune detail
/// is clamped to [-1,1]; water support <= max(ground, lake), frost <= thickness.
/// A strict exclusion removes the *whole* continuous segment; the original
/// chart-edge march and sample phase remain exact for everything else.
fn outside_all_thermal_surfaces(terrain:&ForestTerrain,thickness:f64,origin:DVec3,dir:DVec3,stop:f64)->bool{
    let s=terrain.settings();
    let outer=terrain.radius_m()+s.elevation_bounds_m().1.max(s.lake_level_m)+thickness;
    let ss=dir.length_squared();
    if !outer.is_finite()||!ss.is_finite()||ss<=0.{return false;}
    let t=(-origin.dot(dir)/ss).clamp(0.,stop);
    let closest=(origin+dir*t).length();
    let eps=(origin.abs().max_element()+stop+outer.abs()+1.)*128.*f64::EPSILON+1e-8;
    closest.is_finite()&&eps.is_finite()&&closest>outer+eps
}

/// Actual thermal origin test, shared by hand/fleet arbitration. An
/// embedded source is blocked (not a miss through ground/ice).
pub(crate) struct ClearThermalOrigin<'a>{
    terrain:&'a ForestTerrain,frost:&'a FrostSurface,origin:DVec3,thickness:f64,scalar:u8,clearance:f64
}
impl ClearThermalOrigin<'_>{
    pub(crate) fn first_contact(&self,forward:DVec3,reach:f64,blocker:Option<f64>)->Result<Option<GroundContact>,String>{
        ground_trace_inner(self.terrain,self.frost,self.thickness,self.origin,forward,reach,blocker,Some((self.scalar,self.clearance)))
    }
}
pub(crate) fn heat_origin_clear(terrain:&ForestTerrain,frost:&FrostSurface,thickness_m:f64,origin:DVec3)->Result<bool,String>{
    Ok(certify_thermal_origin(terrain,frost,thickness_m,origin)?.is_some())
}
/// This witness borrows the exact immutable terrain+frost inputs, so its
/// initial support sample cannot be reused after a simulation mutation.
pub(crate) fn certify_thermal_origin<'a>(terrain:&'a ForestTerrain,frost:&'a FrostSurface,thickness_m:f64,origin:DVec3)->Result<Option<ClearThermalOrigin<'a>>,String>{
    if terrain.radius_m().to_bits()!=frost.radius_m().to_bits()||!thickness_m.is_finite()
        ||thickness_m<0.||!origin.is_finite(){return Err("invalid ground trace origin".into())}
    let scalar=frost.frost_at(origin).ok_or("invalid initial frost sample")?;
    let distance=clearance(terrain,thickness_m,origin,scalar).ok_or("invalid initial ground")?;
    Ok((distance>0.).then_some(ClearThermalOrigin{terrain,frost,origin,thickness:thickness_m,scalar,clearance:distance}))
}

/// Bounded canonical trace, partitioned at true frost-grid boundaries. Smooth
/// terrain still uses bounded 12mm samples within each interval. Errors mean
/// unknown rather than clear; real object arbitration must not see an Err as
/// permission to heat through unknown terrain.
pub fn first_ground_contact_checked(
    terrain:&ForestTerrain,frost:&FrostSurface,thickness_m:f64,origin:DVec3,forward:DVec3,
    reach_m:f64,scene_blocker_m:Option<f64>,
)->Result<Option<GroundContact>,String>{
    ground_trace_inner(terrain,frost,thickness_m,origin,forward,reach_m,scene_blocker_m,None)
}
fn ground_trace_inner(
    terrain:&ForestTerrain,frost:&FrostSurface,thickness_m:f64,origin:DVec3,forward:DVec3,
    reach_m:f64,scene_blocker_m:Option<f64>,confirmed:Option<(u8,f64)>,
)->Result<Option<GroundContact>,String>{
    if terrain.radius_m().to_bits()!=frost.radius_m().to_bits()||!thickness_m.is_finite()
        ||thickness_m<0.||!origin.is_finite()||!reach_m.is_finite()||reach_m<=0.
        ||reach_m>MAX_THERMAL_TRACE_M{return Err("invalid ground trace".into())}
    let ray=unit(forward).ok_or("invalid ground trace direction")?;
    let stop=match scene_blocker_m{
        Some(d)if d.is_finite()&&d>=0.=>reach_m.min((d-CONTACT_TIE_M).max(0.)),
        Some(_)=>return Err("invalid ground trace blocker".into()),
        None=>reach_m,
    };
    if stop<=0.{return Ok(None)}
    if !(origin+ray*stop).is_finite(){return Err("invalid ground trace end".into())}
    let (origin_scalar,origin_clearance)=match confirmed{
        Some(read)=>read,
        None=>{
            let read=certify_thermal_origin(terrain,frost,thickness_m,origin)?.ok_or("blocked embedded thermal trace origin")?;
            (read.scalar,read.clearance)
        }
    };
    if outside_all_thermal_surfaces(terrain,thickness_m,origin,ray,stop){return Ok(None);}
    const FORWARD_GUARD_M:f64=1e-8;
    const MAX_INTERVALS:usize=131_072;
    let contact=|d:f64|->Result<Option<GroundContact>,String>{
        let point=origin+ray*d;
        let direction=unit(point).ok_or("invalid trace direction")?;
        Ok(Some(GroundContact{point,direction,distance_m:d}))
    };
    let mut at=0.;let mut steps=0usize;
    while at<stop{
        let probe=if at==0.{0.}else{(at+FORWARD_GUARD_M).min(stop)};
        let (scalar,edge)=if thickness_m>0.{frost.heat_ray_span(origin,ray,probe,stop).ok_or("invalid frost chart trace")?}
            else{(0,stop)};
        let edge=edge.max(probe).min(stop);
        // Higher frosted cell entered from a previously clear interval:
        // return its side hit using the forward-side canonical witness.
        let a=if probe==0. && scalar==origin_scalar{origin_clearance}else{
            clearance(terrain,thickness_m,origin+ray*probe,scalar).ok_or("invalid traced ground")?
        };
        if a<=0.{return contact(probe)}
        let mut lo=probe;
        // Uniform tile spans are usually long on near-radial rays: do not
        // re-read the frost tree for every continuous terrain sample.
        loop{
            steps+=1;
            if steps>MAX_INTERVALS{return Err("ground trace interval work limit".into())}
            if lo>=edge{break}
            let hi=(lo+TERRAIN_STEP_M).min(edge);
            let b=clearance(terrain,thickness_m,origin+ray*hi,scalar).ok_or("invalid traced ground")?;
            if b<=0.{
                let(mut l,mut h)=(lo,hi);
                for _ in 0..REFINEMENT_STEPS{
                    let mid=(l+h)*0.5;
                    if clearance(terrain,thickness_m,origin+ray*mid,scalar).ok_or("invalid trace refinement")?>0.{l=mid}else{h=mid}
                }
                return contact(h)
            }
            lo=hi;
        }
        if edge>=stop{
            let final_scalar=if thickness_m>0.{frost.frost_at(origin+ray*stop).ok_or("invalid final frost")?}else{0};
            if clearance(terrain,thickness_m,origin+ray*stop,final_scalar).ok_or("invalid final ground")?<=0.{return contact(stop)}
            return Ok(None)
        }
        // At an exactly outgoing chart tie, ensure positive forward progress.
        at=if edge<=at{(at+FORWARD_GUARD_M).min(stop)}else{edge};
    }
    Ok(None)
}

/// Compatibility read for historical ground-only probes/visual hints. Actual
/// object-vs-ground authority uses the checked variant above.
pub fn first_ground_contact(
    terrain:&ForestTerrain,frost:&FrostSurface,thickness_m:f64,origin:DVec3,forward:DVec3,
    reach_m:f64,scene_blocker_m:Option<f64>,
)->Option<GroundContact>{
    first_ground_contact_checked(terrain,frost,thickness_m,origin,forward,reach_m,scene_blocker_m).ok().flatten()
}

/// E278 parity: only close gestures can lean toward the ground from standing.
/// The trusted stance height is capped at standing height; jumping adds no
/// reach. The caller must scan scene occluders through this entire envelope,
/// but no object contact may use the extended distance.
pub fn standing_ground_reach(
    id: &str,
    reach: f64,
    eye_height_m: f64,
    origin: DVec3,
    forward: DVec3,
) -> f64 {
    if !matches!(id, "atem" | "feuerstock")
        || !eye_height_m.is_finite()
        || !reach.is_finite()
        || reach <= 0.
    {
        return reach;
    }
    let (Some(up), Some(ray)) = (unit(origin), unit(forward)) else {
        return reach;
    };
    if -up.dot(ray) <= 0. {
        return reach;
    }
    let rise = (eye_height_m.min(1.68) - 0.43).max(0.);
    (reach + rise).hypot(rise)
}

/// Shared witnessed actual contact envelope. Used by the Solo revalidation and
/// the Host router at both grant and commit; never expands horizontal reach.
pub fn object_reach_for_contact(tool_id:&str,eye_height_m:f64,origin:DVec3,forward:DVec3,
    contact_point:DVec3,base:f64)->Option<f64>{
    if !base.is_finite()||base<=0.||!eye_height_m.is_finite()||eye_height_m<0.
        ||!contact_point.is_finite()||!origin.is_finite(){return None}
    let offset=contact_point-origin;let distance=offset.length();
    let dir=unit(forward)?;
    if !distance.is_finite()||distance<=0.||offset.normalize().dot(dir)<1.-1e-6{return None}
    if distance<=base+1e-7{return Some(base)}
    let scan=standing_ground_reach(tool_id,base,eye_height_m,origin,dir);
    if !matches!(tool_id,"atem"|"feuerstock")||scan<=base||distance>scan+1e-7{return None}
    let up=unit(origin)?;let vertical=-up.dot(offset);let horizontal=(offset+up*vertical).length();
    (vertical.is_finite()&&vertical>0.&&horizontal.is_finite()&&horizontal<=base+1e-7).then_some(scan)
}

/// Call only from the host's accepted simulation/input step. Reach, cadence,
/// ownership, sandbox purchasing, footprint and budget all come from its
/// existing ForestEconomy, not an incoming command. A miss still advances
/// the economy's cooldown and releases continuous carry. One authoritative
/// frost mutation and one economy record per accepted pulse; a consumer may
/// partition the witness before invoking this again (after each individual
/// pulse if the scene requires contemporaneous after-state).
pub fn tick_global_heat(
    terrain: &ForestTerrain,
    frost: &mut FrostSurface,
    economy: &mut ForestEconomy,
    thickness_m: f64,
    dt_s: f64,
    holding: bool,
    origin: DVec3,
    forward: DVec3,
    scene_blocker_m: Option<f64>,
) -> Result<GlobalHeatTick, String> {
    tick_global_heat_with_receipt(
        terrain,
        frost,
        economy,
        thickness_m,
        dt_s,
        holding,
        origin,
        forward,
        scene_blocker_m,
        |_, _| {},
    )
}

/// Optional synchronous per-pulse observer sees the exact authoritative
/// after-state and its prior scalar witness, before a later overlapping
/// pulse changes anything. The observer never receives a mutable authority
/// or a guest-generated budget.
pub fn tick_global_heat_with_receipt(
    terrain: &ForestTerrain,
    frost: &mut FrostSurface,
    economy: &mut ForestEconomy,
    thickness_m: f64,
    dt_s: f64,
    holding: bool,
    origin: DVec3,
    forward: DVec3,
    scene_blocker_m: Option<f64>,
    on_receipt: impl FnMut(&FrostSurface, &GlobalHeatReceipt),
) -> Result<GlobalHeatTick, String> {
    tick_global_heat_at_reach(
        terrain,
        frost,
        economy,
        thickness_m,
        dt_s,
        holding,
        origin,
        forward,
        scene_blocker_m,
        None,
        on_receipt,
    )
}

/// Opt-in local E278 parity. The trusted scene query MUST have scanned the
/// entire output of `standing_ground_reach`, not merely the catalog reach.
/// This is ground-only: the caller still rejects distant object contacts.
/// Pulse is unchanged (catalog reach/radius/budget/cooldown stay exact).
pub fn tick_global_heat_with_standing_receipt(
    terrain: &ForestTerrain,
    frost: &mut FrostSurface,
    economy: &mut ForestEconomy,
    thickness_m: f64,
    dt_s: f64,
    holding: bool,
    origin: DVec3,
    forward: DVec3,
    scene_blocker_m: Option<f64>,
    eye_height_m: f64,
    on_receipt: impl FnMut(&FrostSurface, &GlobalHeatReceipt),
) -> Result<GlobalHeatTick, String> {
    if !eye_height_m.is_finite() || eye_height_m < 0. {
        return Err("invalid trusted eye height".into());
    }
    tick_global_heat_at_reach(
        terrain,
        frost,
        economy,
        thickness_m,
        dt_s,
        holding,
        origin,
        forward,
        scene_blocker_m,
        Some(eye_height_m),
        on_receipt,
    )
}

fn tick_global_heat_at_reach(
    terrain: &ForestTerrain,
    frost: &mut FrostSurface,
    economy: &mut ForestEconomy,
    thickness_m: f64,
    dt_s: f64,
    holding: bool,
    origin: DVec3,
    forward: DVec3,
    scene_blocker_m: Option<f64>,
    eye_height_m: Option<f64>,
    mut on_receipt: impl FnMut(&FrostSurface, &GlobalHeatReceipt),
) -> Result<GlobalHeatTick, String> {
    if terrain.radius_m().to_bits() != frost.radius_m().to_bits() {
        return Err("terrain/frost reference radius mismatch".into());
    }
    if !thickness_m.is_finite() || thickness_m < 0. {
        return Err("invalid nominal snow thickness".into());
    }
    // Keep the existing per-substep path allocation-free. Only these two
    // exact catalog IDs have a stance envelope.
    let selected_id = match economy.selected().id.as_str() {
        "atem" => "atem",
        "feuerstock" => "feuerstock",
        _ => "",
    };
    let reach = |base: f64| {
        eye_height_m.map_or(base, |height| {
            standing_ground_reach(selected_id, base, height, origin, forward)
        })
    };
    let selected_reach = reach(f64::from(economy.selected().reach_m));
    let contact = first_ground_contact(
        terrain,
        frost,
        thickness_m,
        origin,
        forward,
        selected_reach,
        scene_blocker_m,
    );
    let offers = economy.tick_heat(dt_s, holding, contact.is_some());
    let mut out = GlobalHeatTick {
        contact,
        ..Default::default()
    };
    if contact.is_none() {
        return Ok(out);
    }
    for (i, pulse) in offers.into_iter().enumerate() {
        let pulse_reach = reach(f64::from(pulse.reach_m));
        // Snow may retreat past reach or reveal another point on an angled ray.
        let current = if i == 0 {
            contact
        } else {
            first_ground_contact(
                terrain,
                frost,
                thickness_m,
                origin,
                forward,
                pulse_reach,
                scene_blocker_m,
            )
        };
        let Some(contact) = current else { continue };
        // Defensive consistency; normally selected reach is identical.
        if contact.distance_m > pulse_reach {
            continue;
        }
        let Some(ground_reach) = GroundReachWitness::for_contact(
            selected_id,
            pulse,
            contact,
            eye_height_m,
            origin,
            forward,
        ) else {
            continue;
        };
        match frost.apply_budgeted_disc_with_before(
            contact.direction,
            f64::from(pulse.radius_m),
            pulse.budget_m2,
        ) {
            Ok((delta, before)) => {
                let before_balance=economy.balance();
                economy.record_area(delta.newly_thawed_m2);
                let receipt = GlobalHeatReceipt {
                    contact,
                    pulse,
                    ground_reach,
                    delta,
                    before,
                    tool_index:economy.selected_index(),
                    paid_after_m2:economy.area(),
                    credited_euros:economy.balance()-before_balance,
                };
                on_receipt(frost, &receipt);
                out.receipts.push(receipt);
            }
            Err(error) => {
                out.rejected = Some(error);
                break;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thaw::FINE_FACE_RESOLUTION;
    use std::path::PathBuf;

    fn economy(sandbox: bool) -> ForestEconomy {
        let assets = std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
        ForestEconomy::load(&assets, sandbox).expect("actual tracked balancing.toml")
    }
    fn setup() -> (ForestTerrain, FrostSurface) {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let frost = FrostSurface::new(terrain.radius_m(), FINE_FACE_RESOLUTION).unwrap();
        (terrain, frost)
    }
    fn radial_origin(t: &ForestTerrain, d: DVec3, height: f64) -> DVec3 {
        t.ground_position(d).unwrap() + d.normalize() * height
    }
    #[test]
    fn shared_close_object_envelope_keeps_original_horizontal_budget(){
        let eye=DVec3::new(2001.6,0.,0.);
        let at=eye+DVec3::new(-1.5,0.3,0.);
        let ray=(at-eye).normalize();
        let reach=object_reach_for_contact("atem",1.68,eye,ray,at,0.5).unwrap();
        assert!(reach>0.5&&reach>=eye.distance(at));
        let far=eye+DVec3::new(-1.5,0.6,0.);
        assert!(object_reach_for_contact("atem",1.68,eye,(far-eye).normalize(),far,0.5).is_none());
        assert!(object_reach_for_contact("other",1.68,eye,ray,at,0.5).is_none());
        assert!(object_reach_for_contact("atem",0.43,eye,ray,at,0.5).is_none());
    }
    #[test]
    fn selected_lake_thermal_contact_is_visible_surface_not_floor(){
        use crate::terrain::{FOREST_TERRAIN_VERSION,ForestTerrainSettings,SelectedPlanetRecipe};
        let settings=ForestTerrainSettings{mean_elevation_m:-2.,broad_amplitude_m:0.,
            hill_amplitude_m:0.,detail_amplitude_m:0.,lake_level_m:0.,..Default::default()};
        let recipe=SelectedPlanetRecipe{size_id:1,version:FOREST_TERRAIN_VERSION,
            face_resolution:FINE_FACE_RESOLUTION,graph_face_side:16,village_count:24,additional_links:12,
            vegetation_subdivisions:4,biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION};
        let t=ForestTerrain::with_selected_recipe(42,2000.,settings,recipe).unwrap();
        let f=FrostSurface::new_compact(2000.,FINE_FACE_RESOLUTION).unwrap();
        let d=DVec3::Y;
        assert!(t.ground_radius_m(d).unwrap()<1999.);
        assert_eq!(t.frost_support_radius_m(d),Some(2000.));
        let hit=first_ground_contact_checked(&t,&f,0.15,d*2002.,-d,3.,None).unwrap().unwrap();
        assert!((hit.distance_m-1.85).abs()<1e-6);
        assert!(first_ground_contact_checked(&t,&f,0.15,d*2000.05,d,1.,None).is_err());
    }
    #[test]
    fn actual_spherical_contact_snow_thickness_reach_and_blockers() {
        let (t, mut f) = setup();
        for d in [
            DVec3::X,
            DVec3::Y,
            DVec3::NEG_Y,
            DVec3::new(1., 0., 1.),
            DVec3::new(1., 1., 1.),
        ] {
            let origin = radial_origin(&t, d, 0.6);
            let fresh = first_ground_contact(&t, &f, 0.15, origin, -d, 0.5, None).unwrap();
            assert!((fresh.distance_m - 0.45).abs() < 3e-7);
            assert!(first_ground_contact(&t, &f, 0.15, origin, -d, 0.44, None).is_none());
            assert!(first_ground_contact(&t, &f, 0.15, origin, -d, 0.5, Some(0.45)).is_none());
            assert!(first_ground_contact(&t, &f, 0.15, origin, d, 0.5, None).is_none());
            assert!(
                first_ground_contact(&t, &f, 0.15, radial_origin(&t, d, 0.1), -d, 0.5, None)
                    .is_none()
            );
            f.apply_disc(d, 0.2, 255).unwrap();
            assert!(first_ground_contact(&t, &f, 0.15, origin, -d, 0.5, None).is_none());
            let clear = first_ground_contact(&t, &f, 0.15, origin, -d, 0.7, None).unwrap();
            assert!((clear.distance_m - 0.6).abs() < 3e-7);
            let earth = first_ground_contact(&t, &f, 0., origin, -d, 0.7, None).unwrap();
            assert_eq!(clear, earth);
        }
    }

    #[test]
    fn host_receipts_exact_repeat_overlap_and_unchanged_earth() {
        let (t, mut f) = setup();
        let mut e = economy(false);
        let directions = [
            DVec3::X,
            DVec3::Y,
            DVec3::NEG_Y,
            DVec3::new(1., 0., 1.),
            DVec3::new(1., 1., 1.),
        ];
        let before_earth = directions.map(|d| t.sample(d).unwrap());
        for d in directions {
            let origin = radial_origin(&t, d, 0.35);
            let before = e.area();
            let fresh =
                tick_global_heat(&t, &mut f, &mut e, 0.15, 1., true, origin, -d, None).unwrap();
            assert!(fresh.rejected.is_none());
            assert_eq!(fresh.receipts.len(), 1);
            let r = &fresh.receipts[0];
            assert!((r.pulse.budget_m2 - 0.01).abs() < 1e-12);
            assert!((0.0099..=0.01).contains(&r.delta.newly_thawed_m2));
            assert_eq!(r.before.len(), r.delta.changed_tiles.len());
            assert_eq!(
                e.area().to_bits(),
                (before + r.delta.newly_thawed_m2).to_bits()
            );
            let again =
                tick_global_heat(&t, &mut f, &mut e, 0.15, 1., true, origin, -d, None).unwrap();
            assert_eq!(again.newly_thawed_m2(), 0.);
            assert_eq!(
                e.area().to_bits(),
                (before + r.delta.newly_thawed_m2).to_bits()
            );
        }
        assert_eq!(before_earth, directions.map(|d| t.sample(d).unwrap()));
        assert!((f.thawed_area_m2() - e.area()).abs() < 1e-10);
        let old = f.snapshot();
        let area = e.area();
        let origin = radial_origin(&t, DVec3::Z, 0.35);
        for (dir, blocker) in [(DVec3::Z, None), (-DVec3::Z, Some(0.1)), (DVec3::NAN, None)] {
            let miss =
                tick_global_heat(&t, &mut f, &mut e, 0.15, 1., true, origin, dir, blocker).unwrap();
            assert!(miss.receipts.is_empty());
        }
        assert_eq!(f.snapshot(), old);
        assert_eq!(e.area(), area);
        assert!(
            tick_global_heat(
                &t,
                &mut f,
                &mut e,
                f64::NAN,
                1.,
                true,
                origin,
                -DVec3::Z,
                None
            )
            .is_err()
        );
        assert_eq!(f.snapshot(), old);
    }

    #[test]
    fn actual_catalog_cadence_observer_and_sandbox_no_extra_budget() {
        let (t, mut a) = setup();
        let (_, mut b) = setup();
        let mut first = economy(true);
        let mut second = economy(true);
        assert!(first.purchase(8).unwrap());
        assert!(second.purchase(8).unwrap());
        assert!(first.select(8));
        assert!(second.select(8));
        let d = DVec3::new(1., 1., 1.);
        let origin = radial_origin(&t, d, 0.35);
        let mut expected = a.clone();
        let mut observed = 0;
        let single = tick_global_heat_with_receipt(
            &t,
            &mut a,
            &mut first,
            0.15,
            0.2,
            true,
            origin,
            -d,
            None,
            |after, r| {
                // Verify every changed cell against the actual state before this
                // pulse. Replay only to a proof replica, never the active authority.
                for tile in &r.delta.changed_tiles {
                    let edge = after.tile_edge();
                    let c = crate::thaw::FrostCell {
                        face: tile.key.face,
                        x: tile.key.x * edge,
                        y: tile.key.y * edge,
                    };
                    assert_eq!(r.before.frost_cell(c), expected.frost_cell(c));
                }
                expected.merge_delta(&r.delta).unwrap();
                assert_eq!(expected.snapshot(), after.snapshot());
                observed += 1;
            },
        )
        .unwrap();
        assert_eq!(observed, single.receipts.len());
        assert!(observed > 1);
        for _ in 0..4 {
            tick_global_heat(&t, &mut b, &mut second, 0.15, 0.05, true, origin, -d, None).unwrap();
        }
        assert_eq!(a.snapshot(), b.snapshot());
        assert_eq!(first.area().to_bits(), second.area().to_bits());
        assert!(first.area() > 0.);
        for r in single.receipts {
            assert!(r.delta.newly_thawed_m2 <= r.pulse.budget_m2);
        }
    }
}
