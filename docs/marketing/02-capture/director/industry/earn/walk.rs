//! Camera-relative walking. All decisions use the previous committed body,
//! current walkable terrain and live frost. Steering never moves the actor.
use super::*;

pub(super) fn turn(heading: DVec3, up: DVec3, by: f64) -> DVec3 {
    tangent(heading * by.cos() + heading.cross(up) * by.sin(), up)
}

fn path_units(world: &World, r: Read, heading: DVec3, to: Option<DVec3>) -> (f64, f64) {
    let v = world.resource::<WorldView>();
    let play = world.resource::<NativeSessionPlay>();
    let mut length = 0.;
    let mut snow = 0.;
    let frost = play.bridge.surface();
    let max_range = to.map_or(7., |t| arc(t,r.at));
    for d in [0.45, 1.1, 2.0, 3.2, 4.7, 6.7] {
        let q = step_dir(r.at,heading,d);
        let Some(foot) = v.support.walkable_ground(&v.terrain,q) else { break };
        if world.get_resource::<native_industry_scene::IndustryPresentation>()
            .is_some_and(|p| p.blocks_ground(foot,0.4))
            || world.get_resource::<native_robots::RobotPresentation>()
                .is_some_and(|p| p.blocks_ground(foot,0.4)) { break; }
        length = d;
        snow += f64::from(frost.and_then(|f| f.frost_at(q)).unwrap_or(0)) / 255.;
        if d >= max_range { break; }
    }
    (length,snow)
}

#[derive(Default)]
pub(super) struct Walk {
    leg: Option<DVec3>,
    change_at: f64,
    monitor: Option<(DVec3,f64,f64)>,
    avoid_until: f64,
    stuck: u32,
}

impl Walk {
    pub(super) fn reset(&mut self) { *self = Self::default(); }

    // Ordinary walking and strafing. Gain checks distinguish a missed target
    // from a stationary player. Both can occur behind a tree or on bare snow.
    fn choose(&mut self, world:&World, r:Read, to:Option<DVec3>, yard:Option<yard::Yard>) -> DVec3 {
        if let Some((at,s,area)) = self.monitor {
            if r.seconds - s > 1.6 {
                let distance = arc(at,r.at);
                if distance < 0.18 || (to.is_none() && r.area <= area + 1e-8) {
                    self.stuck += 1;
                    self.avoid_until = r.seconds + if self.stuck < 3 { 1.1 } else { 2.2 };
                    self.change_at = 0.;
                    println!("EARN DETOUR sim={:.3} stuck={} moved={distance:.3} delta={:.6}",r.seconds,self.stuck,r.area-area);
                } else if distance > 1.3 { self.stuck = 0; }
                self.monitor = None;
            }
        }
        if self.monitor.is_none() { self.monitor = Some((r.at,r.seconds,r.area)); }
        let base = self.leg.unwrap_or(r.heading);
        if r.seconds >= self.change_at || self.leg.is_none() {
            let home = yard::home(world);
            let intended = if let Some(goal) = to {
                tangent(goal,r.at)
            } else if let Some(h) = home {
                let distance = arc(h,r.at);
                let inward = tangent(h,r.at);
                // Keep most earning outside the station's robot work yard.
                if distance < 46. { -inward }
                else if distance > 135. { (inward + inward.cross(r.at)).normalize() }
                else { tangent(base,r.at) }
            } else { tangent(base,r.at) };
            let avoid = self.avoid_until > r.seconds;
            let wished = if avoid {
                let sign = if self.stuck % 4 < 2 { 1. } else { -1. };
                turn(base,r.at,sign * if self.stuck >= 3 { 2.3 } else { 1.26 })
            } else { intended };
            let mut best = (f64::NEG_INFINITY,wished);
            for offset in [0.,0.38,-0.38,0.75,-0.75,1.12,-1.12,1.57,-1.57,2.1,-2.1,2.8,-2.8] {
                let candidate = turn(wished,r.at,offset);
                let (free,snow) = path_units(world,r,candidate,to);
                // During the village walk leave the bots' complete swept
                // areas clear and keep both yards inside the streamed scene.
                let mut penalty=0.;
                if let Some(y)=yard {
                    for d in [0.6,1.3,2.7,4.2] {
                        let q=step_dir(r.at,candidate,d);
                        let a=arc(q,y.lead);
                        let b=arc(q,y.companion);
                        let minimum=if y.two_small{4.2_f64}else{9.0};
                        if a<minimum.min(arc(r.at,y.lead)) || b<4.2_f64.min(arc(r.at,y.companion)) {
                            penalty+=15.;
                        }
                        if a>28.0_f64.max(arc(r.at,y.lead)) || b>31.0_f64.max(arc(r.at,y.companion)) {
                            penalty+=13.;
                        }
                    }
                }
                let score = candidate.dot(wished) * if to.is_some() { 8. } else { 2. }
                    + free.min(3.2) * 1.1 + free * 0.12
                    + if to.is_some() { 0. } else { snow * 0.8 }
                    - penalty - if free < 0.5 { 25. } else { 0. };
                if score > best.0 { best = (score,candidate); }
                if offset == 0. && penalty==0. && free > 4. && (to.is_some() || snow > 4.9) { break; }
            }
            self.leg = Some(best.1);
            self.change_at = r.seconds + if avoid { 1.15 } else if to.is_some() { 0.30 } else { 0.55 };
        }
        tangent(self.leg.unwrap_or(r.heading),r.at)
    }

