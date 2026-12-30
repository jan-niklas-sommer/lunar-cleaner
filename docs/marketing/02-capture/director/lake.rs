//! E311. Survey the actual Solo terrain, then walk to a selected view with
//! ordinary controls. No changed spawn, observer, camera, tool, world or time.
use super::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

#[derive(Clone, Copy)]
struct Axes {
    origin: DVec3,
    right: DVec3,
    up: DVec3,
    ahead: DVec3,
}

impl Axes {
    fn new(v: &WorldView, p: &Pilot) -> Option<Self> {
        let up = p.dir;
        let ahead = tangent(p.heading, up);
        Some(Self { origin: v.terrain.ground_position(up)?, right: ahead.cross(up).normalize(), up, ahead })
    }

    fn local(self, point: DVec3) -> DVec3 {
        let d = point - self.origin;
        DVec3::new(d.dot(self.right), d.dot(self.up), d.dot(self.ahead))
    }

    fn ray(self, degrees: i32) -> DVec3 {
        let (s, c) = (degrees as f64).to_radians().sin_cos();
        self.ahead * c + self.right * s
    }
}

#[derive(Clone, Copy)]
struct View {
    name: &'static str,
    stand: DVec3, // radial direction only
    subject: DVec3, // body position to look at
    score: f64,
}

fn keep(best: &mut Option<View>, candidate: View) {
    if best.as_ref().is_none_or(|old| candidate.score > old.score) {
        *best = Some(candidate);
    }
}

fn describe(v: &WorldView, ax: Axes, site: View) {
    let Some(foot) = v.terrain.ground_position(site.stand) else { return };
    let p = ax.local(foot);
    let look = ax.local(site.subject);
    println!("LAKE SITE {} walk_direct_m={:.2} foot_xyz={:.3},{:.3},{:.3} target_xyz={:.3},{:.3},{:.3} ground_rise_m={:.3}",
        site.name, arc(ax.up,site.stand), p.x,p.y,p.z, look.x,look.y,look.z, foot.length()-ax.origin.length());
}

fn level(v: &WorldView) -> f64 {
    v.terrain.radius_m() + v.terrain.settings().lake_level_m
}

// This margin chooses camera routes only. Every actual step still goes through
// the ordinary movement controller and the live native collision checks.
fn clear(v: &WorldView, q: DVec3) -> bool {
    let margin = 0.98 / v.terrain.radius_m();
    if v.woody.iter().any(|d| d.distance_squared(q) < margin * margin) { return false; }
    let Some(foot) = v.terrain.ground_position(q) else { return false };
    foot.length() > level(v) + 0.045 && !v.support.blocked(foot)
        && v.support.support_radius(&v.terrain, q).is_some_and(|r| (r - foot.length()).abs() < 0.09)
}

fn segment(v: &WorldView, a: DVec3, b: DVec3) -> bool {
    let n = (arc(a, b) / 0.30).ceil().max(1.) as usize;
    (1..=n).all(|i| clear(v, a.lerp(b, i as f64 / n as f64).normalize()))
}

// Sample a real water transition on 360 great-circle bearings. Keep the
// nearest measured edge and, separately, a bank with water across the frame.
fn shore(v: &WorldView, ax: Axes) -> Option<View> {
    let water = level(v);
    let mut first = None;
    let mut selected = None;
    let mut found = [false; 360];
    let dirs: Vec<_> = (0..360).map(|k| ax.ray(k)).collect();
    for step in (3..=2400).step_by(3) {
        let far = step as f64;
        if first.is_some_and(|x: f64| far > x + 72.) && selected.is_some() { break; }
        for (i, &dir) in dirs.iter().enumerate() {
            if found[i] { continue; }
            let at = |m| step_dir(ax.up, dir, m);
            if v.terrain.ground_radius_m(at(far))? >= water { continue; }
            found[i] = true;
            let (mut lo, mut hi) = (far - 3., far);
            for _ in 0..10 {
                let mid = 0.5 * (lo + hi);
                if v.terrain.ground_radius_m(at(mid))? < water { hi = mid; } else { lo = mid; }
            }
            first = Some(first.map_or(hi, |d: f64| d.min(hi)));
            let shore = at(hi);
            let across = dir.cross(ax.up).normalize();
            let mut wet = 0;
            let mut aim = None;
            for m in [4., 10., 18., 28.] {
                let center = at(hi + m);
                for dx in [-12., -6., 0., 6., 12.] {
                    let p = step_dir(center, across, dx);
                    if v.terrain.sample(p)?.water == terrain::WaterKind::Lake {
                        wet += 1;
                        if dx == 0. && m <= 18. { aim = Some(p * water); }
                    }
                }
            }
            let Some(subject) = aim else { continue };
            for back in [4.5, 7.5, 11., 15.] {
                if lo <= back { continue; }
                let stand = at(lo - back);
                if !clear(v, stand) || !segment(v, stand, at(lo - back + 1.)) { continue; }
                let front = tangent(shore, stand);
                let blocked = v.woody.iter().any(|p| {
                    let forward = p.dot(front) * v.terrain.radius_m();
                    (0.0..back + 2.).contains(&forward) && p.dot(across).abs() * v.terrain.radius_m() < 1.9
                });
                if blocked { continue; }
                let score = wet as f64 * 2.5 - hi * 0.6 - back;
                keep(&mut selected, View { name:"bank", stand,subject,score });
                break;
            }
        }
    }
    if let Some(d) = first {
        println!("LAKE NEAREST sampled_m={d:.3} rays=360 radial_step_m=3");
    }
    selected
}

