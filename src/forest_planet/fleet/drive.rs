use super::*;

pub(super) fn surface(world: &WorldView, frost: &FrostSurface, dir: DVec3) -> DVec3 {
    let s = world.terrain.sample(dir).expect("unit vehicle direction");
    let depth = SNOW_M * f64::from(frost.frost_at(dir).unwrap_or_default()) / 255.;
    dir * (s.ground_radius_m + depth).max(s.water_surface_radius_m.unwrap_or(0.))
}
pub(super) fn allowed(
    world: &WorldView,
    q: DVec3,
    alt: f64,
    i: usize,
    p: &VehicleProfile,
    cfg: &FleetProfiles,
    legacy_trees:bool,
) -> bool {
    let Some(s) = world.terrain.sample(q) else {
        return false;
    };
    if alt > cfg.clearance_m {
        return true;
    }
    if i != HOVER
        && (s.water == terrain::WaterKind::Lake || s.slope_radians().tan() > cfg.max_grade)
    {
        return false;
    }
    let half = p.front_width_m / 2.;
    if legacy_trees&&world
        .woody
        .iter()
        .any(|tree| tree.distance_squared(q) * world.terrain.radius_m().powi(2) < half.powi(2))
    {
        return false;
    }
    !world.support.blocked(s.ground_position())
}
/// Ground support samples for the original four wheeled contact positions.
/// All three authored LODs have the same axle pivots and Rubber transverse
/// POSITION extrema; coordinates are actual metres, not bumper or heat width.
/// A tread's centre and both lateral edges follow the candidate chassis
/// heading. This is a bounded shoreline support check, not a second wheel
/// sim, steering-joint controller, or a full continuous tyre collision proof.
fn ground_tread_clear(i:usize,q:DVec3,heading:DVec3,mut land:impl FnMut(DVec3)->bool)->bool{
    let (track,axle,half_tread)=match i{
        0=>(0.93,1.42,0.155), // G-Class front/rear original joints/Rubber
        2=>(1.22,1.55,0.190), // Unimog original joints/Rubber
        _=>return true, // preserve aircraft, hovercraft and UFO
    };
    if !q.is_normalized()||!heading.is_normalized()||heading.dot(q).abs()>1e-6{return false;}
    let right=heading.cross(q);
    for z in [-axle,axle]{
        let row=step_dir(q,heading,z);
        for side in [-track,track]{
            for x in [side-half_tread,side,side+half_tread]{
                if !land(step_dir(row,right,x)){return false;}
            }
        }
    }
    true
}
/// Same authoritative Lake predicate as ForestTerrain::sample: ground below
/// the existing frozen lake level. Use the existing height-only query (no
/// repeated normal/moisture calculation for the extra tread locations).
/// If additive radius rounding could decide a near equality, defer to the
/// actual complete terrain classifier, never a different water threshold.
fn nonlake_ground(terrain:&terrain::ForestTerrain,q:DVec3)->bool{
    let Some(ground)=terrain.ground_radius_m(q)else{return false;};
    let level=terrain.radius_m()+terrain.settings().lake_level_m;
    if !ground.is_finite()||!level.is_finite(){return false;}
    let roundoff=64.*f64::EPSILON*ground.abs().max(level.abs()).max(1.);
    if (ground-level).abs()<=roundoff{
        terrain.sample(q).is_some_and(|s|s.water!=terrain::WaterKind::Lake)
    }else{ground>level}
}
/// The already active unified Fleet owns both the movement candidate and
/// this cheap support read. The historical standalone demonstration keeps
/// its prior rule; no wetland policy change and no effect on other classes.
fn unified_tread_clear(unified:bool,world:&WorldView,i:usize,q:DVec3,heading:DVec3)->bool{
    !unified||ground_tread_clear(i,q,heading,|point|nonlake_ground(&world.terrain,point))
}
/// Same original physical chassis/suspension basis for art and paid-body
/// overlap. Only legacy Cessna bank and UFO bob are presentation offsets.
#[derive(Clone,Copy)]
pub(super) struct MechanicalPose { pub origin:DVec3,pub forward:DVec3,pub up:DVec3,pub right:DVec3 }
pub(super) fn mechanical_pose(world:&WorldView,frost:&FrostSurface,i:usize,p:&VehicleProfile,dir:DVec3,f:DVec3,altitude_m:f64)->MechanicalPose{
    let right = f.cross(dir);
    let mut ground = surface(world, frost, dir);
    let mut up = dir;
    if altitude_m <= 0. && i != UFO {
        // Chassis follows the wheel/support plane across a crest. Sample
        // both tracks, then raise only by the largest real penetration.
        let span = if p.wheel_base_m > 0. {
            p.wheel_base_m / 2.
        } else {
            p.front_width_m / 2.
        };
        let half = p.front_width_m / 2.;
        let at = |x: f64, z: f64| {
            surface(world, frost, step_dir(step_dir(dir, f, z), right, x))
        };
        let (fl, fr, rl, rr) = (
            at(-half, span),
            at(half, span),
            at(-half, -span),
            at(half, -span),
        );
        up = (fr + rr - fl - rl)
            .cross(fl + fr - rl - rr)
            .try_normalize()
            .unwrap_or(up);
        if up.dot(dir) < 0. {
            up = -up
        }
        let mut rise = [fl, fr, rl, rr]
            .iter()
            .map(|pos| (*pos - ground).dot(up))
            .fold(f64::NEG_INFINITY, f64::max);
        for x in [-half, 0., half] {
            rise = rise.max(
                (at(x, -p.front_z_m) - ground).dot(up) - p.front_y_m + p.wheel_radius_m / 2.,
            );
        }
        ground += up * rise;
        if i == HOVER {
            ground += up * art::SKIRT_DEPTH
        }
    }
    let forward=tangent(f,up);
    MechanicalPose{origin:ground+dir*altitude_m,forward,up,right:forward.cross(up).normalize()}
}

