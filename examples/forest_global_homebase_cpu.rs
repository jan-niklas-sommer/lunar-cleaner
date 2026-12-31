#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
use bevy::math::DVec3;
use preview_world_support::{GlobalHomebase, NormalHomebasePlan, WorldSupport};
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
#[path = "../src/forest_planet/planet_size.rs"]
mod planet_size;

// Same real frozen source and 10 m road heading as native_product::world_source.
fn normal_start(size:Option<planet_size::PlanetSize>,planning_only:bool) -> Result<(),String> {
    let profile=planet_size::PlanetSizeProfiles::from_toml(include_str!("../assets/balancing.toml"))?;
    let (t,settings)=if let Some(size)=size {
        let p=profile.get(size);(p.terrain(42)?,p.layout_settings())
    }else{(terrain::ForestTerrain::new(42,2000.)?,layout::ForestLayoutSettings::default())};
    let clock=std::time::Instant::now();
    let mut l=layout::ForestLayout::new(&t,settings)?;
    let v=l.villages().iter().find(|v|v.is_homebase).ok_or("missing home")?;
    let endpoint=l.roads().iter().find_map(|r|if r.from==v.node {Some(r.end)}else if r.to==v.node{Some(r.start)}else{None}).ok_or("missing connected road")?;
    let tangent=|d:DVec3,up:DVec3|(d-up*d.dot(up)).try_normalize().unwrap_or_else(||up.cross(DVec3::X).try_normalize().unwrap_or(DVec3::Z));
    let heading=tangent(endpoint,v.direction);
    let angle=10./t.radius_m();
    let start=(v.direction*angle.cos()+tangent(heading,v.direction)*angle.sin()).normalize();
    let key=size.map_or("legacy",|s|s.key());
    let h=if planning_only{NormalHomebasePlan::probe_unvegetated_plot(&l,&t,start)}else{NormalHomebasePlan::place_and_reserve(&mut l,&t,start)}.map_err(|e|format!("{key}: {e}"))?;
    let yard=h.yard();
    let (w,a)=yard.sampled_ground_ranges();
    let (wg,ag)=yard.sampled_grade_ranges();
    assert!(wg[0]>=-0.90&&wg[1]<=0.90&&wg[1]-wg[0]<=1.35);
    assert!(ag[0]>=-0.70&&ag[1]<=0.70&&ag[1]-ag[0]<=0.85);
    if h.recipe_version()==preview_world_support::NORMAL_HOMEBASE_RECIPE_VERSION{
        assert_eq!((w,a),(wg,ag));
    }

    if planning_only {
        // A geometry-only probe cannot be installed in WorldSupport or used
        // to authenticate an actual session. Only report its true witness.
        assert!(!h.matches_spawn(&t,&l,start));
        println!("NORMAL_HOMEBASE_PLANNING_ONLY size={key} seed=42 access={} origin={:?} ranges={:?}/{:?} elapsed_s={:.3}",h.access_ground().len(),h.base().frame.origin,w,a,clock.elapsed().as_secs_f64());
        return Ok(());
    }
    assert!(h.matches_spawn(&t,&l,start));
    assert!(h.access_ground().len()>=3);
    let mut support=WorldSupport::default();
    support.install_normal_homebase(&t,&l,&h)?;
    for i in 0..=137 {
        let z=-17.+i as f64*0.1;
        let y=(-0.1+i as f64*0.029).min(2.8);
        let p=h.base().frame.to_body(DVec3::new(0.,y,z));
        let q=support.walkable_ground(&t,p.normalize()).ok_or("missing actual ramp support")?;
        assert!(p.distance(q)<0.065,"{key} ramp {i} {}",p.distance(q));
    }
    let mut repeat_layout=layout::ForestLayout::new(&t,settings)?;
    {
        // Independently verify every reserved coarse cell against the raw
        // immutable stream: only explicitly intersecting stable IDs vanish.
        let cells:std::collections::BTreeSet<_>=h.reserved_vegetation().iter().map(|id|layout::NodeId((id.0>>16) as u32)).collect();
        for cell in cells {
            let raw=repeat_layout.vegetation_for_cell(&t,cell);
            let actual=l.vegetation_for_cell(&t,cell);
            assert!(h.reserved_vegetation().iter().filter(|id|id.0>>16==u64::from(cell.0)).all(|id|raw.iter().any(|v|v.id==*id)));
            assert!(raw.iter().filter(|v|!h.reserved_vegetation().contains(&v.id)).eq(actual.iter()));
        }
        if !h.reserved_vegetation().is_empty(){assert!(!h.matches(&t,&repeat_layout));}
    }
    let repeated=NormalHomebasePlan::place_and_reserve(&mut repeat_layout,&t,start)?;
    assert_eq!(h.frozen_selection_bytes(),repeated.frozen_selection_bytes());
    assert!(repeated.matches(&t,&repeat_layout));
    println!("NORMAL_HOMEBASE_OK planning_only={planning_only} size={key} seed=42 radius={} access={} reserved_vegetation={} origin={:?} workshop={:?} hangar={:?} ranges={:?}/{:?} deterministic=true elapsed_s={:.3}",t.radius_m(),h.access_ground().len(),h.reserved_vegetation().len(),h.base().frame.origin,yard.workshop(),yard.hangar(),w,a,clock.elapsed().as_secs_f64());
    Ok(())
}

fn main() {
    if let Some(size)=std::env::args().skip(1).find_map(|s|s.strip_prefix("--normal-start=").map(str::to_owned)) {
        let options:Vec<_>=if size=="all"{vec![None,Some(planet_size::PlanetSize::Small),Some(planet_size::PlanetSize::Medium),Some(planet_size::PlanetSize::Large)]}else if size=="legacy"{vec![None]}else{vec![Some(planet_size::PlanetSize::from_key(&size).expect("known size"))]};
        let mut failed=false;let planning_only=std::env::args().skip(1).any(|s|s=="--plan-only");
        for size in options {if let Err(e)=normal_start(size,planning_only){eprintln!("NORMAL_HOMEBASE_FAIL {e}");failed=true;}}
        if failed {std::process::exit(1);}
        return;
    }
    for seed in [42, 95, 237] {
        let t = terrain::ForestTerrain::new(seed, 2000.).unwrap();
        let l = layout::ForestLayout::new(&t, layout::ForestLayoutSettings::default()).unwrap();
        let v = l.villages().iter().find(|v| v.is_homebase).unwrap();
        let spawn = (v.direction * 2000. + v.access_heading * 10.).normalize();
        let home = GlobalHomebase::place(&l, &t, spawn).unwrap();
        let mut support = WorldSupport::default();
        support.install_homebase(&t, &home).unwrap();
        for i in 0..=137 {
            let z = -17. + i as f64 * 0.1;
            let y = (-0.1 + i as f64 * 0.029).min(2.8);
            let p = home.frame.to_body(DVec3::new(0., y, z));
            let q = support.walkable_ground(&t, p.normalize()).unwrap();
            assert!(p.distance(q) < 0.065, "{seed} {i} {}", p.distance(q));
        }
        println!("{seed}: {:?}", home.frame.origin);
    }
}
