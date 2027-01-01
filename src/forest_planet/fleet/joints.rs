//! Local poses for the authored Waldflotte joints. No movement, collision or
//! heating state is derived from these transforms.
use super::*;
use std::f64::consts::TAU;

#[derive(Default)]
pub(super) struct Motion {
    tier: Option<usize>,
    last_m: f64,
    ground_m: f64,
    rotor: f64,
}

impl Motion {
    fn sample(&mut self, f: &Fleet, i: usize, dt: f64) {
        let p = &f.profiles.tiers[i];
        if self.tier != Some(i) {
            *self = Self {
                tier: Some(i),
                last_m: f.spin,
                ..default()
            };
        }
        // Keep the parked wheel phase in flight. Changing LOD must not reset
        // an airborne wheel or apply the flight distance on touchdown.
        if i != PLANE || f.altitude <= 0. {
            self.ground_m += f.spin - self.last_m;
        }
        self.last_m = f.spin;
        if f.driven && f.profiles.player_motor_available(f.garage.battery[i]) {
            let load = f.speed.abs() / p.motion_reference_m_s();
            let angular = match i {
                PLANE | HOVER => -TAU * p.turn_rad_s * (1. + load),
                UFO => p.turn_rad_s * (1. + load),
                _ => 0.,
            };
            self.rotor = (self.rotor + dt * angular).rem_euclid(TAU);
        }
    }
}

fn steering(p: &VehicleProfile, steer: f64, speed: f64, x: f32) -> Quat {
    // Ackermann geometry. Body clearance of the authored wheel arches is
    // checked through ±0.42 rad by art/pruefen.py. This limit only restricts
    // the visual joint, never the driving model.
    let curvature = steer * p.turn_rad_s / speed.abs().max(p.motion_reference_m_s());
    let angle = (p.wheel_base_m * curvature).atan2(1. - x as f64 * curvature);
    Quat::from_rotation_y(-angle.clamp(-0.42, 0.42) as f32)
}

fn needle(fraction: f64) -> Quat {
    // Dial arc and zero point of the original meshkit instruments.
    Quat::from_rotation_z(((0.5 - fraction.clamp(0., 1.)) * 0.75 * TAU) as f32)
}

/// Solve in the local chassis frame after suspension. Both roof pivots face
/// local -Z. Positive angles are needed to follow eaves and high ridges.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Head {
    pub yaw: f32,
    pub pitch: f32,
}
impl Head {
    pub(super) fn solve(p: &VehicleProfile, root: &Transform, target: Vec3) -> Self {
        let local = root.rotation.inverse() * (target - root.translation) / root.scale;
        let delta = local - Vec3::new(0., p.aux_y_m as f32, p.aux_z_m as f32);
        let limit = p.aux_yaw_limit_deg.to_radians() as f32;
        let yaw = (-delta.x).atan2(-delta.z).clamp(-limit, limit);
        let pitch = delta.y.atan2(delta.x.hypot(delta.z)).clamp(
            -p.depression_limit(yaw as f64) as f32,
            p.aux_rise_limit_deg.to_radians() as f32,
        );
        Self { yaw, pitch }
    }
}