// Authored outer wheel pivots in metres (local +Z below is forward, not GLB Z).
pub(super) fn road_axles(tier:usize)->Option<[(f64,f64);4]> {
    let (x,z)=match tier {0=>(0.93,1.42),2=>(1.22,1.55),_=>return None};
    Some([(-x,z),(x,z),(-x,-z),(x,-z)])
}
fn ground_heights(world:&WorldView,frost:&FrostSurface,q:DVec3,heading:DVec3,axles:&[(f64,f64);4])->[f64;4]{
    let right=heading.cross(q);let radius=world.terrain.radius_m();
    axles.map(|(x,z)|{
        let at=(q+(heading*z+right*x)/radius).normalize();
        surface(world,frost,at).dot(q)
    })
}
/// One sprung chassis integrated inside the existing owner substep. Radius
/// and vertical momentum are absolute, not silently reset to the next terrain
/// sample. On a descending crest all tyres can therefore unload naturally.
#[derive(Clone,Copy,Debug)]
pub(super) struct RoadMotion{
    radius:f64, vertical:f64, pitch:f64, roll:f64, pitch_rate:f64,roll_rate:f64,yaw_rate:f64,
    pub(super) contact:u8, pub(super) wheel:[f64;4], grounds:[f64;4],
    flight_bearing:DVec3,
}
impl RoadMotion{
    fn start(terrain:[f64;4],a:&[(f64,f64);4],h:DVec3)->Self{
        let [fl,fr,rl,rr]=terrain;
        let pitch=((fl+fr-rl-rr)/(4.*a[0].1)).atan();
        let roll=((fr+rr-fl-rl)/(4.*a[1].0)).atan();
        Self{radius:(fl+fr+rl+rr)*0.25,vertical:0.,pitch,roll,pitch_rate:0.,roll_rate:0.,yaw_rate:0.,
            contact:15,wheel:[0.;4],grounds:terrain,flight_bearing:h}
    }
    fn pose(&self,q:DVec3,h:DVec3)->MechanicalPose{
        let base_right=h.cross(q).normalize();
        let f=h*self.pitch.cos()+q*self.pitch.sin();let y=base_right.cross(f).normalize();
        let right=base_right*self.roll.cos()+y*self.roll.sin();
        MechanicalPose{origin:q*self.radius,forward:f,up:right.cross(f).normalize(),right}
    }
    // Wheel travel follows local chassis Y. Convert the radial height gap
    // using the same actual pitch and roll, including near full droop.
    fn tyre_height(&self,x:f64,z:f64)->f64{
        self.radius+z*self.pitch.sin()+x*self.roll.sin()*self.pitch.cos()
    }
    fn advance(mut self,c:&crate::fleet_profiles::RoadSuspensionProfile,a:&[(f64,f64);4],
        grounds:[f64;4],pitch_input:f64,steer:f64,dt:f64)->(Self,f64,f64){
        let quarter=c.mass_kg*0.25;let sag=(quarter*c.gravity_m_s2/c.spring_n_m).min(c.travel_m);
        let bump=c.travel_m-sag;
        let mut force=0.;let mut front_moment=0.;let mut side_moment=0.;let mut touching=0u8;
        let uz=(self.pitch.cos()*self.roll.cos()).max(0.1);
        for (j,&(x,z)) in a.iter().enumerate(){
            let displacement=(grounds[j]-self.tyre_height(x,z))/uz;
            if displacement < -sag {continue;}
            touching|=1<<j;
            // Relative contact velocity on the real terrain, not a velocity
            // inferred from the pitch-control button or repeated wheel pose.
            let surface_v=(grounds[j]-self.grounds[j])/dt;
            let hub_v=self.vertical+self.pitch_rate*(z*self.pitch.cos()-x*self.roll.sin()*self.pitch.sin())
                +self.roll_rate*x*self.pitch.cos()*self.roll.cos();
            let load=(c.spring_n_m*(sag+displacement).clamp(0.,c.travel_m)
                    +c.damper_ns_m*(surface_v-hub_v)).max(0.);
            force+=load;front_moment+=z*load;side_moment+=x*load;
        }
        let was_air=self.contact==0;
        // A 4-corner body has pitch and roll inertias proportional to its
        // actual squared half-wheelbase / half-track. Derive both from the
        // same mass and pivots as the contact spring forces.
        let angular=c.air_rate_limit_rad_s;
        self.pitch_rate+=front_moment/(c.mass_kg*a[0].1.powi(2))*dt;
        self.roll_rate+=side_moment/(c.mass_kg*a[0].0.powi(2))*dt;
        let airborne=touching==0&&was_air;
        let damping=(-c.air_drag_s*dt).exp();
        self.yaw_rate=if was_air{(self.yaw_rate*damping+steer*c.air_yaw_accel_rad_s2*dt).clamp(-angular,angular)}else{0.};
        if airborne{self.pitch_rate=self.pitch_rate*damping+pitch_input*c.air_pitch_accel_rad_s2*dt;}
        self.pitch_rate=self.pitch_rate.clamp(-angular,angular);self.roll_rate=self.roll_rate.clamp(-angular,angular);
        self.pitch=(self.pitch+self.pitch_rate*dt).clamp(-c.pitch_limit_rad,c.pitch_limit_rad);
        self.roll=(self.roll+self.roll_rate*dt).clamp(-c.pitch_limit_rad,c.pitch_limit_rad);
        if self.pitch*self.pitch_rate>0.&&self.pitch.abs()>=c.pitch_limit_rad{self.pitch_rate=0.;}
        if self.roll*self.roll_rate>0.&&self.roll.abs()>=c.pitch_limit_rad{self.roll_rate=0.;}
        self.vertical+=(force/c.mass_kg-c.gravity_m_s2)*dt;
        self.radius+=self.vertical*dt;
        let uz=(self.pitch.cos()*self.roll.cos()).max(0.1);
        // Actual bump stop on compression, never stick a wheel through the
        // terrain. Remove only downward momentum: no launch impulse.
        let lift=a.iter().enumerate().map(|(j,&(x,z))|grounds[j]-self.tyre_height(x,z)-bump*uz).fold(0.,f64::max);
        if lift>0.{self.radius+=lift;self.vertical=self.vertical.max(0.);}
        let mut gap=f64::INFINITY;self.contact=0;
        for (j,&(x,z)) in a.iter().enumerate(){
            let dx=(grounds[j]-self.tyre_height(x,z))/uz;
            self.wheel[j]=dx.clamp(-sag,bump);
            let d=(-sag-dx)*uz;
            if d<=1e-8{self.contact|=1<<j;}gap=gap.min(d.max(0.));
        }
        // This safety envelope is not a hover target. At its apex only outward
        // velocity is removed, so gravity acts normally on the very next step.
        if self.contact==0&&gap>c.max_hop_m{
            self.radius-=gap-c.max_hop_m;self.vertical=self.vertical.min(0.);gap=c.max_hop_m;
        }
        self.grounds=grounds;
        let yaw=self.yaw_rate*dt;
        (self,if self.contact==0{gap}else{0.},yaw)
    }
}
pub(super) fn confirmed_road_offsets(pose:MechanicalPose,q:DVec3,h:DVec3,world:&WorldView,frost:&FrostSurface,
    tier:usize,c:&crate::fleet_profiles::RoadSuspensionProfile)->[f64;4]{
    let Some(a)=road_axles(tier)else{return [0.;4]};
    let ground=ground_heights(world,frost,q,h,&a);
    let sag=(0.25*c.mass_kg*c.gravity_m_s2/c.spring_n_m).min(c.travel_m);
    std::array::from_fn(|j|{
        let(x,z)=a[j];
        let hub=pose.origin+pose.right*x+pose.forward*z;
        ((ground[j]-hub.dot(q))/pose.up.dot(q).max(0.1)).clamp(-sag,c.travel_m-sag)
    })
}