// A level crossing alone can pick a puddle. For the long shot require
// a connected, deep centreline and enough wet samples across the frame.
// Stay on the near bank, so the walker need not cross a previous lake.
fn open_water(v: &WorldView, ax: Axes) -> Option<View> {
    let water = level(v);
    let mut best = None;
    let mut limit = 2400.0_f64;
    let mut visited = [false; 360];
    let dirs: Vec<_> = (0..360).map(|k| ax.ray(k)).collect();
    for metres in (3..=2400).step_by(3) {
        let far = metres as f64;
        if far > limit { break; }
        for (i, &dir) in dirs.iter().enumerate() {
            if visited[i] { continue; }
            let at = |m| step_dir(ax.up, dir, m);
            let depth = |q| v.terrain.ground_radius_m(q).map_or(-1., |h| water - h);
            if depth(at(far)) <= 0. { continue; }
            visited[i] = true;
            let (mut lo, mut hi) = (far - 3., far);
            for _ in 0..10 {
                let mid = 0.5 * (lo + hi);
                if depth(at(mid)) > 0. { hi = mid; } else { lo = mid; }
            }
            if !(1..=42).all(|m| depth(at(hi + m as f64)) > 0.) { continue; }
            let middle = [12., 22., 32., 42.].map(|m| depth(at(hi + m)));
            let deep = middle.iter().copied().fold(0., f64::max);
            if deep < 1.6 || middle[1] < 0.55 || middle[2] < 0.65 { continue; }
            let across = dir.cross(ax.up).normalize();
            let mut wet = 0;
            let mut broad = 0;
            for m in [8., 16., 24., 32., 40., 48., 56.] {
                let p = at(hi + m);
                let mut span = 0;
                for x in -5i32..=5 {
                    let d = depth(step_dir(p, across, x as f64 * 5.));
                    if d > 0.25 { wet += 1; }
                    if x.abs_diff(0) <= 3 && d > 0.25 { span += 1; }
                }
                if span == 7 { broad += 1; }
            }
            if broad < 2 { continue; }
            let focus = at(hi + 24.);
            if v.terrain.sample(focus)?.water != terrain::WaterKind::Lake { continue; }
            for back in [2.4, 3.8, 5.2, 7.5, 10.] {
                if lo <= back { continue; }
                let stand = at(lo - back);
                if !clear(v,stand) || !segment(v,stand,at(lo - back + 1.)) { continue; }
                // A broad inlet within a short walk beats a distant sea.
                let score = wet as f64 * 1.1 + broad as f64 * 2. + deep.min(4.) * 2. - hi * 0.37 - back;
                limit = limit.min(hi + 145.);
                keep(&mut best,View { name: "deep", stand, subject: focus * water, score });
                break;
            }
        }
    }
    if let Some(view) = best {
        let axis = tangent(view.subject, ax.up);
        let di = arc(view.subject.normalize(), ax.up) - 24.;
        let d = [12., 22., 32., 42.].map(|m| {
            let at = step_dir(ax.up, axis, di + m);
            water - v.terrain.ground_radius_m(at).unwrap_or(water)
        });
        println!("LAKE DEEP shore_m={di:.3} depth_at_12_22_32_42_m={:.3},{:.3},{:.3},{:.3}",d[0],d[1],d[2],d[3]);
    }
    best
}

