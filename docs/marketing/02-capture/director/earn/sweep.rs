//! Two connected passes with the currently equipped hand tool. The controller
//! only offers ordinary yaw, pitch, stance and heat. The native camera is read
//! twice so editorial can reject a mismatched pair.
use super::*;

const LEAD:f64=2.8;
const OUT:f64=1.65;
const EDGE:f64=0.65;
const CONNECT:f64=1.05;
const BACK:f64=1.75;
const TAIL:f64=3.2;

#[derive(Clone,Copy)]
struct Pose {heading:DVec3, pitch:f64}

#[derive(Clone,Copy)]
struct Plate {clock:u64, origin:DVec3, forward:DVec3, area:f64}

#[derive(Clone,Copy)]
struct Plan {
    center:Pose, up:DVec3, far:f64, near:f64, half_arc:f64, duration:f64,
    tool:usize, crouch:bool,
}

fn number(key:&str,default:f64,min:f64,max:f64)->f64 {
    std::env::var(key).ok().map_or(default,|arg|arg.parse::<f64>().ok()
        .filter(|&v|v.is_finite() && (min..=max).contains(&v))
        .unwrap_or_else(||panic!("invalid {key}")))
}

fn smooth(t:f64)->f64 {
    let v=t.clamp(0.,1.);
    v*v*v*(10.-15.*v+6.*v*v)
}

impl Plan {
    fn new(world:&World,r:Read)->Option<Self> {
        let p=world.resource::<NativeSessionPlay>();
        let v=world.resource::<WorldView>();
        let b=&p.bridge;
        let cam=p.controls.presentation_camera(b)?;
        let tool=b.economy()?.selected();
        let reach=f64::from(tool.reach_m);
        let crouch=r.tool<=3;
        let eye=movement_settings().eye(crouch);
        let horizontal=(reach*reach-eye*eye).max(0.).sqrt();
        let radius=number("FILM_SWEEP_RANGE",if r.tool==0 {0.27} else {(horizontal*0.76).clamp(0.25,7.8)},0.15,25.);
        let bearing=number("FILM_SWEEP_BEARING",0.,-180.,180.).to_radians();
        let half_arc=number("FILM_SWEEP_ARC",if r.tool<=1 {76.}else{88.},10.,150.).to_radians()*0.5;
        let duration=number("FILM_SWEEP_PASS_S",5.2,2.,18.);
        let heading=walk::turn(r.heading,r.at,bearing);
        let pitch=|distance:f64|->Option<f64>{
            let q=step_dir(r.at,heading,distance);
            let snow=f64::from(b.surface()?.frost_at(q)?)/255.;
            let surface=v.terrain.ground_position(q)?+q*(SNOW_M*snow);
            let ray=(surface-cam.origin_body).try_normalize()?;
            Some(ray.dot(r.at).clamp(-1.,1.).asin().clamp(-1.345,0.2))
        };
        let center=Pose{heading,pitch:pitch(radius)?};
        // Slight overlap between passes. A second line approaches the player.
        // Width and cadence always come from the actual selected tool.
        let pulse=(tool.area_per_s*f64::from(tool.pulse_s)/std::f64::consts::PI).sqrt();
        let extent=(0.5*f64::from(tool.width_m.unwrap_or(0.))).max(pulse);
        let spacing=(extent*1.35).min(radius*0.33);
        let far=pitch(radius+spacing*0.5)?;
        let near=pitch(radius-spacing*0.5)?;
        println!("EARN SWEEP_PLAN id={} reach={reach:.4} distance={radius:.4} half_arc_rad={half_arc:.6} pass_s={duration:.3} bearing_rad={bearing:.6} pitch={:.6} far={far:.6} near={near:.6}",
            tool.id,center.pitch);
        Some(Self {center,up:r.at,far,near,half_arc,duration,tool:r.tool,crouch})
    }

    fn duration(self)->f64 {LEAD+OUT+EDGE+2.*self.duration+CONNECT+EDGE+BACK}

