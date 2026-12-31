//! Offline read-only world-design witness. Uses the exact production terrain,
//! layout and selected-biome source without importing the renderer or frost.
extern crate self as bevy;
pub mod math { pub use bevy_math::*; }
#[path="../../../src/forest_planet/terrain.rs"] mod terrain;
#[path="../../../src/forest_planet/layout.rs"] mod layout;
use math::DVec3;
use terrain::{ForestTerrain,ForestTerrainSettings,SelectedPlanetRecipe,WaterKind};
use layout::{ForestLayout,ForestLayoutSettings,NodeId,RoadKind};
use std::collections::{BTreeMap,BinaryHeap};
use std::cmp::Reverse;
fn arc(a:DVec3,b:DVec3,r:f64)->f64 {a.cross(b).length().atan2(a.dot(b))*r}
fn offset(q:DVec3,dir:DVec3,meters:f64,r:f64)->DVec3 { let a=meters/r; (q*a.cos()+dir*a.sin()).normalize() }
fn ring(q:DVec3,n:usize,meters:f64,r:f64)->impl Iterator<Item=DVec3>{
 let a=q.any_orthonormal_vector();let b=q.cross(a);(0..n).map(move|k|{let v=std::f64::consts::TAU*k as f64/n as f64;offset(q,a*v.cos()+b*v.sin(),meters,r)})
}
fn vec(q:DVec3)->String{format!("{:.17},{:.17},{:.17}",q.x,q.y,q.z)}
fn main(){
 let args=std::env::args().skip(1).collect::<Vec<_>>();assert_eq!(args.len(),8,"seed radius face side villages links veg version");
 let seed:u64=args[0].parse().unwrap();let r:f64=args[1].parse().unwrap();let side:u16=args[3].parse().unwrap();let count:u16=args[4].parse().unwrap();let links:u16=args[5].parse().unwrap();let veg:u8=args[6].parse().unwrap();
 let recipe=SelectedPlanetRecipe{size_id:1,version:args[7].parse().unwrap(),face_resolution:args[2].parse().unwrap(),graph_face_side:side,village_count:count,additional_links:links,vegetation_subdivisions:veg,biome_version:terrain::biome::BIOME_RECIPE_VERSION};
 let terrain=ForestTerrain::with_selected_recipe(seed,r,ForestTerrainSettings::default(),recipe).unwrap();
 let settings=ForestLayoutSettings{graph_face_side:side,village_count:count,additional_links:links,vegetation_subdivisions:veg,..ForestLayoutSettings::default()};
 let start=std::time::Instant::now();let layout=ForestLayout::new(&terrain,settings).expect("exact selected recipe layout");
 eprintln!("layout took {:.3}s",start.elapsed().as_secs_f64());
 assert_eq!(layout.villages().len(),count as usize);assert!(layout.matches_terrain(&terrain));
 let mut graph=BTreeMap::<NodeId,Vec<(NodeId,u64)>>::new();let mut kinds=BTreeMap::<&str,(usize,f64)>::new();
 for edge in layout.roads(){let mm=(edge.length_m*1000.).round() as u64;graph.entry(edge.from).or_default().push((edge.to,mm));graph.entry(edge.to).or_default().push((edge.from,mm));let key=match edge.kind{RoadKind::CountryLane=>"lane",RoadKind::Footpath=>"trail"};let a=kinds.entry(key).or_default();a.0+=1;a.1+=edge.length_m;}
 let home=layout.villages().iter().find(|x|x.is_homebase).unwrap();let mut distances=BTreeMap::<NodeId,u64>::from([(home.node,0)]);let mut queue=BinaryHeap::from([(Reverse(0u64),home.node)]);
 while let Some((Reverse(d),id))=queue.pop(){if distances.get(&id)!=Some(&d){continue;}for &(adj,w) in graph.get(&id).unwrap(){let nd=d+w;if distances.get(&adj).is_none_or(|&old|nd<old){distances.insert(adj,nd);queue.push((Reverse(nd),adj));}}}
 assert!(layout.villages().iter().all(|v|distances.contains_key(&v.node)));
 let min_span=layout.villages().iter().flat_map(|v|layout.villages().iter().filter(move|x|x.id!=v.id).map(move|x|arc(v.direction,x.direction,r))).fold(f64::INFINITY,f64::min);
 println!("PROFILE\tseed={seed}\tradius={r}\tarea_km2={:.8}\tface_resolution={}\tgraph_cells={}\tvillages={}\troads={}\tgraph_nodes={}\treached={}\tmin_village_spacing_m={:.2}\tkinds={kinds:?}\tmax_grade={:.2}\tmax_surface_slope={:.2}\tmin_road_elevation={:.2}",4.*std::f64::consts::PI*r*r/1e6,recipe.face_resolution(),layout.coarse_cell_count(),layout.villages().len(),layout.roads().len(),graph.len(),distances.len(),min_span,layout.roads().iter().map(|x|x.sampled_max_grade_deg).fold(0.,f64::max),layout.roads().iter().map(|x|x.sampled_max_surface_slope_deg).fold(0.,f64::max),layout.roads().iter().map(|x|x.sampled_min_elevation_m).fold(f64::INFINITY,f64::min));
 for (i,v) in layout.villages().iter().enumerate(){
  let s=terrain.sample(v.direction).unwrap();assert_eq!(s.water,WaterKind::Dry);let biome=terrain.biome_mix(v.direction).unwrap().dominant();
  let mut lake=None;let mut wet=None;
  for meters in [30.,50.,75.,100.,150.,200.,300.,450.] {for q in ring(v.direction,32,meters,r){let t=terrain.sample(q).unwrap();if t.water==WaterKind::Lake&&lake.is_none(){lake=Some((meters,q,t.elevation_m));}if t.water==WaterKind::Wetland&&wet.is_none(){wet=Some((meters,q,t.elevation_m));}}if lake.is_some()&&wet.is_some(){break;}}
  let fmt=|v:Option<(f64,DVec3,f64)>|v.map_or("-".into(),|(d,q,e)|format!("{d}/{}/{e:.2}",vec(q)));
  let mut near= BTreeMap::<String,usize>::new();
  for q in ring(v.direction,8,90.,r){let cell=layout.cell_for(q).unwrap(); for a in layout.vegetation_for_cell(&terrain,cell){*near.entry(format!("{:?}",a.kind)).or_default()+=1;}}
  println!("VILLAGE\t{i}\t{}\t{}\t{}\t{:?}\t{:.2}\t{:.3}\t{:.2}\t{:.2}\t{:.2}\t{}\t{}\t{}\t{:?}",v.id.0,v.is_homebase,vec(v.direction),biome,s.elevation_m,s.moisture,v.sampled_max_slope_deg,v.sampled_relief_m,distances[&v.node] as f64/1000.,graph[&v.node].len(),fmt(lake),fmt(wet),near);
 }
 // Genuine views on already connected road segments, not invented new roads.
 // Rank candidates per actual biome by surrounding elevation/nearby water and
 // keep spaced points so the curator can choose a few regional destinations.
 let mut candidates=BTreeMap::<String,Vec<(f64,DVec3,u64,f64,Option<(DVec3,f64)>,f64,u32)>>::new();
 for road in layout.roads(){let q=(road.start+road.end).normalize();let s=terrain.sample(q).unwrap();if s.water!=WaterKind::Dry||layout.village_near(q,15.).is_some(){continue;}
  let b=terrain.biome_mix(q).unwrap();let dom=b.dominant();let mut lake:Option<(DVec3,f64)>=None;
  for m in [12.,24.,40.,60.,90.] {for u in ring(q,8,m,r){let t=terrain.sample(u).unwrap();if t.water==WaterKind::Lake && lake.is_none(){lake=Some((u,m));}}if lake.is_some(){break;}}
  let nearest=layout.villages().iter().min_by(|a,b|arc(q,a.direction,r).total_cmp(&arc(q,b.direction,r))).unwrap();let d=arc(q,nearest.direction,r);
  let score=match dom{terrain::biome::Biome::Highland=>s.elevation_m,terrain::biome::Biome::Tundra=>s.elevation_m,terrain::biome::Biome::Desert=>b.weight(dom)*20.+s.elevation_m*0.1,_=>b.weight(dom)*20.+s.elevation_m*0.05};
  candidates.entry(format!("{dom:?}")).or_default().push((score,q,road.id.0,s.elevation_m,lake,d,nearest.id.0));
  if let Some((_,m))=lake{candidates.entry("RoadShore".into()).or_default().push((90.-m,q,road.id.0,s.elevation_m,lake,d,nearest.id.0));}
 }
 for (kind,mut rows) in candidates{rows.sort_by(|a,b|b.0.total_cmp(&a.0).then(a.2.cmp(&b.2)));let mut chosen=Vec::<DVec3>::new();for (_,q,id,e,water,d,nearest) in rows{if chosen.iter().any(|&v|arc(v,q,r)<500.){continue;}
  let shore=water.map_or("-".into(),|(pos,m)|format!("{m}/{}",vec(pos)));println!("LANDMARK\t{kind}\t{}\t{id}\t{e:.2}\t{d:.2}\t{nearest}\t{shore}",vec(q));chosen.push(q);if chosen.len()==4{break;}
 }}
 let mut distribution=BTreeMap::<String,usize>::new();let mut lakes=0;let mut wetlands=0;let mut min=f64::INFINITY;let mut max=f64::NEG_INFINITY;
 for i in 0..4096{let y=1.-2.*(i as f64+0.5)/4096.;let a=i as f64*2.399963229728653;let h=(1.-y*y).sqrt();let q=DVec3::new(a.cos()*h,y,a.sin()*h);let s=terrain.sample(q).unwrap();min=min.min(s.elevation_m);max=max.max(s.elevation_m);lakes+=usize::from(s.water==WaterKind::Lake);wetlands+=usize::from(s.water==WaterKind::Wetland);*distribution.entry(format!("{:?}",terrain.biome_mix(q).unwrap().dominant())).or_default()+=1;}
 println!("SPHERE_SAMPLE\t4096\tlakes={lakes}\twetlands={wetlands}\tmin={min:.3}\tmax={max:.3}\t{distribution:?}");
}