fn groves(v: &WorldView, ax: Axes) -> (Option<View>, Option<View>) {
    let mut wood = None;
    let mut ridge = None;
    let Some(home) = v.layout.villages().iter().find(|p| p.is_homebase) else { return (wood,ridge) };
    let r = v.terrain.radius_m();
    let village = v.support.buildings()
        .find(|b| b.model.ends_with("/huette_fischer"))
        .map_or(home.ground_position, |b| b.frame.origin);
    for d in (12..=100).step_by(4) {
        for k in (0..360).step_by(5) {
            let stand = step_dir(ax.up, ax.ray(k), d as f64);
            if arc(stand,home.direction) < home.clearing_radius_m + 1. || !clear(v,stand) { continue; }
            let Some(ground) = v.terrain.ground_position(stand) else {continue};
            let center = tangent(village.normalize(), stand);
            let right = center.cross(stand);
            let distance = arc(stand,village.normalize());
            let mut close = 0;
            let mut obstructions = 0;
            let mut left = 0;
            let mut right_count = 0;
            let mut depth = 0;
            for &tree in &v.woody {
                let x = tree.dot(right) * r;
                let z = tree.dot(center) * r;
                if x*x + z*z < 4. {close += 1;}
                if z > 0. && z < distance - 3. && x.abs() < 1.4 + z * 0.055 {obstructions += 1;}
                // Look out of the village, down a gap in the current real tree line.
                if (-25. .. -3.).contains(&z) && x.abs() < -z * 0.70 {
                    if x.abs() < 1.45 && z > -12. {close += 1;}
                    if z > -13. && x.abs() > 1.45 {
                        if x > 0. {left += 1;} else {right_count += 1;}
                    }
                    if z <= -13. { depth += 1; }
                }
            }
            if close != 0 {continue;}
            if d <= 68 && left + right_count > 0 && depth > 0 {
                let look = step_dir(stand,-center,17.);
                if let Some(g) = v.terrain.ground_position(look) {
                    let framing = (left.min(right_count) * 5 + (left+right_count).min(5) + depth.min(8)) as f64;
                    keep(&mut wood, View { name:"wood",stand,subject:g+look*2.7,
                        score:framing - d as f64 * 0.115 });
                }
            }
            if (32.0..=103.).contains(&distance) {
                let rise = ground.length() - village.length();
                let subject = village + village.normalize()*2.2;
                let eye = ground + stand*1.6;
                let sight = (1..20).all(|n| {
                    let q=eye.lerp(subject,n as f64/20.);
                    v.terrain.ground_radius_m(q).is_some_and(|height| height+0.3 < q.length())
                });
                if sight {
                    keep(&mut ridge, View {name:"ridge",stand,subject,
                        score:rise*1.75 - obstructions as f64*6. - (distance-57.).abs()*0.06});
                }
            }
        }
    }
    (wood,ridge)
}

// A small rolling footpath on the current loaded patch. The route is just a
// sequence of steering targets. It cannot grant movement or load remote decor.
fn leg(v: &WorldView, start: DVec3, destination: DVec3) -> Option<VecDeque<DVec3>> {
    let r = v.terrain.radius_m();
    let ahead = tangent(destination, start);
    let right = ahead.cross(start);
    let remaining = arc(start, destination);
    let final_leg = remaining <= 33.;
    let goal = if final_leg {destination} else {step_dir(start,ahead,29.)};
    if segment(v,start,goal) { return Some(VecDeque::from([goal])); }

    const W: usize = 45;
    const H: usize = 50;
    const BEGIN: usize = 7 * W + W/2;
    let at = |i: usize| {
        let x = (i%W) as f64 - (W/2) as f64;
        let z = (i/W) as f64 - 7.;
        (start*r + ahead*z + right*x).normalize()
    };
    let mut frontier = BinaryHeap::new();
    let mut cost = vec![usize::MAX; W*H];
    let mut prev = vec![usize::MAX; W*H];
    cost[BEGIN]=0;
    frontier.push(Reverse((0usize,0usize,BEGIN)));
    let mut end = None;
    while let Some(Reverse((_,spent,i))) = frontier.pop() {
        if spent != cost[i] {continue;}
        let p = at(i);
        let left = arc(p,goal);
        if (!final_leg && left < 3.5) || (left < 2. && segment(v,p,goal)) {
            end=Some(i);
            break;
        }
        for dz in -1isize..=1 {
            for dx in -1isize..=1 {
                let x=(i%W) as isize+dx;
                let z=(i/W) as isize+dz;
                if x<0 || z<0 || x>=W as isize || z>=H as isize {continue;}
                let j=z as usize*W+x as usize;
                let g=spent+if dx!=0 && dz!=0 {141} else {100};
                if g>=cost[j]{continue;}
                let q=at(j);
                if !segment(v,p,q) {continue;}
                cost[j]=g;
                prev[j]=i;
                frontier.push(Reverse((g+(arc(q,goal)*100.) as usize,g,j)));
            }
        }
    }
    let mut i=end?;
    let mut points=Vec::new();
    if final_leg {points.push(goal);}
    while i!=BEGIN {
        points.push(at(i));
        i=prev[i];
    }
    let mut path=VecDeque::new();
    let mut from=start;
    while !points.is_empty() {
        let j=points.iter().position(|&q|segment(v,from,q))?;
        from=points[j];
        path.push_back(from);
        points.truncate(j);
    }
    Some(path)
}

