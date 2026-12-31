//! E291 one selected Cessna mechanical state, integrated in the existing
//! Fleet substep. SI units and body-space tangent flight, not an altitude
//! controller, propeller animation, independent physics clock, or energy sink.
use super::*;
use crate::fleet_profiles::CessnaFlightProfile;
use drive::MechanicalPose;

// Authored all three original buschflugzeug LODs, with z expressed forward
// (negated GLB z). Main wheels at +/-1.24, y=.37, z=-.23; nose joint y=.30,
// z=2.44. Max original rotating wheel extrema exceed radius by <.001m.
const GEAR:[DVec3;3]=[DVec3::new(-1.24,-0.002,-0.23),DVec3::new(1.24,-0.002,-0.23),DVec3::new(0.,-0.002,2.44)];
// Conservative low-point samples from the original three actual mesh banks;
// rotating prop disc bottom y=.4548, tail/fuselage/struts and wing span 5.495.
// The separate continuous original paid/tree OBB sweep covers the entire
// pitched/banked chassis, including propeller and wings. These points are
// the terrain/gear witness; no heat swath enters this calculation.
const LOW:[DVec3;21]=[
    DVec3::new(-0.99,0.45,3.54),DVec3::new(0.,0.45,3.54),DVec3::new(0.99,0.45,3.54),
    DVec3::new(0.,0.70,2.52),DVec3::new(0.,0.53,1.05),DVec3::new(0.,0.50,0.),
    DVec3::new(-1.10,0.30,-0.16),DVec3::new(1.10,0.30,-0.16),DVec3::new(0.,0.54,-1.05),
    DVec3::new(0.,1.08,-4.95),DVec3::new(-1.82,1.64,-4.50),DVec3::new(1.82,1.64,-4.50),
    DVec3::new(-1.80,1.64,1.12),DVec3::new(1.80,1.64,1.12),DVec3::new(-3.60,2.54,1.16),DVec3::new(3.60,2.54,1.16),
    DVec3::new(-5.50,2.68,1.08),DVec3::new(5.50,2.68,1.08),DVec3::new(-5.50,2.68,-0.39),DVec3::new(5.50,2.68,-0.39),
    DVec3::new(0.,1.08,-3.04),
];
const GEAR_TOLERANCE:f64=0.012;
const LIFT_OFF_CLEARANCE:f64=0.0001;

