//! Two static sites on the same unmodified ForestSurfaceV1 as the native
//! preview. Photograph a real, level part of the yard and a remote forest
//! patch. No purchases, placements in a save, work permits or thaw state.
//! The second site is a geometry check outside the permitted work area.
#![allow(dead_code, unused_imports)]

#[path = "../../../src/forest_planet/global_decor_render.rs"]
mod decor;
#[path = "../../../src/forest_planet/global_gas_sites.rs"]
mod gas;
#[path = "../../../src/forest_planet/global_decor_stream.rs"]
pub(super) mod global_decor_stream;
#[path = "../../../src/forest_planet/global_supply.rs"]
pub(super) mod global_supply;
#[path = "../../../src/forest_planet/layout.rs"]
pub(super) mod layout;
#[path = "../../../src/forest_planet/preview_global_layout.rs"]
pub(super) mod preview_global_layout;
#[path = "../../../src/forest_planet/preview_streaming_mesh.rs"]
pub(super) mod preview_streaming_mesh;
#[path = "../../../src/forest_planet/preview_world_placements.rs"]
pub(super) mod preview_world_placements;
#[path = "../../../src/forest_planet/preview_world_support.rs"]
pub(super) mod preview_world_support;
#[path = "../../../src/forest_planet/global_frost_render.rs"]
mod snow;
#[path = "../../../src/forest_planet/streaming.rs"]
pub(super) mod streaming;
#[path = "../../../src/forest_planet/terrain.rs"]
pub(super) mod terrain;
#[path = "../../../src/forest_planet/thaw.rs"]
pub(super) mod thaw;

use super::Plan;
use bevy::{math::DVec3, prelude::*};
use layout::{ForestLayout, NodeId, VegetationAnchor, VegetationKind};
use preview_streaming_mesh::{ChunkMeshRequest, LocalFrame, SurfaceMeshData, build_chunk_mesh};
use std::io::Write;
use streaming::{ChunkLod, StreamingState};
use terrain::{ForestTerrain, WaterKind};

// Native global preview, without any user session or world mutations.
const SEED: u64 = 42;
const SNOW_M: f64 = 0.15;
pub(super) const NAMES: [&str; 6] = [
    "hof-spiel",
    "hof-kette",
    "wald-spiel",
    "wald-kette",
    "hof-ohne-ausrichtung",
    "wald-ohne-ausrichtung",
];

// The two final pictures repeat the contact shots without visual correction.
pub(super) fn site(n: usize) -> usize {
    if n < 4 { n / 2 } else { n - 4 }
}

pub(super) struct Shots {
    pub cameras: [Transform; 2],
    pub correction: Transform,
}
impl Shots {
    pub(super) fn at(&self, n: usize) -> (Transform, Transform) {
        if n < 4 {
            (self.cameras[n % 2], self.correction)
        } else {
            (self.cameras[1], Transform::IDENTITY)
        }
    }
}

#[derive(Clone)]
pub(super) struct Profile {
    radius: f64,
    pub tracks: [Vec2; 6],
}