    fn sample(self,t:f64)->(Pose,bool) {
        let a=self.half_arc;
        let d=self.duration;
        let pose=|offset:f64,pitch:f64| Pose {heading:walk::turn(self.center.heading,self.up,offset),pitch};
        let t=t-LEAD;
        if t<=0. {return (self.center,false);}
        if t<OUT {
            let f=smooth(t/OUT);
            return (pose(-a*f,self.center.pitch+(self.far-self.center.pitch)*f),false);
        }
        let t=t-OUT-EDGE;
        if t<0. {return (pose(-a,self.far),false);}
        if t<d {return (pose(a*(2.*smooth(t/d)-1.),self.far),true);}
        let t=t-d;
        if t<CONNECT {return (pose(a,self.far+(self.near-self.far)*smooth(t/CONNECT)),true);}
        let t=t-CONNECT;
        if t<d {return (pose(a*(1.-2.*smooth(t/d)),self.near),true);}
        let t=t-d-EDGE;
        if t<0. {return (pose(-a,self.near),false);}
        if t<BACK {
            let f=smooth(t/BACK);
            return (pose(a*(f-1.),self.near+(self.center.pitch-self.near)*f),false);
        }
        (self.center,false)
    }
}

#[derive(Default)]
pub(super) struct Sweep {
    plan:Option<Plan>,
    before:Option<Plate>,
    elapsed:f64,
    announced:bool,
    shooting:bool,
    after:bool,
}

impl Sweep {
    pub(super) fn tick(&mut self, world:&mut World, clock:u64, r:Read, dt:f64)->bool {
        let p=world.resource::<NativeSessionPlay>();
        if !p.queued.as_ref().is_some_and(|(f,_)|!f.simulation_paused && !f.local.shop_open && f.local.shop.is_none()) {
            return false;
        }
        if r.tool>9 || yard::industry(world).is_some_and(|i|i.robots().robots().values().any(|bot|bot.job().is_some())) {
            println!("EARN BLOCK sweep_requires_hand_tool_and_no_robot_jobs clock={clock}");
            return true;
        }
        let crouch=r.tool<=3;
        if p.bridge.runtime().movement().crouched()!=crouch || !r.grounded {
            input(world,MovementInput{crouch,..default()},false);
            return false;
        }
        if self.plan.is_none() {self.plan=Plan::new(world,r);}
        let Some(plan)=self.plan else{return false};
        if plan.tool!=r.tool {
            println!("EARN BLOCK sweep_equipment_changed clock={clock}");
            return true;
        }
        let (pose,fire)=plan.sample(self.elapsed);
        let yaw=yaw_to(r,pose.heading);
        let pitch=pose.pitch-r.pitch;
        let settled=yaw.abs()<0.0005 && pitch.abs()<0.0005;
        let Some(cam)=p.controls.presentation_camera(&p.bridge) else{return false};
        let movement=MovementInput {crouch:plan.crouch,yaw_rad:yaw.clamp(-1.4*dt,1.4*dt),
            pitch_rad:pitch.clamp(-0.88*dt,0.88*dt),..default()};
        input(world,movement,fire);
        if self.before.is_none() {
            if !settled {return false;}
            self.before=Some(Plate{clock,origin:cam.origin_body,forward:cam.forward,area:r.area});
            println!("EARN PLATE_BEFORE clock={clock} frame={} source={} tool={} m2={:.9} balance={:.8} origin={:?} forward={:?}",
                r.frame,r.source,r.tool,r.area,r.balance,cam.origin_body,cam.forward);
        }
        if !self.announced && self.elapsed>=LEAD {
            self.announced=true;
            println!("EARN LEAD_END clock={clock}");
        }
        if self.shooting!=fire {
            self.shooting=fire;
            println!("EARN HAND_SWEEP clock={clock} frame={} heat_held={fire} m2={:.9}",r.frame,r.area);
        }
        if self.elapsed>=plan.duration() && !self.after {
            if !settled {return false;}
            let before=self.before.unwrap();
            let origin_error=cam.origin_body.distance(before.origin);
            let axis_error=cam.forward.distance(before.forward);
            let added=r.area-before.area;
            let matched=origin_error<0.001 && axis_error<0.0005;
            println!("EARN PLATE_AFTER clock={clock} frame={} source={} before_clock={} tool={} m2={:.9} balance={:.8} added_m2={added:.9} eye_error_m={origin_error:.9} axis_delta={axis_error:.9} matched={matched} origin={:?} forward={:?}",
                r.frame,r.source,before.clock,r.tool,r.area,r.balance,cam.origin_body,cam.forward);
            if !matched || added<=0. {
                println!("EARN BLOCK sweep_pair_requires_review clock={clock} matched={matched} added_m2={added:.9}");
            }
            self.after=true;
        }
        self.elapsed+=dt;
        if self.elapsed>=plan.duration()+TAIL {
            println!("EARN TAIL_END clock={clock} frame={} tool={} m2={:.9} balance={:.8}",r.frame,r.tool,r.area,r.balance);
            return true;
        }
        false
    }
}
