//! Full selected V2 globe placement and support witness (one actual layout per size).
//! Build directly with the matching cached Rust dependencies to avoid another Cargo build.
#![allow(dead_code, unused_imports)]
extern crate self as bevy;
pub mod math { pub use bevy_math::{DVec2,DVec3,Vec2,Vec3}; }
pub mod prelude { pub use bevy_math::{Vec2,Vec3}; }
#[path = "../../../src/forest_planet/terrain.rs"] mod terrain;
#[path = "../../../src/forest_planet/layout.rs"] mod layout;
#[path = "../../../src/forest_planet/thaw.rs"] mod thaw;
#[path = "../../../src/forest_planet/planet_size.rs"] mod planet_size;
#[path = "../../../src/forest_planet/preview_world_placements.rs"] mod preview_world_placements;
#[path = "../../../src/forest_planet/preview_world_support.rs"] mod preview_world_support;
#[path = "../../../src/forest_planet/world_design.rs"] mod world_design;
// The production detail planner requires only the renderer's plain body-pose
// DTO and path formatter; the actual CPU function is imported below. These
// unchanged field declarations/formatter are isolated here solely to avoid
// pulling the entire ECS/GPU renderer into this read-only CPU witness.
mod global_decor_stream { #[derive(Clone,Copy)] pub enum DecorLod { Lod0,Lod1,Lod2 } }
mod global_decor_render {
    use super::{global_decor_stream::DecorLod,math::{DVec3,Vec3}};
    #[derive(Clone,Copy,Debug)]
    pub struct DecorBodyPose {pub origin:DVec3,pub x:DVec3,pub y:DVec3,pub z:DVec3,pub scale:Vec3}
    pub fn building_paths(model:&str,lod:DecorLod)->(String,String){let n=match lod{DecorLod::Lod0=>0,DecorLod::Lod1=>1,DecorLod::Lod2=>2};(format!("forest/claude/{model}_lod{n}.glb"),format!("forest/claude/{model}_frost_lod{n}.glb"))}
}
#[path = "../../../src/forest_planet/world_design/village_decor.rs"] mod village_decor;
use layout::ForestLayout;
use planet_size::{PlanetSize,PlanetSizeProfiles};
use preview_world_placements::{place_village,place_village_v2,VILLAGE_LAYOUT_V2_VERSION};
use preview_world_support::WorldSupport;
use terrain::{ForestTerrain,WaterKind};
use std::{collections::{BTreeMap,BTreeSet},path::Path,time::{Duration,Instant}};
use std::io::Write;

fn main()->Result<(),String>{
    let root_arg=std::env::args().nth(1).ok_or("usage: probe_v2 <asset_root>")?;
    let profiles=PlanetSizeProfiles::load(Path::new(&root_arg))?;
    let deadline=Instant::now()+Duration::from_secs(360);
    let mut grand_sites=0;let mut grand_entry_fail=0;let mut grand_support_fail=0;let mut grand_atlas_fail=0;
    for size in PlanetSize::ALL {
        let t_start=Instant::now();let profile=profiles.get(size).with_curated_layout();
        let terrain=profile.terrain(42)?;let recipe=terrain.selected_planet_recipe().ok_or("no selected recipe")?;
        assert_eq!(profile.version(),2);assert_eq!(recipe.version(),2);
        eprintln!("V2_GENERATE_START {}",size.key());
        let layout=ForestLayout::new(&terrain,profile.layout_settings())?;
        assert!(layout.matches_terrain(&terrain));assert_eq!(layout.villages().len(),usize::from(profile.layout_settings().village_count));
        let gen_s=t_start.elapsed().as_secs_f64();
        let villages=layout.villages();
        println!("P	{}	{}	{}	{}	{}	{}	{gen_s:.3}",size.key(),recipe.version(),profile.radius_m(),profile.face_resolution(),villages.len(),layout.roads().len());
        match world_design::bind_embedded(layout.selected_planet_recipe(),layout.seed(),layout.radius_m(),layout.terrain_settings(),villages) {
            Ok(Some(a)) => {
                assert_eq!(a.villages().len(),villages.len());assert!(villages.iter().all(|v|a.village(v.id).is_some_and(|x|x.direction==v.direction&&x.is_generated_home==v.is_homebase)));
                println!("ATLAS	{}	PASS	{}	{}	{}",size.key(),a.title(),a.villages().len(),a.landmarks().len());
            },
            bad=>{grand_atlas_fail+=1;println!("ATLAS	{}	FAIL	{bad:?}",size.key());}
        }
        let mut ids=BTreeSet::new();let mut detail_ids=BTreeSet::new();let mut counts=BTreeMap::<usize,usize>::new();let mut omitted=BTreeMap::<String,usize>::new();
        let (mut homes,mut services,mut plazas,mut anchors,mut details,mut support_fail,mut entry_fail,mut stable,mut detail_fail)=(0,0,0,0,0,0,0,0,0);
        let mut max_step:f64=0.;let mut max_build_ms:f64=0.;
        for (index,anchor) in villages.iter().enumerate(){
            if Instant::now()>deadline{return Err(format!("bounded CPU deadline before {} village index {index}",size.key()));}
            let start=Instant::now();let v=place_village_v2(&layout,&terrain,anchor.id)?;let ms=start.elapsed().as_secs_f64()*1000.;max_build_ms=max_build_ms.max(ms);
            assert_eq!(v.version,VILLAGE_LAYOUT_V2_VERSION);assert_eq!(v.buildings.seed,42);assert_eq!(v.buildings.village,anchor.id);
            let building_count=v.buildings.buildings.len();assert_eq!(building_count,v.buildings.homes+usize::from(v.buildings.outbuilding));
            *counts.entry(v.buildings.homes).or_default()+=1;homes+=v.buildings.homes;services+=usize::from(v.buildings.outbuilding);plazas+=usize::from(v.plaza.is_some());anchors+=v.decor_anchors.len();
            let mut role_slots=BTreeSet::new();
            for a in &v.decor_anchors{assert!(role_slots.insert(a.slot));assert!(a.slot<9&&a.direction.is_normalized()&&a.heading.is_normalized()&&a.heading.dot(a.direction).abs()<1e-8);assert_eq!(terrain.sample(a.direction).ok_or("anchor earth")?.water,WaterKind::Dry);assert!(a.ground_position.distance(terrain.ground_position(a.direction).ok_or("anchor ground")?)<1e-7);}
            if let Some(p)=&v.plaza{assert!(role_slots.contains(&0));assert_eq!(terrain.sample(p.center_direction).ok_or("plaza earth")?.water,WaterKind::Dry);assert!(layout.road_proximity(p.road,*p.road_approach.last().ok_or("plaza entry")?).is_some_and(|r|r.centerline_distance_m<=r.half_width_m+0.02));}
            else{assert!(role_slots.is_empty());}
            for slot in 0..9{if !role_slots.contains(&slot){*omitted.entry(format!("planner_missing_slot_{slot}")).or_default()+=1;}}
            let mut admitted=0;let mut model_omissions=0;
            match village_decor::plan_village_details(&layout,&terrain,&v){
                Ok(d)=>{
                    assert_eq!(d.village,anchor.id);assert_eq!(d.seed,42);assert_eq!(d.placements.len()+d.omitted.len(),v.decor_anchors.len());
                    admitted=d.placements.len();model_omissions=d.omitted.len();details+=admitted;
                    for p in &d.placements{assert!(p.id.slot>=128&&p.id.seed==42&&p.id.village==anchor.id);for part in &p.parts{assert!(detail_ids.insert(part.id));}}
                    for (slot,reason) in d.omitted{*omitted.entry(format!("model_{slot}_{reason:?}")).or_default()+=1;println!("O	{}	{}	{}	{reason:?}",size.key(),anchor.id.0,slot);}
                },
                Err(e)=>{detail_fail+=1;println!("DFAIL	{}	{}	{e}",size.key(),anchor.id.0);}
            }
            // V2 dispatch and exact full-structure repeat on representative
            // home/center/last per size; all actual slot/ID invariants checked below.
            let repeat=index==0||index==villages.len()/2||index+1==villages.len();
            if repeat{assert_eq!(v,place_village_v2(&layout,&terrain,anchor.id)?);assert_eq!(v.buildings,place_village(&layout,&terrain,anchor.id)?);stable+=1;}
            for b in &v.buildings.buildings{
                assert!(b.id.seed==42&&b.id.village==anchor.id&&ids.insert(b.id));assert!((32..38).contains(&b.id.slot)||(48..50).contains(&b.id.slot));
                assert!(b.direction.is_normalized()&&b.front_heading.is_normalized()&&b.direction.dot(b.front_heading).abs()<1e-8);
                assert!(b.ground_position.distance(terrain.ground_position(b.direction).ok_or("building ground")?)<1e-7);
                let road=layout.road_proximity(b.road,*b.entry_directions.last().ok_or("entry terminus")?).ok_or("actual road missing")?;
                assert!(road.centerline_distance_m<=road.half_width_m+0.02);
            }
            let mut world=WorldSupport::default();let mut village_entry_fail=0;let mut village_max:f64=0.;let mut loaded=0;
            match world.load_for_layout(&terrain,&layout,&v.buildings){
                Err(e)=>{support_fail+=1;println!("SFAIL	{}	{}	{e}",size.key(),anchor.id.0);},
                Ok(())=>{
                    loaded=world.buildings().count();assert_eq!(loaded,building_count);
                    for b in world.buildings(){
                        assert!((b.frame.right.cross(b.frame.up)-b.frame.back).length()<1e-10);
                        assert!(b.door_openings().count()>0);let mut failed=String::new();let mut peak:f64=0.;let mut prev:Option<f64>=None;
                        'route: for pair in b.route.windows(2){
                            let n=(pair[0].distance(pair[1])*profile.radius_m()/0.05).ceil().max(1.) as usize;
                            for i in 0..=n{
                                let d=pair[0].lerp(pair[1],i as f64/n as f64).normalize();
                                let Some(foot)=world.walkable_ground(&terrain,d)else{failed=format!("blocked:{:?}",b.frame.to_local(d*terrain.ground_radius_m(d).unwrap()));break 'route;};
                                if let Some(old)=prev{let step=(foot.length()-old).abs();peak=peak.max(step);if step>0.25+1e-8{failed=format!("step:{step:.6}:{:?}",b.frame.to_local(foot));break 'route;}}
                                prev=Some(foot.length());
                            }
                        }
                        if !failed.is_empty(){entry_fail+=1;village_entry_fail+=1;}
                        village_max=village_max.max(peak);max_step=max_step.max(peak);
                        println!("B	{}	{}	{}	{}	{}	{}	{peak:.6}	{}",size.key(),anchor.id.0,b.id.slot,b.model,b.route.len(),b.approach.len(),if failed.is_empty(){"PASS".into()}else{failed});
                    }
                    assert!(world.unload(anchor.id));assert_eq!(world.buildings().count(),0);
                }
            }
            println!("V	{}	{}	{}	{:?}	{}	{}	{}	{}	{}	{}	{}	{}	{}	{village_max:.6}	{}	{ms:.3}",size.key(),anchor.id.0,u8::from(anchor.is_homebase),v.archetype,v.buildings.homes,building_count,u8::from(v.buildings.outbuilding),u8::from(v.plaza.is_some()),v.decor_anchors.len(),admitted,model_omissions,loaded,village_entry_fail,u8::from(repeat));
            if index%10==0||index+1==villages.len(){eprintln!("V2_PROGRESS {} {}/{} elapsed_s={:.2}",size.key(),index+1,villages.len(),t_start.elapsed().as_secs_f64());std::io::stdout().flush().map_err(|e|e.to_string())?;}
        }
        grand_sites+=villages.len();grand_entry_fail+=entry_fail;grand_support_fail+=support_fail;
        println!("SUM	{}	sites={} homes={} buildings={} services={} plazas={} anchors={} detail_placements={} detail_parts={} support_fail={} entry_fail={} detail_fail={} repeat_exact={} max_step={max_step:.6} max_build_ms={max_build_ms:.3} elapsed_s={:.3} homes_distribution={counts:?} omitted={omitted:?}",size.key(),villages.len(),homes,ids.len(),services,plazas,anchors,details,detail_ids.len(),support_fail,entry_fail,detail_fail,stable,t_start.elapsed().as_secs_f64());
    }
    println!("FULL_V2_END sites={grand_sites} support_fail={grand_support_fail} entry_fail={grand_entry_fail} atlas_fail={grand_atlas_fail}");
    Ok(())
}