impl Profile {
    pub(super) fn read(cfg: &toml::Value, key: &str) -> Self {
        let tracks = cfg["eisschichten"]["fahrwerk"]["roboter"][key]["aufstand_m"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                Vec2::new(
                    p[0].as_float().unwrap() as f32,
                    p[1].as_float().unwrap() as f32,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(tracks.len(), 6);
        Self {
            radius: cfg["welt"]["radius_m"].as_float().unwrap(),
            tracks: tracks.try_into().unwrap(),
        }
    }
}

pub(super) struct Patch {
    pub ground: Vec<Mesh>,
    pub plants: Vec<(&'static str, Transform)>,
    pub shots: Shots,
}

// The two camera-relative frames are disjoint, beyond each other's far clip.
// The body's real coordinates are recorded in planet.csv for reproducibility.
pub(super) fn origin(site: usize) -> Vec3 {
    Vec3::X * (site as f32 * 512.)
}

/// Signed render-to-track error at the six configured wheel support points.
/// This only measures the mesh. It never replaces canonical terrain queries.
fn contact(meshes: &[SurfaceMeshData], frame: LocalFrame, tracks: [Vec2; 6]) -> Option<[f32; 6]> {
    let mut heights = [f32::NAN; 6];
    for surface in meshes {
        for tri in surface.indices.chunks_exact(3) {
            let at =
                |i: usize| frame.body_to_local(surface.vertices[tri[i] as usize].body_position);
            let a = at(0);
            if a.length_squared() > 64. {
                continue;
            }
            let [b, c] = [at(1) - a, at(2) - a];
            let det = b.xz().perp_dot(c.xz());
            if det.abs() < 1e-10 {
                continue;
            }
            for (hit, xz) in heights.iter_mut().zip(tracks) {
                let p = xz.as_dvec2() - a.xz();
                let u = p.perp_dot(c.xz()) / det;
                let v = b.xz().perp_dot(p) / det;
                if u >= -1e-9 && v >= -1e-9 && u + v <= 1.000000001 {
                    *hit = (a.y + b.y * u + c.y * v) as f32;
                }
            }
        }
    }
    heights.iter().all(|h| h.is_finite()).then_some(heights)
}

struct Location {
    frame: LocalFrame,
    relief: f64,
    before: [f32; 6],
    after: [f32; 6],
    correction: Transform,
}

fn max_error(samples: [f32; 6]) -> f32 {
    samples.into_iter().map(f32::abs).fold(0., f32::max)
}

fn clearance(a: &VegetationAnchor) -> f64 {
    let width = match a.kind {
        VegetationKind::Conifer | VegetationKind::Broadleaf | VegetationKind::Birch => 7.5,
        VegetationKind::Deadwood => 2.8,
        _ => 1.5,
    };
    width * a.scale_hint
}

/// Pick a dry, near-level sample in an open portion of the map.
/// A generous clearance envelops all original model colliders. This search
/// does not certify anything about active scene blockers or purchase access.
fn select(
    profile: &Profile,
    terrain: &ForestTerrain,
    layout: &ForestLayout,
    gas: &gas::GasCatalogue,
    center: DVec3,
    ground: &[SurfaceMeshData],
    plants: &[VegetationAnchor],
    unit: f64,
    forest: bool,
    regression: bool,
) -> Location {
    // Both original GLBs fit within 0.91 * width, before the native pad.
    let padding = unit * 0.91 + 0.08;
    let arc = |a: DVec3, b: DVec3| a.cross(b).length().atan2(a.dot(b)) * profile.radius;
    let mut candidates = Vec::new();
    // Test sub-triangle positions too. Mesh corners alone miss valid areas
    // beside the village while the larger chassis has little room to spare.
    let local = LocalFrame::from_radial(terrain.ground_position(center).unwrap(), center).unwrap();
    let limit = if regression { 0 } else { 80 };
    for (x, z) in (-limit..=limit).flat_map(|x| (-limit..=limit).map(move |z| (x, z))) {
        let q = local
            .local_to_body(DVec3::new(f64::from(x), 0., f64::from(z)) * 0.6)
            .normalize();
        if arc(q, center) > 48. - padding
            || layout.village_near(q, padding + 0.3).is_some()
            || gas
                .sites()
                .any(|s| arc(s.direction, q) <= gas::GAS_SITE_RADIUS_M + padding)
            || plants
                .iter()
                .any(|a| arc(a.direction, q) < clearance(a) + padding)
        {
            continue;
        }
        let sample = terrain.sample(q).unwrap();
        if sample.water != WaterKind::Dry {
            continue;
        }
        let earth = sample.ground_position();
        let base = LocalFrame::from_radial(earth, q).unwrap();
        let mut relief = 0f64;
        for i in 0..16 {
            let t = std::f64::consts::TAU * (i % 8) as f64 / 8.;
            let r = if i < 8 { padding } else { padding * 0.5 };
            let pos = base.local_to_body(DVec3::new(t.cos() * r, 0., t.sin() * r));
            let sample = terrain.sample(pos.normalize()).unwrap();
            if sample.water != WaterKind::Dry {
                relief = f64::INFINITY;
                break;
            }
            relief = relief.max(base.body_to_local(sample.ground_position()).y.abs());
        }
        if relief < 0.10 {
            candidates.push((relief, base.with_origin(earth + q * SNOW_M).unwrap()));
        }
    }
    // At home favour a level yard. In the forest favour a visible grade
    // within the same support envelope so that the correction can be seen.
    let target = if forest { 0.080 } else { 0.018 };
    let cost = |relief: f64| (relief - target).abs();
    candidates.sort_by(|a, b| cost(a.0).total_cmp(&cost(b.0)));
    let score = |p: &Location| max_error(p.after) as f64 + 0.12 * cost(p.relief);
    candidates
        .into_iter()
        .take(40)
        .filter_map(|(relief, frame)| {
            let pads = profile.tracks;
            let before = contact(ground, frame, pads)?;
            let correction = crate::robot_visuals::footing::fit(pads, before)?;
            let moved = pads.map(|p| correction.transform_point(Vec3::new(p.x, 0., p.y)));
            // Rotation changes the projected sample points. Intersect the actual
            // triangles again at those XZ positions, including any seam crossing.
            let snow = contact(ground, frame, moved.map(|p| p.xz()))?;
            let after = std::array::from_fn(|j| snow[j] - moved[j].y);
            Some(Location {
                frame,
                before,
                after,
                correction,
                relief,
            })
        })
        .min_by(|a, b| score(a).total_cmp(&score(b)))
        .expect("no level, open site in the actual forest layout")
}

/// Search the neighbourhood of the existing "wood" material-review
/// location. Keep a real woodland edge with a dry level clearing.
fn woodland(terrain: &ForestTerrain, layout: &ForestLayout) -> DVec3 {
    let wood = DVec3::new(0.4444153851225295, -0.6008656533963794, 0.6644211255182485).normalize();
    let f = LocalFrame::from_radial(terrain.ground_position(wood).unwrap(), wood).unwrap();
    (-40..=40)
        .flat_map(|x| (-40..=40).map(move |z| (x, z)))
        .filter_map(|(x, z)| {
            let q = f
                .local_to_body(DVec3::new(f64::from(x), 0., f64::from(z)) * 8.)
                .normalize();
            let sample = terrain.sample(q)?;
            let slope = sample.slope_radians();
            if slope > 0.015 || sample.water != WaterKind::Dry {
                return None;
            }
            let density = layout.forest_density(&sample);
            (density > 0.35).then_some((slope + 0.01 * (density - 0.60).abs(), q))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("no level woodland edge")
        .1
}

pub(super) fn patches(plan: &Plan, profile: &Profile) -> [Patch; 2] {
    let terrain = ForestTerrain::new(SEED, profile.radius).unwrap();
    let layout = ForestLayout::new(&terrain, Default::default()).unwrap();
    let gas = gas::GasCatalogue::derive(&terrain, &layout).unwrap();
    let home = layout
        .villages()
        .iter()
        .find(|v| v.is_homebase)
        .unwrap()
        .direction;
    // Exact world point where the first unseated small machine showed a
    // 26 mm air gap. Keep this regression reproducible on the original mesh.
    let forest = if plan.large() {
        woodland(&terrain, &layout)
    } else {
        DVec3::new(931.9089440589411, -1188.1089913806113, 1342.428318129921).normalize()
    };
    let mut log = std::fs::File::create_new(plan.out.join("planet.csv")).unwrap();
    writeln!(log,"site,seed,radius_m,home_arc_m,ground_x,ground_y,ground_z,relief_m,chunks,plants,pad,x_m,z_m,before_mesh_minus_pad_y_m,after_mesh_minus_pad_y_m").unwrap();
    std::array::from_fn(|i| {
        let center = [home, forest][i];
        let mut state = StreamingState::new(profile.radius, Default::default()).unwrap();
        // Keep all near neighbours resident so that the surface uses the
        // real stitched indices, including at a cube-cell boundary.
        for _ in 0..8 {
            state.update(&[center]).unwrap();
        }
        let grid = state.grid();
        let mut plants = Vec::new();
        let mut ground = Vec::new();
        for r in state.residents().filter(|r| r.lod == ChunkLod::Near) {
            let req = ChunkMeshRequest::from_streaming(&state, r.id()).unwrap();
            let mut plate = build_chunk_mesh(&terrain, grid, req.spec).unwrap().earth;
            for v in &mut plate.vertices {
                *v = snow::displaced_snow_vertex(*v, thaw::FULL_FROST, SNOW_M);
            }
            ground.push(plate);
            plants.extend(layout.vegetation_for_cell(&terrain, NodeId(r.id().0)));
        }
        let site = select(
            profile,
            &terrain,
            &layout,
            &gas,
            center,
            &ground,
            &plants,
            plan.unit as f64,
            i == 1,
            i == 1 && !plan.large(),
        );
        let frame = site.frame;
        let dir = frame.origin_body().normalize();
        let home_arc = dir.cross(home).length().atan2(dir.dot(home)) * profile.radius;
        let earth = terrain.ground_position(dir).unwrap();
        let name = if i == 0 { "hof" } else { "wald" };
        assert!(if i == 0 {
            home_arc < 48.
        } else {
            home_arc > 500.
        });
        let before = max_error(site.before);
        let after = max_error(site.after);
        if i == 1 && !plan.large() {
            assert!(
                (before - 0.02633341).abs() < 0.00001 && after < before * 0.4,
                "26 mm regression {before} -> {after}"
            );
        }
        assert!(after <= 0.03, "{name}: unsuitable tracked support {after}");
        let offset = origin(i);
        let mut meshes = Vec::new();
        for mut plate in ground {
            if !plate
                .vertices
                .iter()
                .any(|v| v.body_position.distance(earth) < 36.)
            {
                continue;
            }
            for v in &mut plate.vertices {
                // A common chart for the inspection snow material. Preserve
                // every sampled normal, body position and triangle.
                v.uv0 = (frame.body_to_local(v.body_position).xz() / 160.)
                    .as_vec2()
                    .to_array();
            }
            let mut mesh = plate.to_bevy_mesh(frame).unwrap();
            mesh.generate_tangents().expect("planet snow tangents");
            meshes.push(mesh);
        }
        let props = plants
            .iter()
            .filter(|a| a.ground_position.distance(earth) < 30.)
            .map(|a| {
                let mut t = decor::DecorBodyPose::plant(a, &terrain)
                    .unwrap()
                    .transform(frame);
                t.translation += offset;
                (decor::nature_species(a).stem, t)
            })
            .collect::<Vec<_>>();
        let target = offset + Vec3::new(0., 0.267, -0.14) * plan.unit;
        let camera = |xz: Vec3, height: f32| {
            let radial = frame.local_to_body(xz.as_dvec3()).normalize();
            let floor = terrain.ground_position(radial).unwrap() + radial * SNOW_M;
            let position = offset
                + frame
                    .body_to_local(floor + radial * f64::from(height))
                    .as_vec3();
            Transform::from_translation(position).looking_at(target, Vec3::Y)
        };
        let cameras = [
            camera(
                Vec3::new(0.47, 0., -0.88) * (1.95 + 1.80 * plan.unit),
                plan.eye,
            ),
            camera(Vec3::new(2.16, 0., -0.42) * plan.unit, 0.30 * plan.unit),
        ];
        println!(
            "ROBOT_PLANET {name} home_m={home_arc:.2} relief_m={:.4} max_track_error_m={before:.6}->{after:.6} chunks={} plants={}",
            site.relief,
            meshes.len(),
            props.len()
        );
        for (j, pad) in profile.tracks.iter().enumerate() {
            writeln!(
                log,
                "{name},{SEED},{},{home_arc},{},{},{},{},{},{},{j},{},{},{},{}",
                profile.radius,
                earth.x,
                earth.y,
                earth.z,
                site.relief,
                meshes.len(),
                props.len(),
                pad.x,
                pad.y,
                site.before[j],
                site.after[j]
            )
            .unwrap();
        }
        Patch {
            ground: meshes,
            plants: props,
            shots: Shots {
                cameras,
                correction: site.correction,
            },
        }
    })
}
