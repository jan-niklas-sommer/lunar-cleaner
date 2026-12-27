//! E107 review-only real ecotone. The normal generator/renderer is unchanged.
//! Select two naturally chosen sites in different neighboring fields, with
//! overlapping continuous climate weights, then release through E97/E101.
use super::*;
use crate::planet::biomes::BiomeWeights;
use crate::planet::regrowth::GrowthStage;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
struct Site {
    candidate: Candidate,
    actual: Biome,
    weights: BiomeWeights,
    habitat: Habitat,
    geometry: ReviewGrowthSite,
}
#[derive(Clone, Copy, Debug)]
struct MixedPlan {
    pair: [Site; 2],
    review: Plan,
    distance_m: f64,
    max_l1_step: f64,
    boundary_l1: f64,
    boundary_width_m: f64,
}
#[derive(Resource, Default)]
struct MixedReview {
    seeded: bool,
    plan: Option<MixedPlan>,
    cut: bool,
    failed: bool,
}
pub(super) fn install(app: &mut App) {
    app.init_resource::<MixedReview>();
}

fn weights_at(v: &VolumeRound, sampler: &BiomeSampler, direction: DVec3) -> Option<BiomeWeights> {
    v.relief.sample(direction).map(|s| sampler.weights(&s))
}
fn l1(a: BiomeWeights, b: BiomeWeights) -> f64 {
    a.weights
        .into_iter()
        .zip(b.weights)
        .map(|(x, y)| (x - y).abs())
        .sum()
}
/// Exact actual body-space climate across the same global edge. Hex is used
/// only to identify the crossing, never as an input to climate weights.
fn continuity(
    grid: &PlanetGrid,
    v: &VolumeRound,
    climate: &BiomeSampler,
    a: Site,
    b: Site,
) -> Option<(f64, f64, f64)> {
    let direction = |t: f64| {
        a.candidate
            .direction
            .lerp(b.candidate.direction, t)
            .normalize()
    };
    let distance = a.candidate.direction.angle_between(b.candidate.direction) * grid.radius();
    let count = (distance / 0.125).ceil().max(16.) as usize;
    let mut previous = a.weights;
    let mut max_step = 0f64;
    for i in 1..=count {
        let t = i as f64 / count as f64;
        let w = weights_at(v, climate, direction(t))?;
        if (w.weights.iter().sum::<f64>() - 1.).abs() > 1e-8
            || w.weight(a.actual) < 0.04
            || w.weight(b.actual) < 0.04
        {
            return None;
        }
        max_step = max_step.max(l1(previous, w));
        previous = w;
    }
    let (mut lo, mut hi) = (0., 1.);
    // Shrink the real crossing bracket to <1mm, compare climate immediately
    // across it (including a genuine HexId identity switch).
    for _ in 0..24 {
        let m = (lo + hi) * 0.5;
        let h = grid.hex_at_from(a.candidate.hex, direction(m));
        if h == a.candidate.hex {
            lo = m;
        } else {
            hi = m;
        }
    }
    if grid.hex_at_from(a.candidate.hex, direction(lo)) != a.candidate.hex
        || grid.hex_at_from(b.candidate.hex, direction(hi)) != b.candidate.hex
    {
        return None;
    }
    let width = direction(lo).distance(direction(hi)) * grid.radius();
    let boundary = l1(
        weights_at(v, climate, direction(lo))?,
        weights_at(v, climate, direction(hi))?,
    );
    (max_step < 0.20 && boundary < 0.005 && width < 0.001).then_some((max_step, boundary, width))
}