    pub(super) fn approach(&mut self, world:&mut World, r:Read, goal:DVec3, tolerance:f64, dt:f64) -> bool {
        let distance = arc(r.at,goal);
        if distance <= tolerance {
            input(world,MovementInput::default(),false);
            self.reset();
            return r.grounded;
        }
        let lane = self.choose(world,r,Some(goal),None);
        let target = if distance < 2. && self.avoid_until < r.seconds { tangent(goal,r.at) } else { lane };
        let yaw = yaw_to(r,target).clamp(-2.2*dt,2.2*dt);
        let forward = turn(r.heading,r.at,yaw);
        let speed = (distance * 0.8).clamp(0.18,1.);
        let movement = MovementInput { forward:(speed*target.dot(forward)).clamp(-1.,1.),
            right:(speed*target.dot(forward.cross(r.at))).clamp(-1.,1.),
            sprint:distance>12., yaw_rad:yaw, pitch_rad:(-0.18-r.pitch).clamp(-1.6*dt,1.6*dt), ..default() };
        input(world,movement,false);
        false
    }

    pub(super) fn explore(&mut self, world:&mut World, r:Read, y:yard::Yard, dt:f64) {
        let lane=self.choose(world,r,Some(y.village),Some(y));
        let next=step_dir(r.at,lane,0.65);
        if arc(next,y.lead)>29. || arc(next,y.companion)>32.
            || arc(next,y.lead)<(if y.two_small{3.9}else{8.7}) || arc(next,y.companion)<3.9 || arc(r.at,y.village)<9. {
            input(world,MovementInput::default(),false);
            return;
        }
        let yaw=yaw_to(r,lane).clamp(-1.85*dt,1.85*dt);
        let forward=turn(r.heading,r.at,yaw);
        let strength=if arc(r.at,y.village)>22. {1.} else {0.62};
        let movement=MovementInput {forward:(strength*lane.dot(forward)).clamp(-1.,1.),
            right:(strength*lane.dot(forward.cross(r.at))).clamp(-1.,1.),
            yaw_rad:yaw,pitch_rad:(-0.09-r.pitch).clamp(-0.75*dt,0.75*dt),..default()};
        input(world,movement,false);
    }

    pub(super) fn earn(&mut self, world:&mut World, r:Read, dt:f64) {
        let lane = self.choose(world,r,None,None);
        let crouch = r.tool <= 3;
        let strength = if r.tool == 0 { 0.27 } else { 1. };
        // At later tiers, scan a wide strip as we run. The camera and the
        // physical impact still use the real hand tool. No yield multiplier.
        let scan = if r.tool == 9 { 0.78 * (r.seconds*3.4).sin() } else { 0. };
        let look = turn(lane,r.at,scan);
        let yaw = yaw_to(r,look).clamp(-2.9*dt,2.9*dt);
        let ahead = turn(r.heading,r.at,yaw);
        let pitch = match r.tool {
            0 | 1 => -1.25, 2 | 3 => -1.08, 4 => -1.18, 5 | 6 => -0.99,
            7 | 8 => -0.58, _ => {
                let v = world.resource::<WorldView>();
                let cam = world.resource::<NativeSessionPlay>().bridge.runtime().camera();
                let q = step_dir(r.at,ahead,8.5);
                v.terrain.ground_position(q).map_or(-0.2, |p|{
                    let ray = (p-cam.origin_body).normalize();
                    ray.dot(cam.up).clamp(-1.,1.).asin().clamp(-0.65,-0.09)
                })
            }
        };
        let movement = MovementInput {
            forward: strength*lane.dot(ahead), right: strength*lane.dot(ahead.cross(r.at)),
            crouch, sprint: r.tool >= 4, yaw_rad:yaw,
            pitch_rad:(pitch-r.pitch).clamp(-1.85*dt,1.85*dt),..default()
        };
        input(world,movement,r.grounded && (r.pitch-pitch).abs()<0.20);
    }
}
