//! Solo automation shot. All placements and routes are requested by aiming
//! normally, then paging to the corresponding enabled fieldbook command.
use super::*;
use cozy_menu::ForestIndustryCommand as C;
use global_automation::{RobotActivity as Act,RobotId,RobotKind as Kind};
use global_supply::BuildKind;
use std::collections::VecDeque;
use yard::{Yard,offset};

#[derive(Default)]
pub(super) struct Robots {
    yard:Option<Yard>,
    skipped:usize,
    targets:VecDeque<DVec3>,
    pass:usize,
    hold:f64,
    wait:f64,
    sweep_start:f64,
    job:Option<jobs::Job>,
    attempt:usize,
    stage:u8,
    state_at:f64,
    last_tick:Option<u64>,
    last_sample:f64,
    simultaneous:bool,
    village_receipt:bool,
    static_shot:bool,
    started:bool,
    stop:bool,
}

fn by_size(world:&World,kind:Kind)->Option<(RobotId,Act,bool)> {
    yard::industry(world)?.robots().robots().values().find(|r|r.kind==kind)
        .map(|r|(r.id,r.activity,r.job().is_some()))
}

fn aim(world:&mut World,r:Read,target:DVec3,dt:f64,fire:bool)->bool {
    let p=world.resource::<NativeSessionPlay>();
    let v=world.resource::<WorldView>();
    let Some(cam)=p.controls.presentation_camera(&p.bridge) else{return false};
    let Some(earth)=v.terrain.ground_position(target) else{return false};
    let Some(snow)=p.bridge.surface().and_then(|f|f.frost_at(target)) else{return false};
    let ray=(earth+target*(SNOW_M*f64::from(snow)/255.)-cam.origin_body).normalize();
    let pitch=ray.dot(cam.up).clamp(-1.,1.).asin().clamp(-1.35,1.35);
    let dx=yaw_to(r,ray);
    let dy=pitch-r.pitch;
    let aligned=dx.abs()<0.004 && dy.abs()<0.0025 && r.grounded;
    let movement=MovementInput {yaw_rad:dx.clamp(-2.35*dt,2.35*dt),
        pitch_rad:dy.clamp(-1.65*dt,1.65*dt),..default()};
    input(world,movement,fire && aligned);
    aligned
}

fn ground_hit(world:&World)->Option<DVec3> {
    let p=world.resource::<NativeSessionPlay>();
    let cam=p.controls.presentation_camera(&p.bridge)?;
    let v=world.resource::<WorldView>();
    // Forecast only. Fieldbook placement additionally tests mesh occlusion.
    let hit=global_heat::first_ground_contact(&v.terrain,p.bridge.surface()?,SNOW_M,
        cam.origin_body,cam.forward,25.,None)?;
    v.terrain.ground_position(hit.direction)
}

fn valid(world:&World,y:Yard,c:C,q:DVec3)->bool {
    let p=world.resource::<NativeSessionPlay>();
    match c {
        C::QuoteStorage=>yard::building_ok(world,BuildKind::Speicher,q),
        C::QuoteSolar{storage_id}=>yard::building_ok(world,BuildKind::Solarzelle{speicher:global_supply::BuildingId(storage_id)},q),
        C::QuoteRobot{large}=>native_robots::RobotScene::current(world,p,y.home)
            .is_some_and(|s|s.purchase_access(&p.bridge,if large{Kind::Large}else{Kind::Small},q)),
        C::AssignRobot{robot_id}=>{
            let Some(ind)=yard::industry(world) else{return false};
            let id=RobotId(robot_id);
            let Some(robot)=ind.robots().robots().get(&id) else{return false};
            let Some(frost)=p.bridge.surface() else{return false};
            native_robots::RobotScene::current(world,p,y.home)
                .is_some_and(|s|s.make_route(&p.bridge,id,frost,q,ind.robots().profile(robot.kind).breite_m).is_ok())
        }
        _=>false,
    }
}

fn nudge(q:DVec3,n:usize,step:f64)->DVec3 {
    if n==0 {return q;}
    let a=(n-1) as f64*2.39996323;
    let d=(1+(n-1)/7) as f64*step;
    offset(q,a.cos()*d,a.sin()*d)
}

impl Robots {
    fn open(&mut self,world:&mut World,r:Read,c:C) {
        self.job=jobs::Job::open(world,r,c);
    }