fn actual_sites(
    grid: &PlanetGrid,
    home: &HomeBase,
    v: &VolumeRound,
    manifest: &NatureManifest,
    climate: &BiomeSampler,
    sampler: &RegrowthSampler,
    hex: HexId,
) -> Result<Vec<Site>, String> {
    let profile = &v.profile;
    let evaluator = RegrowthEvaluator::new(grid, v, Some(home), sampler);
    let r = grid.radius();
    let outer_start =
        profile.strata.relief.start_korridor_radius_m + profile.strata.relief.start_uebergang_m;
    let mut sites = Vec::new();
    // Only sites close enough to an actual edge to participate in the pair.
    let c = grid.center(hex);
    let corners = grid.corners(hex);
    let inradius = (0..corners.len())
        .map(|i| c.angle_between((corners[i] + corners[(i + 1) % corners.len()]).normalize()) * r)
        .fold(f64::INFINITY, f64::min);
    for candidate in sampler.candidates(grid, hex)? {
        let d = candidate.direction;
        if c.angle_between(d) * r < inradius - 9.0 || home.anchor.distance(d) * r < outer_start + 4.
        {
            continue;
        }
        let Some(relief) = v.relief.sample(d) else {
            continue;
        };
        if relief.ground_radius_m - r <= profile.strata.relief.kueste_hoehe_m + 0.12 {
            continue;
        }
        let weights = climate.weights(&relief);
        let actual = weights.choose(candidate.selector);
        if weights.weight(actual) < 0.10
            || !Biome::ALL
                .into_iter()
                .any(|b| b != actual && weights.weight(b) >= 0.10)
        {
            continue;
        }
        let hw = climate.habitat(&weights);
        let model = |k| manifest.variant(k, actual, candidate.selector);
        let habitat = Habitat {
            weights: hw.kinds,
            density: hw.density,
            clear_radius_m: std::array::from_fn(|i| model(i).footprint_radius_m),
            heights_m: std::array::from_fn(|i| model(i).height_m),
        };
        let Some(geometry) =
            evaluator.review_site(candidate, habitat, &ExclusionZones::default())?
        else {
            continue;
        };
        // Surface still icy, actual selected material volume must be removed.
        if v.sample(grid, d)?.remaining_m <= 0.24
            || geometry.model_height_m < 0.45
            || geometry.required_clear_ref_m > 5.6
        {
            continue;
        }
        // Terrain/coast clearance is the same actual frozen relief, not a
        // selected biome name used as a substitute for land eligibility.
        let u = d.any_orthonormal_vector();
        let w = d.cross(u).normalize();
        let dry = (0..8).all(|i| {
            let a = f64::from(i) * std::f64::consts::TAU / 8.;
            v.relief
                .ground_radius(travel(
                    d,
                    u * a.cos() + w * a.sin(),
                    geometry.clearance_radius_m,
                    r,
                ))
                .is_some_and(|g| g - r > profile.strata.relief.kueste_hoehe_m + 0.12)
        });
        if dry {
            sites.push(Site {
                candidate,
                actual,
                weights,
                habitat,
                geometry,
            });
        }
    }
    Ok(sites)
}
fn choose(world: &World, case: &str) -> Result<MixedPlan, String> {
    let grid = world.resource::<PlanetGrid>();
    let home = world.resource::<HomeBase>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("mixed requires real volume")?;
    let manifest = world.resource::<NatureManifest>();
    let profile = &v.profile;
    let r = grid.radius();
    let climate = BiomeSampler::new(profile, &profile.strata.biome)?;
    let sampler =
        RegrowthSampler::new(profile.seed.decoration(), r, profile.strata.bewuchs.clone())?;
    // Bounded search over coarse field centres, then only candidate lists for
    // up to 48 promising fields and their actual neighboring hexes. No global
    // per-cell sampling/placement or world-profile modifications.
    let mut ranked = Vec::new();
    for h in grid.ids() {
        let d = grid.center(h);
        let Some(w) = weights_at(v, &climate, d) else {
            continue;
        };
        let mut ws = w.weights;
        ws.sort_by(|a, b| b.total_cmp(a));
        if ws[1] >= 0.14 {
            ranked.push((-ws[1] + home.anchor.distance(d) * 0.004, h));
        }
    }
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut cache = BTreeMap::<HexId, Vec<Site>>::new();
    let mut best: Option<(f64, Site, Site, DVec3, f64, f64, f64, f64, f64)> = None;
    let chord_max = (8.0 / r).powi(2);
    for (rank, (_, h)) in ranked.into_iter().take(48).enumerate() {
        if !cache.contains_key(&h) {
            cache.insert(
                h,
                actual_sites(grid, home, v, manifest, &climate, &sampler, h)?,
            );
        }
        for &n in grid.neighbors(h) {
            if !cache.contains_key(&n) {
                cache.insert(
                    n,
                    actual_sites(grid, home, v, manifest, &climate, &sampler, n)?,
                );
            }
            for &a in &cache[&h] {
                for &b in &cache[&n] {
                    if a.actual == b.actual
                        || a.candidate
                            .direction
                            .distance_squared(b.candidate.direction)
                            > chord_max
                        || a.weights.weight(b.actual) < 0.09
                        || b.weights.weight(a.actual) < 0.09
                    {
                        continue;
                    }
                    let ga = a.geometry;
                    let gb = b.geometry;
                    if !(ga.kind.upright() || gb.kind.upright()) {
                        continue;
                    }
                    let ma = manifest.variant(ga.kind.index(), a.actual, a.candidate.selector);
                    let mb = manifest.variant(gb.kind.index(), b.actual, b.candidate.selector);
                    if ma.key == mb.key {
                        continue;
                    }
                    let distance = a.candidate.direction.angle_between(b.candidate.direction) * r;
                    // No canopy/footprint overlap even if both candidates clear.
                    if distance < ga.clearance_radius_m + gb.clearance_radius_m + 0.30 {
                        continue;
                    }
                    let center = (a.candidate.direction + b.candidate.direction).normalize();
                    let disc = (center.angle_between(a.candidate.direction) * r
                        + ga.required_clear_ref_m)
                        .max(
                            center.angle_between(b.candidate.direction) * r
                                + gb.required_clear_ref_m,
                        )
                        + 0.75;
                    if disc > 9.0 || disc < 2.8 {
                        continue;
                    }
                    let stature = ga.model_height_m.min(5.) + gb.model_height_m.min(5.);
                    let distinct = if ga.kind != gb.kind { 2. } else { 1. };
                    let shared = a.weights.weight(b.actual).min(b.weights.weight(a.actual));
                    let score = stature + distinct + shared * 6. - disc * 0.35 - rank as f64 * 0.02;
                    if best.is_some_and(|q| q.0 >= score) {
                        continue;
                    }
                    let Some((maxstep, boundary, width)) = continuity(grid, v, &climate, a, b)
                    else {
                        continue;
                    };
                    best = Some((
                        score, a, b, center, disc, distance, maxstep, boundary, width,
                    ));
                }
            }
        }
        if rank >= 3
            && best
                .as_ref()
                .is_some_and(|q| q.1.geometry.model_height_m.max(q.2.geometry.model_height_m) > 1.0)
        {
            break;
        }
    }
    let (_, a, b, center, clearing_radius, distance_m, max_l1_step, boundary_l1, boundary_width_m) =
        best.ok_or("no bounded real mixed-biome neighbor pair")?;
    // Two cameras face the same pair from a tangent perpendicular to the
    // line between candidates. Pick the higher untouched rim to see both.
    let heading = (b.candidate.direction - a.candidate.direction)
        .reject_from_normalized(center)
        .normalize_or(center.any_orthonormal_vector());
    let side = center.cross(heading).normalize();
    let rim = |s: f64| travel(center, side * s, clearing_radius + 0.35, r);
    let r1 = rim(1.);
    let r2 = rim(-1.);
    let s1 = v.sample(grid, r1)?;
    let s2 = v.sample(grid, r2)?;
    let (cam_dir, cam_outer, approach) = if s1.outer_radius_m >= s2.outer_radius_m {
        (r1, s1.outer_radius_m, side)
    } else {
        (r2, s2.outer_radius_m, -side)
    };
    let target = (a.geometry.ground_pos + b.geometry.ground_pos) * 0.5
        + center * (0.38 * a.geometry.model_height_m.max(b.geometry.model_height_m)).max(0.35);
    let fly_dir = travel(center, approach, clearing_radius + 12.0, r);
    let fly_outer = v.sample(grid, fly_dir)?.outer_radius_m;
    let review = Plan {
        center,
        heading,
        trench_from: center,
        trench_to: center,
        ground_cam: cam_dir * cam_outer,
        look_target: target,
        flight_eye: fly_dir * (fly_outer + 9.0),
        flight_target: target,
        biome: a.actual,
        flight: case.ends_with(":flight"),
        before: case.ends_with(":before"),
        trench_case: false,
        clearing_radius,
        trench_width: 0.,
        grove: None,
    };
    for (i, site) in [a, b].into_iter().enumerate() {
        let model = manifest.variant(
            site.geometry.kind.index(),
            site.actual,
            site.candidate.selector,
        );
        info!(
            "REVIEW MIX PLAN i={i} id={:?} hex={} biome={} kind={:?} model={} weights={:?} ground={:?} clearance_m={:.4} scale={:.5}",
            site.candidate.id,
            site.candidate.hex.0,
            site.actual.key(),
            site.geometry.kind,
            model.key,
            site.weights.weights,
            site.geometry.ground_pos,
            site.geometry.clearance_radius_m,
            site.geometry.scale
        );
    }
    info!(
        "REVIEW MIX EDGE a={} b={} distance_m={distance_m:.6} disc_m={clearing_radius:.6} max_sample_l1={max_l1_step:.9} boundary_l1={boundary_l1:.12} boundary_width_m={boundary_width_m:.12} center={center:?}",
        a.candidate.hex.0, b.candidate.hex.0
    );
    Ok(MixedPlan {
        pair: [a, b],
        review,
        distance_m,
        max_l1_step,
        boundary_l1,
        boundary_width_m,
    })
}