#[derive(Clone,Copy,Debug)]
pub(super) struct Motion {
    pub(super) radius:f64,pub(super) throttle:f64,pub(super) grounded:bool,
    pub(super) vertical:f64,pitch:f64,bank:f64,
}
impl Motion {
    pub(super) fn pose(self,q:DVec3,heading:DVec3)->MechanicalPose{
        let right0=heading.cross(q).normalize();
        let forward=heading*self.pitch.cos()+q*self.pitch.sin();
        let y=right0.cross(forward).normalize();
        let right=right0*self.bank.cos()+y*self.bank.sin();
        MechanicalPose{origin:q*self.radius,forward,up:right.cross(forward).normalize(),right}
    }
}
fn body_point(p:MechanicalPose,v:DVec3)->DVec3{p.origin+p.right*v.x+p.up*v.y+p.forward*v.z}
fn approach(value:f64,target:f64,dt:f64,tau:f64)->f64{value+(target-value)*(1.-(-dt/tau).exp())}
fn turn(h:DVec3,q:DVec3,yaw:f64)->DVec3{tangent(h*yaw.cos()+h.cross(q)*yaw.sin(),q)}
fn smooth(t:f64)->f64{let x=t.clamp(0.,1.);x*x*(3.-2.*x)}
/// Exact same radial ice/earth/water floor as drive::surface, but the cheap
/// height query does not recompute normals for each terrain witness.
fn floor(world:&WorldView,frost:&FrostSurface,q:DVec3)->Option<f64>{
    if !q.is_normalized(){return None;}
    let t=&world.terrain;let earth=t.ground_radius_m(q)?;
    let snow=SNOW_M*f64::from(frost.frost_at(q)?)/255.;
    let radius=(earth+snow).max(t.radius_m()+t.settings().lake_level_m);
    (radius.is_finite()&&radius>0.).then_some(radius)
}
fn gap(world:&WorldView,frost:&FrostSurface,p:MechanicalPose,v:DVec3)->Option<f64>{
    let pt=body_point(p,v);let d=pt.try_normalize()?;
    Some(pt.length()-floor(world,frost,d)?)
}
fn min_gear_gap(world:&WorldView,frost:&FrostSurface,p:MechanicalPose)->Option<f64>{
    GEAR.into_iter().try_fold(f64::INFINITY,|a,v|Some(a.min(gap(world,frost,p,v)?)))
}
fn low_clear(world:&WorldView,frost:&FrostSurface,p:MechanicalPose)->bool{
    // A conservative whole-plane radius bound above the actual terrain
    // maximum means no ground probe can touch (no per-vertex CPU work aloft).
    let (_,hi)=world.terrain.settings().elevation_bounds_m();
    if p.origin.length()-8.>world.terrain.radius_m()+hi.max(world.terrain.settings().lake_level_m)+SNOW_M{return true;}
    LOW.into_iter().all(|v|gap(world,frost,p,v).is_some_and(|g|g>=0.02))
}
/// Three actual gear pivots determine a supported earth/snow plane. Fit
/// radial origin to the lowest rotating tyre at the exact tilted coordinates,
/// never pull an airborne hull up/down simply because terrain changes.
fn fit_gear(world:&WorldView,frost:&FrostSurface,q:DVec3,heading:DVec3,mut state:Motion)->Option<Motion>{
    for _ in 0..3{
        let pose=state.pose(q,heading);
        let g=min_gear_gap(world,frost,pose)?;
        if g.abs()<1e-6{break;}
        state.radius-=g;
    }
    let g=min_gear_gap(world,frost,state.pose(q,heading))?;
    if g<0.{state.radius+=(-g)*1.002;}
    Some(state)
}
/// Actual selected parked/taxi/landing support, not the historical aircraft
/// fake rectangular bumper/wheel plane. A steep or wet approach may be flown
/// over but cannot become a landing by an automatic snap.
pub(super) fn ground_motion(world:&WorldView,frost:&FrostSurface,q:DVec3,heading:DVec3,c:&CessnaFlightProfile)->Option<Motion>{
    let base=floor(world,frost,q)?;let right=heading.cross(q).try_normalize()?;
    let mut support=[0.;3];
    for (j,v) in GEAR.into_iter().enumerate(){
        let d=(q*base+right*v.x+heading*v.z).try_normalize()?;
        let sample=world.terrain.sample(d)?;
        if sample.water!=terrain::WaterKind::Dry||sample.slope_radians()>c.ground_tilt_limit_rad{return None;}
        support[j]=(d*floor(world,frost,d)?).dot(q);
    }
    let [l,r,n]=support;
    let pitch=((n-(l+r)*0.5)/2.67).atan();let bank=((r-l)/2.48).atan();
    if pitch.abs()>c.ground_tilt_limit_rad||bank.abs()>c.ground_tilt_limit_rad{return None;}
    let state=fit_gear(world,frost,q,heading,Motion{radius:base,throttle:0.,grounded:true,vertical:0.,pitch,bank})?;
    low_clear(world,frost,state.pose(q,heading)).then_some(state)
}
/// Positive speed is actual forward motion. W/S changes persistent throttle;
/// neutral does not cut forward velocity to zero. S brakes to zero, never
/// reverses a Cessna or creates thrust/kWh from a second simulation.
fn throttle_and_speed(c:&CessnaFlightProfile,p:&VehicleProfile,throttle:f64,speed:f64,drive:f64,dt:f64)->(f64,f64){
    let throttle=(throttle+drive.clamp(-1.,1.)*c.throttle_rate_s*dt).clamp(0.,1.);
    let target=throttle*p.travel_speed_m_s;
    let acceleration=p.acceleration_m_s2*dt;
    let next=(speed+(target-speed).clamp(-acceleration*1.35,acceleration)).clamp(0.,p.travel_speed_m_s);
    (throttle,next)
}
/// Bounded arcade lift. Neutral cruise levels; slowly losing airflow causes
/// a controlled sink even at zero throttle/speed. Positive pitch not backed
/// by airflow cannot hold the aircraft up. Bank has a small real lift cost.
fn vertical_target(c:&CessnaFlightProfile,p:&VehicleProfile,speed:f64,pitch:f64,bank:f64)->f64{
    let lift=smooth((speed-c.stall_speed_m_s*0.68)/(c.takeoff_speed_m_s-c.stall_speed_m_s*0.68));
    let banked=lift*(0.72+0.28*bank.cos());
    let desired=(speed*pitch.sin()).clamp(-p.climb_m_s,p.climb_m_s);
    (desired*lift-c.stall_sink_m_s*(1.-banked)).clamp(-p.climb_m_s,p.climb_m_s)
}
fn coordinated_turn(c:&CessnaFlightProfile,p:&VehicleProfile,speed:f64,bank:f64)->f64{
    // With positive steer the right wing goes down (negative bank). Positive
    // yaw then follows the actual bank, not an independent cosmetic tilt.
    let authority=(speed/c.stall_speed_m_s).clamp(0.,1.);
    (-c.turn_gravity_m_s2*bank.tan()/speed.max(c.stall_speed_m_s)*authority).clamp(-p.turn_rad_s,p.turn_rad_s)
}