    fn observe(&mut self,world:&World,clock:u64,r:Read) {
        let Some(ind)=yard::industry(world) else{return};
        if ind.last_tick()==self.last_tick {return;}
        self.last_tick=ind.last_tick();
        let robots=ind.robots().robots();
        let working=|kind|robots.values().any(|b|b.kind==kind && b.job().is_some()
            && b.activity==Act::Working && b.last_confirmed_m2>0.);
        let together=working(Kind::Small)&&working(Kind::Large);
        let first_village=together && !self.village_receipt
            && world.resource::<WorldView>().layout.village_near(r.at,0.).is_some();
        if first_village {
            self.village_receipt=true;
            println!("EARN VILLAGE_WORK clock={clock} frame={} source={} tick={:?} sim={:.6} total_m2={:.8} actor={:?}",
                r.frame,r.source,self.last_tick,r.seconds,r.area,r.at);
        }
        if together && !self.simultaneous {
            self.simultaneous=true;
            println!("EARN BOTH_WORKING clock={clock} frame={} source={} tick={:?} sim={:.6} total_m2={:.8}",
                r.frame,r.source,self.last_tick,r.seconds,r.area);
        } else if !first_village && r.seconds-self.last_sample<0.42 {return;}
        self.last_sample=r.seconds;
        for robot in robots.values() {
            let power=ind.storage_power_evidence().and_then(|s|s.robot_rows().find(|v|v.0==robot.id.0));
            println!("EARN ROBOT clock={clock} frame={} tick={:?} sim={:.6} id={} kind={:?} job={:?} status={:?} last_m2={:.8} power={power:?} ground={:?}",
                r.frame,self.last_tick,r.seconds,robot.id.0,robot.kind,robot.job(),
                robot.activity,robot.last_confirmed_m2,robot.ground);
        }
    }

    fn job_result(&mut self,world:&World,c:C,ok:bool,r:Read) {
        if !ok {
            self.attempt+=1;
            return;
        }
        self.attempt=0;
        self.wait=0.25;
        match c {
            C::AssignRobot{robot_id}=> {
                if by_size(world,Kind::Large).is_some_and(|(id,_,_)|id.0==robot_id) {
                    self.stage=1;
                } else {self.stage=3;}
            }
            C::PauseRobot{paused:true,..}=>self.stage=2,
            C::PauseRobot{paused:false,..}=>{
                self.stage=4;
                self.state_at=r.seconds;
            }
            _=>{}
        }
    }

    fn choose(&mut self,world:&mut World,walk:&mut walk::Walk,r:Read,dt:f64)->Option<Yard> {
        if let Some(y)=self.yard {return Some(y);}
        let home=yard::home(world)?;
        if arc(r.at,home)>42. {
            walk.approach(world,r,home,40.,dt);
            return None;
        }
        let Some(y)=Yard::find(world,self.skipped) else {
            println!("EARN NO_YARD sim={:.3} skipped={} home_distance={:.3}",r.seconds,self.skipped,arc(home,r.at));
            self.wait=3.;
            return None;
        };
        println!("EARN YARD sim={:.3} variant={} village_distance={:.3} {y:?}",r.seconds,self.skipped,arc(y.stand,y.village));
        self.yard=Some(y);
        self.pass=0;
        self.hold=0.;
        self.attempt=0;
        self.targets.clear();
        walk.reset();
        Some(y)
    }

    fn clear(&mut self,world:&mut World,y:Yard,r:Read,dt:f64)->bool {
        if self.pass==0 {
            self.targets=y.clearing(world,0).into();
            self.sweep_start=r.area;
            self.pass=1;
            println!("EARN CLEAR sim={:.3} pass=1 targets={} start_m2={:.8}",r.seconds,self.targets.len(),r.area);
        }
        let Some(&next)=self.targets.front() else{return true};
        if aim(world,r,next,dt,true) {
            self.hold+=dt;
            if self.hold>=0.095 {
                self.hold=0.;
                self.targets.pop_front();
                if self.targets.len()%24==0 {
                    println!("EARN SWEEP sim={:.3} remaining={} cleared_m2={:.8}",r.seconds,self.targets.len(),r.area-self.sweep_start);
                }
            }
        }
        false
    }

    fn try_action(&mut self,world:&mut World,y:Yard,r:Read,dt:f64,c:C,base:DVec3) {
        let build=matches!(c,C::QuoteStorage|C::QuoteSolar{..});
        let d=nudge(base,self.attempt,if build{0.20}else{0.65});
        if !aim(world,r,d,dt,false) {return;}
        if let Some(q)=ground_hit(world) && arc(q.normalize(),d)<0.85 && valid(world,y,c,q) {
            println!("EARN AIM sim={:.5} command={c:?} candidate={} hit={q:?}",r.seconds,self.attempt);
            self.open(world,r,c);
            return;
        }
        self.attempt+=1;
        if self.attempt==1 || self.attempt%8==0 {
            println!("EARN AIM_REJECT sim={:.5} command={c:?} tried={}",r.seconds,self.attempt);
        }
        if self.attempt>=8 && build && self.pass==1 {
            self.targets=y.clearing(world,1).into();
            self.pass=2;
            self.attempt=0;
            println!("EARN CLEAR sim={:.3} pass=2 targets={}",r.seconds,self.targets.len());
        }
        if self.attempt>=29 {
            if c==C::QuoteStorage && yard::storage(world).is_none() {
                self.skipped+=1;
                self.yard=None;
            } else {
                println!("EARN BLOCK no_verified_target sim={:.5} command={c:?}",r.seconds);
                self.stop=true;
            }
        }
    }

