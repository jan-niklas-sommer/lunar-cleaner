//! Native pre-E288 yard. Find each robot a separate dry work area,
//! then ask the live scene to test both original imported hulls before buying.
use super::*;
use global_automation::RobotKind;
use global_extended_owner::ExtendedSessionOwner;

#[derive(Clone,Copy,Debug)]
pub(super) struct Yard {
    pub single:Option<RobotKind>,
    pub parking:bool,
    pub home:DVec3,
    pub village:DVec3,
    pub stand:DVec3,
    pub lead:DVec3,
    pub companion:DVec3,
    pub two_small:bool,
}

pub(super) fn offset(at:DVec3,x:f64,z:f64)->DVec3 {
    let o=at.normalize()*RADIUS;
    let Ok(f)=LocalFrame::from_radial(o,at.normalize()) else{return at};
    f.local_to_body(DVec3::new(x,0.,z)).normalize()
}

pub(super) fn home(world:&World)->Option<DVec3> {
    native_industry_runtime::home_direction(world).ok()
}

pub(super) fn industry(world:&World)->Option<&global_industry_state::IndustryState> {
    world.get_resource::<ExtendedSessionOwner>()?.industry()
}

pub(super) fn sites_ready(world:&World,h:DVec3)->bool {
    let v=world.resource::<WorldView>();
    [(0.,0.),(34.,0.),(-34.,0.),(0.,34.),(0.,-34.)].into_iter().any(|(x,z)|
        v.terrain.ground_position(offset(h,x,z)).is_some_and(|p|
            native_gas::NativeGasSites::clear_of_reserved(world,p,0.)))
}

fn plants(v:&WorldView,home:DVec3)->Vec<(DVec3,f64)> {
    let mut ids=BTreeSet::new();
    for x in -8..=8 {for z in -8..=8 {
        if let Some(id)=v.layout.cell_for(offset(home,x as f64*8.,z as f64*8.)){ids.insert(id);}
    }}
    let mut result=Vec::new();
    for cell in ids {
        for a in v.layout.vegetation_for_cell(&v.terrain,cell) {
            let margin=match a.kind {
                VegetationKind::Conifer|VegetationKind::Broadleaf|VegetationKind::Birch=>7.5,
                VegetationKind::Deadwood=>2.8,
                _=>1.5,
            };
            if arc(a.direction,home)<66. {result.push((a.direction,margin*a.scale_hint));}
        }
    }
    result
}


// Search bounds and loose rejection margins for this one capture pin.
// The game reads the actual imported hull and remains the only authority.
// A centre that passes here is just a place to try aiming.
#[derive(Clone,Copy,Debug)]
struct Site {
    center:DVec3,
    grade:f64,
}

#[derive(Default,Debug)]
struct Counts {
    tried:usize, outside:usize, village:usize, vegetation:usize,
    water:usize, gas:usize, relief:usize, clear:usize,
    centers:usize, corner_fail:usize, mid_fail:usize, rectangles:usize,
}

struct Ground<'a> {
    world:&'a World,
    view:&'a WorldView,
    home:DVec3,
    plants:Vec<(DVec3,f64)>,
    clearing:f64,
}

fn pose_at(ground:DVec3,x:f64,z:f64)->DVec3 {
    let dir=ground.normalize();
    let Ok(f)=LocalFrame::from_radial(ground,dir) else{return dir};
    f.local_to_body(DVec3::new(x,0.,z)).normalize()
}