// The original mechanical joint equations are shared by local Fleet art
// and the one authenticated remote Host rig. This state is cosmetic only.
#[derive(Default)]
pub(super) struct RemoteMotion {
    key:Option<(replica::WorldIdentity,u64,u64,crate::transport::FleetTier)>,
    body:Option<DVec3>,
    confirmed:u64,
    altitude_m:f64,
    motion:Motion,
}
impl RemoteMotion {
    fn sample(&mut self,row:&RemoteFleetArtFrame,p:&VehicleProfile,powered:bool,dt:f64){
        let r=row.rig;let i=r.tier.index();
        let key=(row.world,row.session,r.generation,r.tier);let point=DVec3::from_array(r.origin_body);
        if self.key!=Some(key){*self=Self{key:Some(key),body:Some(point),confirmed:row.confirmed_frame,altitude_m:r.altitude_m,..default()};}
        if row.confirmed_frame>self.confirmed{
            if !matches!(i,0|PLANE|2)||r.altitude_m<=0.&&self.altitude_m<=0.{
                // Only distance actually transported by confirmed chassis
                // poses, never a local simulation or elapsed input speed.
                let delta=point-self.body.unwrap_or(point);let meters=delta.length();
                // A long gap/recall is not continuous rolling animation.
                if meters.is_finite()&&meters<=p.travel_speed_m_s*2.{
                    self.motion.ground_m+=meters*delta.dot(DVec3::from_array(r.forward)).signum();
                }
            }
            self.body=Some(point);self.confirmed=row.confirmed_frame;self.altitude_m=r.altitude_m;
        }
        if row.driven&&powered{
            // Exactly the original cosmetic rotor equation, with a bounded
            // local display delta; no world time, driving or gain authority.
            let load=r.speed_m_s.abs()/p.motion_reference_m_s();
            let angular=match i{PLANE|HOVER=>-TAU*p.turn_rad_s*(1.+load),UFO=>p.turn_rad_s*(1.+load),_=>0.};
            self.motion.rotor=(self.motion.rotor+dt.clamp(0.,0.10)*angular).rem_euclid(TAU);
        }
    }
}
#[derive(Clone,Copy)]
struct JointRead {
    tier:usize,steer:f64,speed_m_s:f64,altitude_m:f64,energy_fraction:f64,
    active:bool,driven:bool,heating:bool,head:Head,road_offsets:Option<[f64;4]>,energy_free:bool,
}
fn apply_joints(root:Entity,p:&VehicleProfile,motion:&Motion,r:JointRead,children:&Query<&Children>,joints:&mut Query<(&Name,&mut Transform,Option<&mut Visibility>),(Without<Rig>,Without<art::lod::ReadyPendingRig>,Without<art::lod::fade::RetiredRig>)>){
    let i=r.tier;
    let steer=if r.driven {r.steer.clamp(-1.,1.)}else{0.};
    let steering_input=if i==PLANE&&r.altitude_m>0.{0.}else{steer};
    let speed=r.speed_m_s.abs()/p.travel_speed_m_s;
    let load=if r.driven{(p.drive_kw*speed+if r.active{p.heat_kw}else{0.})/(p.drive_kw+p.heat_kw)}else{0.};
    let axis=match i{0=>Vec3::new(0.,0.50,0.78).normalize(),PLANE=>Vec3::Z,_=>Vec3::new(0.,0.48,0.88).normalize()};
    let nose_radius=if i==PLANE{
        children.iter_descendants(root).find_map(|e|{
            let(name,tr,_)=joints.get(e).ok()?;(name.as_str()=="Joint_Steer_N").then_some(tr.translation.y as f64)
        })
    }else{None};
    for entity in children.iter_descendants(root){
        let Ok((name,mut tr,visible))=joints.get_mut(entity)else{continue;};
        if name.as_str()=="Joint_Gauge_Energy" {
            // Complete original gauge subtree, dial and needle, is absent
            // rather than displaying 0 or a synthetic permanently full tank.
            if let Some(mut vis)=visible {vis.set_if_neq(if r.energy_free{Visibility::Hidden}else{Visibility::Inherited});}
            if r.energy_free{continue;}
        }
        if let Some(w)=r.road_offsets{
            // Original front wheel is a child of Joint_Steer; rear wheel
            // is a direct Ground child. Displace precisely ONE pivot, from
            // its authored position every frame, not relative to the prior
            // translation. Fresh/pending LODs therefore never double travel.
            let k=match name.as_str(){"Joint_Steer_FL"=>Some(0),"Joint_Steer_FR"=>Some(1),
                "Joint_Wheel_RL"=>Some(2),"Joint_Wheel_RR"=>Some(3),_=>None};
            if let Some(k)=k{
                let y=(p.wheel_radius_m+w[k]) as f32;
                if tr.translation.y!=y{tr.translation.y=y;}
            }
        }
        let rotation=match name.as_str(){
            "Joint_Steer_FL"|"Joint_Steer_FR"|"Joint_Steer_N"=>steering(p,steering_input,r.speed_m_s,tr.translation.x),
            wheel if wheel.starts_with("Joint_Wheel_")=>{
                let radius=if wheel=="Joint_Wheel_N"{let Some(r)=nose_radius else{continue;};r}else{p.wheel_radius_m};
                if radius<=0.{continue;}
                Quat::from_rotation_x((-motion.ground_m/radius%TAU)as f32)
            }
            "Joint_HeatYaw"=>Quat::from_rotation_y(r.head.yaw),
            "Joint_HeatPitch"=>Quat::from_rotation_x(r.head.pitch),
            "Joint_Propeller"=>Quat::from_rotation_z(motion.rotor as f32),
            "Joint_Halo"=>Quat::from_rotation_y(motion.rotor as f32),
            "Joint_Control"=>Quat::from_axis_angle(axis,-steer as f32*std::f32::consts::FRAC_PI_3),
            "Joint_Gauge_Speed"=>needle(speed),
            "Joint_Gauge_Load"=>needle(load),
            "Joint_Gauge_Height" if p.max_altitude_m>0.=>needle(r.altitude_m/p.max_altitude_m),
            "Joint_Gauge_Energy"=>needle(r.energy_fraction),
            "Joint_Gauge_Work"=>needle(if r.heating{1.}else{0.}),
            _=>continue,
        };
        if tr.rotation!=rotation{tr.rotation=rotation;}
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn animate(
    f:Option<Res<Fleet>>,time:Res<Time>,mut motion:Local<Motion>,mut remote_motion:Local<RemoteMotion>,
    pilot:Res<Pilot>,world:Res<WorldView>,play:PlayRead,session:Option<Res<NativeSessionPlay>>,remote:Option<Res<RemoteFleetArtRead>>,
    roots:Query<(Entity,&Transform),Or<(With<Rig>,With<art::lod::ReadyPendingRig>,With<art::lod::fade::RetiredRig>)>>,children:Query<&Children>,mut joints:Query<(&Name,&mut Transform,Option<&mut Visibility>),(Without<Rig>,Without<art::lod::ReadyPendingRig>,Without<art::lod::fade::RetiredRig>)>,
){
    if f.as_deref().is_none_or(|f|f.index.is_none()){
        if let Some((profiles,row))=remote.as_deref().and_then(RemoteFleetArtRead::read){
            *motion=Motion::default();
            let r=row.rig;let i=r.tier.index();let p=&profiles.tiers[i];
            remote_motion.sample(row,p,profiles.player_motor_available(r.battery_kwh),time.delta_secs_f64());
            let head=if p.can_heat()&&p.aim_m>0.{row.aim.or(row.auxiliary).map(|point|Head::solve(p,&row.pose,point)).unwrap_or_default()}else{Head::default()};
            // The Guest has no wallet/presentation owner. Read only the
            // confirmed replica surface, never simulate remote springs.
            let road_offsets=profiles.road_suspension(i).and_then(|c|{
                let frost=session.as_deref()?.bridge.surface()?;
                let origin=DVec3::from_array(r.origin_body);
                let forward=DVec3::from_array(r.forward);let up=DVec3::from_array(r.up);
                let q=origin.try_normalize()?;
                let body=drive::MechanicalPose{origin,forward,up,right:forward.cross(up).try_normalize()?};
                Some(drive::confirmed_road_offsets(body,q,tangent(forward,q),&world,frost,i,c))
            });
            let joints_read=JointRead{tier:i,steer:r.steer,speed_m_s:r.speed_m_s,
                altitude_m:r.altitude_m,energy_fraction:if profiles.energy_free_players(){0.}else{r.battery_kwh/p.capacity_kwh},active:r.work.active,driven:row.driven,energy_free:profiles.energy_free_players(),
                heating:r.work.active&&(row.front.is_some()||row.auxiliary.is_some()),head,road_offsets};
            apply_joints(row.root,p,&remote_motion.motion,joints_read,&children,&mut joints);
            if let Some(old)=row.retiring_visual{
                // Same one confirmed motion sample, including each LOD's
                // authored wheel pivots. Never simulate a second chassis.
                apply_joints(old,p,&remote_motion.motion,joints_read,&children,&mut joints);
            }
            return;
        }
    }
    *remote_motion=RemoteMotion::default();
    let Some(f)=f else{*motion=Motion::default();return;};
    let Some(play)=play.view()else{return;};
    let Some(i)=f.index else{*motion=Motion::default();return;};
    let p=&f.profiles.tiers[i];motion.sample(&f,i,time.delta_secs_f64());
    // Same local authored rig/head and existing mechanical/garage values.
    for(root,pose)in &roots{
        let head=if p.can_heat()&&p.aim_m>0.{
            let at=f.work.target(p,f.dir,f.heading);
            let target=pilot.frame.body_to_local(f.work.aim_body.unwrap_or_else(||drive::surface(&world,play.frost,at))).as_vec3();
            Head::solve(p,pose,target)
        }else{Head::default()};
        apply_joints(root,p,&motion,JointRead{tier:i,steer:f.steer,speed_m_s:f.speed,altitude_m:f.altitude,
            energy_fraction:if f.profiles.energy_free_players(){0.}else{f.garage.battery[i]/f.research_machine.capacity_kwh(p)},active:f.work.active,driven:f.driven,energy_free:f.profiles.energy_free_players(),
            heating:f.work.active&&!f.work.contacts.is_empty(),head,road_offsets:f.road.map(|s|s.wheel).or_else(||f.unified.then_some([0.;4]).filter(|_|f.profiles.road_suspension(i).is_some()))},&children,&mut joints);
    }
}
