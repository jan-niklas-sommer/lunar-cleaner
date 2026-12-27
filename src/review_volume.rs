//! E105 / E107 isolated native renderer test stand. Only installed when an
//! explicit volume:* review case and new PNG were requested. The normal
//! world, economy and save paths are not altered. Work is performed through
//! the REAL VolumeRound.process/Heat/ledger path at an accelerated test-only
//! offer, never replaced with fake holes, balances or vegetation objects.
use crate::{
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily},
    },
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::{CameraMode, InputMode},
    planet::{
        biomes::{Biome, BiomeSampler, NatureManifest},
        excavation::VolumeHit,
        grid::PlanetGrid,
        ice::IceWorld,
        nature_view::{NatureViewStats, review_candidate},
        regrowth::{
            Candidate, ExclusionZones, GrowthKind, Habitat, RegrowthEvaluator, RegrowthSampler,
            ReviewGrowthSite,
        },
        volume_round::VolumeRound,
    },
    player::controller::LocalBody,
    session::{GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SnapshotEpoch, types::*},
    shop::Inventory,
    tools::thermal::{MICRO_HEAT_PER_UNIT, ThermalHit},
    world_origin::{MainCamera, WorldOrigin, render_translation},
};
use bevy::{math::DVec3, prelude::*};

#[path="review_mixed_biomes.rs"]
mod mixed_review;

#[path = "review_volume_pair.rs"]
mod grove_pair;

#[path = "review_r4_motion.rs"]
mod r4_motion;