struct RoadOffer{state:RoadMotion,q:DVec3,heading:DVec3,speed:f64,dist:f64,alt:f64,yaw:f64}
impl Fleet{
    /// Only actual selected chassis uses sprung pose, not dormant pad trials.
    pub(super) fn body_at(&self,world:&WorldView,frost:&FrostSurface,i:usize,q:DVec3,h:DVec3,alt:f64)->MechanicalPose{
        if self.arcade_aircraft(i){
            if self.index==Some(i)&&q==self.dir&&h==self.heading&&alt==self.altitude{
                if let Some(state)=self.aircraft.filter(|s|!s.grounded){return state.pose(q,h);}
            }
            if alt==0.{if let Some(state)=self.profiles.cessna_flight().and_then(|c|aircraft::ground_motion(world,frost,q,h,c)){
                return state.pose(q,h);
            }}
        }
        if self.unified&&self.index==Some(i)&&q==self.dir&&h==self.heading&&alt==self.altitude{
            if let Some(state)=self.road{return state.pose(q,h);}
        }
        mechanical_pose(world,frost,i,&self.profiles.tiers[i],q,h,alt)
    }
    fn road_offer(&self,world:&WorldView,frost:&FrostSurface,paid:Option<&dyn FleetPaidRead>,wood:FleetWoodMode<'_>,
        i:usize,input:Controls,desired:f64,h:f64,stationary:bool)->Result<RoadOffer,FieldService>{
        let c=self.profiles.road_suspension(i).ok_or(FieldService::Blocked)?;
        let p=&self.profiles.tiers[i];let a=road_axles(i).ok_or(FieldService::Blocked)?;
        let old=self.road.unwrap_or_else(||RoadMotion::start(ground_heights(world,frost,self.dir,self.heading,&a),&a,self.heading));
        let grounded=old.contact!=0;
        let speed=if stationary{0.}else if grounded{
            self.speed+(desired-self.speed).clamp(-p.acceleration_m_s2*h,p.acceleration_m_s2*h)
        }else{self.speed}; // no airborne throttle, reverse or free acceleration
        let travel=speed*h;
        let ground_yaw=if grounded&&!stationary{
            input.steer*p.turn_rad_s*h*(speed/movement_settings().walk_speed_m_s).clamp(-1.,1.)
        }else{0.};
        let turn=|f:DVec3,q:DVec3,angle:f64|tangent(f*angle.cos()+f.cross(q)*angle.sin(),q);
        let heading=turn(self.heading,self.dir,ground_yaw);
        let motion=if grounded{heading}else{tangent(old.flight_bearing,self.dir)};
        let arc=travel/world.terrain.radius_m();let q=(self.dir*arc.cos()+motion*arc.sin()).normalize();
        let next_heading=tangent(heading,q);
        let air_rate=if old.contact==0{
            (old.yaw_rate*(-c.air_drag_s*h).exp()+(if stationary{0.}else{input.steer})*c.air_yaw_accel_rad_s2*h).clamp(-c.air_rate_limit_rad_s,c.air_rate_limit_rad_s)
        }else{0.};
        let predicted_heading=turn(next_heading,q,air_rate*h);
        let grounds=ground_heights(world,frost,q,predicted_heading,&a);
        // Never pull the vehicle down to fit a cliff that moved under it:
        // stop horizontal travel first and allow the vertical-only fallback.
        if travel!=0.&&a.iter().enumerate().all(|(j,&(x,z))|
            old.tyre_height(x,z)-grounds[j]-c.travel_m>c.max_hop_m){return Err(FieldService::Blocked);}
        let (mut state,alt,air_yaw)=old.advance(c,&a,grounds,if stationary{0.}else{input.climb},if stationary{0.}else{input.steer},h);
        let next_heading=turn(next_heading,q,air_yaw);
        state.flight_bearing=tangent(motion,q);
        if !allowed(world,q,alt,i,p,&self.profiles,wood.is_legacy())
            ||!unified_tread_clear(true,world,i,q,next_heading)
            ||!allowed(world,step_dir(q,next_heading,if speed>=0.{-p.front_z_m}else{-a[0].1}),alt,i,p,&self.profiles,wood.is_legacy())
            ||!alt.is_finite()||alt>c.max_hop_m{return Err(FieldService::Blocked);}
        let from=self.body_at(world,frost,i,self.dir,self.heading,self.altitude);
        let to=state.pose(q,next_heading);
        self.checked_road_sweep(paid,wood,i,from,to,c.travel_m)?;
        Ok(RoadOffer{state,q,heading:next_heading,speed,dist:travel,alt,yaw:ground_yaw+air_yaw})
    }
}

