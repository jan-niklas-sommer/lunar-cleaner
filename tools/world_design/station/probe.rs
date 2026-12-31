//! Independent read-only source → actual production selected Homebase →
//! actual FoundationPlan → analytic contact/visible-part witness. This does
//! not instantiate Bevy GLB scenes, buy stations or prove native publication.
#![allow(dead_code,unused_imports)]
extern crate self as bevy;
pub mod math { pub use bevy_math::*; }
pub mod prelude { pub use bevy_math::*; }
#[path="../../../src/forest_planet/terrain.rs"] mod terrain;
#[path="../../../src/forest_planet/layout.rs"] mod layout;
#[path="../../../src/forest_planet/preview_world_placements.rs"] mod preview_world_placements;
#[path="../../../src/forest_planet/preview_world_support.rs"] mod preview_world_support;
use math::DVec3;
use terrain::{ForestTerrain,ForestTerrainSettings,SelectedPlanetRecipe,WaterKind};
use layout::{ForestLayout,ForestLayoutSettings,RoadId};
use preview_world_support::{BuildingFrame,NormalHomebasePlan,NormalStationWing,NormalHangarSide,NormalWorkshopSide,
    StationPhysicalGeometry,StationContactSolid,FoundationReference,StationFoundationPlan,FoundationPart,FoundationArt,WorldSupport};
