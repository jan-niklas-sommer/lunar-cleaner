//! Optional camera operator for the actual public road network. Only writes
//! the normal queued movement and held-tool input. It never writes a road,
//! snow patch, time step, player transform, payment or renderer setting.
use super::*;

#[derive(Clone,Copy)]
struct Leg {
    road:layout::RoadSegment,
    reverse:bool,
}

impl Leg {
    fn start(self)->DVec3 {if self.reverse{self.road.end}else{self.road.start}}
    fn end(self)->DVec3 {if self.reverse{self.road.start}else{self.road.end}}
    fn node(self)->layout::NodeId {if self.reverse{self.road.from}else{self.road.to}}
    fn flipped(self)->Self {Self{reverse:!self.reverse,..self}}

    fn look_ahead(self,at:DVec3,lead:f64,radius:f64)->(DVec3,f64) {
        let start=self.start();
        let ahead=tangent(self.end(),start);
        let along=at.dot(ahead).atan2(at.dot(start))*radius;
        let s=(along+lead).clamp(0.,self.road.length_m)/radius;
        let goal=(start*s.cos()+ahead*s.sin()).normalize();
        (goal,self.road.length_m-along)
    }
}

fn next_road(v:&WorldView,old:Leg,visits:&BTreeMap<u64,u32>)->Leg {
    let incoming=-tangent(old.start(),old.end());
    let mut choice=None;
    let mut best=f64::NEG_INFINITY;
    for &road in v.layout.roads(){
        let reverse=if road.from==old.node(){false}else if road.to==old.node(){true}else{continue};
        let candidate=Leg{road,reverse};
        let heading=tangent(candidate.end(),candidate.start());
        let seen=visits.get(&road.id.0).copied().unwrap_or(0);
        let value=heading.dot(incoming)*2.+road.half_width_m*0.25
            -f64::from(seen)*9.-if road.id==old.road.id {15.} else {0.};
        if value>best {best=value;choice=Some(candidate);}
    }
    choice.unwrap_or_else(||old.flipped())
}

fn first_road(v:&WorldView,r:Read,home:DVec3)->Option<Leg> {
    let near=v.layout.road_near(r.at,250.)?;
    let road=*v.layout.road_by_id(near.road)?;
    let reverse=home.dot(road.start)<home.dot(road.end);
    Some(Leg{road,reverse})
}

// Keep clear of the active patch edge and of the four or fewer previously
// resolved close-up triangles. A real road crossing remains walkable with
// the tool released. Neither mesh nor query outcome can be overridden.
fn footprint(world:&World,q:DVec3,margin:f64)->Option<(u32,&'static str)> {
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let state=stream.state();
    let grid=state.grid();
    let id=grid.cell_for(q)?;
    let radius=stream.terrain().radius_m();
    let snow=world.get_resource::<GlobeSnow>()?;
    let row=snow.resident.get(&id)?;
    let n=row.request.spec.segments;
    if n<3 || n!=state.settings().near_segments || snow.staged.contains_key(&id){
        return Some((id.0,"stream"));
    }
    let corners=[
        grid.vertex_direction(id,0,0,n)?,
        grid.vertex_direction(id,n,0,n)?,
        grid.vertex_direction(id,n,n,n)?,
        grid.vertex_direction(id,0,n,n)?,
    ];
    let cell=2.*radius/(f64::from(grid.side())*f64::from(n));
    for i in 0..4 {
        let normal=corners[i].cross(corners[(i+1)%4]).try_normalize()?;
        if normal.dot(q).abs()*radius<margin+cell {
            return Some((id.0,"edge"));
        }
    }
    let columns=usize::from(n-2);
    for &index in &row.refined_original {
        // The original mesh builder starts with two triangles per interior
        // grid square, row-major. The outside strip is covered above.
        if index>=columns*columns*2 {continue;}
        let x=1+(index/2%columns) as u16;
        let y=1+(index/2/columns) as u16;
        let a=grid.vertex_direction(id,x,y,n)?;
        let b=grid.vertex_direction(id,x+1,y+1,n)?;
        let c=grid.vertex_direction(id,x+1,y,n)?;
        let d=grid.vertex_direction(id,x,y+1,n)?;
        let center=(a+b+c+d).normalize();
        let rad=[a,b,c,d].iter().map(|p|center.distance(*p)*radius).fold(0.,f64::max);
        if center.distance(q)*radius<rad+margin {return Some((id.0,"old"));}
    }
    Some((id.0,"ready"))
}