impl Work {
    /// Steering changes vehicle-relative bearings, not a held world direction.
    /// Rotate both ends of a tracked slew together, including across +/-pi.
    pub(super) fn compensate_turn(&mut self, yaw: f64) {
        if self.mode == Mode::Auto && self.tracker.goal.is_some() {
            self.tracker.yaw = wrap_yaw(self.tracker.yaw - yaw);
        } else if self.mode != Mode::Manual {
            return;
        }
        self.lateral = wrap_yaw(self.lateral - yaw);
    }
}

impl Fleet {
    pub(super) fn step(
        &mut self,
        play: &mut dyn FleetAuthority,
        world: &WorldView,
        _stream: &GlobalStreamRender,
        input: Controls,
        dt: f64,
    ) -> Result<(), String> {
        let i = self.index.ok_or("Kein Fahrzeug im Sitz")?;
        if !dt.is_finite()||dt<0.{return Err("invalid fleet step duration".into());}
        if dt==0.{return Ok(());}
        let p = &self.profiles.tiers[i];
        if !self.garage.owned[i] {
            return Err("Fahrzeug fehlt in der Garage".into());
        }
        if !p.can_heat() {
            self.work.switch(Mode::Off);
        }
        self.work.pending.clear();
        let wood=self.resolve_wood_mode(play.wood_mode());
        if !wood.is_available(){
            self.stop_for_barrier();self.steer=0.;self.charging=false;self.work.stop();self.msg="HD-Baumkontakt wird geladen".into();
            return Ok(());
        }
        // An actual stationary selected HD hull must already be clear before
        // any motor/heat/charge work. A lost read cannot become a new pulse
        // even on a frame without a requested translation.
        if !wood.is_legacy(){
            if let Err(why)=service::wood_service(self.selected_wood_pose_status(world,play.frost(),wood)){
                self.stop_for_barrier();self.steer=0.;self.charging=false;self.work.stop();
                self.msg=if why==FieldService::Loading{"HD-Baumkontakt wird geladen".into()}else{"Fahrzeugkarosserie versperrt".into()};
                return Ok(());
            }
        }

        if self.profiles.energy_free_players(){self.charging=false;}
        if self.charging {
            if input.drive != 0. || input.climb != 0. || self.work.mode != Mode::Off {
                self.charging = false;
            } else {
                let access=if self.unified {self.field_charge(world,play.frost(),play.paid_obstacles(),wood)}
                    else if self.station(self.dir,play){Ok(())}else{Err(FieldService::Outside)};
                match access {
                    Ok(())=>{
                        self.speed = 0.;
                        self.work.stop();
                        self.dirty = true;
                        if let Err(e) = self.garage.charge_via(&self.profiles,play,i,dt,self.research_machine) {
                            self.charging = false;
                            return Err(e);
                        }
                        self.charging = self.garage.battery[i]<self.research_machine.capacity_kwh(p);
                        if !self.charging { self.msg = "Voll geladen".into(); }
                        return Ok(());
                    }
                    Err(why)=>{self.charging=false;if self.unified{self.msg=why.label().into();}}
                }
            }
        }
        let count = (dt / movement_settings().max_substep_s.min(self.profiles.pulse_s))
            .ceil()
            .max(1.) as usize;
        let h = dt / count as f64;
        for _ in 0..count {
            let heating = self.work.heating(input, self.altitude, p);
            let cap = if heating {
                p.work_speed_m_s
            } else {
                p.travel_speed_m_s
            };
            let desired = input.drive * cap;
            let continuing = self.speed.abs() > f64::EPSILON;
            let moving = continuing
                || input.drive != 0.
                || input.climb != 0. && p.climb_m_s > 0.
                || self.altitude > 0.
                || input.steer != 0.;
            let cost=self.profiles.player_energy_kwh(i,self.research_machine,h,moving,heating);
            if cost > self.garage.battery[i] {
                self.speed = 0.;
                self.work.switch(Mode::Off);
                if self.unified&&self.profiles.road_suspension(i).is_some(){
                    // Gravity and landing spring forces do not run on the
                    // traction battery. No paid drive, work or input torque.
                    if let Ok(v)=self.road_offer(world,play.frost(),play.paid_obstacles(),wood,i,Controls::default(),0.,h,true){
                        self.road=Some(v.state);self.altitude=v.alt;
                    }
                    self.msg="Akku leer".into();continue;
                }
                let descent=(self.altitude-p.climb_m_s*h).max(0.);
                if (!self.unified || descent>self.profiles.clearance_m || self.groundable(world,i,self.dir,self.heading,wood))
                    && (descent==self.altitude||self.motion_status(world,play.frost(),play.paid_obstacles(),wood,i,
                        (self.dir,self.heading,self.altitude),(self.dir,self.heading,descent)).is_ok()) {self.altitude=descent;}
                self.msg = "Akku leer • R zur Basis halten, dann L zum Laden".into();
                continue;
            }
            if !self.profiles.energy_free_players(){
                self.garage.battery[i] -= cost;
                self.dirty |= cost > 0.;
            }
            if self.arcade_aircraft(i){
                match self.aircraft_offer(world,play.frost(),play.paid_obstacles(),wood,input,h,aircraft::FlightAttempt::Normal){
                    Ok(offer)=>{
                        self.dir=offer.q;self.heading=offer.heading;self.speed=offer.speed;
                        self.steer=input.steer;self.altitude=offer.altitude;self.travel+=offer.distance.abs();
                        if self.aircraft.is_none_or(|s|s.grounded)&&offer.state.grounded{self.spin+=offer.distance;}
                        self.aircraft=Some(offer.state);self.msg.clear();
                    }
                    Err(FieldService::Loading)=>{self.msg=FieldService::Loading.label().into();}
                    Err(why)=>{
                        // A rejected landing on wet/steep ground must not
                        // reset airborne throttle and speed below stall on
                        // every attempted frame. Try the explicit go-around
                        // proposal from the last actual aircraft state, with
                        // all original gear/terrain/hull/peer checks intact.
                        let airborne=self.airborne_aircraft();
                        let (attempt,recovery_input)=if airborne{
                            (aircraft::FlightAttempt::GoAround,input)
                        }else{(aircraft::FlightAttempt::GroundStop,Controls::default())};
                        if let Ok(offer)=self.aircraft_offer(world,play.frost(),play.paid_obstacles(),wood,recovery_input,h,attempt){
                            self.dir=offer.q;self.heading=offer.heading;self.speed=offer.speed;
                            self.steer=recovery_input.steer;self.altitude=offer.altitude;self.travel+=offer.distance.abs();
                            if self.aircraft.is_none_or(|s|s.grounded)&&offer.state.grounded{self.spin+=offer.distance;}
                            self.aircraft=Some(offer.state);
                        }else if !airborne{
                            self.speed=0.;self.steer=0.;
                            if let Some(s)=self.aircraft.as_mut(){s.throttle=0.;s.vertical=0.;}
                        }else{
                            // No new state, flight energy or pose was admitted
                            // by the sweep. Keep the actual last accepted state.
                            self.steer=0.;
                        }
                        self.msg=why.label().into();
                    }
                }
            }else if self.unified&&self.profiles.road_suspension(i).is_some(){
                let candidate=self.road_offer(world,play.frost(),play.paid_obstacles(),wood,i,input,desired,h,false);
                let failed=candidate.as_ref().err().copied();
                let candidate=candidate.or_else(|_|self.road_offer(world,play.frost(),play.paid_obstacles(),wood,i,input,desired,h,true));
                if matches!(candidate,Err(FieldService::Blocked)){
                    // Impact at the last accepted pose. Never re-offer the
                    // same upward velocity forever against an overhead hull.
                    if let Some(s)=self.road.as_mut(){s.vertical=s.vertical.min(0.);s.pitch_rate=0.;s.roll_rate=0.;s.yaw_rate=0.;}
                }
                if let Ok(v)=candidate{
                    self.road=Some(v.state);self.speed=v.speed;self.steer=input.steer;
                    self.altitude=v.alt;self.dir=v.q;self.heading=v.heading;
                    self.travel+=v.dist.abs();if v.state.contact!=0{self.spin+=v.dist;}
                    if p.aim_m>0.{self.work.compensate_turn(v.yaw);}
                    self.msg.clear();
                }
                if let Some(why)=failed{self.speed=0.;self.steer=0.;self.msg=why.label().into();}
            }else{
            let accel = p.acceleration_m_s2 * h;
            self.speed += (desired - self.speed).clamp(-accel, accel);
            if p.climb_m_s > 0. {
                let climb = if i == PLANE
                    && self.speed < self.profiles.min_flight_speed_m_s
                    && input.drive <= 0.
                {
                    -1.
                } else if i == PLANE && self.speed < self.profiles.min_flight_speed_m_s {
                    input.climb.min(0.)
                } else {
                    input.climb
                };
                let mut next =
                    (self.altitude + climb * p.climb_m_s * h).clamp(0., p.max_altitude_m);
                if (self.altitude - p.work_altitude_m) * (next - p.work_altitude_m) < 0. {
                    next = p.work_altitude_m
                }
                if next >= self.altitude || (allowed(world,self.dir,next,i,p,&self.profiles,wood.is_legacy())
                    && (next>self.profiles.clearance_m || self.groundable(world,i,self.dir,self.heading,wood))) {
                    let motion=if next==self.altitude{Ok(())}else{self.motion_status(world,play.frost(),play.paid_obstacles(),wood,i,
                        (self.dir,self.heading,self.altitude),(self.dir,self.heading,next))};
                    match motion {
                        Ok(())=>self.altitude=next,
                        Err(FieldService::Loading)=>self.msg="HD-Baumkontakt wird geladen".into(),
                        Err(_)=>{},
                    }
                }
            }
            self.steer = input.steer;
            let authority = if i == HOVER || i == UFO || self.altitude > 0. {
                1.
            } else {
                (self.speed / movement_settings().walk_speed_m_s).clamp(-1., 1.)
            };
            let yaw = input.steer * p.turn_rad_s * h * authority;
            let heading=tangent(self.heading*yaw.cos()+self.heading.cross(self.dir)*yaw.sin(),self.dir);
            let turn=if yaw==0.{Ok(())}
                else if !unified_tread_clear(self.unified,world,i,self.dir,heading){Err(FieldService::Wet)}
                else{self.motion_status(world,play.frost(),play.paid_obstacles(),wood,i,
                (self.dir,self.heading,self.altitude),(self.dir,heading,self.altitude))};
            match turn {
                Ok(())=>{
                    if p.aim_m>0.&&yaw!=0.{self.work.compensate_turn(yaw);}
                    self.heading=heading;
                }
                Err(why)=>{
                    self.speed=0.;self.steer=0.;self.msg=if why==FieldService::Loading{"HD-Baumkontakt wird geladen".into()}else{"Fahrzeugkarosserie versperrt".into()};
                }
            }
            let length = self.speed * h;
            if length != 0. {
                let next = step_dir(self.dir, self.heading, length);
                // Sweep the body at substep resolution. The front heaters have
                // no independent collider or downward ray that can snag a ramp.
                let leading = if self.speed > 0. {
                    -p.front_z_m
                } else {
                    -p.wheel_base_m / 2.
                };
                let next_heading=tangent(self.heading,next);
                let motion=if allowed(world,next,self.altitude,i,p,&self.profiles,wood.is_legacy())
                    && allowed(world,step_dir(next,self.heading,leading),self.altitude,i,p,&self.profiles,wood.is_legacy())
                    && unified_tread_clear(self.unified,world,i,next,next_heading){
                    self.motion_status(world,play.frost(),play.paid_obstacles(),wood,i,
                        (self.dir,self.heading,self.altitude),(next,next_heading,self.altitude))
                }else{Err(FieldService::Blocked)};
                if motion.is_ok() {
                    self.dir = next;
                    self.heading = next_heading;
                    self.travel += length.abs();
                    self.spin += length;
                    self.msg.clear();
                } else {
                    self.speed = 0.;
                    self.msg = if motion==Err(FieldService::Loading){"HD-Baumkontakt wird geladen".into()}else{"Hindernis • zurücksetzen oder abdrehen".into()};
                }
            }
            }
            self.work.altitude_m = self.altitude;
            if p.can_heat() {
                self.work.aim(&self.profiles, p, input, h);
            }
            if !heating || !self.work.heating(input, self.altitude, p) {
                self.work.stop();
                continue;
            }
            if !self.work.active {
                self.measured = 0.;
                self.elapsed = 0.;
                self.rate = 0.;
            }
            self.work.active = true;
            // Count only this actual active work substep. A flight can cross
            // its work-height gate halfway through a frame; preceding travel
            // must not dilute the confirmed pulse-rate denominator.
            self.elapsed += h;
            self.work.carry += h;
            if self.work.carry + f64::EPSILON >= self.profiles.pulse_s {
                self.work.carry = (self.work.carry - self.profiles.pulse_s).max(0.);
                // The exclusive contact pass consumes this exact position
                // and bearing once against the last propagated scene.
                self.work
                    .pending
                    .push(self.work.shot(self.dir, self.heading));
            }
        }
        if !self.work.active {
            self.rate = 0.;
        }
        Ok(())
    }