impl Ground<'_> {
    // The local helpers use a slightly looser test than the actual native
    // scene, which will enforce the full live support and collision rules.
    fn open(&self,d:DVec3,margin:f64,c:&mut Counts)->Option<f64> {
        let distance=d.distance(self.home)*RADIUS;
        if distance+margin>48.01 {c.outside+=1;return None;}
        if distance<self.clearing+margin+0.29 {c.village+=1;return None;}
        if self.plants.iter().any(|(q,r)|d.distance_squared(*q)*(RADIUS*RADIUS)<(r+margin)*(r+margin)) {
            c.vegetation+=1;return None;
        }
        let sample=self.view.terrain.sample(d)?;
        if sample.water!=terrain::WaterKind::Dry {c.water+=1;return None;}
        let ground=sample.ground_position();
        if !native_gas::NativeGasSites::clear_of_reserved(self.world,ground,margin) {
            c.gas+=1;return None;
        }
        let frame=LocalFrame::from_radial(ground,d).ok()?;
        let mut relief=0.0_f64;
        for i in [0,2,4,6,1,3,5,7] {
            let a=std::f64::consts::TAU*f64::from(i)/8.;
            let q=frame.local_to_body(DVec3::new(margin*a.cos(),0.,margin*a.sin()));
            relief=relief.max(frame.body_to_local(self.view.terrain.ground_position(q)?).y.abs());
            if relief>0.109 {c.relief+=1;return None;}
        }
        Some(relief)
    }

    fn sites(&self,k:RobotKind,parking:bool)->Vec<Site> {
        let v=self.view;
        let large=k==RobotKind::Large;
        let width=industry(self.world).unwrap().robots().profile(k).breite_m;
        let edge=1.5*width;
        let margin=if large {2.79} else {0.91};
        let frost=self.world.resource::<NativeSessionPlay>().bridge.surface().unwrap();
        let stride=std::env::var("FILM_YARD_MM").ok().map_or(if large{0.16_f64}else{0.32_f64},|s|
            f64::from(s.parse::<u32>().ok().filter(|n|(40..=500).contains(n))
                .expect("FILM_YARD_MM outside 40..500"))*0.001);
        let mut c=Counts::default();
        let mut candidates=Vec::new();
        let mut best=None;
        let mut best_score=f64::INFINITY;
        let mut row=0;
        let mut distance=self.clearing+margin+0.29;
        let Some(anchor)=v.layout.villages().iter().find(|a|a.is_homebase) else{return Vec::new()};
        while distance<=48.01-margin {
            let n=(std::f64::consts::TAU*distance/stride).ceil() as usize;
            for i in 0..n {
                let phase=if row%2==0{0.}else{0.5};
                let angle=std::f64::consts::TAU*(i as f64+phase)/n as f64;
                let axis=walk::turn(anchor.access_heading,self.home,angle);
                let center=step_dir(self.home,axis,distance);
                c.tried+=1;
                let Some(mut worst)=self.open(center,margin,&mut c) else{continue};
                c.centers+=1;
                if worst<best_score {best_score=worst;best=Some(center);}
                if parking {
                    candidates.push(Site{center,grade:worst*70.});
                    continue;
                }
                let Some(ground)=v.terrain.ground_position(center) else{continue};
                let mut count=0;
                for (x,z) in [(1.,-1.),(-1.,1.),(-1.,-1.),(1.,1.),(-1.,0.),(1.,0.),(0.,-1.),(0.,1.)] {
                    let d=pose_at(ground,x*edge,z*edge);
                    let Some(grade)=self.open(d,margin,&mut c) else{break};
                    count+=1;
                    worst=worst.max(grade);
                }
                if count<4 {c.corner_fail+=1;continue;}
                if count<8 {c.mid_fail+=1;continue;}
                let mut snow=0usize;
                for x in -3..=3 {for z in -3..=3 {
                    let d=pose_at(ground,f64::from(x)*width*0.5,f64::from(z)*width*0.5);
                    if frost.frost_at(d).is_some_and(|f|f>0){snow+=1;}
                }}
                if snow==0 {c.clear+=1;continue;}
                c.rectangles+=1;
                candidates.push(Site{center,grade:worst*70.+(49-snow) as f64*0.3});
            }
            row+=1;
            distance+=stride;
        }
        println!("EARN SEARCH_BOUNDS seed={} kind={k:?} parking={parking} width={width:.3} step={stride:.3} plants={} clearing={:.3} primary={best:?} {c:?}",
            v.terrain.seed(),self.plants.len(),self.clearing);
        // Keep distinct areas and alternate offsets in each area. Offsets
        // within one footprint matter for seeded trees and genuine slopes.
        candidates.sort_by(|a,b|a.grade.total_cmp(&b.grade));
        let mut result:Vec<Site>=Vec::new();
        for gap in [2.4_f64,0.65,0.2] {
            for s in &candidates {
                if result.len()>=384 {break;}
                if result.iter().all(|q|q.center.distance(s.center)*RADIUS>gap){result.push(*s);}
            }
        }
        result
    }
}