struct Walk {
    site: View,
    map: Axes,
    way: VecDeque<DVec3>,
    last: DVec3,
    stall: f64,
    stay: f64,
    started: bool,
    ended: bool,
    legs: usize,
}

impl Walk {
    fn drive(&mut self, world: &World, ready:u64)->Result<RuntimeInput,&'static str>{
        let v=world.resource::<WorldView>();
        let play=world.resource::<NativeSessionPlay>();
        let m=play.bridge.runtime().movement();
        let dt=world.resource::<Time>().delta_secs_f64();
        let here=m.direction();
        let step=arc(here,self.last);
        self.last=here;
        if m.swimming() || m.crouched() { return Err("unplanned_stance"); }
        if arc(here,self.site.stand)<32. && !clear(v,self.site.stand) {
            // A distant bank may have acquired a real tree as it streamed in.
            // Re-evaluate only nearby physical footing, never remove the tree.
            let toward=tangent(self.site.subject.normalize(),self.site.stand);
            let across=toward.cross(self.site.stand);
            let alternative=[1.5,-1.5,2.8,-2.8,4.0,-4.0].into_iter()
                .map(|x| step_dir(self.site.stand,across,x))
                .find(|&q|clear(v,q)).ok_or("landing_blocked")?;
            self.site.stand=alternative;
            self.way.clear();
            describe(v,self.map,self.site);
        }
        let left=arc(here,self.site.stand);
        if ready%60==0 {
            let foot=self.map.local(m.foot_body());
            println!("LAKE WALK ready={ready} left_m={left:.2} walked_m={:.2} foot_xyz={:.3},{:.3},{:.3}",
                m.distance_m(),foot.x,foot.y,foot.z);
        }
        let settled=left<0.155;
        if !settled {
            self.stall=if step<0.001 {self.stall+dt}else{0.};
            if self.stall>1.3 {return Err("obstructed");}
            while self.way.front().is_some_and(|&q|arc(here,q)<0.16){self.way.pop_front();}
            if self.way.front().is_some_and(|&q|!segment(v,here,q)) {self.way.clear();}
            if self.way.is_empty(){
                self.legs+=1;
                if self.legs>160 {return Err("route_budget");}
                self.way=leg(v,here,self.site.stand).ok_or("no_local_path")?;
            }
        }
        let eye=m.camera_pose(play.bridge.runtime().settings()).origin_body;
        let sight=self.site.subject-eye;
        let framed=tangent(sight,here);
        let end_pitch=sight.dot(here).atan2(sight.cross(here).length()).clamp(-0.49,0.28);
        let heading=m.heading();
        let right=heading.cross(here);
        let mut input=MovementInput::default();
        let (look,pitch)=if settled {
            if !self.started {
                let p=self.map.local(m.foot_body());
                let focus=self.map.local(self.site.subject);
                println!("LAKE ARRIVE {} ready={ready} walked_m={:.3} foot_xyz={:.3},{:.3},{:.3} target_xyz={:.3},{:.3},{:.3}",
                    self.site.name,m.distance_m(),p.x,p.y,p.z,focus.x,focus.y,focus.z);
                self.started=true;
            }
            self.stay+=dt;
            let u=((self.stay-1.6)/7.0).clamp(0.,1.);
            let drift=(u*u*(3.-2.*u)-0.5)*0.28;
            let pan=framed*drift.cos()+framed.cross(here)*drift.sin();
            if !self.ended && self.stay>=10. {
                println!("LAKE END {} ready={ready}",self.site.name);
                self.ended=true;
            }
            (pan,end_pitch)
        } else {
            let aim=*self.way.front().ok_or("missing_mark")?;
            let stride=tangent(aim,here);
            input.sprint=left>18. && arc(here,aim)>5.;
            let progress=((8.-left)/7.).clamp(0.,1.);
            let gaze=stride.lerp(framed,progress).try_normalize().unwrap_or(framed);
            (gaze,-0.085+(end_pitch+0.085)*progress)
        };
        let bearing=look.dot(right).atan2(look.dot(heading));
        let turn=|e:f64| if e.abs()<0.0007{0.}else{(e*4.5).clamp(-1.25,1.25)*dt};
        input.yaw_rad=turn(bearing);
        input.pitch_rad=turn(pitch-m.pitch());
        if !settled {
            let q=*self.way.front().ok_or("missing_mark")?;
            let stride=tangent(q,here);
            let next=heading*input.yaw_rad.cos()+right*input.yaw_rad.sin();
            let speed=(arc(here,q)/1.35).clamp(0.15,1.);
            let pace=if left>8. && bearing.abs()>0.95 {0.4} else {1.};
            input.forward=stride.dot(next)*speed*pace;
            input.right=stride.dot(next.cross(here))*speed*pace;
        }
        Ok(RuntimeInput{movement:input,controls_enabled:true,..default()})
    }
}