    pub(super) fn tick(&mut self,world:&mut World,clock:u64,r:Read,dt:f64,walk:&mut walk::Walk) {
        self.observe(world,clock,r);
        if self.stop {return;}
        self.wait-=dt;
        if self.wait>0. {return;}
        if let Some(job)=self.job.as_mut() {
            if let Some(ok)=job.tick(world,clock,r,dt) {
                let cmd=job.goal;
                if !ok && job.unexplained(r) {
                    println!("EARN BLOCK unexpected_wallet_change clock={clock} goal={cmd:?}");
                    self.stop=true;
                } else {self.job_result(world,cmd,ok,r);}
                self.job=None;
            }
            return;
        }
        if !world.resource::<FieldState>().is_hidden() {return;}
        let Some(ind)=yard::industry(world) else{return;};
        let powered=ind.robot_power_enabled();
        let store=yard::storage(world);
        let connected=store.is_some_and(|id|ind.supply().buildings().values().any(|b|b.kind==BuildKind::Solarzelle{speicher:id}));
        let kwh=store.and_then(|id|ind.supply().stored_kwh(id)).unwrap_or(0.);
        let small=by_size(world,Kind::Small);
        let large=by_size(world,Kind::Large);
        if !self.started {
            self.started=true;
            self.static_shot=std::env::var("FILM_ROBOT_SHOT").as_deref()==Ok("work");
            println!("EARN ROBOT_BEGIN clock={clock} powered={powered} storage={store:?} solar={connected} initial_kwh={kwh:.8} small={small:?} large={large:?}");
            if (!connected && (r.tool!=9 || (store.is_none() && r.balance<20_000. && small.is_none() && large.is_none()))) || !powered {
                println!("EARN BLOCK need_power_profile_equipped_lava_gun_and_funds clock={clock}");
                self.stop=true;
                return;
            }
            if small.is_some_and(|s|s.2) && large.is_some_and(|s|s.2) {
                self.stage=if large.is_some_and(|s|s.1==Act::Paused){3}else{4};
                self.state_at=r.seconds;
            } else if large.is_some_and(|s|s.2) {
                self.stage=if large.is_some_and(|s|s.1==Act::Paused){2}else{1};
            }
        }
        let Some(y)=self.choose(world,walk,r,dt) else{return;};
        if self.stage<4 && !walk.approach(world,r,y.stand,0.42,dt) {return;}
        if !connected {
            if !self.clear(world,y,r,dt) {return;}
            if let Some(id)=store {
                self.try_action(world,y,r,dt,C::QuoteSolar{storage_id:id.0},y.solar);
            } else {self.try_action(world,y,r,dt,C::QuoteStorage,y.store);}
            return;
        }
        if small.is_none() || large.is_none() {
            let kind=if small.is_none(){Kind::Small}else{Kind::Large};
            let width=yard::industry(world).unwrap().robots().profile(kind).breite_m;
            let pad=offset(y.work(kind),1.5*width,-1.5*width);
            self.try_action(world,y,r,dt,C::QuoteRobot{large:kind==Kind::Large},pad);
            return;
        }
        let (large,activity,_)=large.unwrap();
        let (small,_,_)=small.unwrap();
        if self.stage==0 && kwh<0.22 {
            println!("EARN SUN clock={clock} sim={:.3} store={store:?} kwh={kwh:.8}",r.seconds);
            self.wait=2.;
            return;
        }
        match self.stage {
            0=>self.try_action(world,y,r,dt,C::AssignRobot{robot_id:large.0},y.large),
            1=>self.open(world,r,C::PauseRobot{robot_id:large.0,paused:true}),
            2=>self.try_action(world,y,r,dt,C::AssignRobot{robot_id:small.0},y.small),
            3 if activity==Act::Paused=>self.open(world,r,C::PauseRobot{robot_id:large.0,paused:false}),
            3=>{self.stage=4; self.state_at=r.seconds;}
            _=>{
                if self.static_shot || r.seconds-self.state_at<2.5 {
                    let goal=y.large.lerp(y.small,0.5).normalize();
                    aim(world,r,goal,dt,false);
                } else {
                    walk.explore(world,r,y,dt);
                }
                if r.seconds-self.state_at>30. {
                    println!("EARN ROBOT_HOLD clock={clock} sim={:.3} simultaneous_receipt={} village_receipt={} kwh={kwh:.8}",r.seconds,self.simultaneous,self.village_receipt);
                    self.stop=true;
                }
            }
        }
    }
}
