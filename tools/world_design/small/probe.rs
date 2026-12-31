//! Read-only physical witness of the real selected Small world; no generator fork.
//! Build with rustc and existing crate metadata (see docs/world-design/small.md).
#![allow(dead_code, unused_imports)]
pub extern crate bevy_math as math;
extern crate self as bevy;
#[path = "../../../src/forest_planet/layout.rs"]
mod layout;
#[path = "../../../src/forest_planet/planet_size.rs"]
mod planet_size;
#[path = "../../../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../../../src/forest_planet/thaw.rs"]
mod thaw;
use layout::{ForestLayout, NodeId, RoadKind, VillageAnchor};
use math::DVec3;
use planet_size::{PlanetSize, PlanetSizeProfiles};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};
use terrain::{ForestTerrain, TerrainSample, WaterKind};

fn arc(a: DVec3, b: DVec3, r: f64) -> f64 {
    a.angle_between(b) * r
}
fn basis(d: DVec3) -> (DVec3, DVec3) {
    let x = d
        .cross(if d.y.abs() < 0.9 { DVec3::Y } else { DVec3::X })
        .normalize();
    (x, d.cross(x).normalize())
}
fn offset(d: DVec3, a: f64, t: f64) -> DVec3 {
    let (x, y) = basis(d);
    (d * a.cos() + (x * t.cos() + y * t.sin()) * a.sin()).normalize()
}
fn coords(d: DVec3) -> String {
    format!("[{:.15}, {:.15}, {:.15}]", d.x, d.y, d.z)
}
fn label(t: &ForestTerrain, d: DVec3) -> String {
    let s = t.sample(d).unwrap();
    format!(
        "{} elev={:.3} water={:?} moisture={:.3} slope={:.3} biome={:?}",
        coords(d),
        s.elevation_m,
        s.water,
        s.moisture,
        s.slope_radians().to_degrees(),
        t.biome_mix(d).unwrap().dominant()
    )
}
fn road_distances(
    graph: &BTreeMap<NodeId, Vec<(NodeId, f64)>>,
    start: NodeId,
) -> BTreeMap<NodeId, f64> {
    let mut dist = BTreeMap::new();
    let mut remaining: BTreeSet<_> = graph.keys().copied().collect();
    dist.insert(start, 0.0);
    while let Some((&node, &d)) = dist
        .iter()
        .filter(|(n, _)| remaining.contains(n))
        .min_by(|a, b| f64::total_cmp(a.1, b.1))
    {
        remaining.remove(&node);
        for (next, len) in &graph[&node] {
            let n = d + len;
            if n < *dist.get(next).unwrap_or(&f64::INFINITY) {
                dist.insert(*next, n);
            }
        }
    }
    dist
}
fn main() {
    let mut txt = String::new();
    std::io::stdin().read_to_string(&mut txt).unwrap();
    let seed = std::env::args()
        .nth(1)
        .map(|s| s.parse().unwrap())
        .unwrap_or(42u64);
    let selected = PlanetSizeProfiles::from_toml(&txt)
        .unwrap()
        .get(PlanetSize::Small);
    let t = selected.terrain(seed).unwrap();
    let radius = t.radius_m();
    let at = std::time::Instant::now();
    let l = ForestLayout::new(&t, selected.layout_settings()).unwrap();
    println!(
        "PROFILE seed={seed} radius={} area={} face_resolution={} coarse={} villages={} roads={} elapsed={:?}",
        radius,
        selected.area_m2(),
        selected.face_resolution(),
        l.coarse_cell_count(),
        l.villages().len(),
        l.roads().len(),
        at.elapsed()
    );
    let mut graph: BTreeMap<NodeId, Vec<(NodeId, f64)>> = BTreeMap::new();
    for r in l.roads() {
        graph.entry(r.from).or_default().push((r.to, r.length_m));
        graph.entry(r.to).or_default().push((r.from, r.length_m));
    }
    println!(
        "ROADS total_m={:.2} lanes={} trails={} max_grade={:.3} max_cross_slope={:.3} min_height={:.3} graph_nodes={}",
        l.roads().iter().map(|r| r.length_m).sum::<f64>(),
        l.roads()
            .iter()
            .filter(|r| r.kind == RoadKind::CountryLane)
            .count(),
        l.roads()
            .iter()
            .filter(|r| r.kind == RoadKind::Footpath)
            .count(),
        l.roads()
            .iter()
            .map(|r| r.sampled_max_grade_deg)
            .fold(0., f64::max),
        l.roads()
            .iter()
            .map(|r| r.sampled_max_surface_slope_deg)
            .fold(0., f64::max),
        l.roads()
            .iter()
            .map(|r| r.sampled_min_elevation_m)
            .fold(f64::INFINITY, f64::min),
        graph.len()
    );
    for v in l.villages() {
        let dist = road_distances(&graph, v.node);
        println!(
            "VILLAGE {} home={} {} max_slope={:.3} relief={:.3} road_degree={} access={}",
            v.id.0,
            v.is_homebase,
            label(&t, v.direction),
            v.sampled_max_slope_deg,
            v.sampled_relief_m,
            graph[&v.node].len(),
            coords(v.access_heading)
        );
        print!("DIST {}", v.id.0);
        for to in l.villages() {
            print!(
                " {}:{:.1}/{:.1}",
                to.id.0,
                dist[&to.node],
                arc(v.direction, to.direction, radius)
            );
        }
        println!();
        let mut nearest_water = None;
        let mut nearest_wet = None;
        let mut shore = None;
        let mut high = None;
        for metres in (20..=500).step_by(10) {
            for j in 0..32 {
                let d = offset(
                    v.direction,
                    f64::from(metres) / radius,
                    f64::from(j) * std::f64::consts::TAU / 32.0,
                );
                let s = t.sample(d).unwrap();
                if s.water == WaterKind::Lake && nearest_water.is_none() {
                    nearest_water = Some((metres, d));
                }
                if s.water == WaterKind::Wetland && nearest_wet.is_none() {
                    nearest_wet = Some((metres, d));
                }
                if s.water == WaterKind::Dry
                    && s.elevation_m < 2.0
                    && s.slope_radians().to_degrees() < 12.0
                    && shore.is_none()
                {
                    let lake_near = (0..12).any(|k| {
                        t.sample(offset(
                            d,
                            7.0 / radius,
                            f64::from(k) * std::f64::consts::TAU / 12.0,
                        ))
                        .unwrap()
                        .water
                            == WaterKind::Lake
                    });
                    if lake_near {
                        shore = Some((metres, d));
                    }
                }
                if metres <= 250
                    && s.water == WaterKind::Dry
                    && high.is_none_or(|(_, h): (DVec3, f64)| s.elevation_m > h)
                {
                    high = Some((d, s.elevation_m));
                }
            }
        }
        for (name, point) in [
            ("lake", nearest_water),
            ("wetland", nearest_wet),
            ("shore", shore),
        ] {
            if let Some((m, d)) = point {
                println!(
                    "NEAR {} {} {:}m {} road_near25={:?}",
                    v.id.0,
                    name,
                    m,
                    label(&t, d),
                    l.road_near(d, 25.0).map(|p| p.road.0)
                );
            }
        }
        if let Some((d, _)) = high {
            println!(
                "NEAR {} high250 {} arc_m={:.1}",
                v.id.0,
                label(&t, d),
                arc(v.direction, d, radius)
            );
        }
    }
    let mut counts = BTreeMap::<String, usize>::new();
    let mut water = BTreeMap::<String, usize>::new();
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let n = 2048;
    let golden = std::f64::consts::PI * (3.0 - 5.0f64.sqrt());
    for i in 0..n {
        let y = 1.0 - 2.0 * (f64::from(i) + 0.5) / f64::from(n);
        let r = (1.0 - y * y).sqrt();
        let a = f64::from(i) * golden;
        let d = DVec3::new(r * a.cos(), y, r * a.sin());
        let s = t.sample(d).unwrap();
        *counts
            .entry(format!("{:?}", t.biome_mix(d).unwrap().dominant()))
            .or_default() += 1;
        *water.entry(format!("{:?}", s.water)).or_default() += 1;
        min = min.min(s.elevation_m);
        max = max.max(s.elevation_m);
    }
    println!(
        "GLOBAL sample={n} biome={counts:?} water={water:?} sampled_relief=[{min:.3},{max:.3}]"
    );
    // Actual connected road anchors. Rank only observed dry road midpoints, not invented scenery.
    let mut candidates = Vec::new();
    for r in l.roads() {
        let d = (r.start + r.end).normalize();
        let s = t.sample(d).unwrap();
        if s.water != WaterKind::Dry {
            continue;
        }
        let nearest = l
            .villages()
            .iter()
            .map(|v| (arc(v.direction, d, radius), v.id.0))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        if nearest.0 > 35.0 {
            candidates.push((s.elevation_m, r, d, nearest));
        }
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut used = Vec::new();
    for (_, r, d, (dist, v)) in candidates.iter() {
        if used.iter().any(|u| arc(*u, *d, radius) < 140.0) {
            continue;
        }
        println!(
            "ROADHIGH {} from={} to={} near_village={} arc={:.1}m kind={:?} {}",
            r.id.0,
            r.from.0,
            r.to.0,
            v,
            dist,
            r.kind,
            label(&t, *d)
        );
        used.push(*d);
        if used.len() == 5 {
            break;
        }
    }
    for (_, r, d, (dist, v)) in candidates.iter().rev() {
        if t.sample(*d).unwrap().elevation_m > 2.0 {
            break;
        }
        if used.iter().any(|u| arc(*u, *d, radius) < 140.0) {
            continue;
        }
        println!(
            "ROADLOW {} from={} to={} near_village={} arc={:.1}m kind={:?} {}",
            r.id.0,
            r.from.0,
            r.to.0,
            v,
            dist,
            r.kind,
            label(&t, *d)
        );
        used.push(*d);
        if used.len() == 10 {
            break;
        }
    }
    // Read actual vegetation slot kinds within 180m of each anchor (no meshes).
    for v in l.villages() {
        let mut cells = BTreeSet::new();
        for m in (0..=210).step_by(25) {
            for i in 0..32 {
                let d = offset(
                    v.direction,
                    f64::from(m) / radius,
                    f64::from(i) * std::f64::consts::TAU / 32.0,
                );
                if let Some(node) = l.cell_for(d) {
                    cells.insert(node);
                }
            }
        }
        let mut kinds = BTreeMap::<String, usize>::new();
        for node in cells {
            for a in l.vegetation_for_cell(&t, node) {
                if arc(v.direction, a.direction, radius) <= 180.0 {
                    *kinds.entry(format!("{:?}", a.kind)).or_default() += 1;
                }
            }
        }
        println!(
            "HABITAT {} mix={:?} local_anchor_counts={kinds:?}",
            v.id.0,
            t.biome_mix(v.direction).unwrap().weights()
        );
    }
    // Genuine dry walking witness from a connected road midpoint to a dry lake-edge
    // viewpoint. Segment is a sampled terrain corridor, NOT an additional built road or collision proof.
    let mut shores = Vec::new();
    for r in l.roads() {
        let start = (r.start + r.end).normalize();
        let tangent = (r.end - start * start.dot(r.end)).normalize();
        let lateral = start.cross(tangent).normalize();
        for sign in [-1.0, 1.0] {
            for metres in (8..=64).step_by(4) {
                let a = f64::from(metres) / radius;
                let dest = (start * a.cos() + lateral * (sign * a.sin())).normalize();
                let s = t.sample(dest).unwrap();
                if s.water != WaterKind::Dry
                    || s.elevation_m > 1.5
                    || s.slope_radians().to_degrees() > 14.0
                {
                    continue;
                }
                if !(0..12).any(|k| {
                    t.sample(offset(
                        dest,
                        5.0 / radius,
                        f64::from(k) * std::f64::consts::TAU / 12.0,
                    ))
                    .unwrap()
                    .water
                        == WaterKind::Lake
                }) {
                    continue;
                }
                let mut previous = t.sample(start).unwrap();
                let mut grade = 0.0f64;
                let mut valid = true;
                for m in (2..=metres).step_by(2) {
                    let b = f64::from(m) / radius;
                    let d = (start * b.cos() + lateral * (sign * b.sin())).normalize();
                    let v = t.sample(d).unwrap();
                    grade = grade.max(
                        ((v.elevation_m - previous.elevation_m).abs() / 2.0)
                            .atan()
                            .to_degrees(),
                    );
                    if v.water != WaterKind::Dry
                        || v.slope_radians().to_degrees() > 18.0
                        || grade > 14.0
                    {
                        valid = false;
                        break;
                    }
                    previous = v;
                }
                if valid {
                    let near = l
                        .villages()
                        .iter()
                        .map(|v| (arc(v.direction, dest, radius), v.id.0))
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .unwrap();
                    shores.push((near.0, r.id.0, dest, start, near.1, metres, grade));
                    break;
                }
            }
        }
    }
    shores.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut used = BTreeSet::new();
    for (d, id, shore, start, v, m, g) in shores {
        if !used.insert(v) {
            continue;
        }
        println!(
            "SHORE_WALK {} near={} arc_village={d:.1}m corridor={m}m max_sampled_grade={g:.2} start={} end={}",
            id,
            v,
            coords(start),
            label(&t, shore)
        );
    }
    assert_eq!(l.villages().len(), 6);
    assert!(
        l.villages()
            .iter()
            .all(|v| t.sample(v.direction).unwrap().water == WaterKind::Dry)
    );
}
