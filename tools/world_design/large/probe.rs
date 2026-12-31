//! Read-only selected Large world inventory. Compile against the current
//! production modules; no alternate layout/frost generator and no renderer.
#![allow(dead_code, unused_imports)]
extern crate self as bevy;
pub mod math { pub use bevy_math::DVec3; }
#[path = "../../../src/forest_planet/terrain.rs"] mod terrain;
#[path = "../../../src/forest_planet/layout.rs"] mod layout;
#[path = "../../../src/forest_planet/thaw.rs"] mod thaw;
#[path = "../../../src/forest_planet/planet_size.rs"] mod planet_size;

use layout::{ForestLayout, VillageAnchor};
use math::DVec3;
use planet_size::{PlanetSize, PlanetSizeProfiles};
use std::{path::Path, time::Instant};
use terrain::{ForestTerrain, WaterKind};

fn near(villages: &[VillageAnchor], q: DVec3, radius: f64) -> (u32, f64) {
    let v = villages.iter().max_by(|a, b| a.direction.dot(q).total_cmp(&b.direction.dot(q)))
        .expect("generated village layout");
    let angle = q.cross(v.direction).length().atan2(q.dot(v.direction));
    (v.id.0, angle * radius)
}

fn main() -> Result<(), String> {
    let root_arg = std::env::args().nth(1).ok_or("usage: probe <asset_root> [seed]")?;
    let root = Path::new(&root_arg);
    let seed = std::env::args().nth(2).map(|s| s.parse::<u64>()).transpose().map_err(|e| e.to_string())?.unwrap_or(42);
    let profiles = PlanetSizeProfiles::load(root)?;
    let profile = profiles.get(PlanetSize::Large);
    let terrain = profile.terrain(seed)?;
    let settings = profile.layout_settings();
    eprintln!("WORLD_LARGE_LAYOUT_START seed={seed} grid={} villages={}", settings.graph_face_side, settings.village_count);
    let timer = Instant::now();
    let layout = ForestLayout::new(&terrain, settings)?;
    eprintln!("WORLD_LARGE_LAYOUT_FINISH elapsed_s={:.3} villages={} roads={}",timer.elapsed().as_secs_f64(), layout.villages().len(),layout.roads().len());
    if !layout.matches_terrain(&terrain) || layout.villages().len() != settings.village_count as usize {
        return Err("nonmatching or incomplete actual layout".into());
    }
    let radius = profile.radius_m();
    println!("P\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.9}",seed,radius,profile.face_resolution(),settings.graph_face_side,layout.villages().len(),layout.roads().len(),layout.coarse_cell_count(),profile.area_m2());
    let villages = layout.villages();
    for v in villages {
        let t = terrain.sample(v.direction).ok_or("invalid actual village direction")?;
        let b = terrain.biome_mix(v.direction).ok_or("selected biome missing")?.dominant();
        let deg = layout.roads().iter().filter(|r| r.from == v.node || r.to == v.node).count();
        println!("V\t{}\t{}\t{:.17}\t{:.17}\t{:.17}\t{:.3}\t{:.6}\t{:?}\t{:?}\t{:.3}\t{:.3}\t{}",v.id.0,u8::from(v.is_homebase),v.direction.x,v.direction.y,v.direction.z,t.elevation_m,t.moisture,t.water,b,v.sampled_max_slope_deg,v.sampled_relief_m,deg);
    }
    // Candidate places are genuine path midpoints. Candidate natural sights
    // use only the immutable terrain sampler along short cross-path offsets;
    // never certify a new path or claim a building/prop is already placed.
    for r in layout.roads() {
        let q = (r.start + r.end).normalize();
        let t = terrain.sample(q).ok_or("invalid actual road midpoint")?;
        let b = terrain.biome_mix(q).ok_or("selected road biome missing")?.dominant();
        let (vid, vdist) = near(villages, q, radius);
        println!("R\t{}\t{}\t{}\t{:?}\t{:.6}\t{:.17}\t{:.17}\t{:.17}\t{:.3}\t{:.6}\t{:?}\t{:?}\t{}\t{:.3}\t{:.3}\t{:.3}",r.id.0,r.from.0,r.to.0,r.kind,r.length_m,q.x,q.y,q.z,t.elevation_m,t.moisture,t.water,b,vid,vdist,r.sampled_max_grade_deg,r.sampled_max_surface_slope_deg);
        let cross = r.start.cross(r.end).normalize();
        for offset in [-400.,-200.,-80.,80.,200.,400.] {
            let ang = offset / radius;
            let p = (q * ang.cos() + cross * ang.sin()).normalize();
            let Some(s) = terrain.sample(p) else { continue; };
            if s.water == WaterKind::Dry { continue; }
            println!("W\t{}\t{}\t{:.17}\t{:.17}\t{:.17}\t{:?}\t{:.3}\t{:.6}",r.id.0,offset,p.x,p.y,p.z,s.water,s.elevation_m,s.moisture);
        }
    }
    // Independent sparse witnesses of all seven selected habitat roles and
    // actual water classification across the full sphere, not a dense raster.
    let mut habitat = std::collections::BTreeMap::<String,usize>::new();
    let mut water = std::collections::BTreeMap::<String,usize>::new();
    for k in 0..4096 {
        let z = 1.0 - 2.0 * (f64::from(k)+0.5)/4096.;
        let a = f64::from(k)*2.399963229728653;
        let s = (1.-z*z).sqrt(); let q = DVec3::new(s*a.cos(),z,s*a.sin());
        let t=terrain.sample(q).ok_or("invalid sparse sphere witness")?;
        let b=terrain.biome_mix(q).ok_or("missing sparse biome witness")?.dominant();
        *habitat.entry(format!("{b:?}")).or_default() += 1;
        *water.entry(format!("{:?}",t.water)).or_default() += 1;
    }
    for (name,count) in habitat {println!("H\t{name}\t{count}");}
    for (name,count) in water {println!("S\t{name}\t{count}");}
    Ok(())
}