use std::collections::{BTreeMap,BTreeSet};
struct Source{solid:Vec<StationContactSolid>,neutral:Vec<(String,DVec3,DVec3)>,reference:FoundationReference,pin:Option<(String,u64)>}
impl Source{fn new()->Self{Self{solid:Vec::new(),neutral:Vec::new(),reference:FoundationReference{markers:BTreeMap::new(),zones:BTreeMap::new(),ground_bounds:(DVec3::ZERO,DVec3::ZERO),lane_width_m:None,aircraft_height_m:None},pin:None}}}
fn n(x:&str)->f64{let v:f64=x.parse().unwrap();assert!(v.is_finite());v}
fn vec(x:&[&str])->DVec3{DVec3::new(n(x[0]),n(x[1]),n(x[2]))}
fn original_input(path:&str)->([Source;2],(DVec3,DVec3)){
    let input=std::fs::read_to_string(path).unwrap();let mut src=[Source::new(),Source::new()];let mut aircraft=None;let mut lines=input.lines();assert_eq!(lines.next(),Some("STATION_SOURCE_V1"));
    for line in lines{let c=line.split('\t').collect::<Vec<_>>();if c[0]=="AIRCRAFT"{assert_eq!(c.len(),8);aircraft=Some((vec(&c[1..4]),vec(&c[4..7])));continue;}
        let d=&mut src[match c[1]{"Workshop"=>0,"Hangar"=>1,_=>panic!("unknown station source wing")}];match c[0]{
            "MARKER"=>{assert_eq!(c.len(),6);assert!(d.reference.markers.insert(c[2].into(),vec(&c[3..6])).is_none());},
            "SOLID"=>{assert_eq!(c.len(),13);d.solid.push(StationContactSolid::from_verified_reference(c[2],vec(&c[3..6]),vec(&c[6..9]),[n(c[9]),n(c[10])],[n(c[11]),n(c[12])]).unwrap());},
            "NEUTRAL"=>{assert_eq!(c.len(),9);d.neutral.push((c[2].into(),vec(&c[3..6]),vec(&c[6..9])));},
            "ZONE"=>{assert_eq!(c.len(),9);assert!(d.reference.zones.insert(c[2].into(),(vec(&c[3..6]),vec(&c[6..9]))).is_none());},
            "GROUND"=>d.reference.ground_bounds=(vec(&c[2..5]),vec(&c[5..8])),
            "DETAIL"=>{let v=(c[3]!="-").then(||n(c[3]));match c[2]{"lane_width_m"=>d.reference.lane_width_m=v,"aircraft_height_m"=>d.reference.aircraft_height_m=v,_=>panic!("unknown original detail")}},
            "PIN"=>{assert!(d.pin.replace((c[2].into(),u64::from_str_radix(c[3].trim_start_matches("0x"),16).unwrap())).is_none());},
            x=>panic!("unknown measured source row {x}")
        }}(src,aircraft.unwrap())
}
fn ground(t:&ForestTerrain,f:BuildingFrame,x:f64,z:f64)->(f64,f64){let q=f.to_body(DVec3::new(x,0.,z)).normalize();let s=t.sample(q).expect("actual earth");assert_eq!(s.water,WaterKind::Dry);(f.to_local(s.ground_position()).y,s.slope_radians().to_degrees())}
#[derive(Clone,Copy,Debug)]
struct Shape{x0:f64,x1:f64,z0:f64,z1:f64,bot:[f64;2],top:[f64;2],art:FoundationArt}
impl Shape{fn from_part(p:&FoundationPart)->Self{let v=p.vertices();assert!(v.iter().all(|v|v.is_finite()));Self{x0:v[0].x,x1:v[1].x,z0:v[0].z,z1:v[4].z,bot:[v[0].y,v[4].y],top:[v[2].y,v[6].y],art:p.art}}
 fn at(self,z:f64,values:[f64;2])->f64{let q=((z-self.z0)/(self.z1-self.z0)).clamp(0.,1.);values[0]+q*(values[1]-values[0])}
 fn inside(self,x:f64,z:f64)->bool{x>=self.x0-1e-8&&x<=self.x1+1e-8&&z>=self.z0-1e-8&&z<=self.z1+1e-8}
}
fn verify_part_mesh(p:&FoundationPart)->Shape{
    let v=p.vertices();let s=Shape::from_part(p);assert!(s.x1>s.x0&&s.z1>s.z0&&s.top[0]>s.bot[0]&&s.top[1]>s.bot[1]);
    let mut edges=BTreeMap::<(u32,u32),(u32,i32)>::new();let center=v.iter().copied().sum::<DVec3>()/8.;let mut vol=0.;
    for [a,b,c] in FoundationPart::TRIANGLES{let tri=[v[a as usize],v[b as usize],v[c as usize]];let [aa,bb,cc]=tri.map(|x|x-center);
        assert!((bb-aa).cross(cc-aa).length_squared()>1e-14,"degenerate generated visual face");vol+=aa.dot(bb.cross(cc))/6.;
        for (u,w) in [(a,b),(b,c),(c,a)]{let e=edges.entry((u.min(w),u.max(w))).or_default();e.0+=1;e.1+=if u<w{1}else{-1};}
    }assert!(edges.values().all(|e|*e==(2,0)));
    let expected=(s.x1-s.x0)*(s.z1-s.z0)*((s.top[0]-s.bot[0]+s.top[1]-s.bot[1])*0.5);assert!(vol>0.&&(vol-expected).abs()<1e-8*expected.max(1.),"wrong generated outward visible/contact volume {vol} {expected}");s
}
fn prove_wing(t:&ForestTerrain,plan:&NormalHomebasePlan,source:Source,wing:NormalStationWing,air:(DVec3,DVec3),support:&mut WorldSupport,layout:&ForestLayout){
    let (path,fnv)=source.pin.unwrap();let path_static=match wing{NormalStationWing::Workshop=>"forest/claude/infrastructure/workshop/workshop_right_lod0.glb",NormalStationWing::Hangar=>"forest/claude/infrastructure/hangar/hangar_left.glb"};assert_eq!(path,path_static);
    let g=StationPhysicalGeometry::from_verified_original(wing,path_static,fnv,source.solid,source.neutral).unwrap();
    let f=plan.base().frame;let foundation=g.prepare_adaptive_foundation(t,plan,&source.reference).unwrap();assert!(foundation.matches(plan,&g));
    let replay=g.prepare_adaptive_foundation(t,plan,&source.reference).unwrap();assert_eq!(foundation,replay);let witness=foundation.witness_bytes();assert_eq!(witness,replay.witness_bytes());
    let adapted=g.clone().with_adaptive_foundation(plan,foundation.clone()).unwrap();assert!(adapted.adaptive_foundation().is_some());
    let shapes=foundation.parts.iter().map(verify_part_mesh).collect::<Vec<_>>();let mut samples=0;let mut max_ground_penetration=f64::NEG_INFINITY;let mut max_bottom_gap=f64::NEG_INFINITY;let mut max_slope:f64=0.;let mut max_toe_gap:f64=0.;let mut floor_samples=0;
    for s in &shapes{
        let nx=((s.x1-s.x0)/0.25).ceil().max(1.) as usize;let nz=((s.z1-s.z0)/0.25).ceil().max(1.) as usize;
        let grounded=s.art!=FoundationArt::GroundRamp||wing==NormalStationWing::Hangar;
        let walkable=matches!(s.art,FoundationArt::GroundRamp|FoundationArt::GroundPlatform);
        for i in 0..=nx{for j in 0..=nz{let x=s.x0+(s.x1-s.x0)*i as f64/nx as f64;let z=s.z0+(s.z1-s.z0)*j as f64/nz as f64;let(y,slope)=ground(t,f,x,z);samples+=1;max_slope=max_slope.max(slope);
            let allowed=if wing==NormalStationWing::Hangar&&s.art==FoundationArt::GroundRamp{12.}else{14.};assert!(slope<=allowed+1e-7,"actual finer ground grade {slope} > {allowed}");
            if grounded{let gap=s.at(z,s.bot)-y;max_bottom_gap=max_bottom_gap.max(gap);assert!(gap<=0.002,"floating grounded foundation part {s:?} gap={gap}");}
            if walkable{let pen=y-s.at(z,s.top);max_ground_penetration=max_ground_penetration.max(pen);assert!(pen<=0.04+1e-6,"actual finer earth penetrates generated walkway {s:?} {pen}");}
            if walkable&&i>0&&i<nx&&j>0&&j<nz{let p=f.to_body(DVec3::new(x,s.at(z,s.top),z));let q=p.normalize();let answer=adapted.floor_below(f,q,p.length()+0.02,0.2).expect("missing generated physical walkway support");assert!((answer-p.length()).abs()<0.002,"visible/contact support mismatch");floor_samples+=1;}
            if s.art==FoundationArt::GroundRamp&&j==nz{let gap=(s.top[1]-y).abs();max_toe_gap=max_toe_gap.max(gap);assert!(gap<=0.12+0.002,"actual fine toe alignment differs {gap}");}
        }}
        if s.art==FoundationArt::GroundRamp{let longitudinal=((s.top[1]-s.top[0])/(s.z1-s.z0)).abs();let limit=if wing==NormalStationWing::Workshop{0.19435420683629084}else{12_f64.to_radians().tan()};assert!(longitudinal<=limit+1e-8,"generated longitudinal grade exceeds exact gate");}
    }
    let ramps=shapes.iter().filter(|s|s.art==FoundationArt::GroundRamp).collect::<Vec<_>>();let mut seams=0;let mut seam_max:f64=0.;
    for a in &ramps{for b in &ramps{if (a.x1-b.x0).abs()<1e-8&&(a.z0-b.z0).abs()<1e-8&&(a.z1-b.z1).abs()<1e-8{seams+=1;let step=(a.top[0]-b.top[0]).abs().max((a.top[1]-b.top[1]).abs());seam_max=seam_max.max(step);assert!(step<=0.06+1e-8,"transverse panel seam larger than physical step gate");}}}
    for (name,p) in &source.reference.markers{if name.starts_with("Post_Foot_"){
        let marker=foundation.adjusted_markers[name];assert!((marker.x-p.x).abs()<1e-9&&(marker.z-p.z).abs()<1e-9);
        let pad=shapes.iter().find(|s|s.art==FoundationArt::StoneFoot&&s.inside(p.x,p.z)).expect("missing grounded original post footing");assert!((marker.y-pad.at(p.z,pad.top)).abs()<1e-7&&marker.y>=p.y+foundation.lift_m,"original post fails actual structural join");
    }else if name=="Ramp_Toe"||name.starts_with("Berth_")||name.starts_with("Exit_"){
        let m=foundation.adjusted_markers[name];let pt=f.to_body(m);let q=pt.normalize();
        let answer=adapted.floor_below(f,q,pt.length()+0.012,0.04);
        if let Some(y)=answer{assert!((y-pt.length()).abs()<0.003,"adjusted source marker has no actual contact {name} diff={}",y-pt.length());}
        else if name=="Ramp_Toe"{
            // Exact closed panel endpoint can round just outside the
            // ray/rectangle comparison. The actual toe still has to meet
            // real earth and have continuous true contact immediately inside.
            let panel=shapes.iter().find(|s|s.art==FoundationArt::GroundRamp&&s.inside(m.x,m.z)&&(s.at(m.z,s.top)-m.y).abs()<1e-8).expect("source toe not on exact visible ramp endpoint");
            let z=m.z-0.001;let inside=f.to_body(DVec3::new(m.x,panel.at(z,panel.top),z));let y=adapted.floor_below(f,inside.normalize(),inside.length()+0.02,0.04).expect("actual contact absent just inside ramp toe");assert!((y-inside.length()).abs()<0.002);
            let earth=ground(t,f,m.x,m.z).0;assert!((earth-m.y).abs()<=0.12+0.002,"toe edge cannot transition to actual earth");
            println!("EXACT_TOE_BOUNDARY_QUERY_NONE actual marker={m:?} 1mm_inward_contact=true actual_earth_step={:.6}",(earth-m.y).abs());
        }else{panic!("adjusted original {name} lacks real contact at {m:?}");}
    }}
    if wing==NormalStationWing::Hangar{let(alo,ahi)=air;let p=foundation.adjusted_markers["Berth_Aircraft"];let(blo,bhi)=source.reference.zones["Bay_Aircraft_Berth"];let ceiling=bhi.y+foundation.lift_m;let margin=ceiling-(p.y+ahi.y);assert!(margin>=0.10,"original actual aircraft roof envelope fails");assert!(p.x+alo.x>=blo.x&&p.x+ahi.x<=bhi.x&&p.z+alo.z>=blo.z&&p.z+ahi.z<=bhi.z,"actual aircraft original envelope exceeds exact berth zone");println!("ACTUAL_AIRCRAFT_ROOF_CLEARANCE {margin:.6}m body={alo:?}..{ahi:?}");}
    // Real selected support admission, no native/paid authority here.
    support.prepare_normal_station_support(t,layout,plan,adapted).unwrap().publish();assert!(support.normal_station_support_matches_with_foundation(plan,wing,path_static,fnv,Some(&witness)));let mut foreign=witness.clone();foreign[0]^=1;assert!(!support.normal_station_support_matches_with_foundation(plan,wing,path_static,fnv,Some(&foreign)));
    // Genuine movement/support from existing dry earth onto each real
    // external approach centerline. Stop outside original closed door: this
    // offline test does not claim authorization to drive through it.
    let mut approach_steps=0;let mut approach_max_step:f64=0.;
    let mut lanes=Vec::<(f64,f64,f64)>::new();
    if wing==NormalStationWing::Workshop{
        let toe=source.reference.markers["Ramp_Toe"];lanes.push((toe.x,7.40,toe.z+0.35));
    }else{for key in ["Aircraft","RobotLeft","RobotRight"]{let p=source.reference.markers[&format!("Exit_{key}")];let(_,hi)=source.reference.zones[&format!("Bay_{key}_Corridor")];lanes.push((p.x,6.85,hi.z+0.35));}}
    for (x,z0,z1) in lanes{let count=((z1-z0)/0.12).ceil() as usize;let mut last:Option<DVec3>=None;
        for i in 0..=count{let z=z1-(z1-z0)*i as f64/count as f64;let dir=f.to_body(DVec3::new(x,0.,z)).normalize();let foot=if let Some(prev)=last{
                let rad=support.support_radius_for_foot(t,dir,prev.length(),0.23).unwrap_or_else(||panic!("actual step support missing wing={wing:?} x={x} z={z}"));dir*rad
            }else{support.walkable_ground(t,dir).expect("missing initial real dry approach earth")};
            if let Some(prev)=last{let step=(foot.length()-prev.length()).abs();approach_max_step=approach_max_step.max(step);assert!(step<=0.23+1e-8,"actual approach step exceeds foot limit");assert!(!support.movement_blocked(prev,foot,1.74,0.23),"actual selected approach blocks intended walk wing={wing:?} x={x} z={z}");}
            last=Some(foot);approach_steps+=1;
        }
    }
    println!("ACTUAL_EXTERNAL_WALK_PASS wing={wing:?} steps={approach_steps} max_radial_step_m={approach_max_step:.6}");
    println!("ADAPTIVE_SOURCE_CONTACT_PASS wing={wing:?} parts={} lift={:.12} terrain_samples={samples} floor_samples={floor_samples} seams={seams} max_seam_m={seam_max:.6} max_slope_deg={max_slope:.6} max_earth_penetration_m={max_ground_penetration:.6} max_bottom_gap_m={max_bottom_gap:.6} max_toe_gap_m={max_toe_gap:.6} witness_bytes={}",shapes.len(),foundation.lift_m,witness.len());
}
fn main(){
    let source=std::env::args().nth(1).expect("independent verify_sources.py measured TSV");let ([w,h],air)=original_input(&source);
    let settings=ForestLayoutSettings::default();let recipe=SelectedPlanetRecipe{size_id:1,version:2,face_resolution:262144,graph_face_side:settings.graph_face_side,village_count:settings.village_count,additional_links:settings.additional_links,vegetation_subdivisions:settings.vegetation_subdivisions,biome_version:terrain::biome::BIOME_RECIPE_VERSION};
    let t=ForestTerrain::with_selected_recipe(42,2000.,ForestTerrainSettings::default(),recipe).unwrap();let mut layout=ForestLayout::new(&t,settings).unwrap();let home=*layout.villages().iter().find(|v|v.is_homebase).unwrap();let endpoint=layout.roads().iter().find_map(|r|if r.from==home.node{Some(r.end)}else if r.to==home.node{Some(r.start)}else{None}).unwrap();let heading=(endpoint-home.direction*endpoint.dot(home.direction)).normalize();let angle=10./t.radius_m();let start=(home.direction*angle.cos()+heading*angle.sin()).normalize();
    let plan=NormalHomebasePlan::place_and_reserve(&mut layout,&t,start).unwrap();assert!(plan.matches_spawn(&t,&layout,start));assert_eq!(plan.access_road(),RoadId(78108275263297));assert_eq!(plan.reserved_vegetation().len(),39);assert_eq!(plan.access_ground().len(),15);assert_eq!(plan.yard().workshop(),NormalWorkshopSide::Right);assert_eq!(plan.yard().hangar(),NormalHangarSide::Left);println!("ACTUAL_SELECTED_MEDIUM_V2_BASE {:?}",plan.base().frame);
    let mut support=WorldSupport::default();support.install_normal_homebase(&t,&layout,&plan).unwrap();prove_wing(&t,&plan,w,NormalStationWing::Workshop,air,&mut support,&layout);prove_wing(&t,&plan,h,NormalStationWing::Hangar,air,&mut support,&layout);
    println!("STATION_CPU_PASS independently verified actual source + exact selected actual site + generated physical contact. Native GLB/render/paid/vehicle movement gates still open.");
}