    pub(super) fn finish_receipts(&mut self) {
        // Display confirmed work per completed pulse interval. The first
        // second after switching modes must never include previous travel.
        if self.work.active {
            let complete = self.elapsed - self.work.carry;
            if complete > self.profiles.pulse_s * 0.5 {
                self.rate = self.measured / complete;
                if complete >= 1. {
                    self.elapsed = self.work.carry;
                    self.measured = 0.;
                }
            }
        } else {
            self.rate = 0.;
        }
    }
    pub(super) fn pose(
        &self,
        world: &WorldView,
        frame: LocalFrame,
        frost: &FrostSurface,
        now: f32,
    ) -> Transform {
        let i=self.index.unwrap();
        let body=self.body_at(world,frost,i,self.dir,self.heading,self.altitude);
        let mut t=Transform::from_translation(frame.body_to_local(body.origin).as_vec3())
            .looking_to(frame.vector_to_local(body.forward).as_vec3(),frame.vector_to_local(body.up).as_vec3());
        if i == UFO && self.driven {
            t.translation.y += (now * 1.7).sin() * 0.10 + 0.12;
        }
        if i == PLANE && !self.arcade_aircraft(i) && self.altitude > self.profiles.clearance_m {
            t.rotate_local_z(-self.steer as f32 * 0.18)
        }
        t
    }
    pub(super) fn manual_roof(&self) -> bool {
        self.driven && matches!(self.index, Some(2 | HOVER)) && self.work.mode == Mode::Manual
    }

