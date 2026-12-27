//! E226: one real generated world, with reproducible views of Homebase, a
//! genuinely thawed coast grove, pond and the exact still-iced baseline.
//! This is an isolated native QA fixture, not a new game mode or art model.
//! Test-only accelerated heat enters the normal checked volume/ledger path.
use crate::{
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily},
    },
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::CameraMode,
    planet::{
        biomes::NatureManifest,
        coast::water_sample,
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
    session::{GameState, LocalPlayer, Players, Role, RoundInfo, SnapshotEpoch, types::*},
    tools::thermal::{MICRO_HEAT_PER_UNIT, ThermalHit},
    world_origin::{MainCamera, WorldOrigin, render_translation},
};
use bevy::diagnostic::DiagnosticsStore;
use bevy::{math::DVec3, prelude::*};

const POND_R: f64 = 4.8;
const LANE_W: f64 = 2.8;
const SEARCH_FIELDS: usize = 64;
const SEED_DEFAULT: u64 = 42;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shot {
    Before,
    Rim,
    Close,
    Base,
    Hero,
    Flight,
    Motion,
}
impl Shot {
    fn parse(case: &str) -> Option<Self> {
        match case {
            "art:before" => Some(Self::Before),
            "art:rim" => Some(Self::Rim),
            "art:close" => Some(Self::Close),
            "art:base" => Some(Self::Base),
            "art:hero" => Some(Self::Hero),
            "art:flight" => Some(Self::Flight),
            "art:motion" => Some(Self::Motion),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug)]
struct WalkView {
    feet: DVec3,
    target: DVec3,
}
#[derive(Clone, Copy, Debug)]
struct FlyView {
    eye: DVec3,
    target: DVec3,
}
#[derive(Clone, Debug)]
struct Plan {
    tree: Candidate,
    site: ReviewGrowthSite,
    model_key: String,
    grove_r: f64,
    pond: DVec3,
    pond_depth: f64,
    rim: WalkView,
    base: WalkView,
    close_dir: DVec3,
    target: DVec3,
    hero: FlyView,
    flight: FlyView,
    home_span_m: f64,
    initial_depth_m: f64,
}
#[derive(Resource, Default)]
struct ArtReview {
    started: bool,
    failed: bool,
    plan: Option<Plan>,
    prepared: usize,
    last_log: u32,
    perf: ArtPerf,
}
#[derive(Default)]
struct ArtPerf {
    frame_ms: Vec<f64>,
    render_cpu_ms: Vec<f64>,
    render_gpu_ms: Vec<f64>,
    last_cpu: Option<std::time::Instant>,
    last_gpu: Option<std::time::Instant>,
}
fn percentiles(values: &[f64]) -> Option<[f64; 3]> {
    let mut sorted: Vec<_> = values
        .iter()
        .copied()
        .filter(|x| x.is_finite() && *x > 0.)
        .collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(f64::total_cmp);
    let at = |q: f64| sorted[((q * sorted.len() as f64).ceil() as usize).saturating_sub(1)];
    Some([at(0.50), at(0.95), at(0.99)])
}
/// Sample the genuine Bevy E172 render-span CPU/GPU measurements (unique
/// timestamps) plus full frame wall time, never label the latter CPU time.
/// Unsupported hardware/absent diagnostics remain None. Fixed tail window
/// excludes actual heat preparation/asset startup; motion capture is
/// separately labeled because screenshot readback can affect frame times.
fn perf_sample(world: &mut World, frame: u32, end: u32) {
    if frame < end.saturating_sub(300).max(300) {
        return;
    }
    let wall = world.resource::<Time<Real>>().delta_secs_f64() * 1000.;
    let measurements = world.get_resource::<DiagnosticsStore>().map(|store| {
        let get = |name: &str| {
            store
                .iter()
                .find(|d| d.path().as_str() == name)
                .and_then(|d| d.measurement())
                .and_then(|m| {
                    (m.value.is_finite() && m.value > 0. && m.time.elapsed().as_secs_f64() < 2.)
                        .then_some((m.time, m.value))
                })
        };
        (
            get("render/e172_render_graph/elapsed_cpu"),
            get("render/e172_render_graph/elapsed_gpu"),
        )
    });
    let mut state = world.resource_mut::<ArtReview>();
    let perf = &mut state.perf;
    if wall.is_finite() && wall > 0. {
        perf.frame_ms.push(wall);
    }
    if let Some((cpu, gpu)) = measurements {
        if let Some((stamp, ms)) = cpu.filter(|(stamp, _)| perf.last_cpu != Some(*stamp)) {
            perf.last_cpu = Some(stamp);
            perf.render_cpu_ms.push(ms);
        }
        if let Some((stamp, ms)) = gpu.filter(|(stamp, _)| perf.last_gpu != Some(*stamp)) {
            perf.last_gpu = Some(stamp);
            perf.render_gpu_ms.push(ms);
        }
    }
    if frame == end.saturating_sub(2) {
        info!(
            "REVIEW E226 PERF candidate={} screenshot_sequence={} wall_n={} wall_p50_p95_p99_ms={:?} render_cpu_n={} render_cpu_p50_p95_p99_ms={:?} render_gpu_n={} render_gpu_p50_p95_p99_ms={:?}",
            crate::palette::e226_preview_enabled(),
            std::env::var_os("EISPLANET_REVIEW_SEQUENCE").is_some(),
            perf.frame_ms.len(),
            percentiles(&perf.frame_ms),
            perf.render_cpu_ms.len(),
            percentiles(&perf.render_cpu_ms),
            perf.render_gpu_ms.len(),
            percentiles(&perf.render_gpu_ms)
        );
    }
}
pub(super) fn install(app: &mut App, case: &str) {
    if Shot::parse(case).is_some() {
        app.init_resource::<ArtReview>();
    }
}

fn travel(d: DVec3, t: DVec3, meters: f64, radius: f64) -> DVec3 {
    let v = (t - d * d.dot(t)).normalize_or(d.any_orthonormal_vector());
    let a = meters / radius;
    (d * a.cos() + v * a.sin()).normalize()
}
fn tangent(d: DVec3, to: DVec3) -> DVec3 {
    (to - d * d.dot(to)).normalize_or(d.any_orthonormal_vector())
}
fn radial_distance(a: DVec3, b: DVec3, r: f64) -> f64 {
    a.angle_between(b) * r
}

fn dry_footprint(v: &VolumeRound, d: DVec3, r: f64, radius: f64, sea: f64) -> bool {
    let u = d.any_orthonormal_vector();
    let w = d.cross(u).normalize();
    (0..12).all(|i| {
        let a = i as f64 * std::f64::consts::TAU / 12.;
        let p = travel(d, u * a.cos() + w * a.sin(), radius, r);
        v.relief.ground_radius(p).is_some_and(|h| h > sea + 0.12)
    })
}

/// A genuine composition must have *both* an unchanged snowy rim and a
/// cleared, dry close eye outside E104's actual actor exclusion. Search
/// the real neighboring bed before ranking a tree/pond pair: a tiny
/// dry island can support a tree but not a standing player beside it.
fn camera_pair(
    grid: &PlanetGrid,
    v: &VolumeRound,
    home: &HomeBase,
    d: DVec3,
    site: ReviewGrowthSite,
    grove_r: f64,
    pond: DVec3,
    sea: f64,
    eye_height: f64,
) -> Option<(WalkView, DVec3, DVec3)> {
    let r = grid.radius();
    let toward = tangent(d, pond);
    let side = d.cross(toward).normalize();
    let pond_pos = pond * sea;
    let target = (site.ground_pos + d * (site.model_height_m * 0.50)) * 0.60 + pond_pos * 0.40;
    let close_limit = site.clearance_radius_m
        + home.spec.collision_radius_m
        + v.profile.strata.bewuchs.spieler_abstand_m;
    let minimum = ((close_limit + 0.40) * r / site.ground_pos.length()).max(2.6);
    let maximum = grove_r - 0.5;
    if minimum > maximum {
        return None;
    }
    let mut best_close: Option<(f64, DVec3)> = None;
    for i in 0..32 {
        let a = i as f64 * std::f64::consts::TAU / 32.;
        let t = toward * a.cos() + side * a.sin();
        for m in [minimum, (minimum + maximum) * 0.5, maximum] {
            let direction = travel(d, t, m, r);
            let Some(bed) = v.relief.sample(direction) else {
                continue;
            };
            let feet = direction * bed.ground_radius_m;
            if bed.ground_radius_m <= sea + 0.15
                || feet.distance(site.ground_pos) <= close_limit + 0.20
                || bed.normal.dot(direction)
                    < v.profile
                        .strata
                        .bewuchs
                        .max_steigung_grad
                        .to_radians()
                        .cos()
            {
                continue;
            }
            let eye = feet + direction * eye_height;
            let pitch = (target - eye)
                .normalize()
                .dot(direction)
                .asin()
                .to_degrees();
            if !(-55.0..=45.0).contains(&pitch) {
                continue;
            }
            let score =
                -(pitch + 5.).abs() * 0.15 - t.dot(toward).abs() * 3.0 - (m - minimum) * 0.2;
            if best_close.is_none_or(|(old, _)| score > old) {
                best_close = Some((score, direction));
            }
        }
    }
    let (_, close_dir) = best_close?;
    let mut best_rim: Option<(f64, WalkView)> = None;
    let pond_span = radial_distance(d, pond, r);
    for i in 0..24 {
        let a = i as f64 * std::f64::consts::TAU / 24.;
        let t = toward * a.cos() + side * a.sin();
        let rim_radius = grove_r + 3.0;
        let rim_dir = travel(d, t, rim_radius, r);
        if radial_distance(rim_dir, pond, r) < POND_R + 2.7 {
            continue;
        }
        // Outside the connection's capsule as well as both discs.
        let along = rim_radius * t.dot(toward);
        let lateral = rim_radius * t.dot(side).abs();
        if (0.0..pond_span).contains(&along) && lateral < LANE_W * 0.5 + 0.5 {
            continue;
        }
        let Some(z) = v.outer_radius(grid, rim_dir) else {
            continue;
        };
        let feet = rim_dir * z;
        let eye = feet + rim_dir * eye_height;
        let pitch = (target - eye).normalize().dot(rim_dir).asin().to_degrees();
        if !(-64.0..=20.).contains(&pitch) {
            continue;
        }
        let score = -(pitch + 23.).abs() - t.dot(toward).abs() * 5.;
        if best_rim.is_none_or(|(old, _)| score > old) {
            best_rim = Some((score, WalkView { feet, target }));
        }
    }
    Some((best_rim?.1, close_dir, target))
}

/// Pick a real seed candidate on the dry side and a nearby lower real bed,
/// outside the protected start corridor. Stable sorting makes all views
/// and A/B processes choose exactly the same ID, never a hand-placed tree.
fn choose_plan(world: &World) -> Result<Plan, String> {
    let grid = world.resource::<PlanetGrid>();
    let home = world.resource::<HomeBase>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("E226 needs real volume world")?;
    let manifest = world
        .get_resource::<NatureManifest>()
        .ok_or("E226 needs real nature manifest")?;
    let profile = &v.profile;
    let r = grid.radius();
    let sea = r + profile.strata.relief.kueste_hoehe_m;
    let protected =
        profile.strata.relief.start_korridor_radius_m + profile.strata.relief.start_uebergang_m;
    let sampler =
        RegrowthSampler::new(profile.seed.decoration(), r, profile.strata.bewuchs.clone())?;
    let evaluator = RegrowthEvaluator::new(grid, v, Some(home), &sampler);
    let zones = ExclusionZones::default();
    let mut fields: Vec<_> = grid
        .ids()
        .filter_map(|h| {
            let distance = radial_distance(home.anchor, grid.center(h), r);
            if distance < protected - 75. || distance > 550. {
                return None;
            }
            Some((distance, h))
        })
        .collect();
    fields.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut best: Option<(
        f64,
        Candidate,
        ReviewGrowthSite,
        String,
        f64,
        DVec3,
        f64,
        f64,
        WalkView,
        DVec3,
        DVec3,
    )> = None;
    let eye_height = world.resource::<Balancing>().bewegung.augenhoehe_m;
    for (field_rank, (_, hex)) in fields.into_iter().take(SEARCH_FIELDS).enumerate() {
        for c in sampler.candidates(grid, hex)? {
            let d = c.direction;
            let distance = radial_distance(home.anchor, d, r);
            if distance < protected + 8. || distance > 480. {
                continue;
            }
            let Some(relief) = v.relief.sample(d) else {
                continue;
            };
            let dry = relief.ground_radius_m - sea;
            if !(0.18..=3.0).contains(&dry)
                || relief.normal.dot(d)
                    < profile.strata.bewuchs.max_steigung_grad.to_radians().cos()
            {
                continue;
            }
            let weights = v.biome.weights(&relief);
            let biome = weights.choose(c.selector);
            let h = v.biome.habitat(&weights);
            let variant = |k| manifest.variant(k, biome, c.selector);
            let habitat = Habitat {
                weights: h.kinds,
                density: h.density,
                clear_radius_m: std::array::from_fn(|i| variant(i).footprint_radius_m),
                heights_m: std::array::from_fn(|i| variant(i).height_m),
            };
            let Some(site) = evaluator.review_site(c, habitat, &zones)? else {
                continue;
            };
            if !matches!(site.kind, GrowthKind::Tree | GrowthKind::Bush)
                || site.model_height_m < 0.7
            {
                continue;
            }
            let grove_r = (site.required_clear_ref_m + 2.2).max(5.8);
            if grove_r > 8.0 || !dry_footprint(v, d, r, site.clearance_radius_m, sea) {
                continue;
            }
            let depth = v.sample(grid, d)?.remaining_m;
            if depth < 0.75 {
                continue;
            }
            // Search actual neighboring relief samples, not a fabricated shoreline.
            let down =
                (relief.normal - d * relief.normal.dot(d)).normalize_or(d.any_orthonormal_vector());
            let side = d.cross(down).normalize();
            let minimum = (site.clearance_radius_m + 1.5).max(4.5);
            for j in 0..8 {
                let a = j as f64 * std::f64::consts::TAU / 8.;
                let heading = down * a.cos() + side * a.sin();
                for m in [minimum, minimum + 2., minimum + 4., minimum + 6.] {
                    if m > 15. {
                        continue;
                    }
                    let pond = travel(d, heading, m, r);
                    if radial_distance(home.anchor, pond, r) < protected + POND_R + 0.5 {
                        continue;
                    }
                    let Some(bed) = v.relief.ground_radius(pond) else {
                        continue;
                    };
                    let water = sea - bed;
                    if !(0.25..=2.3).contains(&water) {
                        continue;
                    }
                    // Ensure a real pool rather than a single wet sample.
                    let cross = pond.cross(tangent(pond, d)).normalize();
                    let wet_sides = [cross, -cross, -tangent(pond, d)]
                        .into_iter()
                        .filter(|&t| {
                            v.relief
                                .ground_radius(travel(pond, t, 2., r))
                                .is_some_and(|z| z < sea - 0.08)
                        })
                        .count();
                    if wet_sides < 2 {
                        continue;
                    }
                    let score = if site.kind == GrowthKind::Tree {
                        100.
                    } else {
                        40.
                    } + site.model_height_m.min(6.) * 3.
                        - distance * 0.25
                        - m * 0.8
                        - (water - 0.8).abs() * 2.;
                    if best.as_ref().is_none_or(|b| score > b.0) {
                        let Some((rim, close_dir, target)) =
                            camera_pair(grid, v, home, d, site, grove_r, pond, sea, eye_height)
                        else {
                            continue;
                        };
                        best = Some((
                            score,
                            c,
                            site,
                            variant(site.kind.index()).key.clone(),
                            grove_r,
                            pond,
                            water,
                            depth,
                            rim,
                            close_dir,
                            target,
                        ));
                    }
                }
            }
        }
        // Earlier nearby valid tree preferred; rest of search is bounded.
        if field_rank >= 12 && best.as_ref().is_some_and(|b| b.2.kind == GrowthKind::Tree) {
            break;
        }
    }
    let (
        _,
        tree,
        site,
        model_key,
        grove_r,
        pond,
        pond_depth,
        initial_depth_m,
        rim,
        close_dir,
        target,
    ) = best.ok_or(
        "E226 no genuine seed grove/pond with dry close and unchanged rim in bounded search",
    )?;
    let d = tree.direction;
    let toward = tangent(d, pond);
    let side = d.cross(toward).normalize();
    let base_dir = (home.point(DVec3::new(
        home.deck_half_width() + 8.,
        0.,
        home.ramp_front_z() - 5.,
    )))
    .normalize();
    let base = WalkView {
        feet: base_dir
            * v.outer_radius(grid, base_dir)
                .ok_or("E226 actual base support missing")?,
        target: home.point(DVec3::new(0., home.spec.deck_height_m + 1.8, 0.)),
    };
    let mid = (d + home.anchor).normalize();
    let span = radial_distance(home.anchor, d, r);
    let home_tangent = tangent(mid, d);
    let perpendicular = mid.cross(home_tangent).normalize();
    let hero_dir = travel(mid, perpendicular, span * 0.65, r);
    let hero_ground = v
        .outer_radius(grid, hero_dir)
        .ok_or("E226 hero support missing")?;
    let hero = FlyView {
        eye: hero_dir * (hero_ground + span * 0.68 + 12.),
        target: (home.point(DVec3::new(0., home.spec.deck_height_m + 1.5, 0.)) + target) * 0.5,
    };
    let fdir = travel(d, -toward + side * 0.75, 19., r);
    let flight = FlyView {
        eye: fdir
            * (v.outer_radius(grid, fdir)
                .ok_or("E226 flight support missing")?
                + 14.),
        target,
    };
    Ok(Plan {
        tree,
        site,
        model_key,
        grove_r,
        pond,
        pond_depth,
        rim,
        base,
        close_dir,
        target,
        hero,
        flight,
        home_span_m: span,
        initial_depth_m,
    })
}

fn thermal_budget(v: &VolumeRound, area: f64) -> Result<ThermalHit, String> {
    let family = ToolFamily::ALL
        .into_iter()
        .filter(|&f| {
            MaterialId::ALL
                .into_iter()
                .all(|m| v.profile.material(m).efficiency(f) > 0.)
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
        .ok_or("E226 no common heat family")?;
    let worst = MaterialId::ALL
        .into_iter()
        .map(|m| {
            let p = v.profile.material(m);
            p.waerme_pro_m3 / p.efficiency(family)
        })
        .fold(0., f64::max);
    let amount = (area
        * v.profile.strata.verteilung.max_saeule_m
        * worst
        * 1.5
        * MICRO_HEAT_PER_UNIT as f64)
        .ceil();
    if !amount.is_finite() || !(1.0..u64::MAX as f64).contains(&amount) {
        return Err("E226 fixture heat cannot be encoded".into());
    }
    Ok(ThermalHit {
        family,
        energy_uj: amount as u64,
    })
}
fn prepare_step(world: &mut World, p: &Plan, step: usize) -> Result<(), String> {
    let (label, shape, point, area) = match step {
        0 => (
            "grove",
            HitShape::Disc {
                center: p.tree.direction,
                radius_m: p.grove_r,
            },
            p.tree.direction,
            std::f64::consts::PI * p.grove_r.powi(2),
        ),
        1 => (
            "pond",
            HitShape::Disc {
                center: p.pond,
                radius_m: POND_R,
            },
            p.pond,
            std::f64::consts::PI * POND_R.powi(2),
        ),
        2 => (
            "connection",
            HitShape::Lane {
                from: p.tree.direction,
                to: p.pond,
                width_m: LANE_W,
            },
            (p.tree.direction + p.pond).normalize(),
            radial_distance(
                p.tree.direction,
                p.pond,
                world.resource::<PlanetGrid>().radius(),
            ) * LANE_W
                + std::f64::consts::PI * (LANE_W / 2.).powi(2),
        ),
        _ => return Err("E226 invalid prep step".into()),
    };
    let id = world.resource::<LocalPlayer>().0;
    world.resource_scope(|world,mut ice:Mut<IceWorld>|world.resource_scope(
        |world,mut ledger:Mut<Ledger>|{
            let grid=world.resource::<PlanetGrid>();
            let values=world.resource::<Balancing>();
            let v=ice.volume_mut().ok_or("E226 volume disappeared")?;
            let thermal=thermal_budget(v,area)?;
            let previous=v.removed_m3();
            let hit=VolumeHit{surface:SurfaceHit{cause:Cause::Player(id),shape,
                max_area_m2:None,thermal:Some(thermal)},thermal};
            let begin=std::time::Instant::now();
            let (report,receipt)=v.process(grid,values,&mut ledger,&[hit])?;
            let sample=v.sample(grid,point)?;
            info!("REVIEW E226 prep={label} test_only=true family={:?} area_m2={area:.4} energy_uj={} receipt={} delta_fields={} removed_delta_m3={:.6} removed_total_m3={:.6} ledger_earned={:.6} remaining_m={:.4} cpu_ms={:.3}",
                thermal.family,thermal.energy_uj,receipt.is_some(),report.deltas.len(),
                v.removed_m3()-previous,v.removed_m3(),ledger.earned,
                sample.remaining_m,begin.elapsed().as_secs_f64()*1000.);
            if sample.remaining_m!=0. {return Err(format!("E226 {label} did not fully clear"));}
            if step<2 && v.removed_m3()<=previous {return Err(format!("E226 {label} no actual new removal"));}
            if step==1 && water_sample(&v.profile,v.relief.start_direction(),p.pond,&sample).is_none(){
                return Err("E226 pond is not genuine E108 water".into());
            }
            Ok(())
        }))
}

fn walk(world: &mut World, view: WalkView) {
    *world.resource_mut::<CameraMode>() = CameraMode::Walk;
    let eye =
        view.feet + view.feet.normalize() * world.resource::<Balancing>().bewegung.augenhoehe_m;
    let pose = PlayerPose {
        pos: view.feet,
        look: (view.target - eye).normalize(),
    };
    let id = world.resource::<LocalPlayer>().0;
    if let Some(p) = world.resource_mut::<Players>().get_mut(id) {
        p.pose = pose;
        p.motion.reset();
        p.using_tool = false;
        p.vehicle = None;
    }
    let epoch = world.resource::<SnapshotEpoch>().0;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
}
fn fly(world: &mut World, view: FlyView) {
    *world.resource_mut::<CameraMode>() = CameraMode::Fly;
    let origin = *world.resource::<WorldOrigin>();
    let mut q = world.query_filtered::<&mut Transform, With<MainCamera>>();
    if let Ok(mut camera) = q.single_mut(world) {
        *camera = Transform::from_translation(render_translation(view.eye, origin.0)).looking_at(
            render_translation(view.target, origin.0),
            view.eye.normalize().as_vec3(),
        );
    }
}
fn place(
    world: &mut World,
    plan: &Plan,
    shot: Shot,
    frame: u32,
    end: u32,
    prepared: usize,
) -> Result<(), String> {
    match shot {
        Shot::Before | Shot::Rim => walk(world, plan.rim),
        Shot::Base => walk(world, plan.base),
        Shot::Hero => fly(world, plan.hero),
        Shot::Flight => fly(world, plan.flight),
        Shot::Close if prepared == 3 => {
            let grid = world.resource::<PlanetGrid>();
            let v = world
                .resource::<IceWorld>()
                .volume()
                .ok_or("E226 volume missing")?;
            let s = v.sample(grid, plan.close_dir)?;
            if s.remaining_m > 0.
                || water_sample(&v.profile, v.relief.start_direction(), plan.close_dir, &s)
                    .is_some()
            {
                return Err("E226 close view lacks cleared dry support".into());
            }
            let feet = plan.close_dir * s.outer_radius_m;
            walk(
                world,
                WalkView {
                    feet,
                    target: plan.target,
                },
            );
        }
        Shot::Close => walk(world, plan.rim),
        Shot::Motion => {
            let grid = world.resource::<PlanetGrid>();
            let v = world
                .resource::<IceWorld>()
                .volume()
                .ok_or("E226 motion volume missing")?;
            let t = (f64::from(frame.saturating_sub(270))
                / f64::from(end.saturating_sub(310).max(1)))
            .clamp(0., 1.);
            let t = t * t * (3. - 2. * t);
            let d = plan.tree.direction;
            let toward = tangent(d, plan.pond);
            let side = d.cross(toward).normalize();
            let a = -0.65 + t * 1.25;
            let camera_dir = travel(
                d,
                -toward * a.cos() + side * a.sin(),
                19. + 20. * t,
                grid.radius(),
            );
            let h = v
                .outer_radius(grid, camera_dir)
                .ok_or("E226 motion support missing")?;
            let eye = camera_dir * (h + 14. + 10. * t);
            fly(
                world,
                FlyView {
                    eye,
                    target: plan.target,
                },
            );
        }
    }
    Ok(())
}
fn report(world: &mut World, plan: &Plan, shot: Shot, frame: u32) {
    let (seed, removed, pond, tree, outer) = {
        let grid = world.resource::<PlanetGrid>();
        let v = world
            .resource::<IceWorld>()
            .volume()
            .expect("actual E226 volume");
        let p = v.sample(grid, plan.pond).expect("pond sample");
        let t = v.sample(grid, plan.tree.direction).expect("grove sample");
        let rim = v
            .sample(grid, plan.rim.feet.normalize())
            .expect("rim sample");
        let water = water_sample(&v.profile, v.relief.start_direction(), plan.pond, &p)
            .map_or(0., |w| w.depth_m);
        (
            v.profile.seed.0,
            v.removed_m3(),
            water,
            t.remaining_m,
            rim.outer_radius_m,
        )
    };
    let stats = world
        .get_resource::<NatureViewStats>()
        .cloned()
        .unwrap_or_default();
    let candidate = review_candidate(world, plan.tree.id);
    let meshes = candidate.as_ref().map_or(0, |r| r.mesh_parts);
    let visible = candidate.as_ref().is_some_and(|r| r.inherited_visible);
    let model = candidate.as_ref().map_or("none", |r| r.model_key.as_str());
    let stage = candidate.as_ref().map(|r| r.growth.stage);
    let camera = {
        let mut q = world.query_filtered::<&Transform, With<MainCamera>>();
        q.single(world).ok().copied()
    };
    let actual_eye = camera.map(|c| world.resource::<WorldOrigin>().absolute(c.translation));
    let actual_look = camera.map(|c| c.forward().as_dvec3());
    info!(
        "REVIEW E226 frame={frame} shot={shot:?} candidate={} seed={seed} removed_m3={removed:.6} tree_remaining_m={tree:.4} water_depth_m={pond:.4} rim_support_gap_m={:.6} candidate_id={:?} model_expected={} model_actual={model} stage={stage:?} inherited_visible={visible} mesh_parts={meshes} released={} instances={} eye={actual_eye:?} look={actual_look:?}",
        crate::palette::e226_preview_enabled(),
        plan.rim.feet.length() - outer,
        plan.tree.id,
        plan.model_key,
        stats.released_candidates,
        stats.spawned_instances
    );
}

pub(super) fn frame(world: &mut World, frame: u32, end: u32, case: &str) {
    let Some(shot) = Shot::parse(case) else {
        return;
    };
    if *world.resource::<Role>() != Role::Solo
        || *world.resource::<State<GameState>>().get() != GameState::Playing
    {
        return;
    }
    if !crate::session::volume_requested() || frame < 20 {
        return;
    }
    if world.resource::<ArtReview>().failed {
        return;
    }
    let result = (|| -> Result<(), String> {
        if !world.resource::<ArtReview>().started {
            world.resource_mut::<ArtReview>().started = true;
            let seed = std::env::var("EISPLANET_REVIEW_SEED")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(SEED_DEFAULT);
            if world.resource::<RoundInfo>().seed != seed {
                crate::session::begin_new_solo(world, seed)?;
            }
            info!(
                "REVIEW E226 isolated seed={seed}, genuine accelerated heat/ledger, no gameplay timing claim"
            );
            return Ok(());
        }
        if frame >= 35 && world.resource::<ArtReview>().plan.is_none() {
            let plan = choose_plan(world)?;
            info!(
                "REVIEW E226 PLAN tree={:?} model={} scale={:.4} height_m={:.4} tree_dir={:?} initial_m={:.4} grove_radius={:.3} pond_dir={:?} expected_depth_m={:.4} home_span_m={:.3} rim={:?} hero={:?} flight={:?}",
                plan.tree.id,
                plan.model_key,
                plan.site.scale,
                plan.site.model_height_m,
                plan.tree.direction,
                plan.initial_depth_m,
                plan.grove_r,
                plan.pond,
                plan.pond_depth,
                plan.home_span_m,
                plan.rim,
                plan.hero,
                plan.flight
            );
            world.resource_mut::<ArtReview>().plan = Some(plan);
        }
        let Some(plan) = world.resource::<ArtReview>().plan.clone() else {
            return Ok(());
        };
        let prep = world.resource::<ArtReview>().prepared;
        // Exact same optical scene preparation for all "after" views; the
        // intact Before case deliberately never modifies a column or wallet.
        if shot != Shot::Before && prep < 3 && frame >= 75 + prep as u32 * 40 {
            prepare_step(world, &plan, prep)?;
            world.resource_mut::<ArtReview>().prepared += 1;
        }
        let prep = world.resource::<ArtReview>().prepared;
        place(world, &plan, shot, frame, end, prep)?;
        if shot == Shot::Before || prep == 3 {
            perf_sample(world, frame, end);
        }
        if frame.saturating_sub(world.resource::<ArtReview>().last_log) >= 60 {
            world.resource_mut::<ArtReview>().last_log = frame;
            report(world, &plan, shot, frame);
        }
        Ok(())
    })();
    if let Err(e) = result {
        warn!("REVIEW E226 failed: {e}");
        world.resource_mut::<ArtReview>().failed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{balancing::strata::WorldSeed, planet::regrowth::GrowthStage};

    fn test_world() -> World {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(SEED_DEFAULT), &values.welt)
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

    #[test]
    #[ignore = "explicit E226 QA: real generated coast search and large checked heat preparation"]
    fn representative_seed_has_real_tree_water_and_unchanged_rim() {
        let mut w = test_world();
        let p = choose_plan(&w).unwrap();
        let repeat = choose_plan(&w).unwrap();
        assert_eq!(repeat.tree, p.tree);
        assert_eq!(repeat.pond, p.pond);
        assert_eq!(repeat.rim.feet, p.rim.feet);
        assert_eq!(repeat.rim.target, p.rim.target);
        let before = w
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .sample(w.resource::<PlanetGrid>(), p.tree.direction)
            .unwrap();
        assert!(before.remaining_m > 0.75);
        for i in 0..3 {
            prepare_step(&mut w, &p, i).unwrap();
        }
        let grid = w.resource::<PlanetGrid>();
        let v = w.resource::<IceWorld>().volume().unwrap();
        let home = w.resource::<HomeBase>();
        let manifest = w.resource::<NatureManifest>();
        let sampler = RegrowthSampler::new(
            v.profile.seed.decoration(),
            grid.radius(),
            v.profile.strata.bewuchs.clone(),
        )
        .unwrap();
        let relief = v.relief.sample(p.tree.direction).unwrap();
        let weights = v.biome.weights(&relief);
        let biome = weights.choose(p.tree.selector);
        let h = v.biome.habitat(&weights);
        let model = |k| manifest.variant(k, biome, p.tree.selector);
        let habitat = Habitat {
            weights: h.kinds,
            density: h.density,
            clear_radius_m: std::array::from_fn(|i| model(i).footprint_radius_m),
            heights_m: std::array::from_fn(|i| model(i).height_m),
        };
        let mut evaluator = RegrowthEvaluator::new(grid, v, Some(home), &sampler);
        let actual = evaluator
            .evaluate(p.tree, habitat, &ExclusionZones::default())
            .unwrap()
            .unwrap();
        assert_eq!(actual.stage, GrowthStage::Released);
        assert_eq!(actual.ground_pos, p.site.ground_pos);
        assert_eq!(actual.scale, p.site.scale);
        let water = v.sample(grid, p.pond).unwrap();
        assert_eq!(water.remaining_m, 0.);
        assert!(
            water_sample(&v.profile, v.relief.start_direction(), p.pond, &water)
                .unwrap()
                .depth_m
                > 0.25
        );
        let rim = v.sample(grid, p.rim.feet.normalize()).unwrap();
        assert!((rim.outer_radius_m - p.rim.feet.length()).abs() < 1e-6);
        let close = v.sample(grid, p.close_dir).unwrap();
        assert_eq!(close.remaining_m, 0.);
        assert!(
            water_sample(&v.profile, v.relief.start_direction(), p.close_dir, &close).is_none()
        );
        let close_actor = crate::planet::regrowth::ActorZone {
            position: p.close_dir * close.outer_radius_m,
            radius_m: home.spec.collision_radius_m,
        };
        let close_zones = ExclusionZones {
            players: vec![close_actor],
            ..default()
        };
        assert!(actual.visible(&v.profile.strata.bewuchs, &close_zones));
        assert!(w.resource::<Ledger>().earned > 0.);
        eprintln!(
            "E226 real seed42 tree={:?} model={} home_span={:.4} initial_depth={:.4} pond={:.4} removed={:.6}",
            p.tree.id,
            p.model_key,
            p.home_span_m,
            p.initial_depth_m,
            p.pond_depth,
            v.removed_m3()
        );
    }
}
