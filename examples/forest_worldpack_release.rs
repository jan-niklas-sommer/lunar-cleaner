//! Offline release cooker. Never called by native startup.
#![allow(dead_code)]

#[path = "../src/forest_planet/global_gameplay_runtime.rs"]
mod global_gameplay_runtime;
#[path = "../src/forest_planet/global_heat.rs"]
mod global_heat;
#[path = "../src/forest_planet/global_movement.rs"]
mod global_movement;
#[path = "../src/forest_planet/global_save_adapter.rs"]
mod global_save_adapter;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/progression.rs"]
mod progression;
#[path = "../src/forest_planet/receipt_regions.rs"]
mod receipt_regions;
#[path = "../src/forest_planet/replica.rs"]
mod replica;
#[path = "../src/forest_planet/save.rs"]
mod save;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;

pub(crate) use global_save_adapter::planet_size;
#[path="../src/forest_planet/worldpack.rs"] mod worldpack;
#[cfg(not(feature="shipping"))]
fn run()->Result<(),String>{
    let args:Vec<_>=std::env::args().skip(1).collect();
    if args.len()<4{return Err("usage: forest_worldpack_release <assets-root> <size> <new-output-folder> start|all|<1..256 IDs>".into());}
    let root=std::path::Path::new(&args[0]);let out=std::path::Path::new(&args[2]);
    let size=planet_size::PlanetSize::from_key(&args[1]).ok_or("invalid curated size")?;
    let profile=planet_size::PlanetSizeProfiles::load(root)?.get(size).with_curated_layout();
    let t=profile.terrain(worldpack::ATLAS_SEED)?;
    use worldpack::release::CookRegion;
    let mode=match args[3].as_str(){
        "start" if args.len()==4=>CookRegion::Start,
        "all" if args.len()==4=>CookRegion::All,
        _=>CookRegion::Ids(args[3..].iter().map(|x|x.parse::<u32>().map(streaming::ChunkId).map_err(|e|e.to_string())).collect::<Result<Vec<_>,_>>()?)};
    let pin=worldpack::release::cook(&t,profile,out,mode,|t,l|Ok(global_save_adapter::global_save_profile(t,l,0.15)?.identity().layout.recipe_digest))?;
    let name=format!("{}-{}-{}.pin.toml",pin.os,pin.arch,pin.size);
    use std::io::Write;
    let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(out.join(&name)).map_err(|e|e.to_string())?;
    f.write_all(toml::to_string(&pin).map_err(|e|e.to_string())?.as_bytes()).map_err(|e|e.to_string())?;
    f.sync_all().map_err(|e|e.to_string())?;println!("cooked {} on {}/{}: {}",pin.size,pin.os,pin.arch,name);Ok(())
}
#[cfg(not(feature="shipping"))] fn main(){if let Err(e)=run(){eprintln!("{e}");std::process::exit(1);}}
#[cfg(feature="shipping")] fn main(){eprintln!("Offline cooker must be built without shipping");std::process::exit(2);}