pub(super) struct Offer {pub(super) state:Motion,pub(super) q:DVec3,pub(super) heading:DVec3,pub(super) speed:f64,pub(super) distance:f64,pub(super) altitude:f64}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) enum FlightAttempt {
    Normal,
    GroundStop,
    // A real pilot-commanded landing abort at immediate gear clearance.
    // Level off from the rejected sinking step; never lift without airflow.
    GoAround,
}
fn go_around_supported(c:&CessnaFlightProfile,p:&VehicleProfile,gear:f64,dt:f64,grounded:bool,input:Controls,throttle:f64,speed:f64)->bool{
    !grounded && gear.is_finite() && gear>=-GEAR_TOLERANCE
        && gear<=0.025+p.climb_m_s*dt+GEAR_TOLERANCE
        // Neutral W/S holds the actual existing throttle. Shift alone is
        // a real climb request if already powered or carrying flight speed.
        // An explicitly braking pilot must not be put into go-around.
        && input.drive>=0. && (input.drive>0. || throttle>0. || speed>=c.takeoff_speed_m_s)
        && input.climb>0.08 && c.takeoff_speed_m_s>0.
}
/// Same existing flight response, except a contact-aborted sink cannot
/// accumulate/reoffer blocked downward velocity. A low stalled aircraft may
/// only level against the rejected landing boundary; upward motion still
/// needs actual back-pressure, airflow, attitude response, and sweep proof.
fn airborne_vertical(c:&CessnaFlightProfile,p:&VehicleProfile,old:f64,target:f64,dt:f64,recover:bool)->f64{
    let (old,target)=if recover{(old.max(0.),target.max(0.))}else{(old,target)};
    approach(old,target,dt,c.vertical_response_s).clamp(-p.climb_m_s,p.climb_m_s)
}
impl Fleet {
    /// A single prospective aircraft state (including full pitched/banked
    /// mechanical transform). Commit it only after the actual source, terrain,
    /// old/new original hull, paid property and peer collision all pass.
    pub(super) fn aircraft_offer(&self,world:&WorldView,frost:&FrostSurface,paid:Option<&dyn FleetPaidRead>,wood:FleetWoodMode<'_>,input:Controls,dt:f64,attempt:FlightAttempt)->Result<Offer,FieldService>{
        let c=self.profiles.cessna_flight().ok_or(FieldService::Blocked)?;
        let p=&self.profiles.tiers[PLANE];
        let existing=self.aircraft;
        let mut old=if existing.is_none_or(|s|s.grounded){
            let mut s=ground_motion(world,frost,self.dir,self.heading,c).ok_or(FieldService::Blocked)?;
            s.throttle=existing.map_or(0.,|s|s.throttle);s
        }else{existing.ok_or(FieldService::Blocked)?};
        let from=old.pose(self.dir,self.heading);
        if !dt.is_finite()||dt<=0.||!self.speed.is_finite(){return Err(FieldService::Blocked);}
        let impact=attempt==FlightAttempt::GroundStop;
        let recover=attempt==FlightAttempt::GoAround;
        // A ground-stop proposal cannot erase an airborne forward velocity.
        // Landing abort is allowed only at a real currently proved imminent
        // gear contact, with an explicit positive throttle/pitch command.
        if (impact&&!old.grounded)||(recover&&!go_around_supported(
            c,p,min_gear_gap(world,frost,from).ok_or(FieldService::Blocked)?,dt,old.grounded,input,old.throttle,self.speed
        )){return Err(FieldService::Blocked);}
        let (throttle,speed)=if impact{(0.,0.)}else{throttle_and_speed(c,p,old.throttle,self.speed.max(0.),input.drive,dt)};
        old.throttle=throttle;
        let steer=if impact{0.}else{input.steer.clamp(-1.,1.)};
        let pitch_axis=if impact{0.}else{input.climb.clamp(-1.,1.)};
        let mut next=old;
        if !old.grounded&&!recover{
            next.pitch=approach(old.pitch,pitch_axis*c.pitch_limit_rad,dt,c.attitude_response_s).clamp(-c.pitch_limit_rad,c.pitch_limit_rad);
            next.bank=approach(old.bank,-steer*c.bank_limit_rad,dt,c.attitude_response_s).clamp(-c.bank_limit_rad,c.bank_limit_rad);
        }
        // While aborting an imminent rejected touchdown, hold the last
        // certified attitude: trying to rotate a tail/main wheel through
        // the water boundary can otherwise reject every throttle substep.
        // Normal pitch/bank control immediately resumes on a safe normal
        // offer. The whole fixed-attitude recovery still undergoes sweep.
        let yaw=if old.grounded{steer*p.turn_rad_s*(speed/6.).clamp(0.,1.)}else{coordinated_turn(c,p,speed,next.bank)}*dt;
        let heading=turn(self.heading,self.dir,yaw);
        let distance=if impact{0.}else{(self.speed.max(0.)+speed)*0.5*dt};
        let arc=distance/world.terrain.radius_m();
        let q=(self.dir*arc.cos()+heading*arc.sin()).normalize();let heading=tangent(heading,q);
        let mut altitude=0.;
        if old.grounded{
            // First roll on the actual three gear contacts, requiring dry
            // body support. Takeoff is a deliberate rotation after real speed.
            let mut ground=ground_motion(world,frost,q,heading,c).ok_or(FieldService::Blocked)?;
            ground.throttle=throttle;next=ground;
            if !drive::allowed(world,q,0.,PLANE,p,&self.profiles,wood.is_legacy())||!self.groundable(world,PLANE,q,heading,wood){return Err(FieldService::Blocked);}
            if speed>=c.takeoff_speed_m_s&&pitch_axis>0.08&&!impact{
                let requested=(ground.pitch+pitch_axis*0.16).clamp(-c.pitch_limit_rad,c.pitch_limit_rad);
                next.pitch=approach(old.pitch,requested,dt,c.attitude_response_s);
                next=fit_gear(world,frost,q,heading,next).ok_or(FieldService::Blocked)?;
                // Rotation is relative to the supported runway. An initial
                // damped pitch may still point below the radial horizon on a
                // downhill takeoff, so do not reset every tiny lift substep.
                let command=(speed*(pitch_axis*0.16).sin()).clamp(0.,p.climb_m_s);
                next.vertical=approach(0.,command,dt,c.vertical_response_s);
                let rise=next.vertical*dt;
                next.radius+=rise;
                let gear=min_gear_gap(world,frost,next.pose(q,heading)).ok_or(FieldService::Blocked)?;
                if gear>1e-7{next.grounded=false;altitude=gear;}else{next=ground;}
            }
        }else{
            let center=floor(world,frost,q).ok_or(FieldService::Blocked)?;
            let margin=p.max_altitude_m-(old.radius-center);
            let mut v=vertical_target(c,p,speed,next.pitch,next.bank);
            if recover{
                // Same speed-qualified arcade pull-up used for runway
                // rotation. No free upward motion while below takeoff speed,
                // even if the previous blocked pose was pitched up.
                v=if speed>=c.takeoff_speed_m_s{
                    (speed*(pitch_axis*0.16).sin()).clamp(0.,p.climb_m_s)
                }else{0.};
            }
            if v>0.{v=v.min((margin/dt).max(0.));}
            next.vertical=airborne_vertical(c,p,next.vertical,v,dt,recover);
            next.radius+=next.vertical*dt;
            // Absolute radius is continuous: do not snap to terrain on an
            // uphill/downhill crossing or silently pull down to an AGL cap.
            if next.radius>center+p.max_altitude_m{
                if old.radius<=center+p.max_altitude_m&&next.vertical>0.{next.radius=center+p.max_altitude_m;next.vertical=0.;}
                else{return Err(FieldService::Blocked);}
            }
            let gear=min_gear_gap(world,frost,next.pose(q,heading)).ok_or(FieldService::Blocked)?;
            if !recover&&gear<=0.025&&next.vertical<=0.{
                // No snap through an obstruction or while wing-low: only
                // actual plausible dry gear/support, bounded pitch and bank.
                let mut landed=ground_motion(world,frost,q,heading,c).ok_or(FieldService::Blocked)?;
                if (next.pitch-landed.pitch).abs()>c.landing_tilt_limit_rad||(next.bank-landed.bank).abs()>c.landing_tilt_limit_rad
                    ||gear < -(p.climb_m_s*dt+0.08)||!self.groundable(world,PLANE,q,heading,wood){return Err(FieldService::Blocked);}
                // Same actual point, supported plane. The original complete
                // sweep below also covers this bounded settling rotation.
                landed.throttle=throttle;next=landed;altitude=0.;
            }else{
                // Recovery is never a landing or water taxi. Its actual
                // prospective gear pose must remain above the surface.
                let clearance_limit=if recover{0.}else{-GEAR_TOLERANCE};
                if gear<clearance_limit{return Err(FieldService::Blocked);}
                altitude=gear.max(LIFT_OFF_CLEARANCE);
                if altitude>p.max_altitude_m{return Err(FieldService::Blocked);}
            }
        }
        let to=next.pose(q,heading);
        if !low_clear(world,frost,to){return Err(FieldService::Blocked);}
        // Sample actual intermediate low-airframe ground clearance for a
        // moving/turning flight below its conservative terrain envelope.
        if !old.grounded&&!next.grounded&&distance>0.{
            let middle=self.dir.lerp(q,0.5).try_normalize().ok_or(FieldService::Blocked)?;
            let mh=tangent(self.heading.lerp(heading,0.5),middle);
            let mid=Motion{radius:(old.radius+next.radius)*0.5,pitch:(old.pitch+next.pitch)*0.5,bank:(old.bank+next.bank)*0.5,..old};
            let pose=mid.pose(middle,mh);
            if !low_clear(world,frost,pose)||min_gear_gap(world,frost,pose).is_none_or(|v|v< -GEAR_TOLERANCE){return Err(FieldService::Blocked);}
        }
        self.checked_road_sweep(paid,wood,PLANE,from,to,0.)?;
        Ok(Offer{state:next,q,heading,speed,distance,altitude})
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn profiles()->crate::fleet_profiles::FleetProfiles{crate::fleet_profiles::FleetProfiles::from_toml(include_str!("../../../assets/balancing.toml")).unwrap()}
    #[test]
    fn e291_throttle_forward_only_neutral_holds_and_brake_stalls(){
        let f=profiles();let c=f.cessna_flight().unwrap();let p=&f.tiers[PLANE];
        let (mut thrust,mut speed)=(0.,0.);
        for _ in 0..360{(thrust,speed)=throttle_and_speed(c,p,thrust,speed,1.,1./60.);}
        assert_eq!(thrust,1.);assert_eq!(speed,p.travel_speed_m_s);
        for _ in 0..60{(thrust,speed)=throttle_and_speed(c,p,thrust,speed,0.,1./60.);}
        assert_eq!(speed,p.travel_speed_m_s);
        for _ in 0..360{(thrust,speed)=throttle_and_speed(c,p,thrust,speed,-1.,1./60.);assert!(speed>=0.);}
        assert_eq!((thrust,speed),(0.,0.));assert!(vertical_target(c,p,speed,0.,0.)<=-c.stall_sink_m_s);
        assert_eq!(vertical_target(c,p,p.travel_speed_m_s,0.,0.),0.);
        assert!(vertical_target(c,p,c.takeoff_speed_m_s,0.16,0.)>0.);
        assert!(vertical_target(c,p,p.travel_speed_m_s,-0.2,0.)<0.);
    }
    #[test]
    fn e291_actual_lake_contact_abort_preserves_airflow_and_only_swept_candidate_moves() {
        use crate::{layout::{ForestLayout,ForestLayoutSettings},terrain::ForestTerrain};
        use std::sync::Arc;
        let profiles=profiles();
        let c=profiles.cessna_flight().unwrap().clone();
        let terrain=Arc::new(ForestTerrain::new(42,2000.).unwrap());
        let layout=Arc::new(ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap());
        // Find an actual dry-forbidden lake approach with room for all three
        // gear samples and the original lower airframe. No invented floor.
        let q=(0..4096).find_map(|i|{
            let y=1.-2.*(i as f64+0.5)/4096.;
            let phi=i as f64*2.399963229728653;
            let horizontal=(1.-y*y).sqrt();
            let q=DVec3::new(horizontal*phi.cos(),y,horizontal*phi.sin());
            let h=tangent(DVec3::Z,q);let right=h.cross(q);
            let wet=[(0.,0.),(-8.,0.),(8.,0.),(0.,-8.),(0.,8.)]
                .into_iter().all(|(x,z)|{
                    let d=(q*terrain.radius_m()+right*x+h*z).normalize();
                    terrain.sample(d).is_some_and(|s|s.water==terrain::WaterKind::Lake)
                });
            wet.then_some(q)
        }).expect("actual terrain contains an open lake approach");
        let heading=tangent(DVec3::Z,q);
        let world=WorldView{terrain,layout,support:WorldSupport::default(),center:None,
            entities:Vec::new(),villages:Vec::new(),woody:Vec::new()};
        let frost=FrostSurface::new(world.terrain.radius_m(),8192).unwrap();
        let mut fleet=Fleet::new(profiles,q,heading,true);
        fleet.unified=true;
        fleet.index=Some(PLANE);
        fleet.speed=c.takeoff_speed_m_s;
        let mut motion=Motion{radius:floor(&world,&frost,q).unwrap(),throttle:0.7,
            grounded:false,vertical:-1.,pitch:0.,bank:0.};
        motion=fit_gear(&world,&frost,q,heading,motion).unwrap();
        motion.radius+=0.020;
        fleet.altitude=min_gear_gap(&world,&frost,motion.pose(q,heading)).unwrap();
        fleet.aircraft=Some(motion);
        let input=Controls{drive:1.,climb:1.,..Default::default()};
        let dt=1./120.;
        let before=(fleet.dir,fleet.heading,fleet.speed,motion.radius);
        assert!(matches!(fleet.aircraft_offer(&world,&frost,None,FleetWoodMode::Legacy,input,dt,FlightAttempt::Normal),
            Err(FieldService::Blocked)));
        // A failed offer is not an authoritative mutation.
        assert_eq!((fleet.dir,fleet.heading,fleet.speed,fleet.aircraft.unwrap().radius),before);
        let recovered=fleet.aircraft_offer(&world,&frost,None,FleetWoodMode::Legacy,input,dt,FlightAttempt::GoAround)
            .expect("bounded commanded go-around must be possible over a clear wet site");
        assert!(!recovered.state.grounded && recovered.state.radius>=motion.radius);
        assert!(recovered.speed>0. && recovered.distance>0. && recovered.state.throttle>motion.throttle);
        assert!(min_gear_gap(&world,&frost,recovered.state.pose(recovered.q,recovered.heading)).unwrap()>=0.);
        // At zero airflow an abort levels the rejected sink, but cannot lift.
        let p=&fleet.profiles.tiers[PLANE];
        let stall=vertical_target(&c,p,0.,c.pitch_limit_rad,0.);
        assert_eq!(airborne_vertical(&c,p,-2.,stall,dt,true),0.);
        assert!(airborne_vertical(&c,p,-2.,stall,dt,false)<0.);
    }

    #[test]
    fn neutral_throttle_pitch_up_can_abort_with_existing_power_but_brake_cannot() {
        let f=profiles();let c=f.cessna_flight().unwrap();let p=&f.tiers[PLANE];
        let dt=1./120.;
        let climb=Controls{climb:1.,..Default::default()};
        assert!(go_around_supported(c,p,0.02,dt,false,climb,0.7,c.takeoff_speed_m_s));
        assert!(go_around_supported(c,p,0.02,dt,false,climb,0.,c.takeoff_speed_m_s));
        assert!(!go_around_supported(c,p,0.02,dt,false,climb,0.,0.));
        assert!(!go_around_supported(c,p,0.02,dt,false,
            Controls{drive:-1.,..climb},0.7,c.takeoff_speed_m_s));
        assert!(!go_around_supported(c,p,0.02,dt,true,climb,0.7,c.takeoff_speed_m_s));
    }

    #[test]
    fn e291_coordinated_banking_and_pitch_are_actual_orthonormal_body(){
        let f=profiles();let c=f.cessna_flight().unwrap();let p=&f.tiers[PLANE];
        let q=DVec3::Y;let h=DVec3::NEG_Z;
        let moving=Motion{radius:2005.,throttle:0.7,grounded:false,vertical:1.,pitch:0.24,bank:-0.5};
        let pose=moving.pose(q,h);
        assert!(pose.forward.dot(q)>0.&&pose.right.dot(q)<0.&&pose.forward.dot(pose.up).abs()<1e-10&&pose.up.dot(q)>0.);
        assert!(coordinated_turn(c,p,22.,moving.bank)>0.&&coordinated_turn(c,p,22.,-moving.bank)<0.);
        assert_eq!(coordinated_turn(c,p,0.,moving.bank),0.);
        let mut pitch=moving.pitch;let mut bank=moving.bank;
        for _ in 0..180{pitch=approach(pitch,0.,1./60.,c.attitude_response_s);bank=approach(bank,0.,1./60.,c.attitude_response_s);}
        assert!(pitch.abs()<0.001&&bank.abs()<0.001);
    }
}