    /// The gun sight and orbit camera share a single sight line. A higher
    /// shoulder keeps the cab visible when the operator aims above the eaves.
    pub(super) fn gun_view(
        &self,
        world: &WorldView,
        frame: LocalFrame,
        frost: &FrostSurface,
    ) -> Transform {
        let p = &self.profiles.tiers[self.index.unwrap()];
        let head = target::Mount::new(self, world, frame, frost);
        let horizontal = target::bearing(self.dir, self.heading, self.work.lateral);
        let axis = head.axis(p, self.work.shot(self.dir, self.heading));
        let look = self.work.aim_body.unwrap_or(head.pivot + axis * p.aim_m);
        let mut eye = if self.cockpit {
            head.pivot + axis * p.aux_y_m.min(p.front_width_m) * 0.48
        } else {
            let back = self
                .work
                .tracker
                .camera_clearance
                .unwrap_or(p.camera_m)
                .min(p.camera_m);
            let back = back * self.work.pitch.max(0.).cos();
            head.pivot - horizontal * back
                + self.dir * (back * (0.18 + (-self.work.pitch).max(0.).tan()))
        };
        let ground = surface(world, frost, eye.normalize());
        if eye.length() < ground.length() + self.profiles.clearance_m {
            eye = ground + eye.normalize() * self.profiles.clearance_m;
        }
        let direction = (look - eye)
            .try_normalize()
            .filter(|v| v.dot(axis) > 0.)
            .unwrap_or(axis);
        Transform::from_translation(frame.body_to_local(eye).as_vec3()).looking_to(
            frame.vector_to_local(direction).as_vec3(),
            frame.vector_to_local(self.dir).as_vec3(),
        )
    }

