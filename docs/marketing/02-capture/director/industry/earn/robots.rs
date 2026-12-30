//! Paid native Solo on cb182690. Its work permits are scoped to a confirmed
//! live actor frame. It has no robot electricity claim or power cutaway.
use super::*;
use cozy_menu::ForestIndustryCommand as C;
use global_automation::{RobotActivity as Act,RobotId,RobotKind as Kind};
use yard::{Yard,offset};

#[derive(Default)]
pub(super) struct Robots {
    yard:Option<Yard>,
    single:Option<Kind>,
    solo_receipt:bool,
    parking:bool,
    two_small:bool,
    skipped:usize,
    choices:Vec<Yard>,
    checked:bool,
    hulls:bool,
    sight:usize,
    survey_only:bool,
    wait:f64,
    arrived_at:Option<f64>,
    walking_since:f64,
    job:Option<jobs::Job>,
    attempt:usize,
    stage:u8,
    state_at:f64,
    last_tick:Option<u64>,
    last_sample:f64,
    simultaneous:bool,
    village_receipt:bool,
    walking_receipt:bool,
    static_shot:bool,
    near:Option<NearLook>,
    started:bool,
    stop:bool,
}

// Optional spectator position for a single paid helper. All movement remains
// ordinary local input. The route and its dates belong to the native job.
#[derive(Default)]
struct NearLook {
    first_work:Option<f64>,
    reported:Option<usize>,
}