#[derive(Resource, Default)]
pub(super) struct VolumeReview {
    started: bool,
    failed: bool,
    plan: Option<Plan>,
    clearing: bool,
    trench: bool,
    last_scanner: u32,
    last_log: u32,
    flight_motion: Option<FlightMotion>,
    motion_last_ownership: std::collections::BTreeSet<crate::planet::patch::PatchKey>,
}
#[derive(Clone, Copy, Debug)]
struct FlightMotion {
    sunward: DVec3,
    cross: DVec3,
    base_radius: f64,
}
#[derive(Clone, Copy, Debug)]
struct GroveTarget {
    candidate: Candidate,
    site: ReviewGrowthSite,
    clearing_radius: f64,
}
#[derive(Clone, Copy, Debug)]
struct Plan {
    center: DVec3,
    heading: DVec3,
    trench_from: DVec3,
    trench_to: DVec3,
    ground_cam: DVec3,
    look_target: DVec3,
    flight_eye: DVec3,
    flight_target: DVec3,
    biome: Biome,
    flight: bool,
    before: bool,
    trench_case: bool,
    clearing_radius: f64,
    trench_width: f64,
    grove: Option<GroveTarget>,
}
pub(super) fn install(app: &mut App, case: &str) {
    if case == r4_motion::CASE { r4_motion::install(app); return; }
    if case.starts_with("volume:mixed") { mixed_review::install(app); return; }
    if grove_pair::install(app, case) { return; }
    if case.starts_with("volume:") && !case.starts_with("volume:coast") {
        app.init_resource::<VolumeReview>();
    }
}
fn travel(dir: DVec3, tangent: DVec3, meters: f64, radius: f64) -> DVec3 {
    let v = (tangent - dir * dir.dot(tangent)).normalize_or(dir.any_orthonormal_vector());
    let a = meters / radius;
    (dir * a.cos() + v * a.sin()).normalize()
}
fn column_description(grid: &PlanetGrid, v: &VolumeRound, d: DVec3) -> String {
    let b = v.strata.baseline(grid, &v.relief);
    match v.excavation.sample_at(grid, &b, d) {
        Ok(c) => format!(
            "hex={} initial_mm={} rem_m={:.4} removed_m={:.4} material={:?} layers={:?}",
            c.key.hex.0,
            c.baseline.total_depth_mm(),
            c.remaining_m(),
            c.removed_m(),
            c.exposed(),
            c.baseline
                .remaining_layers(c.cell)
                .iter()
                .map(|l| (l.material, l.depth_mm))
                .collect::<Vec<_>>()
        ),
        Err(e) => format!("sample_error={e}"),
    }
}
fn requested_biome(case: &str) -> Option<Biome> {
    let key = case.strip_prefix("volume:biome:")?.split(':').next()?;
    Biome::ALL
        .into_iter()
        .find(|b| b.key() == key || format!("{b:?}").eq_ignore_ascii_case(key))
}
/// Only native review composition prefers an existing characteristic
/// species. The frozen habitat still chooses the candidate kind and real
/// manifest variant; we never force a category, species, position or GLB.
fn grove_priority(biome: Biome, kind: GrowthKind, key: &str) -> Option<f64> {
    use Biome::*;
    use GrowthKind::*;
    match (biome, kind) {
        (Conifer, Tree) if key.starts_with("pine_") => Some(12.),
        (Coast, Tree) if key.starts_with("birch_") => Some(12.),
        (Coast, Grass) if key == "coastal_reed" => Some(3.),
        (Dryland, Tree) if key == "pine_sparse" => Some(9.),
        (Dryland, Rock) if key == "stone_cluster" => Some(8.),
        (Dryland, Grass) if key == "dry_tuft" => Some(3.),
        (Mountain, Rock) if key == "stone_tall" || key == "stone_cluster" => Some(12.),
        (Volcanic, Rock) if key.starts_with("basalt_") => Some(12.),
        (Fungal, Tree) if key.starts_with("fungus_") => Some(12.),
        (Fungal, Bush) if key == "fungus_cluster" => Some(4.),
        _ => None,
    }
}
fn choose_plan(world: &World, case: &str) -> Result<Plan, String> {
    let grid = world.resource::<PlanetGrid>();
    let home = world.resource::<HomeBase>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("volume world missing")?;
    let profile = &v.profile;
    let r = grid.radius();
    let biome = BiomeSampler::new(profile, &profile.strata.biome)?;
    let growth =
        RegrowthSampler::new(profile.seed.decoration(), r, profile.strata.bewuchs.clone())?;
    let wanted = requested_biome(case).unwrap_or(Biome::Conifer);
    let explicit = case.starts_with("volume:biome:");
    if explicit && requested_biome(case).is_none() {
        return Err(format!("unknown biome {case}"));
    }
    let flight =
        matches!(case, "volume:flight" | "volume:flight-motion") || case.ends_with(":flight");
    let before = case == "volume:before" || case.ends_with(":before");
    let nature_case = explicit || case.starts_with("volume:grove");
    // Leave the seed42 E99 before/trench/flight/scanner plan byte-for-byte
    // equivalent in its candidate scoring and documented real heat sizes.
    let trench_case = !nature_case;
    let manifest = if nature_case {
        Some(
            world
                .get_resource::<NatureManifest>()
                .ok_or("review requires loaded actual nature manifest")?,
        )
    } else {
        None
    };
    let evaluator = RegrowthEvaluator::new(grid, v, Some(home), &growth);
    let empty_zones = ExclusionZones::default();
    let outer_start =
        profile.strata.relief.start_korridor_radius_m + profile.strata.relief.start_uebergang_m;
    // Search actual generated candidates, not a hardcoded model placement.
    // Nearby natural fields are preferred for the trench; distinct biome
    // cases may select another real field by frozen climate weights.
    let mut fields = Vec::<(f64, HexId)>::new();
    for h in grid.ids() {
        let d = grid.center(h);
        let distance = home.anchor.distance(d) * r;
        if distance < outer_start - 35.0 {
            continue;
        }
        let Some(relief) = v.relief.sample(d) else {
            continue;
        };
        let weights = biome.weights(&relief);
        if weights.weight(wanted) < 0.12 {
            continue;
        }
        let score = if explicit {
            -weights.weight(wanted) * 10_000.0 + distance * 0.0001
        } else {
            distance * 0.35 - weights.weight(wanted) * 65.0
        };
        fields.push((score, h));
    }
    fields.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let base = v.strata.baseline(grid, &v.relief);
    let mut chosen: Option<(f64, DVec3, Biome, Option<GroveTarget>)> = None;
    for (field_rank, (_, h)) in fields.into_iter().take(36).enumerate() {
        for c in growth.candidates(grid, h)? {
            let d = c.direction;
            let distance = home.anchor.distance(d) * r;
            if distance < outer_start + 4.0 {
                continue;
            }
            let relief = v.relief.sample(d).ok_or("candidate relief")?;
            let weights = biome.weights(&relief);
            let actual = weights.choose(c.selector);
            if actual != wanted && nature_case {
                continue;
            }
            if relief.ground_radius_m - r <= profile.strata.relief.kueste_hoehe_m + 0.12 {
                continue;
            }
            let slope = relief.normal.dot(d);
            if slope < profile.strata.bewuchs.max_steigung_grad.to_radians().cos() {
                continue;
            }
            let column = v.excavation.sample_at(grid, &base, d)?;
            let depth = column.remaining_m();
            if depth < 0.24 || (trench_case && depth < 0.65) {
                continue;
            }
            let mut grove = None;
            let mut priority = 0.0;
            if let Some(manifest) = manifest {
                let hw = biome.habitat(&weights);
                let model = |k| manifest.variant(k, actual, c.selector);
                let habitat = Habitat {
                    weights: hw.kinds,
                    density: hw.density,
                    clear_radius_m: std::array::from_fn(|i| model(i).footprint_radius_m),
                    heights_m: std::array::from_fn(|i| model(i).height_m),
                };
                let Some(site) = evaluator.review_site(c, habitat, &empty_zones)? else {
                    continue;
                };
                let variant = model(site.kind.index());
                let Some(kind_priority) = grove_priority(actual, site.kind, &variant.key) else {
                    continue;
                };
                // Actual scaled canopy + slope/road reservation from E104;
                // leave spare cleared ground for neighboring seed candidates.
                // Bound a test scene's accelerated work, not the live game.
                let clearing_radius = (site.required_clear_ref_m + 1.6).max(5.8);
                if clearing_radius > 7.2 {
                    continue;
                }
                // Selected terrestrial model must remain genuinely dry, even
                // on a mixed coastal field. Production coast owns water.
                let a = d.any_orthonormal_vector();
                let b = d.cross(a).normalize();
                let dry = (0..8).all(|i| {
                    let angle = f64::from(i) * std::f64::consts::TAU / 8.;
                    v.relief
                        .ground_radius(travel(
                            d,
                            a * angle.cos() + b * angle.sin(),
                            site.clearance_radius_m,
                            r,
                        ))
                        .is_some_and(|ground| {
                            ground - r > profile.strata.relief.kueste_hoehe_m + 0.12
                        })
                });
                if !dry {
                    continue;
                }
                priority = kind_priority * 8.0 + site.model_height_m.min(6.) * 1.2;
                grove = Some(GroveTarget {
                    candidate: c,
                    site,
                    clearing_radius,
                });
            }
            // Real exposure potential: prefer thicker multi-material cuts and
            // flat enough beds with actual candidates. No demand for a rare
            // vein when none is generated nearby.
            let rare = column.baseline.layers().iter().any(|l| l.material >= 3);
            let score = if nature_case {
                priority + weights.weight(wanted) * 12.0 + slope * 3.0
                    - (depth - 2.0).abs() * 0.7
                    - field_rank as f64 * 0.08
                    - if explicit { 0.0 } else { distance * 0.004 }
            } else {
                (if rare { 5.0 } else { 0.0 }) + depth.min(4.0) * 1.1 + slope * 2.0
                    - distance * 0.005
                    + if actual == Biome::Conifer { 2.0 } else { 0.0 }
            };
            if chosen.as_ref().is_none_or(|(best, _, _, _)| score > *best) {
                chosen = Some((score, d, actual, grove));
            }
        }
        // Nearby trench after a few genuine fields is enough for review;
        // distinct biome searches still check multiple climate regions.
        if let Some((_, _, _, target)) = chosen.as_ref() {
            // For lower-priority small shore/grass options keep searching
            // a few more genuine fields for a characteristic upright model.
            let mature =
                target.is_none_or(|g| g.site.kind.upright() && g.site.model_height_m >= 1.0);
            if field_rank >= 5 && (!nature_case || mature || field_rank >= 15) {
                break;
            }
        }
    }
    let (_, center, actual, grove) =
        chosen.ok_or("no bounded real vegetation/ice candidate for requested scene")?;
    let clearing_radius = grove.map_or(5.8, |g| g.clearing_radius);
    let trench_width = 1.8;
    // Pick a real band through one of the eight tangent directions from the
    // clearing candidate. Favor actual exposed rare material on the wall.
    let u = center.any_orthonormal_vector();
    let w = center.cross(u).normalize();
    let mut direction_choice = None;
    for i in 0..16 {
        let a = f64::from(i) * std::f64::consts::TAU / 16.0;
        let f = u * a.cos() + w * a.sin();
        let d = travel(center, f, 9.0, r);
        let col = v.excavation.sample_at(grid, &base, d)?;
        let rare = col
            .baseline
            .layers()
            .iter()
            .filter(|l| l.material >= 3)
            .count() as f64;
        let score = rare * 3.0 + col.remaining_m().min(5.0);
        if direction_choice.is_none_or(|(best, _)| score > best) {
            direction_choice = Some((score, f));
        }
    }
    let heading = direction_choice.map_or(u, |(_, f)| f);
    let side = center.cross(heading).normalize();
    let trench_from = travel(center, heading, 3.8, r);
    let trench_to = travel(center, heading, 11.8, r);
    let focus = travel(center, heading, 8.5, r);
    // Before/after eye stays on untouched ice just outside the circular
    // clearance, not 4m from the narrow lane. The original close downward
    // aim hit the near bank of snow, hiding both the cut and released flora.
    // Choose the side opposite the lane, looking diagonally ACROSS the disc
    // at its far layered wall. Exact camera/support coordinates are frozen
    // BEFORE any real heat is applied (same seed and pose in both cases).
    let approach = (-heading * 0.62 + side * 0.78).normalize();
    let rim = travel(center, approach, clearing_radius + 0.34, r);
    let scanner_close = case == "volume:scanner";
    let cam_dir = if scanner_close {
        (focus + side * (4.0 / r)).normalize()
    } else {
        rim
    };
    let cam_surface = v.sample(grid, cam_dir)?;
    let ground_cam = cam_dir * cam_surface.outer_radius_m;
    let focus_sample = v.sample(grid, focus)?;
    let look_target = if scanner_close {
        // Independent, close actual scanner level-4 read on preserved ice.
        focus * (focus_sample.ground_radius_m + focus_sample.remaining_m * 0.30)
    } else if let Some(g) = grove {
        // Actual planned model is stable in the seed. Frame the root and
        // crown together, including the surrounding ice opening, and use
        // this identical camera in the paired unthawed review.
        g.site.ground_pos + center * (g.site.model_height_m * 0.45).max(0.35)
    } else {
        let across = travel(center, -approach, clearing_radius * 0.67, r);
        let column = v.sample(grid, across)?;
        across * (column.ground_radius_m + (column.remaining_m * 0.56).max(0.9))
    };
    // Native developer flight camera: broad oblique view, not a downward
    // plan view at 24m altitude that hides walls and all horizon/light.
    let mid = travel(center, heading, if trench_case { 3.5 } else { 0. }, r);
    let flight_side = travel(mid, approach, 14.5, r);
    let fly_surface = v.sample(grid, flight_side)?;
    let flight_eye = flight_side * (fly_surface.outer_radius_m + 7.0);
    let mid_sample = v.sample(grid, mid)?;
    let flight_target = if let Some(g) = grove {
        g.site.ground_pos + center * (g.site.model_height_m * 0.40).max(0.35)
    } else {
        mid * (mid_sample.ground_radius_m + (mid_sample.remaining_m * 0.58).max(0.8))
    };
    if let (Some(g), Some(manifest)) = (grove, manifest) {
        let model = manifest.variant(g.site.kind.index(), actual, g.candidate.selector);
        info!(
            "REVIEW VOLUME GROVE PLAN candidate={:?} biome={} kind={:?} model={} direction={:?} bed={:?} height_m={:.4} scale={:.4} model_clearance_m={:.4} required_clear_ref_m={:.4} disc_m={:.4}",
            g.candidate.id,
            actual.key(),
            g.site.kind,
            model.key,
            g.candidate.direction,
            g.site.ground_pos,
            g.site.model_height_m,
            g.site.scale,
            g.site.clearance_radius_m,
            g.site.required_clear_ref_m,
            g.clearing_radius
        );
    }
    info!(
        "REVIEW VOLUME PLAN seed={} biome={} actual={} center_hex={} center_dir={:?} start_distance_m={:.3} clearing_radius_m={} trench_width_m={} cam={:?}",
        profile.seed.0,
        wanted.key(),
        actual.key(),
        grid.hex_at(center).0,
        center,
        home.anchor.distance(center) * r,
        clearing_radius,
        trench_width,
        ground_cam
    );
    let eye = ground_cam + cam_dir * world.resource::<Balancing>().bewegung.augenhoehe_m;
    let pitch = || {
        (look_target - eye)
            .normalize()
            .dot(cam_dir)
            .asin()
            .to_degrees()
    };
    let fly_pitch = (flight_target - flight_eye)
        .normalize()
        .dot(flight_eye.normalize())
        .asin()
        .to_degrees();
    info!(
        "REVIEW VOLUME COMPOSITION rim_distance_m={:.3} ground_pitch_deg={:.2} flight_pitch_deg={:.2} flight_eye={flight_eye:?} scanner_close={scanner_close}",
        center.angle_between(cam_dir) * r,
        pitch(),
        fly_pitch
    );
    for (label, d) in [
        ("clearing", center),
        ("trench", focus),
        ("ground_camera", cam_dir),
    ] {
        info!(
            "REVIEW VOLUME BEFORE {label}: {}",
            column_description(grid, v, d)
        );
    }
    Ok(Plan {
        center,
        heading,
        trench_from,
        trench_to,
        ground_cam,
        look_target,
        flight_eye,
        flight_target,
        biome: actual,
        flight,
        before,
        trench_case,
        clearing_radius,
        trench_width,
        grove,
    })
}
fn place_view(world: &mut World, plan: Plan) {
    if plan.flight {
        *world.resource_mut::<CameraMode>() = CameraMode::Fly;
        let origin = *world.resource::<WorldOrigin>();
        let eye = render_translation(plan.flight_eye, origin.0);
        let target = render_translation(plan.flight_target, origin.0);
        let up = plan.flight_eye.normalize().as_vec3();
        let mut query = world.query_filtered::<&mut Transform, With<MainCamera>>();
        if let Ok(mut cam) = query.single_mut(world) {
            *cam = Transform::from_translation(eye).looking_at(target, up);
        }
    } else {
        *world.resource_mut::<CameraMode>() = CameraMode::Walk;
        let feet = plan.ground_cam;
        let up = feet.normalize();
        let eye = feet + up * world.resource::<Balancing>().bewegung.augenhoehe_m;
        let pose = PlayerPose {
            pos: feet,
            look: (plan.look_target - eye).normalize(),
        };
        let id = world.resource::<LocalPlayer>().0;
        if let Some(me) = world.resource_mut::<Players>().get_mut(id) {
            me.pose = pose;
            me.motion.reset();
            me.using_tool = false;
            me.vehicle = None;
        }
        let epoch = world.resource::<SnapshotEpoch>().0;
        world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    }
}
/// Genuine moving developer-camera review of the same volume scene and
/// sun. A native frame sequence traverses the actual renderer's changing
/// projected LOD/ownership; it is not an animated still or fabricated cut.
fn flight_motion_direction(plan: Plan, motion: FlightMotion, t: f64, r: f64) -> DVec3 {
    let x = -23.0 + 58.0 * t;
    let lateral = 3.2 + 1.4 * (t * std::f64::consts::PI).sin();
    let offset = motion.sunward * x + motion.cross * lateral;
    travel(plan.center, offset.normalize(), offset.length(), r)
}
fn prepare_flight_motion(world: &mut World, plan: Plan) -> Result<FlightMotion, String> {
    let mut lights = world.query::<(&DirectionalLight, &GlobalTransform)>();
    let sun = lights
        .iter(world)
        .max_by(|a, b| a.0.illuminance.total_cmp(&b.0.illuminance))
        .map(|(_, x)| (x.rotation() * Vec3::Z).as_dvec3())
        .ok_or("actual sun missing")?;
    let sunward = (sun - plan.center * sun.dot(plan.center)).normalize_or(plan.heading);
    let cross = plan.center.cross(sunward).normalize();
    let mut motion = FlightMotion {
        sunward,
        cross,
        base_radius: plan.flight_eye.length(),
    };
    let grid = world.resource::<PlanetGrid>();
    let volume = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("flight volume missing")?;
    // Stay above the actual unthawed travel envelope, not in a reference
    // sphere. One bounded sample pass before heat establishes safe altitude.
    for i in 0..=48 {
        let d = flight_motion_direction(plan, motion, f64::from(i) / 48., grid.radius());
        let outer = volume
            .outer_radius(grid, d)
            .ok_or("flight sample unavailable")?;
        motion.base_radius = motion.base_radius.max(outer + 6.0);
    }
    info!(
        "REVIEW E99 FLIGHT motion plan real_sun={sun:?} start_opposite_sun={:?} altitude_radius={:.4} frames=240..1050 traverse_m=58",
        -motion.sunward, motion.base_radius
    );
    Ok(motion)
}
fn place_flight_motion(world: &mut World, plan: Plan, motion: FlightMotion, frame: u32) {
    // Camera travels from the sun-opposed rim over the real cleared disc,
    // then climbs beyond the original near radius to trigger real ownership
    // updates. Keep the final 50 frames stable for clean final capture.
    let t = (f64::from(frame.saturating_sub(240)) / 810.0).clamp(0., 1.);
    let eased = t * t * (3. - 2. * t);
    let grid = world.resource::<PlanetGrid>();
    let volume = world.resource::<IceWorld>().volume().unwrap();
    let d = flight_motion_direction(plan, motion, eased, grid.radius());
    let outer = volume
        .outer_radius(grid, d)
        .unwrap_or(motion.base_radius - 6.0);
    let height = (motion.base_radius + 8.0 * eased + 2.5 * (eased * std::f64::consts::PI).sin())
        .max(outer + 6.0);
    let eye = d * height;
    let target = plan.flight_target;
    let origin = *world.resource::<WorldOrigin>();
    *world.resource_mut::<CameraMode>() = CameraMode::Fly;
    let mut q = world.query_filtered::<&mut Transform, With<MainCamera>>();
    if let Ok(mut camera) = q.single_mut(world) {
        *camera = Transform::from_translation(render_translation(eye, origin.0))
            .looking_at(render_translation(target, origin.0), d.as_vec3());
    }
    if frame % 60 == 0 {
        use crate::planet::volume_view::VolumeFineVisible;
        let mut visible = world.query::<(&VolumeFineVisible, &Visibility)>();
        let keys = visible
            .iter(world)
            .filter(|(_, v)| **v != Visibility::Hidden)
            .map(|(m, _)| m.key)
            .collect::<std::collections::BTreeSet<_>>();
        let mut review = world.resource_mut::<VolumeReview>();
        let changed = keys
            .symmetric_difference(&review.motion_last_ownership)
            .count();
        info!(
            "REVIEW E99 FLIGHT motion frame={frame} t={t:.3} eye={eye:?} altitude_actual_m={:.3} look_sun_dot={:.4} exact_visible={} changed_owners={changed}",
            height - outer,
            (target - eye).normalize().dot(motion.sunward),
            keys.len()
        );
        review.motion_last_ownership = keys;
    }
}
fn heat_offer(v: &VolumeRound, area: f64) -> Result<ThermalHit, String> {
    // Abstract test-only accelerator. Calculate a conservative real thermal
    // offer from frozen heat+efficiency so all actual layers under this
    // footprint may clear. Never write the depth or Ledger directly.
    let family = ToolFamily::ALL
        .into_iter()
        .filter(|&f| {
            MaterialId::ALL
                .into_iter()
                .all(|m| v.profile.material(m).efficiency(f) > 0.0)
        })
        .min_by(|&a, &b| {
            let worst = |f| {
                MaterialId::ALL
                    .into_iter()
                    .map(|m| {
                        let p = v.profile.material(m);
                        p.waerme_pro_m3 / p.efficiency(f)
                    })
                    .fold(0., f64::max)
            };
            worst(a).total_cmp(&worst(b))
        })
        .ok_or("no common heat family can clear every material in fixture")?;
    let worst = MaterialId::ALL
        .into_iter()
        .map(|m| {
            let p = v.profile.material(m);
            p.waerme_pro_m3 / p.efficiency(family)
        })
        .fold(0., f64::max);
    let units = area * v.profile.strata.verteilung.max_saeule_m * worst * 1.35;
    let raw = (units * MICRO_HEAT_PER_UNIT as f64).ceil();
    if !raw.is_finite() || raw <= 0. || raw >= u64::MAX as f64 {
        return Err("fixture heat out of bounds".into());
    }
    Ok(ThermalHit {
        family,
        energy_uj: raw as u64,
    })
}
fn actually_heat(world: &mut World, plan: Plan, trench: bool) -> Result<(), String> {
    let before = world.resource::<Ledger>().earned;
    let (shape, area, dir) = if trench {
        (
            HitShape::Lane {
                from: plan.trench_from,
                to: plan.trench_to,
                width_m: plan.trench_width,
            },
            plan.trench_from.angle_between(plan.trench_to)
                * world.resource::<PlanetGrid>().radius()
                * plan.trench_width,
            (plan.trench_from + plan.trench_to).normalize(),
        )
    } else {
        (
            HitShape::Disc {
                center: plan.center,
                radius_m: plan.clearing_radius,
            },
            std::f64::consts::PI * plan.clearing_radius.powi(2),
            plan.center,
        )
    };
    let id = world.resource::<LocalPlayer>().0;
    let result: Result<(),String>=world.resource_scope(|world,mut ice:Mut<IceWorld>| {
        world.resource_scope(|world,mut ledger:Mut<Ledger>| {
            let grid=world.resource::<PlanetGrid>();
            let values=world.resource::<Balancing>();
            let v=ice.volume_mut().ok_or("volume missing in actual fixture")?;
            let thermal=heat_offer(v,area)?;
            let h=VolumeHit{surface:SurfaceHit{cause:Cause::Player(id),shape,max_area_m2:None,thermal:Some(thermal)},thermal};
            let now=std::time::Instant::now();
            let (report,receipt)=v.process(grid,values,&mut ledger,&[h])?;
            let text=column_description(grid,v,dir);
            info!("REVIEW VOLUME ACTUAL {} family={:?} energy_uj={} offered_area_m2={:.3} receipt={} deltas={} removed_total_m3={:.6} earned={:.6} cpu_ms={:.3} {}",
                if trench{"trench"}else{"clearing"},thermal.family,thermal.energy_uj,area,receipt.is_some(),report.deltas.len(),v.removed_m3(),ledger.earned,
                now.elapsed().as_secs_f64()*1000.0,text);
            let sample=v.sample(grid,dir)?;
            if sample.remaining_m>0.0 {return Err(format!("fixture center did not clear: {}",sample.remaining_m));}
            Ok(())
        })
    });
    result?;
    info!(
        "REVIEW VOLUME actual earned_delta={:.6}",
        world.resource::<Ledger>().earned - before
    );
    Ok(())
}
fn scanner_buy(world: &mut World, frame: u32) {
    let level = crate::ui::ice_scanner::level(world.resource::<Inventory>());
    if level >= 4 {
        return;
    }
    let key = crate::ui::ice_scanner::KEYS[level - 1];
    let price = world
        .resource::<IceWorld>()
        .volume()
        .and_then(|v| crate::ui::ice_scanner::price(v, key));
    if price.is_some_and(|p| world.resource::<Ledger>().money >= p) {
        let id = world.resource::<LocalPlayer>().0;
        let at = world
            .resource::<Players>()
            .get(id)
            .map(|p| p.pose.pos)
            .unwrap_or(DVec3::Y);
        world.resource_mut::<Outbox>().push(ActionKind::Buy {
            item: ItemKey {
                category: Category::Ausruestung,
                key: key.into(),
            },
            at,
        });
        info!("REVIEW VOLUME actual earned-ledger scanner purchase requested {key} frame={frame}");
    }
}
fn report(world: &mut World, plan: Plan, frame: u32) {
    let camera = {
        let mut q = world.query_filtered::<&Transform, With<MainCamera>>();
        q.single(world).ok().copied()
    };
    let visible_fine = {
        use crate::planet::volume_view::VolumeFineVisible;
        let mut q = world.query::<(&VolumeFineVisible, &Visibility)>();
        q.iter(world)
            .filter(|(_, vis)| **vis != Visibility::Hidden)
            .map(|(p, _)| p.key)
            .collect::<std::collections::BTreeSet<_>>()
    };
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume().unwrap();
    let changed = v
        .excavation
        .depth()
        .changed_keys()
        .collect::<std::collections::BTreeSet<_>>();
    let visible_changed = changed.intersection(&visible_fine).count();
    let nature = world.get_resource::<NatureViewStats>();
    let ledger = world.resource::<Ledger>();
    let level = crate::ui::ice_scanner::level(world.resource::<Inventory>());
    let scanner = camera.and_then(|c| {
        let eye = world.resource::<WorldOrigin>().absolute(c.translation);
        crate::ui::ice_scanner::direction(grid, v, eye, c.forward().as_dvec3())
            .and_then(|d| crate::ui::ice_scanner::read(grid, v, d, "atem", level))
    });
    if let Some(g) = plan.grove {
        if let Some(actual) = review_candidate(world, g.candidate.id) {
            let delta = actual.growth.ground_pos.distance(g.site.ground_pos);
            let matches = actual.growth.candidate.id == g.candidate.id
                && actual.growth.kind == g.site.kind
                && actual.biome == plan.biome
                && delta < 1e-8;
            info!(
                "REVIEW VOLUME GROVE frame={frame} expected={:?} actual_id={:?} kind={:?} model={} biome={} stage={:?} ground={:?} expected_match={matches} ground_delta_m={delta:.9} scale={:.4} mesh_parts={} inherited_visible={} (actual ECS; inspect PNG)",
                g.candidate.id,
                actual.growth.candidate.id,
                actual.growth.kind,
                actual.model_key,
                actual.biome.key(),
                actual.growth.stage,
                actual.growth.ground_pos,
                actual.growth.scale,
                actual.mesh_parts,
                actual.inherited_visible
            );
        } else {
            info!(
                "REVIEW VOLUME GROVE frame={frame} candidate={:?} expected_kind={:?} no_actual_record",
                g.candidate.id, g.site.kind
            );
        }
    }
    let home = world.resource::<HomeBase>();
    let start = v.sample(grid, home.anchor).ok();
    info!(
        "REVIEW VOLUME frame={frame} biome={} actual_removed_m3={:.6} earned={:.6} money={:.6} complete={} scanner_level={} scanner_actual={scanner:?} nature={nature:?} exact_visible={} exact_changed_visible={visible_changed}/{} starter_outer={:?}",
        plan.biome.key(),
        v.removed_m3(),
        ledger.earned,
        ledger.money,
        v.excavation.completed_count(),
        level,
        visible_fine.len(),
        changed.len(),
        start.map(|s| s.outer_radius_m)
    );
}
pub(super) fn frame(world: &mut World, frame: u32, case: &str) {
    if case == r4_motion::CASE { r4_motion::frame(world, frame); return; }
    if case.starts_with("volume:mixed") { mixed_review::frame(world, frame, case); return; }
    if grove_pair::frame(world, frame, case) { return; }
    if *world.resource::<Role>() != Role::Solo
        || *world.resource::<State<GameState>>().get() != GameState::Playing
    {
        return;
    }
    if !crate::session::volume_requested() {
        if frame == 30 {
            warn!("REVIEW VOLUME requires explicitly --volume --solo");
        }
        return;
    }
    if frame < 20 || world.resource::<VolumeReview>().failed {
        return;
    }
    if !world.resource::<VolumeReview>().started {
        world.resource_mut::<VolumeReview>().started = true;
        let seed = std::env::var("EISPLANET_REVIEW_SEED")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(42u64);
        if world.resource::<RoundInfo>().seed != seed {
            if let Err(e) = crate::session::begin_new_solo(world, seed) {
                warn!("REVIEW VOLUME fixed-seed isolated start failed: {e}");
                world.resource_mut::<VolumeReview>().failed = true;
                return;
            }
        }
        info!(
            "REVIEW VOLUME explicit test-only seed={seed}; real heat/ledger/mesh; no manual gameplay timing claim"
        );
        return;
    }
    if frame >= 35 && world.resource::<VolumeReview>().plan.is_none() {
        match choose_plan(world, case) {
            Ok(plan) => world.resource_mut::<VolumeReview>().plan = Some(plan),
            Err(e) => {
                warn!("REVIEW VOLUME scene plan failed: {e}");
                world.resource_mut::<VolumeReview>().failed = true;
                return;
            }
        }
    }
    let Some(plan) = world.resource::<VolumeReview>().plan else {
        return;
    };
    if case == "volume:flight-motion" {
        if world.resource::<VolumeReview>().flight_motion.is_none() {
            match prepare_flight_motion(world, plan) {
                Ok(motion) => world.resource_mut::<VolumeReview>().flight_motion = Some(motion),
                Err(e) => {
                    warn!("REVIEW E99 FLIGHT motion setup failed: {e}");
                    world.resource_mut::<VolumeReview>().failed = true;
                    return;
                }
            }
        }
        let motion = world.resource::<VolumeReview>().flight_motion.unwrap();
        place_flight_motion(world, plan, motion, frame);
    } else {
        place_view(world, plan);
    }
    if !plan.before && frame >= 75 && !world.resource::<VolumeReview>().clearing {
        match actually_heat(world, plan, false) {
            Ok(()) => world.resource_mut::<VolumeReview>().clearing = true,
            Err(e) => {
                warn!("REVIEW VOLUME clearing failed: {e}");
                world.resource_mut::<VolumeReview>().failed = true;
                return;
            }
        }
    }
    if !plan.before && plan.trench_case && frame >= 110 && !world.resource::<VolumeReview>().trench
    {
        match actually_heat(world, plan, true) {
            Ok(()) => world.resource_mut::<VolumeReview>().trench = true,
            Err(e) => {
                warn!("REVIEW VOLUME trench failed: {e}");
                world.resource_mut::<VolumeReview>().failed = true;
                return;
            }
        }
    }
    if !plan.before
        && frame > 115
        && frame.saturating_sub(world.resource::<VolumeReview>().last_scanner) >= 30
    {
        world.resource_mut::<VolumeReview>().last_scanner = frame;
        scanner_buy(world, frame);
    }
    if (case == "volume:scanner"
        || case == "volume:grove:flight"
        || (case.starts_with("volume:biome:") && case.ends_with(":flight")))
        && frame == 720
    {
        crate::planet::volume_view::review_scanner_meshes(world, frame);
    }
    if frame.saturating_sub(world.resource::<VolumeReview>().last_log) >= 60 {
        world.resource_mut::<VolumeReview>().last_log = frame;
        report(world, plan, frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{balancing::strata::WorldSeed, planet::regrowth::GrowthStage};
    fn world() -> World {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut ice = IceWorld::new(&grid, profile.abschluss_prozent);
        ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
        let manifest =
            NatureManifest::parse(include_str!("../assets/nature/manifest.toml")).unwrap();
        let mut world = World::new();
        world.insert_resource(values);
        world.insert_resource(grid);
        world.insert_resource(home);
        world.insert_resource(ice);
        world.insert_resource(manifest);
        world.insert_resource(Ledger::default());
        world.insert_resource(LocalPlayer(PlayerId::HOST));
        world
    }
    fn real_release(case: &str, paired: bool) {
        let mut world = world();
        let plan = choose_plan(&world, case).unwrap();
        let target = plan.grove.expect("actual planned seed candidate");
        assert!(!plan.trench_case);
        if paired {
            let before = choose_plan(&world, &format!("{case}:before")).unwrap();
            assert_eq!(before.ground_cam, plan.ground_cam);
            assert_eq!(before.look_target, plan.look_target);
            assert_eq!(before.grove.unwrap().candidate, target.candidate);
            let flight = choose_plan(&world, &format!("{case}:flight")).unwrap();
            assert_eq!(flight.grove.unwrap().candidate, target.candidate);
        }
        {
            let grid = world.resource::<PlanetGrid>();
            let volume = world.resource::<IceWorld>().volume().unwrap();
            assert!(
                volume
                    .sample(grid, target.candidate.direction)
                    .unwrap()
                    .remaining_m
                    > 0.24
            );
        }
        actually_heat(&mut world, plan, false).unwrap();
        let grid = world.resource::<PlanetGrid>();
        let volume = world.resource::<IceWorld>().volume().unwrap();
        let home = world.resource::<HomeBase>();
        let manifest = world.resource::<NatureManifest>();
        let profile = &volume.profile;
        let sampler = RegrowthSampler::new(
            profile.seed.decoration(),
            grid.radius(),
            profile.strata.bewuchs.clone(),
        )
        .unwrap();
        let biomes = BiomeSampler::new(profile, &profile.strata.biome).unwrap();
        let sample = volume.relief.sample(target.candidate.direction).unwrap();
        let weights = biomes.weights(&sample);
        let actual = weights.choose(target.candidate.selector);
        assert_eq!(actual, plan.biome);
        let hw = biomes.habitat(&weights);
        let model = |k| manifest.variant(k, actual, target.candidate.selector);
        let habitat = Habitat {
            weights: hw.kinds,
            density: hw.density,
            clear_radius_m: std::array::from_fn(|i| model(i).footprint_radius_m),
            heights_m: std::array::from_fn(|i| model(i).height_m),
        };
        let mut evaluator = RegrowthEvaluator::new(grid, volume, Some(home), &sampler);
        let release = evaluator
            .evaluate(target.candidate, habitat, &ExclusionZones::default())
            .unwrap()
            .expect("actual released candidate");
        assert_eq!(release.stage, GrowthStage::Released);
        assert_eq!(release.kind, target.site.kind);
        assert_eq!(release.ground_pos, target.site.ground_pos);
        assert_eq!(release.scale, target.site.scale);
        assert_eq!(release.clearance_radius_m, target.site.clearance_radius_m);
        assert!(world.resource::<Ledger>().earned > 0.);
        eprintln!(
            "E104/E107 actual seed42 {case} id={:?} biome={} model={} stage={:?} ground={:?} scale={:.5} disc={:.3} removed_m3={:.6}",
            target.candidate.id,
            actual.key(),
            model(release.kind.index()).key,
            release.stage,
            release.ground_pos,
            release.scale,
            plan.clearing_radius,
            volume.removed_m3()
        );
    }
    #[test]
    fn seed42_grove_plan_keeps_identity_and_releases_real_tree_after_heat() {
        real_release("volume:grove", true);
    }
    #[test]
    #[ignore = "six additional real heat fixtures; run explicitly for E107 evidence"]
    fn seed42_six_biomes_release_characteristic_real_candidates() {
        for b in Biome::ALL {
            real_release(&format!("volume:biome:{}", b.key()), false);
        }
    }
}