    pub(super) fn camera(
        &self,
        world: &WorldView,
        pilot: &mut Pilot,
        stream: &mut GlobalStreamRender,
        camera: &mut Transform,
        play: &dyn FleetAuthority,
    ) {
        pilot.dir = self.dir;
        pilot.heading = self.heading;
        pilot.frame =
            LocalFrame::from_radial(world.terrain.ground_position(self.dir).unwrap(), self.dir)
                .unwrap();
        stream.set_frame(pilot.frame);
        stream
            .set_observers(&[pilot.dir])
            .expect("vehicle observer");
        *camera = if self.manual_roof() {
            self.gun_view(world, pilot.frame, play.frost())
        } else {
            self.chase_view(pilot.frame, |at| surface(world, play.frost(), at))
        };
    }

    /// Keep the driver's view independent of search, target and pulse state.
    pub(super) fn chase_view(
        &self,
        frame: LocalFrame,
        ground_at: impl Fn(DVec3) -> DVec3,
    ) -> Transform {
        let i = self.index.unwrap();
        let p = &self.profiles.tiers[i];
        let back = -target::bearing(self.dir, self.heading, self.orbit);
        let pitch = (if i == UFO { 0.34 } else { 0.40 } + self.tilt).clamp(0.08, 1.34);
        let mut base = ground_at(self.dir);
        if let Some(road)=self.road{base=self.dir*(road.radius-self.altitude);}
        if let Some(plane)=self.aircraft{base=self.dir*(plane.radius-self.altitude);}
        let distance = if i == UFO {
            p.camera_m + self.altitude.min(p.work_altitude_m) * 0.78
        } else {
            p.camera_m
        };
        let mut eye = base
            + back * distance * pitch.cos()
            + self.dir * (self.altitude + distance * pitch.sin());
        let local_ground = ground_at(eye.normalize());
        if eye.length() < local_ground.length() + self.profiles.clearance_m {
            eye = local_ground + eye.normalize() * self.profiles.clearance_m;
        }
        let look = if i == UFO {
            base + self.dir * self.altitude * 0.60
        } else {
            base + self.dir * (self.altitude * 0.78 + p.camera_m * 0.11) - back * p.camera_m * 0.31
        };
        Transform::from_translation(frame.body_to_local(eye).as_vec3())
            .looking_at(frame.body_to_local(look).as_vec3(), Vec3::Y)
    }