#[derive(Resource,Default)]
struct Survey {
    attempted:bool,
    walk:Option<Walk>,
}

pub(super) fn step(world:&mut World,ready:u64,mode:&str) {
    world.init_resource::<Survey>();
    world.resource_scope(|world,mut survey:Mut<Survey>|{
        let Some(play)=world.get_resource::<NativeSessionPlay>()else{return};
        if play.bridge.role()!=SessionRole::Solo || play.bridge.compact_tool_only_profile().is_none()
            || play.bridge.economy().is_none_or(|e|e.sandbox()) || play.bridge.fault().is_some()
            || play.controls.fault().is_some() || play.fatal_visual {
            if !survey.attempted{println!("LAKE BLOCK wrong_profile_or_fault ready={ready}");}
            survey.attempted=true;
            survey.walk=None;
            return;
        }
        if !play.snow_ready || !play.history_ready || play.shop ||
            play.queued.as_ref().is_none_or(|(f,_)|f.simulation_paused||f.local.shop_open||f.local.shop.is_some()) {return;}
        if !survey.attempted {
            let v=world.resource::<WorldView>();
            if v.center.is_none() {return;}
            let Some(ax)=Axes::new(v,world.resource::<Pilot>())else{return};
            survey.attempted=true;
            let (wood,ridge)=groves(v,ax);
            let bank=shore(v,ax);
            let deep=if mode=="lake-deep" {open_water(v,ax)} else {None};
            println!("LAKE MAP ready={ready} seed={} radius_m={} wood_anchors={}",v.terrain.seed(),v.terrain.radius_m(),v.woody.len());
            for site in [bank,wood,ridge,deep].into_iter().flatten(){describe(v,ax,site);}
            let site=match mode{
                "lake-map"=>return,
                "lake-walk"=>bank,
                "lake-deep"=>deep,
                "lake-wood"=>wood,
                "lake-ridge"=>ridge,
                _=>None,
            };
            let Some(site)=site else{println!("LAKE BLOCK missing_site ready={ready}");return};
            survey.walk=Some(Walk{site,map:ax,way:VecDeque::new(),last:ax.up,stall:0.,stay:0.,
                started:false,ended:false,legs:0});
        }
        let Some(walk)=survey.walk.as_mut()else{return};
        let input=match walk.drive(world,ready){
            Ok(input)=>input,
            Err(reason)=>{
                println!("LAKE BLOCK {reason} ready={ready}");
                survey.walk=None;
                RuntimeInput::default()
            }
        };
        if let Some((frame,_))=world.resource_mut::<NativeSessionPlay>().queued.as_mut(){
            frame.local=input;
        }
    });
}