impl Yard {
    pub(super) fn choices(world:&World,single:Option<RobotKind>,survey:bool,parking:bool,two_small:bool)->Vec<Self> {
        let Some(home)=home(world) else{return Vec::new()};
        let v=world.resource::<WorldView>();
        let Some(anchor)=v.layout.villages().iter().find(|a|a.is_homebase) else{return Vec::new()};
        let p=world.resource::<NativeSessionPlay>();
        if p.bridge.surface().is_none() || industry(world).is_none(){return Vec::new();}
        let initial=p.bridge.runtime().movement().direction();
        let field=Ground{world,view:v,home,plants:plants(v,home),clearing:anchor.clearing_radius_m};
        let large=if two_small || single==Some(RobotKind::Small){Vec::new()}else{field.sites(RobotKind::Large,parking)};
        let small=if single==Some(RobotKind::Large){Vec::new()}else{field.sites(RobotKind::Small,parking)};
        let mut candidates=Vec::new();
        let mut matches=0;
        let mut blocked=0;
        let mut test=|big:Site,little:Site,one:Option<RobotKind>| {
            let gap=arc(big.center,little.center);
            let minimum=if two_small{6.5}else{12.35};
            if one.is_none() && !(minimum..=32.).contains(&gap){return;}
            matches+=1;
            let center=if one.is_some(){big.center}else{big.center.lerp(little.center,0.38).normalize()};
            let inward=tangent(home,center);
            for (reach,angle) in [(12.,0.),(10.,0.35),(10.,-0.35),(13.,0.75),(13.,-0.75),(10.,1.5),(10.,-1.5),(12.,3.14)] {
                let stand=step_dir(center,walk::turn(inward,center,angle),reach);
                let d_lead=arc(stand,big.center);
                let d_small=arc(stand,little.center);
                if two_small {
                    if !(5.0..=22.3).contains(&d_lead) {continue;}
                } else if one!=Some(RobotKind::Small) && !(9.9..=18.0).contains(&d_lead) {continue;}
                if one!=Some(RobotKind::Large) && !(4.0..=22.3).contains(&d_small) {continue;}
                if v.support.walkable_ground(&v.terrain,stand).is_none(){blocked+=1;continue;}
                let score=big.grade+little.grade*0.55+0.08*arc(initial,stand)+0.23*arc(stand,home)
                    +0.08*gap+angle.abs()*0.1;
                candidates.push((score,Self{single:one,parking,home,village:home,stand,companion:little.center,lead:big.center,two_small}));
                break;
            }
        };
        if two_small {
            for (i,&a) in small.iter().enumerate() {for &b in &small[..i] {test(a,b,None);}}
        } else if single.is_none() {
            for &a in &large {for &b in &small {test(a,b,None);}}
        }
        if single.is_some() || (survey && !two_small && (large.is_empty() || small.is_empty())) {
            for (k,options) in [(RobotKind::Large,&large),(RobotKind::Small,&small)] {
                if single.is_some_and(|wanted|wanted!=k){continue;}
                for &site in options {test(site,site,Some(k));}
            }
        }
        println!("EARN SEARCH_STAND large={} small={} matches={matches} blocked={blocked} choices={}",large.len(),small.len(),candidates.len());
        candidates.sort_by(|a,b|a.0.total_cmp(&b.0));
        candidates.truncate(1024);
        candidates.into_iter().map(|(_,y)|y).collect()
    }
    pub(super) fn work(&self,lead:bool)->DVec3 {
        if lead {self.lead} else {self.companion}
    }

    pub(super) fn spawn(&self,world:&World,lead:bool,width:f64)->DVec3 {
        // The last waypoint is joined to the first by the surveyed closing
        // diagonal. Prefer its far end if the near end would hide the job
        // centre behind the robot when the player next aims at the snow.
        let q=self.work(lead);
        if self.parking {return q;}
        let edge=1.5*width;
        let ground=world.resource::<WorldView>().terrain.ground_position(q).unwrap_or(q*RADIUS);
        let first=pose_at(ground,edge,-edge);
        let last=pose_at(ground,-edge,edge);
        if arc(first,self.stand)<arc(last,self.stand) {last} else {first}
    }

    pub(super) fn survey(&self,world:&World,kind:RobotKind,lead:bool)->Option<bool> {
        let play=world.resource::<NativeSessionPlay>();
        let v=world.resource::<WorldView>();
        let frost=play.bridge.surface()?;
        let scene=native_robots::RobotScene::current(world,play,self.home)?;
        let center=v.terrain.ground_position(self.work(lead))?;
        if self.parking {
            let allowed=scene.purchase_access(&play.bridge,kind,center);
            println!("EARN PAD_CHECK kind={kind:?} actual_purchase_access={allowed} ground={center:?}");
            return Some(allowed);
        }
        let step=0.5*industry(world)?.robots().profile(kind).breite_m;
        let mut points=Vec::new();
        for z in -3i32..=3 {for j in 0..7 {
            let x=if z%2==0{j-3}else{3-j};
            let q=pose_at(center,f64::from(x)*step,f64::from(z)*step);
            let d=frost.cell_direction(frost.cell_at(q)?)?;
            let ground=v.terrain.ground_position(d)?;
            if !scene.purchase_access(&play.bridge,kind,ground){
                println!("EARN SITE_REJECT kind={kind:?} point={} phase=grid x={x} z={z} actor_m={:.4} home_m={:.4} ground={ground:?}",points.len(),arc(play.bridge.runtime().movement().direction(),d),arc(d,self.home));
                return Some(false);
            }
            points.push(d);
        }}
        // Include the diagonal return and the swept segments. No world
        // change, no fabricated robot identifier, route, permit or contact.
        for (i,&a) in points.iter().enumerate() {
            let b=points[(i+1)%points.len()];
            let steps=(arc(a,b)/0.25).ceil() as usize;
            for j in 1..steps {
                let d=a.lerp(b,j as f64/steps as f64).normalize();
                let ground=v.terrain.ground_position(d)?;
                if !scene.purchase_access(&play.bridge,kind,ground){
                    println!("EARN SITE_REJECT kind={kind:?} point={i} phase=segment at={j} of={steps} ground={ground:?}");
                    return Some(false);
                }
            }
        }
        Some(true)
    }
}