#[derive(Default)]
pub(super) struct Road {
    leg:Option<Leg>,
    visits:BTreeMap<u64,u32>,
    last:Option<DVec3>,
    distance:f64,
    elapsed:f64,
    jam:f64,
    turn:usize,
    escape:f64,
    report:f64,
    last_source:u64,
    range:f64,
    skip:f64,
    last_tool:Option<usize>,
    last_patch:Option<u32>,
    held:f64,
    misses:f64,
}

fn number(key:&str,default:f64)->f64 {
    std::env::var(key).ok().map_or(default,|v|v.parse::<f64>().ok()
        .filter(|n|n.is_finite() && (0.0..=5000.).contains(n)).expect("invalid FILM_ROAD distance"))
}

impl Road {
    pub(super) fn selected(mode:&str)->Option<Self> {
        match std::env::var("FILM_EARN_ROUTE").as_deref() {
            Err(_)|Ok("free")=>None,
            Ok("road") if mode=="earn"=>Some(Self{
                range:number("FILM_ROAD_HOME_M",55.),
                skip:number("FILM_ROAD_SKIP_M",0.),
                ..Self::default()
            }),
            _=>panic!("FILM_EARN_ROUTE accepts free or road for earn"),
        }
    }
    fn enter(&mut self,leg:Leg,clock:u64) {
        self.leg=Some(leg);
        let used=self.visits.entry(leg.road.id.0).or_default();
        *used+=1;
        println!("EARN ROAD_LEG clock={clock} id={} reverse={} length={:.3} used={} distance={:.3}",
            leg.road.id.0,leg.reverse,leg.road.length_m,*used,self.distance);
    }