impl NearLook {
    fn watch(&mut self,world:&mut World,clock:u64,r:Read,id:RobotId,dt:f64,center:DVec3) {
        // Walk indices belong to the actual accepted 7 x 7 serpentine. Keep
        // looking at the middle of lane one until a confirmed positive tick.
        // Then follow the first bend and the return to the second bend.
        let index=match self.first_work.map(|t|r.seconds-t) {
            None=>3,
            Some(t) if t<0.24=>3,
            Some(t) if t<1.72=>5,
            Some(t) if t<2.62=>9,
            Some(t) if t<3.86=>12,
            Some(t) if t<4.68=>15,
            Some(_)=>24,
        };
        let point=yard::industry(world).and_then(|ind|{
            let robot=ind.robots().robots().get(&id)?;
            let route=robot.route()?;
            if robot.kind!=Kind::Small || route.len()!=49{return None;}
            let frost=world.resource::<NativeSessionPlay>().bridge.surface()?;
            frost.cell_direction(*route.get(index)?)
        });
        let Some(target)=point else {aim(world,r,center,dt,false);return;};
        if !aim(world,r,target,dt,false) || self.reported==Some(index) {return;}
        self.reported=Some(index);
        let measured=ground_hit(world).map(|p|arc(p.normalize(),target));
        let play=world.resource::<NativeSessionPlay>();
        let reach=play.bridge.economy().map(|e|e.selected().reach_m);
        println!("EARN NEAR_LOOK clock={clock} sim={:.3} id={} route_index={index} target={target:?} ground_m={:.4} reach_m={reach:?} visible_hit_error_m={measured:?} player_heat=false",
            r.seconds,id.0,arc(r.at,target));
    }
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

fn ground_hit(world:&mut World)->Option<DVec3> {
    let mut contacts=bevy::ecs::system::SystemState::<SceneContactQuery>::new(world);
    let p=world.resource::<NativeSessionPlay>();
    let cam=p.controls.presentation_camera(&p.bridge)?;
    let v=world.resource::<WorldView>();
    // Read the real aiming ray. Fieldbook placement independently repeats
    // this check alongside its own current-stamp and financial admission.
    let pilot=world.resource::<Pilot>();
    let ray=AimRay::new(pilot.frame.body_to_local(cam.origin_body).as_vec3(),
        pilot.frame.vector_to_local(cam.forward).as_vec3(),25.)?;
    let hits=contacts.get(world).ok()?.collect(ray).ok()?;
    let blocked=hits.iter().map(|h|f64::from(h.distance_m)).filter(|d|d.is_finite() && *d>=0.).min_by(f64::total_cmp);
    let hit=global_heat::first_ground_contact(&v.terrain,p.bridge.surface()?,SNOW_M,
        cam.origin_body,cam.forward,25.,blocked)?;
    v.terrain.ground_position(hit.direction)
}

fn valid(world:&World,y:Yard,c:C,q:DVec3)->bool {
    let p=world.resource::<NativeSessionPlay>();
    match c {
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
    fn lead_kind(&self)->Kind {
        if self.two_small {Kind::Small}else{Kind::Large}
    }

    fn lead(&self,world:&World)->Option<(RobotId,Act,bool)> {
        if !self.two_small {return by_size(world,Kind::Large);}
        yard::industry(world)?.robots().robots().values().filter(|r|r.kind==Kind::Small)
            .nth(1).map(|r|(r.id,r.activity,r.job().is_some()))
    }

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
        let together=if self.single.is_some() {false} else if self.two_small {
            let pair=by_size(world,Kind::Small).zip(self.lead(world));
            pair.is_some_and(|((a,_,_),(b,_,_))|a!=b && [a,b].iter().all(|id|
                robots.get(id).is_some_and(|r|r.kind==Kind::Small && r.job().is_some()
                    && r.activity==Act::Working && r.last_confirmed_m2>0.)))
        } else {working(Kind::Small)&&working(Kind::Large)};
        if !self.solo_receipt && self.single.is_some_and(working) {
            self.solo_receipt=true;
            if let Some(near)=self.near.as_mut(){near.first_work=Some(r.seconds);}
            println!("EARN SINGLE_WORKING clock={clock} frame={} source={} tick={:?} sim={:.6} total_m2={:.8} kind={:?}",r.frame,r.source,self.last_tick,r.seconds,r.area,self.single);
        }
        let composition=if self.two_small{"small_pair"}else{"mixed_pair"};
        let village=together && world.resource::<WorldView>().layout.village_near(r.at,0.).is_some();
        let first_village=village && !self.village_receipt;
        let distance=self.yard.map_or(0.,|y|arc(y.stand,r.at));
        let walking=village && self.stage==4 && !self.static_shot && !self.walking_receipt && distance>2.;
        if walking {
            self.walking_receipt=true;
            println!("EARN VILLAGE_WALK clock={clock} composition={composition} frame={} source={} tick={:?} sim={:.6} from_stand_m={distance:.4} total_m2={:.8} actor={:?}",
                r.frame,r.source,self.last_tick,r.seconds,r.area,r.at);
        }
        if first_village {
            self.village_receipt=true;
            println!("EARN VILLAGE_WORK clock={clock} composition={composition} frame={} source={} tick={:?} sim={:.6} total_m2={:.8} actor={:?}",
                r.frame,r.source,self.last_tick,r.seconds,r.area,r.at);
        }
        if together && !self.simultaneous {
            self.simultaneous=true;
            let label=if self.two_small {"TWO_SMALL_WORKING"}else{"BOTH_WORKING"};
            println!("EARN {label} clock={clock} frame={} source={} tick={:?} sim={:.6} total_m2={:.8}",
                r.frame,r.source,self.last_tick,r.seconds,r.area);
        } else if !first_village && !walking && r.seconds-self.last_sample<0.42 {return;}
        self.last_sample=r.seconds;
        for robot in robots.values() {
            println!("EARN ROBOT clock={clock} frame={} tick={:?} sim={:.6} id={} kind={:?} job={:?} status={:?} last_m2={:.8} ground={:?}",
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
                if self.single.is_some() {
                    self.stage=4;
                    self.state_at=r.seconds;
                } else if self.lead(world).is_some_and(|(id,_,_)|id.0==robot_id) {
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
        if self.choices.is_empty() {
            if !native_robots::RobotModels::ready(world) {
                println!("EARN WAIT_ROBOT_MODELS sim={:.3}",r.seconds);
                self.wait=0.5;
                return None;
            }
            if !yard::sites_ready(world,home) {
                println!("EARN WAIT_GAS_SITES sim={:.3}",r.seconds);
                self.wait=0.5;
                return None;
            }
            self.choices=Yard::choices(world,self.single,self.survey_only,self.parking,self.two_small);
            println!("EARN SEARCH clock_s={:.3} candidates={} home_distance={:.3}",r.seconds,self.choices.len(),arc(r.at,home));
        }
        let Some(&y)=self.choices.get(self.skipped) else {
            println!("EARN NO_YARD sim={:.3} skipped={} home_distance={:.3}",r.seconds,self.skipped,arc(home,r.at));
            self.stop=true;
            return None;
        };
        if y.single.is_some() && self.single.is_none() {
            if !self.survey_only {self.stop=true; return None;}
            println!("EARN SURVEY_SINGLE_FALLBACK kind={:?} pair_available=false",y.single);
        }
        let mut y=y;
        if self.near.is_some() {
            // Choose AFTER sorting. Stay on the same radial line as the
            // original stand and retain the same paid work centre and pad.
            let center=y.work(false);
            let original=y.stand;
            y.stand=step_dir(center,tangent(y.home,center),4.4);
            println!("EARN NEAR_STAND clock_s={:.3} variant={} original={original:?} stand={:?} work={center:?} distance_m={:.4}",
                r.seconds,self.skipped,y.stand,arc(y.stand,center));
        }
        println!("EARN YARD sim={:.3} variant={} village_distance={:.3} {y:?}",r.seconds,self.skipped,arc(y.stand,y.village));
        self.yard=Some(y);
        self.walking_since=r.seconds;
        self.arrived_at=None;
        self.attempt=0;
        walk.reset();
        Some(y)
    }

    fn reject(&mut self,world:&World,reason:&str) {
        println!("EARN SKIP_YARD variant={} reason={reason}",self.skipped);
        if by_size(world,Kind::Small).is_some() || by_size(world,Kind::Large).is_some() {
            println!("EARN BLOCK already_paid_robot_needs_review");
            self.stop=true;
            return;
        }
        self.skipped+=1;
        self.yard=None;
        self.checked=false;
        self.hulls=false;
        self.sight=0;
    }

    fn try_action(&mut self,world:&mut World,y:Yard,r:Read,dt:f64,c:C,base:DVec3) {
        let d=nudge(base,self.attempt,if matches!(c,C::AssignRobot{..}){0.16}else{0.45});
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
        if self.attempt>=29 {self.reject(world,"no_verified_target");}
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
        let small=by_size(world,Kind::Small);
        if !self.started {
            self.two_small=std::env::var("FILM_YARD_KIND").as_deref()==Ok("small_pair");
        }
        let lead=self.lead(world);
        if !self.started {
            self.started=true;
            self.static_shot=std::env::var("FILM_ROBOT_SHOT").as_deref()==Ok("work");
            self.survey_only=std::env::var("FILM_YARD_ONLY").as_deref()==Ok("1");
            self.parking=std::env::var("FILM_YARD_KIND").as_deref()==Ok("large_park");
            self.single=match std::env::var("FILM_YARD_KIND").as_deref() {
                Ok("small")=>Some(Kind::Small),Ok("large"|"large_park")=>Some(Kind::Large),
                Ok("pair"|"small_pair")|Err(_)=>None,
                _=>panic!("invalid FILM_YARD_KIND"),
            };
            if self.single==Some(Kind::Small) && std::env::var("FILM_YARD_NEAR").as_deref()==Ok("1"){
                self.near=Some(NearLook::default());
            }
            self.skipped=std::env::var("FILM_YARD_INDEX").ok().map_or(0,|v|v.parse().expect("invalid FILM_YARD_INDEX"));
            let missing_price=[(Kind::Small,small),(self.lead_kind(),lead)].into_iter()
                .filter(|(k,r)|self.single.is_none_or(|s|s==*k) && r.is_none())
                .map(|(k,_)|ind.robots().profile(k).preis).sum::<f64>();
            println!("EARN ROBOT_BEGIN clock={clock} pin=cb182690 missing_cost={missing_price:.8} funds={:.8} survey_only={} small={small:?} lead={lead:?} lead_kind={:?}",r.balance,self.survey_only,self.lead_kind());
            if !self.survey_only && r.balance<missing_price {
                println!("EARN BLOCK insufficient_robot_funds clock={clock}");
                self.stop=true;
                return;
            }
            if let Some(k)=self.single {
                if by_size(world,k).is_some_and(|s|s.2) {self.stage=4; self.state_at=r.seconds;}
            } else if small.is_some_and(|s|s.2) && lead.is_some_and(|s|s.2) {
                self.stage=if lead.is_some_and(|s|s.1==Act::Paused){3}else{4};
                self.state_at=r.seconds;
            } else if lead.is_some_and(|s|s.2) {
                self.stage=if lead.is_some_and(|s|s.1==Act::Paused){2}else{1};
            }
        }
        let Some(y)=self.choose(world,walk,r,dt) else{return;};
        if self.stage<4 && !walk.approach(world,r,y.stand,0.42,dt) {
            if r.seconds-self.walking_since>20. {self.reject(world,"blocked_walk");}
            return;
        }
        if !self.checked {
            let at=*self.arrived_at.get_or_insert(r.seconds);
            if r.seconds-at<0.7 {return;}
            let lanes=[(self.lead_kind(),lead,true),(Kind::Small,small,false)];
            if !self.hulls {
                for (k,bot,first) in lanes {
                    if y.single.is_some_and(|s|s!=k) || bot.is_some(){continue;}
                    match y.survey(world,k,first) {
                        None=>{
                            if r.seconds-at>6. {self.reject(world,"scene_not_ready");}
                            return;
                        }
                        Some(false)=>{
                            self.reject(world,if k==Kind::Large{"large_hull"}else{"small_hull"});
                            return;
                        }
                        Some(true)=>{}
                    }
                }
                self.hulls=true;
            }
            // Look at each actual pad and work centre before spending.
            // A clear path for the machine does not imply a clear player ray.
            while self.sight<4 {
                let (kind,bot,first)=lanes[self.sight/2];
                let center=self.sight%2==1;
                if y.single.is_some_and(|s|s!=kind) || bot.is_some() || (center && self.parking) {
                    self.sight+=1;
                    continue;
                }
                let width=yard::industry(world).unwrap().robots().profile(kind).breite_m;
                let target=if center{y.work(first)}else{y.spawn(world,first,width)};
                if !aim(world,r,target,dt,false){
                    if r.seconds-at>12. {self.reject(world,"no_aim");}
                    return;
                }
                let measured=ground_hit(world);
                let quote=C::QuoteRobot{large:kind==Kind::Large};
                let ok=measured.is_some_and(|q|arc(q.normalize(),target)<0.40 && valid(world,y,quote,q));
                println!("EARN SIGHT clock={clock} kind={kind:?} lead={first} center={center} clear={ok} hit={measured:?}");
                if !ok {self.reject(world,"occluded_pad_or_center");return;}
                self.sight+=1;
                return;
            }
            self.checked=true;
            println!("EARN SURVEY clock={clock} variant={} observed_only={} sim={:.4} {y:?}",self.skipped,self.survey_only,r.seconds);
            if self.survey_only {self.stop=true;return;}
        }
        let missing=[(Kind::Small,small,false),(self.lead_kind(),lead,true)].into_iter()
            .find(|(k,bot,_)|self.single.is_none_or(|s|s==*k) && bot.is_none());
        if let Some((kind,_,first))=missing {
            let width=yard::industry(world).unwrap().robots().profile(kind).breite_m;
            let pad=y.spawn(world,first,width);
            self.try_action(world,y,r,dt,C::QuoteRobot{large:kind==Kind::Large},pad);
            return;
        }
        if let Some(kind)=self.single {
            let Some((id,activity,assigned))=by_size(world,kind) else{return};
            let goal=y.work(kind==Kind::Large);
            if self.parking {
                let p=world.resource::<NativeSessionPlay>();
                let ready=native_robots::RobotPresentation::control_available(world,p,id);
                if assigned || activity!=Act::Idle {
                    println!("EARN BLOCK parking_requires_unassigned_idle_robot kind={kind:?} id={}",id.0);
                    self.stop=true;
                    return;
                }
                if ready && self.stage!=4 {
                    println!("EARN PARKED clock={clock} sim={:.3} kind={kind:?} id={} status={activity:?} no_work_order=true",r.seconds,id.0);
                    self.stage=4;
                    self.state_at=r.seconds;
                }
                aim(world,r,goal,dt,false);
                if self.stage==4 && r.seconds-self.state_at>10. {self.stop=true;}
                return;
            }
            if !assigned && self.stage==0 {
                self.try_action(world,y,r,dt,C::AssignRobot{robot_id:id.0},goal);
            } else if activity==Act::Paused {
                self.open(world,r,C::PauseRobot{robot_id:id.0,paused:false});
            } else if let Some(near)=self.near.as_mut() {
                near.watch(world,clock,r,id,dt,goal);
            } else if self.static_shot || r.seconds-self.state_at<2.5 {
                aim(world,r,goal,dt,false);
            } else {
                walk.explore(world,r,y,dt);
            }
            if self.stage==4 && r.seconds-self.state_at>30. {
                println!("EARN ROBOT_HOLD clock={clock} sim={:.3} kind={kind:?} positive_work={}",r.seconds,self.solo_receipt);
                self.stop=true;
            }
            return;
        }
        let (lead,activity,_)=lead.unwrap();
        let (small,_,_)=small.unwrap();
        match self.stage {
            0=>self.try_action(world,y,r,dt,C::AssignRobot{robot_id:lead.0},y.lead),
            1=>self.open(world,r,C::PauseRobot{robot_id:lead.0,paused:true}),
            2=>self.try_action(world,y,r,dt,C::AssignRobot{robot_id:small.0},y.companion),
            3 if activity==Act::Paused=>self.open(world,r,C::PauseRobot{robot_id:lead.0,paused:false}),
            3=>{self.stage=4; self.state_at=r.seconds;}
            _=>{
                if self.static_shot || r.seconds-self.state_at<2.5 {
                    let goal=y.lead.lerp(y.companion,0.5).normalize();
                    aim(world,r,goal,dt,false);
                } else {
                    walk.explore(world,r,y,dt);
                }
                if r.seconds-self.state_at>30. {
                    println!("EARN ROBOT_HOLD clock={clock} sim={:.3} simultaneous_receipt={} village_receipt={}",r.seconds,self.simultaneous,self.village_receipt);
                    self.stop=true;
                }
            }
        }
    }
}