    pub(super) fn seat_view(&self, seat: Transform) -> Transform {
        Transform::from_translation(seat.translation).with_rotation(
            seat.rotation
                * Quat::from_rotation_y(-self.orbit as f32)
                * Quat::from_rotation_x(-self.tilt as f32 - 0.18),
        )
    }
}

/// Resolve the authored seat from this frame's chassis pose. Reading the
/// previous GlobalTransform here would shake when the streamed origin moves.
#[allow(clippy::type_complexity)]
pub(super) fn driver_view(
    f: Option<Res<Fleet>>,
    rigs: Query<(Entity, &Transform), (With<Rig>, Without<GlobalCamera>)>,
    nodes: Query<(&Name, &Transform, &ChildOf), (Without<Rig>, Without<GlobalCamera>)>,
    children: Query<&Children>,
    mut camera: Single<&mut Transform, (With<GlobalCamera>, Without<Rig>)>,
    mut cached: Local<Option<(Entity, Entity)>>,
    mut lens: Single<&mut Projection, With<GlobalCamera>>,
    mut original: Local<Option<f32>>,
) {
    let inside = f.as_deref().is_some_and(|f| f.driven&&f.cockpit&&!f.menu);
    if let Projection::Perspective(current) = &**lens {
        let fov = if inside {
            original.get_or_insert(current.fov);
            std::f32::consts::FRAC_PI_3
        } else {
            original.take().unwrap_or(current.fov)
        };
        // Do not flag the projection as changed every frame in the seat.
        if current.fov != fov
            && let Projection::Perspective(next) = &mut **lens
        {
            next.fov = fov;
        }
    }
    let Some(f)=f else{*cached=None;return;};
    if !inside || f.manual_roof() {
        return;
    }
    let Ok((root, pose)) = rigs.single() else {
        return;
    };
    let anchor = cached
        .filter(|(e, anchor)| *e == root && nodes.contains(*anchor))
        .map(|(_, a)| a)
        .or_else(|| {
            children
                .iter_descendants(root)
                .find(|e| nodes.get(*e).is_ok_and(|(n, _, _)| n.as_str() == "Camera"))
        });
    let Some(anchor) = anchor else { return };
    *cached = Some((root, anchor));
    let Ok((_, seat, parent)) = nodes.get(anchor) else {
        *cached = None;
        return;
    };
    let mut local = *seat;
    let mut at = parent.parent();
    while at != root {
        let Ok((_, joint, parent)) = nodes.get(at) else {
            // A partially loaded parent chain is not a valid seat pose.
            *cached = None;
            return;
        };
        local = joint.mul_transform(local);
        at = parent.parent();
    }
    **camera = f.seat_view(pose.mul_transform(local));
}

#[cfg(test)]
mod shore_support_source_tests{
    use super::*;
    #[test]
    fn original_side_tread_catches_lake_despite_dry_center_and_pivot(){
        let q=DVec3::Y;let h=DVec3::NEG_Z;
        let inland=|d:DVec3|d.x*RADIUS<=1.0;
        assert!(inland(q));assert!(inland(step_dir(q,h,2.50)));
        assert!(inland(step_dir(q,DVec3::X,0.93))); // wheel pivot still dry
        assert!(!ground_tread_clear(0,q,h,inland)); // outer Rubber edge isn't
        assert!(!ground_tread_clear(2,q,h,|d|d.x*RADIUS<=1.30));
        assert!(!ground_tread_clear(0,q,-h,inland)); // reverse heading
    }
    #[test]
    fn actual_candidate_turn_checks_both_axles_and_other_classes_are_unchanged(){
        let q=DVec3::Y;
        let side_lake=|d:DVec3|d.x*RADIUS<=1.20;
        assert!(ground_tread_clear(0,q,DVec3::NEG_Z,side_lake));
        assert!(!ground_tread_clear(0,q,DVec3::X,side_lake));
        assert!(!ground_tread_clear(0,q,DVec3::NEG_Z,|d|d.z*RADIUS<1.30)); // rear only
        let mut count=0;
        assert!(ground_tread_clear(2,q,DVec3::NEG_Z,|_|{count+=1;true}));assert_eq!(count,12);
        for tier in [PLANE,HOVER,UFO]{assert!(ground_tread_clear(tier,q,DVec3::NEG_Z,|_|panic!("other vehicle must not query tread")));}
        assert!(!ground_tread_clear(0,q,q,|_|true));
    }
}

#[cfg(test)]
mod e287_regressions { include!("e287_regressions.rs"); }