fn observed(world: &World, p: MixedPlan, frame: u32) {
    for (i, s) in p.pair.into_iter().enumerate() {
        if let Some(actual) = review_candidate(world, s.candidate.id) {
            let delta = actual.growth.ground_pos.distance(s.geometry.ground_pos);
            let expected = actual.growth.candidate.id == s.candidate.id
                && actual.biome == s.actual
                && actual.growth.kind == s.geometry.kind
                && delta < 1e-8;
            info!(
                "REVIEW MIX ACTUAL frame={frame} i={i} id={:?} hex={} biome={} model={} stage={:?} ground={:?} match={expected} ground_delta_m={delta:.9} scale={:.5} mesh_parts={} visible={}",
                actual.growth.candidate.id,
                actual.growth.candidate.hex.0,
                actual.biome.key(),
                actual.model_key,
                actual.growth.stage,
                actual.growth.ground_pos,
                actual.growth.scale,
                actual.mesh_parts,
                actual.inherited_visible
            );
        } else {
            info!(
                "REVIEW MIX ACTUAL frame={frame} i={i} id={:?} no_actual_record",
                s.candidate.id
            );
        }
    }
    let v = world.resource::<IceWorld>().volume().unwrap();
    let ledger = world.resource::<Ledger>();
    info!(
        "REVIEW MIX FRAME frame={frame} removed_m3={:.6} earned={:.6} money={:.6} distance_m={:.6} max_sample_l1={:.9} boundary_l1={:.12} boundary_width_m={:.12} nature={:?}",
        v.removed_m3(),
        ledger.earned,
        ledger.money,
        p.distance_m,
        p.max_l1_step,
        p.boundary_l1,
        p.boundary_width_m,
        world.get_resource::<NatureViewStats>()
    );
}
pub(super) fn frame(world: &mut World, frame: u32, case: &str) {
    if *world.resource::<Role>() != Role::Solo
        || *world.resource::<State<GameState>>().get() != GameState::Playing
        || !crate::session::volume_requested()
        || frame < 20
        || world.resource::<MixedReview>().failed
    {
        return;
    }
    if !world.resource::<MixedReview>().seeded {
        world.resource_mut::<MixedReview>().seeded = true;
        let seed = std::env::var("EISPLANET_REVIEW_SEED")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(42u64);
        if world.resource::<RoundInfo>().seed != seed
            && let Err(e) = crate::session::begin_new_solo(world, seed)
        {
            warn!("REVIEW MIX FAILED seed {e}");
            world.resource_mut::<MixedReview>().failed = true;
        }
        return;
    }
    if frame >= 35 && world.resource::<MixedReview>().plan.is_none() {
        match choose(world, case) {
            Ok(plan) => world.resource_mut::<MixedReview>().plan = Some(plan),
            Err(e) => {
                warn!("REVIEW MIX FAILED plan {e}");
                world.resource_mut::<MixedReview>().failed = true;
                return;
            }
        }
    }
    let Some(plan) = world.resource::<MixedReview>().plan else {
        return;
    };
    place_view(world, plan.review);
    if !plan.review.before && frame >= 75 && !world.resource::<MixedReview>().cut {
        match actually_heat(world, plan.review, false) {
            Ok(()) => world.resource_mut::<MixedReview>().cut = true,
            Err(e) => {
                warn!("REVIEW MIX FAILED cut {e}");
                world.resource_mut::<MixedReview>().failed = true;
                return;
            }
        }
    }
    if frame % 60 == 0 {
        observed(world, plan, frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::balancing::strata::WorldSeed;
    #[test]
    fn real_seed42_cross_hex_ecotone_raster_free_climate_and_both_released() {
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
        let plan = choose(&world, "volume:mixed").unwrap();
        let other = choose(&world, "volume:mixed:flight").unwrap();
        assert_eq!(
            plan.pair.map(|s| s.candidate),
            other.pair.map(|s| s.candidate)
        );
        assert_ne!(plan.pair[0].candidate.hex, plan.pair[1].candidate.hex);
        assert_ne!(plan.pair[0].actual, plan.pair[1].actual);
        assert!(
            plan.boundary_l1 < 0.005 && plan.boundary_width_m > 0. && plan.boundary_width_m < 0.001
        );
        for s in plan.pair {
            let grid = world.resource::<PlanetGrid>();
            let v = world.resource::<IceWorld>().volume().unwrap();
            assert!(v.sample(grid, s.candidate.direction).unwrap().remaining_m > 0.24);
        }
        actually_heat(&mut world, plan.review, false).unwrap();
        let grid = world.resource::<PlanetGrid>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        let home = world.resource::<HomeBase>();
        let sampler = RegrowthSampler::new(
            v.profile.seed.decoration(),
            grid.radius(),
            v.profile.strata.bewuchs.clone(),
        )
        .unwrap();
        let mut evaluator = RegrowthEvaluator::new(grid, v, Some(home), &sampler);
        for s in plan.pair {
            let release = evaluator
                .evaluate(s.candidate, s.habitat, &ExclusionZones::default())
                .unwrap()
                .expect("actual released mixed-zone seed candidate");
            assert_eq!(release.stage, GrowthStage::Released);
            assert_eq!(release.ground_pos, s.geometry.ground_pos);
            assert_eq!(release.kind, s.geometry.kind);
            assert_eq!(release.scale, s.geometry.scale);
            println!(
                "E107 MIX actual id={:?} hex={} biome={} ground={:?} scale={:.5}",
                release.candidate.id,
                release.candidate.hex.0,
                s.actual.key(),
                release.ground_pos,
                release.scale
            );
        }
        assert!(world.resource::<Ledger>().earned > 0.);
        assert!(v.removed_m3() > 0.);
        println!(
            "E107 MIX real distance_m={} boundary_l1={} boundary_width_m={} max_sample_l1={} removed_m3={} earned={}",
            plan.distance_m,
            plan.boundary_l1,
            plan.boundary_width_m,
            plan.max_l1_step,
            v.removed_m3(),
            world.resource::<Ledger>().earned
        );
    }
}