    pub(super) fn tick(&mut self,world:&mut World,clock:u64,r:Read,dt:f64) {
        let p=world.resource::<NativeSessionPlay>();
        if !p.queued.as_ref().is_some_and(|(f,_)|!f.simulation_paused && !f.local.shop_open && f.local.shop.is_none()){
            if clock%60==0 {println!("EARN ROAD_WAIT clock={clock} frame={} sim={:.3}",r.frame,r.seconds);}
            self.last=None;
            return;
        }
        let v=world.resource::<WorldView>();
        let radius=v.terrain.radius_m();
        let Some(home)=v.layout.villages().iter().find(|h|h.is_homebase).map(|h|h.direction) else{return};
        if self.leg.is_none() {
            let Some(leg)=first_road(v,r,home) else {
                if clock%60==0 {println!("EARN ROAD_BLOCK clock={clock} reason=no_connected_road");}
                return;
            };
            println!("EARN ROAD_BEGIN clock={clock} home_m={:.3} skip_m={:.3} initial_m2={:.8} tool={}",
                self.range,self.skip,r.area,r.tool);
            self.enter(leg,clock);
        }
        self.elapsed+=dt;
        let progress=self.last.replace(r.at).map(|last|last.angle_between(r.at)*radius);
        let moved=progress.unwrap_or(0.);
        self.distance+=moved;
        if progress.is_some() && moved<0.24*dt {self.jam+=dt;} else {self.jam=0.;}
        self.escape=(self.escape-dt).max(0.);
        let mut leg=self.leg.unwrap();
        if self.jam>0.38 && self.escape<=0. {
            self.turn+=1;
            self.jam=0.;
            self.escape=0.68;
            if self.turn%6==0 {
                leg=leg.flipped();
                self.enter(leg,clock);
            }
            println!("EARN ROAD_AVOID clock={clock} attempt={} id={} at_m={:.3}",self.turn,leg.road.id.0,self.distance);
        }
        let (mut goal,left)=leg.look_ahead(r.at,3.8,radius);
        if left<0.8 || r.at.distance(leg.end())*radius<1.6 {
            leg=next_road(v,leg,&self.visits);
            self.enter(leg,clock);
            (goal,_)=leg.look_ahead(r.at,3.8,radius);
            self.escape=0.;
            self.turn=0;
        }
        let desired=tangent(goal,r.at);
        let mut lane=desired;
        if self.escape>0. {
            let offset=[-2.45,0.94,-0.94,1.66,-1.66,2.45][self.turn%6];
            lane=walk::turn(desired,r.at,offset);
        }
        let home_m=home.angle_between(r.at)*radius;
        let transit=self.distance<self.skip || home_m<self.range || self.escape>0.;
        let crouch=!transit && r.tool<=3;
        let sprint=transit || r.tool>=4;
        let settings=*p.bridge.runtime().settings();
        let speed=if crouch{settings.crouch_speed_m_s}else if sprint{settings.sprint_speed_m_s}else{settings.walk_speed_m_s};
        let gait=if transit {1.} else {match r.tool {4..=6=>0.76,7|8=>0.88,_=>1.}};
        let distance=dt.min(settings.max_dt_s)*speed*gait;
        let cam=p.bridge.runtime().camera();
        let scan=if !transit && r.tool==9 {0.72*(self.elapsed*2.9).sin()} else {0.};
        let yaw=yaw_to(r,walk::turn(lane,r.at,scan)).clamp(-3.1*dt,3.1*dt);
        let ahead=walk::turn(r.heading,r.at,yaw);
        let pitch=if transit {-0.21}else{match r.tool {
            0|1=>-1.25,2|3=>-1.10,4=>-1.18,5|6=>-1.01,7|8=>-0.64,
            _=>{
                let q=(r.at*radius+ahead*10.4).normalize();
                v.terrain.ground_position(q).map_or(-0.2,|p|{
                    (p-cam.origin_body).normalize().dot(r.at).clamp(-1.,1.).asin().clamp(-0.50,-0.10)
                })
            }
        }};
        let pitch_step=(pitch-r.pitch).clamp(-2.2*dt,2.2*dt);
        let movement=MovementInput{
            forward:(gait*lane.dot(ahead)).clamp(-1.,1.),
            right:(gait*lane.dot(ahead.cross(r.at))).clamp(-1.,1.),
            crouch,sprint,yaw_rad:yaw,pitch_rad:pitch_step,..default()
        };
        let direction=(ahead*(r.pitch+pitch_step).cos()+r.at*(r.pitch+pitch_step).sin()).normalize();
        let stable=r.grounded && p.bridge.runtime().movement().crouched()==crouch
            && moved>=dt*0.24 && (r.pitch-pitch).abs()<0.13 && ahead.dot(lane)>0.58;
        let mut reason=if transit {"walk"}else if !stable {"align"}else{"contact"};
        let mut patch=None;
        if !transit && stable
            && let Some(e)=p.bridge.economy()
            && let Some((pulse,_,_))=e.catalog_heat_terms(r.tool)
            && let Some(frost)=p.bridge.surface() {
            let reach=global_heat::standing_ground_reach(&e.tools()[r.tool].id,f64::from(pulse.reach_m),
                settings.eye(crouch),cam.origin_body,direction);
            // Forecast the held input only. The physical scene independently
            // checks all blockers and the exact ground ray at every substep.
            if let Some(hit)=global_heat::first_ground_contact(&v.terrain,frost,SNOW_M,
                cam.origin_body,direction,reach,None) {
                let margin=f64::from(pulse.radius_m)+distance+0.96;
                if let Some((id,status))=footprint(world,hit.direction,margin){
                    patch=Some(id);
                    reason=status;
                    if status=="ready" && r.tool>=7 {
                        let after=(r.at*radius+lane*distance).normalize();
                        let up=ahead-after*ahead.dot(after);
                        let ray=(up.normalize()*(r.pitch+pitch_step).cos()+after*(r.pitch+pitch_step).sin()).normalize();
                        let next=v.support.walkable_ground(&v.terrain,after).and_then(|foot|
                            global_heat::first_ground_contact(&v.terrain,frost,SNOW_M,
                                foot+after*settings.eye(crouch),ray,reach,None));
                        if next.is_none_or(|hit|footprint(world,hit.direction,margin)!=Some((id,"ready"))){
                            reason="exit";
                        }
                    }
                }
            }
        }
        let held=reason=="ready";
        if held {self.held+=dt;}
        if held && self.last_source==r.source {self.misses+=dt;} else if self.last_source!=r.source {self.misses=0.;}
        self.last_source=r.source;
        if self.elapsed>=self.report || self.last_tool!=Some(r.tool)
            || (held && self.last_patch!=patch) {
            println!("EARN ROAD clock={clock} sim={:.3} tool={} id={} home_m={home_m:.3} track_m={:.3} moved_m={moved:.4} patch={patch:?} gate={reason} held_s={:.3} since_receipt_s={:.3} area={:.8} funds={:.8}",
                r.seconds,r.tool,leg.road.id.0,self.distance,self.held,self.misses,r.area,r.balance);
            self.report=self.elapsed+4.;
            self.last_tool=Some(r.tool);
            if held {self.last_patch=patch;}
        }
        input(world,movement,held);
    }
}
