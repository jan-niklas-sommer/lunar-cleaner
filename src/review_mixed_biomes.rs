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
/// Explicit opt-in; the original ground/flight/before cases are unchanged.
#[derive(Clone, Copy, PartialEq, Eq)]
enum E227Phase {
    Frozen,
    Thin,
    Released,
}
fn e227_phase(case: &str) -> Option<E227Phase> {
    match case {
        "volume:mixed:e227-before" | "volume:mixed:e227-basin-before" => Some(E227Phase::Frozen),
        "volume:mixed:e227-thin" | "volume:mixed:e227-basin-thin" => Some(E227Phase::Thin),
        "volume:mixed:e227-released" | "volume:mixed:e227-basin-released" => {
            Some(E227Phase::Released)
        }
        _ => None,
    }
}
fn e227_basin(case: &str) -> bool {
    case.starts_with("volume:mixed:e227-basin-")
}
/// Lock the independently native-reviewed E107 pair, not a new successful
/// pair chosen after changes to shell generation or model availability.
fn e227_pair(
    grid: &PlanetGrid,
    home: &HomeBase,
    v: &VolumeRound,
    manifest: &NatureManifest,
    climate: &BiomeSampler,
    sampler: &RegrowthSampler,
) -> Result<(f64, Site, Site, DVec3, f64, f64, f64, f64, f64), String> {
    if v.profile.seed.0 != 42 || grid.radius() != 2000. {
        return Err("E227 mixed comparison requires archived seed 42, R2000".into());
    }
    let find = |hex: HexId, x, y, key: &str| -> Result<Site, String> {
        let s = actual_sites(grid, home, v, manifest, climate, sampler, hex)?
            .into_iter()
            .find(|s| s.candidate.id.face == 2 && s.candidate.id.x == x && s.candidate.id.y == y)
            .ok_or("E227 archived candidate changed or no longer supports a real model")?;
        if manifest
            .variant(s.geometry.kind.index(), s.actual, s.candidate.selector)
            .key
            != key
        {
            return Err("E227 archived model variant changed".into());
        }
        Ok(s)
    };
    let a = find(HexId(899), 1030, 822, "birch_a")?;
    let b = find(HexId(881), 1032, 824, "stone_cluster")?;
    let center = (a.candidate.direction + b.candidate.direction).normalize();
    let r = grid.radius();
    let disc = (center.angle_between(a.candidate.direction) * r + a.geometry.required_clear_ref_m)
        .max(center.angle_between(b.candidate.direction) * r + b.geometry.required_clear_ref_m)
        + 0.75;
    let distance = a.candidate.direction.angle_between(b.candidate.direction) * r;
    let (step, boundary, width) =
        continuity(grid, v, climate, a, b).ok_or("E227 pair lost its true climate edge")?;
    Ok((0., a, b, center, disc, distance, step, boundary, width))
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
    let (_, a, b, center, clearing_radius, distance_m, max_l1_step, boundary_l1, boundary_width_m) =
        if e227_phase(case).is_some() {
            e227_pair(grid, home, v, manifest, &climate, &sampler)?
        } else {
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
                            let ma =
                                manifest.variant(ga.kind.index(), a.actual, a.candidate.selector);
                            let mb =
                                manifest.variant(gb.kind.index(), b.actual, b.candidate.selector);
                            if ma.key == mb.key {
                                continue;
                            }
                            let distance =
                                a.candidate.direction.angle_between(b.candidate.direction) * r;
                            // No canopy/footprint overlap even if both candidates clear.
                            if distance < ga.clearance_radius_m + gb.clearance_radius_m + 0.30 {
                                continue;
                            }
                            let center =
                                (a.candidate.direction + b.candidate.direction).normalize();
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
                            let score =
                                stature + distinct + shared * 6. - disc * 0.35 - rank as f64 * 0.02;
                            if best.is_some_and(|q| q.0 >= score) {
                                continue;
                            }
                            let Some((maxstep, boundary, width)) =
                                continuity(grid, v, &climate, a, b)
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
                    && best.as_ref().is_some_and(|q| {
                        q.1.geometry.model_height_m.max(q.2.geometry.model_height_m) > 1.0
                    })
                {
                    break;
                }
            }
            best.ok_or("no bounded real mixed-biome neighbor pair")?
        };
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
    let mut review = Plan {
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
    if let Some(phase) = e227_phase(case) {
        // Fixed real developer camera, from the high untouched rim. Flight
        // avoids thickness-dependent walking/collision camera repositioning.
        // Each phase independently builds this pose on the untouched seed.
        review.flight = true;
        review.before = phase == E227Phase::Frozen;
        review.flight_eye = cam_dir * (cam_outer + 2.6);
        review.flight_target = (a.geometry.ground_pos + b.geometry.ground_pos) * 0.5 + center * 0.9;
        if e227_basin(case) {
            // Fixed close overhead angle, not a rim-side camera pointed past
            // the openings. The pair axis is horizontal on screen. Sample
            // the actual virgin surface so the camera never starts inside it.
            let mut max_outer = v
                .sample(grid, center)?
                .outer_radius_m
                .max(v.sample(grid, a.candidate.direction)?.outer_radius_m)
                .max(v.sample(grid, b.candidate.direction)?.outer_radius_m);
            for i in 0..8 {
                let t = i as f64 * std::f64::consts::TAU / 8.;
                let d = travel(
                    center,
                    heading * t.cos() + side * t.sin(),
                    clearing_radius + 0.5,
                    r,
                );
                max_outer = max_outer.max(v.sample(grid, d)?.outer_radius_m);
            }
            review.flight_eye = center * (max_outer + 5.5) + approach * 1.1;
            // Small perpendicular offset keeps radial 'up' well-defined;
            // the view centers BOTH actual bed roots (not their pit rims).
            review.flight_target =
                (a.geometry.ground_pos + b.geometry.ground_pos) * 0.5 + center * 0.45;
        }

        info!(
            "REVIEW E227 PAIR CAMERA eye={:?} target={:?}",
            review.flight_eye, review.flight_target
        );
    }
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

/// Plan an incident dose for the real root column. The final dose acts on
/// a meter-scale disc via E97/E101, not on this isolated planner sample.
fn target_dose(
    v: &VolumeRound,
    column: &crate::planet::excavation::SurfaceColumn,
    radius: f64,
    cell_area: f64,
    target_mm: u32,
) -> Result<u64, String> {
    use crate::planet::excavation::melt_cell;
    let rules = v.rules.for_cell_area(cell_area)?;
    let needed = |e: u64| -> Result<bool, String> {
        let result = melt_cell(&column.baseline, column.cell, ToolFamily::Plasma, e, &rules)
            .map_err(|e| e.to_string())?;
        Ok(column.baseline.remaining_mm(result.next) <= target_mm)
    };
    let (mut lo, mut hi) = (0u64, 1_000_000_000u64);
    if !needed(hi)? {
        return Err("E227 bounded test dose too small for generated column".into());
    }
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if needed(mid)? {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    let estimate = lo as f64 / cell_area * std::f64::consts::PI * radius * radius;
    if !(estimate.is_finite() && estimate >= 1. && estimate < 1.0e14) {
        return Err("E227 disc dose outside review bounds".into());
    }
    // Stop safely short of the desired residual thickness: chart/raster
    // area varies slightly. Actual residual is checked before next dose.
    Ok((estimate * 0.80).ceil() as u64)
}

/// Widen and shallow the mouth before near-cover capture. This is a
/// sequence of broad, real confirmed excavation discs, not a forged mesh,
/// edited depth cell, or magically transparent side wall. The intact route
/// still shows the completely unaltered initial state.
fn prepare_basin(world: &mut World, plan: MixedPlan) -> Result<(), String> {
    let owner = world.resource::<LocalPlayer>().0;
    world.resource_scope(|world,mut ice:Mut<IceWorld>|world.resource_scope(|world,mut ledger:Mut<Ledger>|{
        let grid=world.resource::<PlanetGrid>();
        let values=world.resource::<Balancing>();
        let v=ice.volume_mut().ok_or("E227 broad cavity requires volume")?;
        let tallest=plan.pair.iter().map(|s|s.geometry.model_height_m).fold(0.,f64::max);
        // Progressively narrower passes. Root-specific dose estimates are
        // evaluated against *both* actual column materials; the more
        // conservative one protects the shallower canopy.
        for (i,(wide,extra_cover)) in [(3.0,2.1),(1.6,1.3),(0.15,0.65)].into_iter().enumerate() {
            let radius=plan.review.clearing_radius+wide;
            let target_mm=((tallest+extra_cover)*1000.).ceil() as u32;
            let mut energy=u64::MAX;
            let mut before=[0.;2];
            for (j,s) in plan.pair.into_iter().enumerate() {
                let baseline=v.strata.baseline(grid,&v.relief);
                let col=v.excavation.sample_at(grid,&baseline,s.candidate.direction)?;
                before[j]=col.remaining_m();
                if col.baseline.remaining_mm(col.cell)<=target_mm {energy=0;break;}
                let area=v.excavation.field(col.key.hex).map_or(crate::planet::patch::CELL_M.powi(2),|f|f.reference_cell_area_m2);
                energy=energy.min(target_dose(v,&col,radius,area,target_mm)?);
            }
            // If already shallow enough at either root, continue without
            // overdosing that site. The camera trace still tests real floors.
            if energy==0 {continue;}
            let thermal=ThermalHit{family:ToolFamily::Plasma,energy_uj:energy};
            let (report,receipt)=v.process(grid,values,&mut ledger,&[VolumeHit{
                surface:SurfaceHit{cause:Cause::Player(owner),shape:HitShape::Disc{center:plan.review.center,radius_m:radius},max_area_m2:None,thermal:Some(thermal)},thermal
            }])?;
            if receipt.is_none()||report.deltas.is_empty(){return Err("E227 broad disc did not commit actual depth".into())}
            let after=[
                v.sample(grid,plan.pair[0].candidate.direction)?.remaining_m,
                v.sample(grid,plan.pair[1].candidate.direction)?.remaining_m,
            ];
            info!("REVIEW E227 BASIN pass={i} radius_m={radius:.3} before={before:?} remaining={after:?}");
            for (s,m) in plan.pair.iter().zip(after) {
                if m<s.geometry.model_height_m+0.50{return Err("E227 preparatory disc overran actual buried model cover".into());}
            }
        }
        Ok(())
    }))
}

/// CPU-only diagnostic along a segment from the identical developer camera
/// to the current *actual* upper ice surface at this direction. It does not
/// replace renderer visibility, only rejects a physically occluded witness.
fn clear_segment(
    v: &VolumeRound,
    grid: &PlanetGrid,
    eye: DVec3,
    dir: DVec3,
) -> Result<(bool, f64), String> {
    let dest = dir
        * (v.outer_radius(grid, dir)
            .ok_or("E227 actual surface missing")?
            + 0.065);
    let steps = (eye.distance(dest) / 0.10).ceil().max(2.) as usize;
    let mut min = f64::INFINITY;
    for i in 0..=steps {
        let p = eye.lerp(dest, i as f64 / steps as f64);
        let outward = p.length()
            - v.outer_radius(grid, p.normalize())
                .ok_or("E227 camera ray missing actual column")?;
        min = min.min(outward);
    }
    Ok((min >= 0.02, min))
}
fn site_sight(
    v: &VolumeRound,
    grid: &PlanetGrid,
    eye: DVec3,
    site: Site,
) -> Result<(bool, usize, f64), String> {
    let (clear, min) = clear_segment(v, grid, eye, site.candidate.direction)?;
    let dir = site.candidate.direction;
    let a = dir.any_orthonormal_vector();
    let b = dir.cross(a).normalize();
    let mut visible = 0;
    for i in 0..8 {
        let angle = i as f64 * std::f64::consts::TAU / 8.;
        let d = travel(
            dir,
            a * angle.cos() + b * angle.sin(),
            site.geometry.clearance_radius_m * 0.58,
            grid.radius(),
        );
        visible += usize::from(clear_segment(v, grid, eye, d)?.0);
    }
    Ok((clear, visible, min))
}
fn sight_gate(v: &VolumeRound, grid: &PlanetGrid, plan: MixedPlan) -> Result<(), String> {
    for site in plan.pair {
        let (clear, ring, min) = site_sight(v, grid, plan.review.flight_eye, site)?;
        let d = site.candidate.direction;
        let surface = v
            .outer_radius(grid, d)
            .ok_or("E227 actual review surface missing")?;
        let distance = plan.review.flight_eye.distance(d * surface);
        info!(
            "REVIEW E227 SIGHT id={:?} root_clear={clear} ring_visible={ring} minimum_clearance_m={min:.3} actual_surface_distance_m={distance:.3}",
            site.candidate.id
        );
        if !clear || ring < 5 || distance >= 23.0 {
            return Err("E227 actual camera path to one of the model-envelope surfaces is occluded/out of local range".into());
        }
    }
    Ok(())
}

fn thin_pair(world: &mut World, plan: MixedPlan, top_cap: bool) -> Result<(), String> {
    const MAX_ROUNDS: usize = 7;
    let id = world.resource::<LocalPlayer>().0;
    world.resource_scope(|world,mut ice:Mut<IceWorld>|{
       world.resource_scope(|world,mut ledger:Mut<Ledger>|{
           let grid=world.resource::<PlanetGrid>();
           let values=world.resource::<Balancing>();
           let v=ice.volume_mut().ok_or("E227 fixture requires volume")?;
           for s in plan.pair {
               let d=s.candidate.direction;
               // Meter-scale disc wide enough for the actual authored
               // silhouette. No overlap between the two independent sites.
               let radius=(s.geometry.clearance_radius_m*grid.radius()/s.geometry.ground_pos.length()+0.20).min(2.5);
               let base_mm=if top_cap{(s.geometry.model_height_m*1000.).ceil() as u32}else{0};
               let target_mm=base_mm+250;
               let lo_mm=base_mm+180;let hi_mm=base_mm+500;
               let mut pulses=0;
               let mut final_mm=0;
               for _ in 0..=MAX_ROUNDS {
                   let (column,area) = {
                       let baseline=v.strata.baseline(grid,&v.relief);
                       let column=v.excavation.sample_at(grid,&baseline,d)?;
                       let area=v.excavation.field(column.key.hex)
                           .map_or(crate::planet::patch::CELL_M.powi(2),|f|f.reference_cell_area_m2);
                       (column,area)
                   };
                   final_mm=column.baseline.remaining_mm(column.cell);
                   if (lo_mm..=hi_mm).contains(&final_mm) && column.removed_m()>0. {break;}
                   if final_mm<lo_mm || pulses==MAX_ROUNDS {
                       return Err(format!("E227 root {:?} did not retain bounded ice: {final_mm}mm",s.candidate.id));
                   }
                   let energy=target_dose(v,&column,radius,area,if top_cap {target_mm}else{300})?;
                   let thermal=ThermalHit{family:ToolFamily::Plasma,energy_uj:energy};
                   let (report,receipt)=v.process(grid,values,&mut ledger,&[VolumeHit{
                        surface:SurfaceHit{cause:Cause::Player(id),shape:HitShape::Disc{center:d,radius_m:radius},max_area_m2:None,thermal:Some(thermal)},thermal
                   }])?;
                   if receipt.is_none()||report.deltas.is_empty(){
                       return Err("E227 disc pulse did not commit actual depth".into());
                   }
                   pulses+=1;
               }
               let u=d.any_orthonormal_vector(); let w=d.cross(u).normalize();
               let mut ring=[(0.,0.);8];
               for (i,point) in ring.iter_mut().enumerate() {
                   let a=i as f64*std::f64::consts::TAU/8.;
                   let sample=v.sample(grid,travel(d,u*a.cos()+w*a.sin(),radius*0.65,grid.radius()))?;
                   *point=(sample.remaining_m,sample.removed_m);
               }
               if ring.iter().any(|&(_,removed)|removed<=0.) || final_mm==0 || pulses==0 {
                   return Err("E227 meter-scale thinning failed: no actual removed volume at ring/root".into());
               }
               // Some neighbouring cells may already be bare or retain
               // thicker material: never call that uniform transplantation
               // or a shader proof. Report actual surviving cover samples.
               let margin=(s.geometry.model_height_m*0.30).min(0.8);
               let covered=ring.iter().filter(|&&(remaining,_)|if top_cap {
                   remaining>=s.geometry.model_height_m && remaining<=s.geometry.model_height_m+margin
               }else{remaining>0. && remaining<s.geometry.model_height_m}).count();
               info!("REVIEW E227 THIN id={:?} radius_m={radius:.3} root_mm={final_mm} top_cap={top_cap} height_m={:.6} pulses={pulses} ring_covered={covered} ring={ring:?}",s.candidate.id,s.geometry.model_height_m);
               if covered<4 {
                   return Err(format!("E227 {:?}: only {covered}/8 real footprint samples retain readable ice cover",s.candidate.id));
               }
           }
           Ok(())
       })
    })
}

fn e227_observed(world: &mut World, plan: MixedPlan, phase: E227Phase, frame: u32) {
    use crate::planet::nature_view::NatureTints;
    let profile = world
        .get_resource::<crate::preferences::Preferences>()
        .map(|p| p.graphics.profile);
    {
        let origin = *world.resource::<WorldOrigin>();
        let mut query = world.query_filtered::<&Transform, With<MainCamera>>();
        if let Ok(camera) = query.single(world) {
            let eye = origin.absolute(camera.translation);
            let d = eye.distance(plan.review.flight_eye);
            info!(
                "REVIEW E227 CAMERA frame={frame} exact_delta_m={d:.6} eye={eye:?} profile={profile:?}"
            );
        }
    }
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume().unwrap();
    let manifest = world.resource::<NatureManifest>();
    for (i, s) in plan.pair.into_iter().enumerate() {
        let sample = v.sample(grid, s.candidate.direction).unwrap();
        let marker = world
            .get_resource::<NatureTints>()
            .and_then(|r| r.fields.get(&s.candidate.hex))
            .and_then(|entries| entries.iter().find(|m| m.id == s.candidate.id));
        let m = manifest.variant(s.geometry.kind.index(), s.actual, s.candidate.selector);
        let matching_marker = marker.is_some_and(|t| {
            t.ground_pos == s.geometry.ground_pos
                && t.ground_normal == s.geometry.normal
                && t.yaw_rad == s.geometry.yaw_rad
                && t.model_height_m == s.geometry.model_height_m
                && t.footprint_radius_m == m.footprint_radius_m * s.geometry.scale
                && match phase {
                    E227Phase::Thin => t.stage == GrowthStage::Tint,
                    E227Phase::Released => t.stage == GrowthStage::Released,
                    _ => false,
                }
        });
        info!(
            "REVIEW E227 COVER frame={frame} i={i} id={:?} remaining_m={:.6} removed_m={:.6} marker_present={} marker_match={matching_marker} normal={:?} yaw_rad={:.12} height_m={:.6}",
            s.candidate.id,
            sample.remaining_m,
            sample.removed_m,
            marker.is_some(),
            s.geometry.normal,
            s.geometry.yaw_rad,
            s.geometry.model_height_m
        );
    }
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
        // This capture deliberately calls E97/E101 directly rather than
        // emitting ordinary fixed-tick deltas. Do not record a fake history.
        if let Err(e) = crate::victory::timelapse::HistoryRuntime::suspend_synthetic_review(world) {
            warn!("REVIEW MIX FAILED history isolation {e}");
            world.resource_mut::<MixedReview>().failed = true;
            return;
        }
        let action = if e227_basin(case) {
            prepare_basin(world, plan)
                .and_then(|_| thin_pair(world, plan, true))
                .and_then(|_| {
                    if e227_phase(case) == Some(E227Phase::Released) {
                        actually_heat(world, plan.review, false)?;
                    }
                    let v = world.resource::<IceWorld>().volume().unwrap();
                    sight_gate(v, world.resource::<PlanetGrid>(), plan)
                })
        } else if e227_phase(case) == Some(E227Phase::Thin) {
            thin_pair(world, plan, false)
        } else {
            actually_heat(world, plan.review, false)
        };
        match action {
            Ok(()) => world.resource_mut::<MixedReview>().cut = true,
            Err(e) => {
                warn!("REVIEW MIX FAILED cut {e}");
                world.resource_mut::<MixedReview>().failed = true;
                return;
            }
        }
    }
    if frame == 420 {
        crate::planet::rim_diagnostics::trace_native_basin(world, frame, case);
    }
    if frame % 60 == 0 {
        observed(world, plan, frame);
        if let Some(phase) = e227_phase(case) {
            e227_observed(world, plan, phase, frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::balancing::strata::WorldSeed;
    fn seed42_world() -> World {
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

    #[test]
    fn real_seed42_cross_hex_ecotone_raster_free_climate_and_both_released() {
        let mut world = seed42_world();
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
    #[test]
    fn e227_native_review_true_meter_scale_disc_preserves_pair() {
        let mut world = seed42_world();
        let before = choose(&world, "volume:mixed:e227-before").unwrap();
        let thin = choose(&world, "volume:mixed:e227-thin").unwrap();
        let released = choose(&world, "volume:mixed:e227-released").unwrap();
        for other in [thin, released] {
            assert_eq!(
                before.pair.map(|s| s.candidate),
                other.pair.map(|s| s.candidate)
            );
            assert_eq!(before.review.flight_eye, other.review.flight_eye);
            assert_eq!(before.review.flight_target, other.review.flight_target);
        }
        thin_pair(&mut world, thin, false).unwrap();
        let grid = world.resource::<PlanetGrid>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        let home = world.resource::<HomeBase>();
        let sampler = RegrowthSampler::new(
            v.profile.seed.decoration(),
            grid.radius(),
            v.profile.strata.bewuchs.clone(),
        )
        .unwrap();
        let mut eval = RegrowthEvaluator::new(grid, v, Some(home), &sampler);
        for s in before.pair {
            let partial = eval
                .evaluate_for_view(s.candidate, s.habitat, &ExclusionZones::default())
                .unwrap()
                .expect("real marker");
            assert_eq!(partial.stage, GrowthStage::Tint);
            assert_eq!(partial.ground_pos, s.geometry.ground_pos);
            assert_eq!(partial.normal, s.geometry.normal);
            assert_eq!(partial.yaw_rad, s.geometry.yaw_rad);
            let d = v.sample(grid, s.candidate.direction).unwrap();
            assert!((0.18..=0.5).contains(&d.remaining_m));
            assert!(d.removed_m > 0.);
            println!(
                "E227 thin actual {:?} remaining={:.3} removed={:.3}",
                s.candidate.id, d.remaining_m, d.removed_m
            );
        }
        assert!(v.removed_m3() > 1.);
        assert!(world.resource::<Ledger>().earned > 0.);
        actually_heat(&mut world, released.review, false).unwrap();
        let grid = world.resource::<PlanetGrid>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        let home = world.resource::<HomeBase>();
        let mut eval = RegrowthEvaluator::new(grid, v, Some(home), &sampler);
        for s in before.pair {
            let full = eval
                .evaluate_for_view(s.candidate, s.habitat, &ExclusionZones::default())
                .unwrap()
                .expect("real released");
            assert_eq!(full.stage, GrowthStage::Released);
            assert_eq!(full.ground_pos, s.geometry.ground_pos);
            assert_eq!(full.yaw_rad, s.geometry.yaw_rad);
            assert_eq!(full.scale, s.geometry.scale);
        }
    }
    #[test]
    fn e227_basin_thin_cap_looks_into_both_actual_footprints() {
        let mut world = seed42_world();
        let before = choose(&world, "volume:mixed:e227-basin-before").unwrap();
        let thin = choose(&world, "volume:mixed:e227-basin-thin").unwrap();
        let released = choose(&world, "volume:mixed:e227-basin-released").unwrap();
        for other in [thin, released] {
            assert_eq!(
                before.pair.map(|s| s.candidate),
                other.pair.map(|s| s.candidate)
            );
            assert_eq!(before.review.flight_eye, other.review.flight_eye);
            assert_eq!(before.review.flight_target, other.review.flight_target);
        }
        prepare_basin(&mut world, thin).unwrap();
        thin_pair(&mut world, thin, true).unwrap();
        let grid = world.resource::<PlanetGrid>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        let home = world.resource::<HomeBase>();
        let sampler = RegrowthSampler::new(
            v.profile.seed.decoration(),
            grid.radius(),
            v.profile.strata.bewuchs.clone(),
        )
        .unwrap();
        let mut eval = RegrowthEvaluator::new(grid, v, Some(home), &sampler);
        sight_gate(v, grid, thin).unwrap();
        for s in before.pair {
            let remaining = v.sample(grid, s.candidate.direction).unwrap().remaining_m;
            let cap = remaining - s.geometry.model_height_m;
            assert!((0.179..=0.501).contains(&cap));
            assert!(cap < (s.geometry.model_height_m * 0.30).min(0.8));
            // New real top cap is still OVER the selected authored model
            // envelope. Without the new view-only threshold this failed
            // even while the old low-ice proxy test passed.
            assert!(
                eval.evaluate(s.candidate, s.habitat, &ExclusionZones::default())
                    .unwrap()
                    .is_none()
            );
            let hint = eval
                .evaluate_for_view(s.candidate, s.habitat, &ExclusionZones::default())
                .unwrap()
                .expect("same buried model marker");
            assert_eq!(hint.stage, GrowthStage::Tint);
            assert_eq!(
                (hint.ground_pos, hint.normal, hint.scale, hint.yaw_rad),
                (
                    s.geometry.ground_pos,
                    s.geometry.normal,
                    s.geometry.scale,
                    s.geometry.yaw_rad
                )
            );
        }
        drop(eval);
        actually_heat(&mut world, released.review, false).unwrap();
        let grid = world.resource::<PlanetGrid>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        sight_gate(v, grid, released).unwrap();
        let home = world.resource::<HomeBase>();
        let mut eval = RegrowthEvaluator::new(grid, v, Some(home), &sampler);
        for s in before.pair {
            let actual = eval
                .evaluate_for_view(s.candidate, s.habitat, &ExclusionZones::default())
                .unwrap()
                .expect("actual released native pair");
            assert_eq!(actual.stage, GrowthStage::Released);
            assert_eq!(
                (
                    actual.ground_pos,
                    actual.normal,
                    actual.scale,
                    actual.yaw_rad
                ),
                (
                    s.geometry.ground_pos,
                    s.geometry.normal,
                    s.geometry.scale,
                    s.geometry.yaw_rad
                )
            );
        }
    }
    #[test]
    fn e227_r9_actual_native_basin_edited_shoulders_and_exact_cache_invalidation(){
        use crate::planet::{patch::{CELL_M,fixture_cell_center},surface_query::{DepthSurface,RadialSurface,raycast,ContactKind},smooth_surface::reconstruct_with_edit};
        use crate::save::format_v4::VolumeSave;
        let mut world=seed42_world();let plan=choose(&world,"volume:mixed:e227-basin-thin").unwrap();
        prepare_basin(&mut world,plan).unwrap();thin_pair(&mut world,plan,true).unwrap();
        let (witness,heading,raw_witness,far,first_stats)={
            let grid=world.resource::<PlanetGrid>();let v=world.resource::<IceWorld>().volume().unwrap();
            let old=DepthSurface::with_smoothing(grid,v,true);let new=DepthSurface::with_edit_shoulder(grid,v);
            let before=VolumeSave::from_excavation(&v.profile,&v.excavation,&v.accounting,v.simulation_tick).unwrap();let wallet=world.resource::<Ledger>().earned.to_bits();
            let c=plan.review.center;let x=c.any_orthonormal_vector();let z=c.cross(x).normalize();let mut improvements=0;let mut witness=None;let mut max_displacement=0_f64;
            'rings: for r in [plan.review.clearing_radius+0.15,plan.review.clearing_radius+1.6,plan.review.clearing_radius+3.] {
                for i in 0..8 {let a=i as f64*std::f64::consts::TAU/8.;let tangent=(x*a.cos()+z*a.sin()).normalize();
                    let dirs=(-20..=20).map(|k|travel(c,tangent,r+k as f64*0.01,grid.radius())).collect::<Vec<_>>();
                    // Genuine rotated chart-edge fade intentionally remains
                    // old R8; choose only an actual interior ring witness.
                    if dirs.iter().any(|&d|!crate::planet::smooth_edit::relevant(grid,&v.excavation,d)){continue;}
                    let(mut old_jump,mut new_jump)=(0_f64,0_f64);let mut last=None::<(f64,f64)>;let mut best=None;
                    for d in dirs{
                        let raw=v.sample(grid,d).unwrap();let aa=old.outer_radius_m(d).unwrap();let bb=new.outer_radius_m(d).unwrap();
                        assert!(bb<=raw.outer_radius_m+1e-8&&bb>=raw.ground_radius_m-1e-8);
                        if raw.remaining_m>0.1 {assert!(bb>raw.ground_radius_m);}
                        let shape=reconstruct_with_edit(grid,v,d,true).unwrap();assert_eq!(shape.material,raw.material);assert_eq!(shape.outer_radius_m.to_bits(),bb.to_bits());
                        if let Some((a,b))=last {old_jump=old_jump.max((aa-a).abs());new_jump=new_jump.max((bb-b).abs());}last=Some((aa,bb));
                        max_displacement=max_displacement.max(aa-bb);
                        if aa-bb>0.035&&raw.remaining_m>0.3&&best.is_none(){best=Some(d);}
                    }
                    println!("E227-R9 actual native ring r={r:.3} angle={i} 1cm jump R8 {old_jump:.6}→R9 {new_jump:.6}m");
                    if old_jump>0.10&&new_jump<old_jump*0.80&&old_jump-new_jump>0.025&&best.is_some(){
                        improvements+=1;witness=witness.or_else(||best.map(|d|(d,tangent)));
                    }
                    if improvements>=2 {break 'rings;}
                }
            }
            assert!(improvements>=2,"R9 needs substantive actual multi-ring native scene contour improvement");
            let (d,heading)=witness.unwrap();let raw=v.sample(grid,d).unwrap();let shape=new.outer_radius_m(d).unwrap();
            let contact=crate::vehicles::terrain_contact::VolumeContact{grid,volume:v}.sample_continuous_with_edit(d,true).unwrap();assert_eq!(contact.terrain_radius_m.to_bits(),shape.to_bits());assert!(!contact.cleared);
            for m in [12.,24.,48.]{let hit=raycast(&new,d*(shape+m),-d,m+1.).unwrap().unwrap();assert_eq!(hit.kind,ContactKind::Surface);assert!((hit.distance_m-m).abs()<0.002);}
            // Same actual H881/H899 canonical shared chart profile; R9 is
            // deliberately still the exact old shared R8 there.
            let corners=grid.corners(HexId(881));let other=grid.corners(HexId(899));
            let (a,b)=(0..corners.len()).find_map(|i|{let a=corners[i];let b=corners[(i+1)%corners.len()];(other.iter().any(|x|x.distance_squared(a)<1e-18)&&other.iter().any(|x|x.distance_squared(b)<1e-18)).then_some((a,b))}).unwrap();
            for k in 0..=8 {let q=a.lerp(b,k as f64/8.).normalize();assert_eq!(old.outer_radius_m(q).unwrap().to_bits(),new.outer_radius_m(q).unwrap().to_bits());}
            assert_eq!(VolumeSave::from_excavation(&v.profile,&v.excavation,&v.accounting,v.simulation_tick).unwrap(),before);assert_eq!(world.resource::<Ledger>().earned.to_bits(),wallet);
            let s0=v.excavation.edit_shoulder_cache().lock().unwrap().stats();
            for _ in 0..30{assert_eq!(new.outer_radius_m(d).unwrap().to_bits(),shape.to_bits());}
            let s1=v.excavation.edit_shoulder_cache().lock().unwrap().stats();assert_eq!(s0.builds,s1.builds);assert!(s1.hits>s0.hits);
            assert!(s1.entries<=96&&s1.bytes<=96*64*64*8);
            // Another real, unedited far field cell, safely outside all
            // potential local dependencies. No derived far build on the ray.
            let far=(0..grid.len()).map(|i|HexId(i as u32)).find_map(|h|{
                let q=grid.from_local(h,fixture_cell_center(0,0));
                (q.angle_between(d)*grid.radius()>30.&&v.sample(grid,q).is_ok_and(|s|s.remaining_m>0.1)&&!crate::planet::smooth_edit::relevant(grid,&v.excavation,q)).then_some(q)
            }).unwrap();
            assert_eq!(old.outer_radius_m(far).unwrap().to_bits(),new.outer_radius_m(far).unwrap().to_bits());
            assert_eq!(v.excavation.edit_shoulder_cache().lock().unwrap().stats().builds,s1.builds);
            println!("E227-R9 actual native ring improvements={improvements}, max additional derived displacement={max_displacement:.6}m, bounded cache {s1:?}, real ray/vehicle support exact, unchanged paid state");
            (d,heading,raw.remaining_m,far,s1)
        };
        // Real E97 edit in a distant patch: generation advances but the exact
        // actual local COW dependencies are unchanged, so no rebuild.
        let melt_one=|world:&mut World,d:DVec3|{world.resource_scope(|world,mut ice:Mut<IceWorld>|world.resource_scope(|world,mut ledger:Mut<Ledger>|{
            let g=world.resource::<PlanetGrid>();let b=world.resource::<Balancing>();let v=ice.volume_mut().unwrap();let thermal=ThermalHit{family:ToolFamily::Plasma,energy_uj:9_000_000_000};
            let(_,receipt)=v.process(g,b,&mut ledger,&[VolumeHit{surface:SurfaceHit{cause:Cause::Player(PlayerId::HOST),shape:HitShape::Disc{center:d,radius_m:CELL_M*0.30},max_area_m2:None,thermal:Some(thermal)},thermal}]).unwrap();assert!(receipt.is_some());
        }));};
        melt_one(&mut world,far);
        let before_neighbor={let g=world.resource::<PlanetGrid>();let v=world.resource::<IceWorld>().volume().unwrap();let s=DepthSurface::with_edit_shoulder(g,v);s.outer_radius_m(witness).unwrap();
            let st=v.excavation.edit_shoulder_cache().lock().unwrap().stats();assert_eq!(st.builds,first_stats.builds);assert!(st.validated>first_stats.validated);
            // Find a genuine nearby different cell, so raw witness itself
            // stays identical; its wider actual potential shoulder changes.
            let h=g.hex_at(witness);let q=(g.to_local(h,witness)/CELL_M).floor();let (x,y)=(q.x as i32,q.y as i32);
            let d=[(4,0),(-4,0),(0,4),(0,-4)].into_iter().map(|(dx,dy)|g.from_local(h,fixture_cell_center(x+dx,y+dy))).find(|&d|v.sample(g,d).is_ok_and(|s|s.remaining_m>0.1)&&g.hex_at(d)==h).unwrap();
            (d,st)
        };
        melt_one(&mut world,before_neighbor.0);
        let g=world.resource::<PlanetGrid>();let v=world.resource::<IceWorld>().volume().unwrap();assert_eq!(v.sample(g,witness).unwrap().remaining_m.to_bits(),raw_witness.to_bits());
        DepthSurface::with_edit_shoulder(g,v).outer_radius_m(witness).unwrap();let st=v.excavation.edit_shoulder_cache().lock().unwrap().stats();assert!(st.builds>before_neighbor.1.builds);
        println!("E227-R9 actual distant mutation leaves local cache intact, adjacent actual E97 receipt rebuilds it with unchanged raw witness; stats {st:?}, witness heading {heading:?}");
    }

    #[test]
    fn e227_r8_actual_equal_integer_removal_across_native_macro_face() {
        use crate::planet::{excavation::melt_cell,patch::{CELL_M,fixture_cell_area,fixture_cell_center},
            smooth_surface::{reconstruct,reconstruct_r7_for_comparison},surface_query::{DepthSurface,RadialSurface}};
        use crate::save::format_v4::VolumeSave;
        let mut world=seed42_world();
        let (pair,hex,raw_before,shape_before)={
            let grid=world.resource::<PlanetGrid>();let v=world.resource::<IceWorld>().volume().unwrap();
            // Actual R25 native old macro-wall reference position z=936,
            // away from the adjacent x=408 cube plane. Find two genuinely
            // adjacent E97 cell centres across that same frozen 8m E96 face.
            let focus=DVec3::new(407.56293243017603,1719.8254844006865,935.9982688631752).normalize();
            let hex=grid.hex_at(focus);let xy=(grid.to_local(hex,focus)/CELL_M).floor();
            let (cx,cy)=(xy.x as i32,xy.y as i32);let mut found=None;
            'search: for radius in 1..=16_i32 {
                for y in cy-radius..=cy+radius {for x in cx-radius..=cx+radius {
                    if (x-cx).abs().max((y-cy).abs())!=radius {continue;}
                    for (dx,dy) in [(1,0),(0,1)] {
                        let d=[grid.from_local(hex,fixture_cell_center(x,y)),grid.from_local(hex,fixture_cell_center(x+dx,y+dy))];
                        if d.iter().any(|&p|grid.hex_at_from(hex,p)!=hex){continue;}
                        let p=d.map(|p|p*grid.radius());
                        if (p[0].z<936.)==(p[1].z<936.)||(p[0].x/8.).floor()!=(p[1].x/8.).floor()||(p[0].y/8.).floor()!=(p[1].y/8.).floor(){continue;}
                        let raw=d.map(|p|v.sample(grid,p).unwrap().remaining_m);
                        if raw[0].min(raw[1])<3. || (raw[0]-raw[1]).abs()<0.5 {continue;}
                        let shape=d.map(|q|{let v=reconstruct(grid,v,q).unwrap();v.outer_radius_m-v.ground_radius_m});
                        // Both actual virgin rounded profiles already agree
                        // within 2cm; a later unequal residual is not a true
                        // initial topography difference used to fake success.
                        if (shape[0]-shape[1]).abs()>0.02 || shape[0].min(shape[1])<2. {continue;}
                        let predicted_old=(shape[0]*(raw[0]-1.)/raw[0]-shape[1]*(raw[1]-1.)/raw[1]).abs();
                        if predicted_old<0.08 {continue;}
                        found=Some((d,hex,raw,shape));break 'search;
                    }
                }}
            }
            found.expect("actual R25 natural macro face must contain adjacent real E97 cells with shared rounded baseline")
        };
        // Calibrate each exact real column using the existing game's virtual
        // E97 melt_cell integer solver, then submit actual normal one-cell
        // disc offers; no direct depth state edits, no synthetic receipt.
        for (i,d) in pair.into_iter().enumerate(){
            world.resource_scope(|world,mut ice:Mut<IceWorld>|world.resource_scope(|world,mut ledger:Mut<Ledger>|{
                let grid=world.resource::<PlanetGrid>();let values=world.resource::<Balancing>();let v=ice.volume_mut().unwrap();
                let area=fixture_cell_area(grid,hex);
                let rules=v.rules.for_cell_area(area).unwrap();
                let col=v.excavation.sample_at(grid,&v.strata.baseline(grid,&v.relief),d).unwrap();
                let initial=col.baseline.total_depth_mm();let target=initial-1000;
                let mut lo=0u64;let mut hi=1_000_000_000u64;
                while lo<hi {let e=lo+(hi-lo)/2;let r=melt_cell(&col.baseline,col.cell,ToolFamily::Plasma,e,&rules).unwrap();if col.baseline.remaining_mm(r.next)<=target {hi=e;} else {lo=e+1;}}
                assert_eq!(col.baseline.remaining_mm(melt_cell(&col.baseline,col.cell,ToolFamily::Plasma,lo,&rules).unwrap().next),target);
                let thermal=ThermalHit{family:ToolFamily::Plasma,energy_uj:lo};
                let (report,receipt)=v.process(grid,values,&mut ledger,&[VolumeHit{surface:SurfaceHit{cause:Cause::Player(PlayerId::HOST),shape:HitShape::Disc{center:d,radius_m:CELL_M*0.30},max_area_m2:None,thermal:Some(thermal)},thermal}]).unwrap();
                let direct=report.deltas.iter().flat_map(|x|x.direct_mm_cells).sum::<u128>();
                let auto=report.deltas.iter().flat_map(|x|x.auto_mm_cells).sum::<u128>();
                assert_eq!(direct,1000,"actual one-cell E97 receipt {i} must remove exactly the requested equal integer depth");assert_eq!(auto,0);
                assert!(receipt.is_some());assert_eq!(v.sample(grid,d).unwrap().removed_m,1.);
                v.accounting.validate(&ledger,grid.len()).unwrap();
            }));
        }
        let grid=world.resource::<PlanetGrid>();let v=world.resource::<IceWorld>().volume().unwrap();
        let saved=VolumeSave::from_excavation(&v.profile,&v.excavation,&v.accounting,v.simulation_tick).unwrap();let wallet=world.resource::<Ledger>().earned.to_bits();
        let surface=DepthSurface::with_smoothing(grid,v,true);
        let mut old=[0.;2];let mut new=[0.;2];
        for (i,d) in pair.into_iter().enumerate(){
            let a=v.sample(grid,d).unwrap();assert_eq!(a.removed_m,1.);assert!((a.remaining_m-(raw_before[i]-1.)).abs()<1e-10);
            let r7=reconstruct_r7_for_comparison(grid,v,d).unwrap();let r8=reconstruct(grid,v,d).unwrap();
            old[i]=r7.outer_radius_m-r7.ground_radius_m;new[i]=r8.outer_radius_m-r8.ground_radius_m;
            assert!(new[i]>0. && new[i]<=a.remaining_m+1e-9);assert!((surface.outer_radius_m(d).unwrap()-r8.outer_radius_m).abs()<1e-9);
        }
        let old_jump=(old[0]-old[1]).abs();let new_jump=(new[0]-new[1]).abs();
        assert!(old_jump>=0.05 && new_jump<0.03 && new_jump<old_jump*0.5,"actual equal-removal macro control raw {raw_before:?} rounded before {shape_before:?} after R7 {old:?} R8 {new:?}");
        assert_eq!(VolumeSave::from_excavation(&v.profile,&v.excavation,&v.accounting,v.simulation_tick).unwrap(),saved);assert_eq!(world.resource::<Ledger>().earned.to_bits(),wallet);
        println!("E227-R8 actual E97 same-removal control field={:?}, two confirmed 1000mm-cell receipts, virgin raw={raw_before:?} derived={shape_before:?}, R7={old:?} R8={new:?}, retained-step reduction {old_jump:.6}→{new_jump:.6}m; paid state exact",hex);
    }

    #[test]
    fn e227_r7_actual_native_macro_wall_rays_round_without_paid_volume_or_inaccessible_ice() {
        use crate::planet::surface_query::{ContactKind,DepthSurface,RadialSurface,raycast,walk_support};
        use crate::planet::smooth_surface::reconstruct;
        use crate::save::format_v4::VolumeSave;
        let mut world=seed42_world();
        let thin=choose(&world,"volume:mixed:e227-basin-thin").unwrap();
        // Same immutable actual R25 review sequence/camera and candidate IDs.
        prepare_basin(&mut world,thin).unwrap();
        thin_pair(&mut world,thin,true).unwrap();
        let grid=world.resource::<PlanetGrid>();
        let v=world.resource::<IceWorld>().volume().unwrap();
        let exact=DepthSurface::with_smoothing(grid,v,false);
        let smooth=DepthSurface::with_smoothing(grid,v,true);
        let vehicle=crate::vehicles::terrain_contact::VolumeContact{grid,volume:v};
        let before=VolumeSave::from_excavation(&v.profile,&v.excavation,&v.accounting,v.simulation_tick).unwrap();
        let money=world.resource::<Ledger>().earned.to_bits();
        let dirty=(v.net_dirty.clone(),v.render_dirty.clone());
        let eye=thin.review.flight_eye;
        let directions=[
            ((638,100),DVec3::new(0.22161629796028137,-0.6116532683372498,-0.7594513893127441)),
            ((655,64),DVec3::new(0.28207477927207947,-0.5889633297920227,-0.7573348879814148)),
            ((734,42),DVec3::new(0.3919776380062103,-0.6238982677459717,-0.6760950088500977)),
            ((676,107),DVec3::new(0.2602532207965851,-0.6510400772094727,-0.7130323052406311)),
        ];
        // These are actual R25 Native diagnostics from the matched 1920x1080
        // thin image, not fabricated rays or a lower-depth synthetic scene.
        let mut reduced=0;
        let mut receipt_dir=None;
        let mut max_displacement=0_f64;
        for (i,(pixel,axis)) in directions.into_iter().enumerate(){
            let old=raycast(&exact,eye,axis,48.).unwrap().expect("actual raw native ray");
            let new=raycast(&smooth,eye,axis,48.).unwrap().expect("actual shared shaped ray");
            if i<3 {assert_eq!(old.kind,ContactKind::Wall);assert!((old.direction.z*grid.radius()-936.).abs()<0.04,"must reproduce genuine 8m E96 global z=936 macro edge");}
            assert_ne!(new.kind,ContactKind::StartsInside);
            assert!(new.distance_m+0.002>=old.distance_m,"cannot invent exterior solid contact");
            assert!(new.outer_radius_m<=exact.outer_radius_m(new.direction).unwrap()+0.002);
            assert!((new.point.length()-new.outer_radius_m).abs()<0.002 || new.kind==ContactKind::Wall);
            let tangent=DVec3::Z.reject_from_normalized(old.direction).normalize();
            let mut last=None::<(f64,f64)>;
            let (mut original_jump,mut shaped_jump)=(0_f64,0_f64);
            // Dense real local scan across the recorded macro border plus a
            // sparse wider shoulder to document the actual peak displacement.
            for k in -20..=20 {
                let m=k as f64*0.01;
                let dir=travel(old.direction,tangent,m,grid.radius());
                let raw=v.sample(grid,dir).unwrap();
                let shaped=reconstruct(grid,v,dir).unwrap();
                assert!(shaped.outer_radius_m<=raw.outer_radius_m+1e-8);
                assert!(shaped.outer_radius_m>=raw.ground_radius_m-1e-8);
                assert_eq!(shaped.material,raw.material);
                if raw.remaining_m==0. {assert!((shaped.outer_radius_m-raw.ground_radius_m).abs()<1e-8);}
                max_displacement=max_displacement.max(raw.outer_radius_m-shaped.outer_radius_m);
                if let Some((a,b))=last {original_jump=original_jump.max((a-raw.outer_radius_m).abs());shaped_jump=shaped_jump.max((b-shaped.outer_radius_m).abs());}
                last=Some((raw.outer_radius_m,shaped.outer_radius_m));
            }
            for k in -16..=16 {
                let dir=travel(old.direction,tangent,k as f64*0.20,grid.radius());
                let raw=v.sample(grid,dir).unwrap();let derived=reconstruct(grid,v,dir).unwrap();
                max_displacement=max_displacement.max(raw.outer_radius_m-derived.outer_radius_m);
            }
            // The first two rays land inside the already prepared basin;
            // the third also touches the true heat disc boundary and may
            // retain a real edited slope. Reject a merely recolored wall.
            if i<3&&(old.distance_m+0.03<new.distance_m)&&(shaped_jump<original_jump*0.60){reduced+=1;}
            println!("E227-R7 native pixel={pixel:?} raw={:?}/{:.6} shape={:?}/{:.6} 1cm jump raw={:.4} shape={:.4}",old.kind,old.distance_m,new.kind,new.distance_m,original_jump,shaped_jump);
            // Exact shared radial contact at actual matching 12/24/48m
            // observations independent of any camera/streamed visual LOD.
            let d=new.direction;
            let r=smooth.outer_radius_m(d).unwrap();
            let ground=vehicle.sample_continuous(d).unwrap();
            assert_eq!(r.to_bits(),ground.terrain_radius_m.to_bits());
            for distance in [12.,24.,48.] {
                let hit=raycast(&smooth,d*(r+distance),-d,distance+2.).unwrap().expect("bounded real radial contact");
                assert_eq!(hit.kind,ContactKind::Surface);
                assert!((hit.distance_m-distance).abs()<0.002);
            }
            if receipt_dir.is_none()&&v.sample(grid,d).unwrap().remaining_m>0.1 {receipt_dir=Some(d);}
        }
        // R28 observed the old large wall improved, but two new coarse
        // H881[-32,16] terrace rays remained steep, near the same true Z=936
        // macro plane. Use their exact new native directions and reference
        // intersections, not a second hand-built terrain or screen-space fix.
        use crate::planet::smooth_surface::reconstruct_r7_for_comparison;
        let r28 = [
            ((473,254),DVec3::new(-0.20360872149467468,-0.5693018436431885,-0.7965167760848999),DVec3::new(402.4221323784862,1721.0767884286256,935.9226013427389)),
            ((481,254),DVec3::new(-0.1941245049238205,-0.5796416997909546,-0.7914108633995056),DVec3::new(402.5401185296043,1721.0259178429974,935.9654069926099)),
            ((489,254),DVec3::new(-0.18450213968753815,-0.5899531841278076,-0.786075234413147),DVec3::new(402.66189496801184,1720.908559710766,936.1287985394886)),
        ];
        let mut compared = 0;
        let mut best_improvement = 0_f64;
        for (pixel,axis,point) in r28 {
            let hit=raycast(&smooth,eye,axis,48.).unwrap().expect("R28 actual new local ray");
            let raw_hit=raycast(&exact,eye,axis,48.).unwrap().expect("R28 actual raw ray");
            assert!(hit.distance_m+0.002>=raw_hit.distance_m);
            let d=point.normalize();
            let tangent=DVec3::Z.reject_from_normalized(d).normalize();
            let mut last=None::<(f64,f64,f64,f64)>;
            let (mut old_jump,mut new_jump)=(0_f64,0_f64);
            for k in -32..=32 {
                let q=travel(d,tangent,k as f64*0.01,grid.radius());
                let raw=v.sample(grid,q).unwrap();
                let previous=reconstruct_r7_for_comparison(grid,v,q).unwrap().outer_radius_m-raw.ground_radius_m;
                let current=reconstruct(grid,v,q).unwrap().outer_radius_m-raw.ground_radius_m;
                assert!(current>=-1e-8 && current<=raw.remaining_m+1e-8);
                if raw.remaining_m>0.01 { assert!(current>0.); }
                max_displacement=max_displacement.max(raw.remaining_m-current);
                let initial=raw.remaining_m+raw.removed_m;
                if let Some((old_a,new_a,initial_a,removed_a))=last {
                    let old_d=(previous-old_a).abs();let new_d=(current-new_a).abs();
                    old_jump=old_jump.max(old_d);new_jump=new_jump.max(new_d);
                    // Specifically actual shared-border samples with the
                    // SAME real absolute removal, not a genuine excavation
                    // jump or arbitrary different-material hit.
                    if (raw.removed_m-removed_a).abs()<0.001 && (initial-initial_a).abs()>0.01 && old_d>0.001 {
                        compared+=1;
                        best_improvement=best_improvement.max(old_d-new_d);
                    }
                }
                last=Some((previous,current,initial,raw.removed_m));
            }
            println!("E227-R8 real R28 pixel={pixel:?} new hit {:?}/{:.6} raw {:.6}, 1cm retained depth jump previous={old_jump:.6} new={new_jump:.6}",hit.kind,hit.distance_m,raw_hit.distance_m);
        }
        // R30b independently confirmed these particular left-band rays do
        // NOT sample equal absolute removal across the macro edge. Preserve
        // this genuine negative evidence and all physical/raw gates above;
        // the mechanism needs its own real equal-removal E97 control below.
        println!("E227-R8 R28 left-band actual same-removal macro pairs={compared}, best improvement={best_improvement:.7}m (not a demonstrated equal-removal case)");
        assert_eq!(compared,0,"R28 captured actual left-band witness changed; re-evaluate its mechanism");
        assert!(reduced>=2,"R7 must substantially round at least two of three actual native macro wedges");
        // Fixed real large slope remains a physically constrained traverse.
        // Check a short path crossing the recorded macro plane if the
        // measured radius rises beyond the unchanged 0.25m allowed step.
        let dir=receipt_dir.unwrap();
        let tangent=DVec3::Z.reject_from_normalized(dir).normalize();
        let a=travel(dir,tangent,-0.45,grid.radius());let b=travel(dir,tangent,0.45,grid.radius());
        let lo=smooth.outer_radius_m(a).unwrap();let hi=smooth.outer_radius_m(b).unwrap();
        let (low,high,lr,hr)=if lo<=hi{(a,b,lo,hi)}else{(b,a,hi,lo)};
        if hr-lr>0.26 {assert!(walk_support(&smooth,low*lr,high,true,0.25,0.,0.05).unwrap().blocked);}
        for s in thin.pair {let raw=v.sample(grid,s.candidate.direction).unwrap();let derived=reconstruct(grid,v,s.candidate.direction).unwrap();assert!(derived.outer_radius_m>raw.ground_radius_m+0.10);println!("E227-R7 covered {:?}: raw {:.3}m derived {:.3}m actual model {:.3}m",s.candidate.id,raw.remaining_m,derived.outer_radius_m-raw.ground_radius_m,s.geometry.model_height_m);}
        assert_eq!(VolumeSave::from_excavation(&v.profile,&v.excavation,&v.accounting,v.simulation_tick).unwrap(),before);
        assert_eq!(world.resource::<Ledger>().earned.to_bits(),money);
        assert_eq!((v.net_dirty.clone(),v.render_dirty.clone()),dirty);
        println!("E227-R7 real max raw-derived displacement={max_displacement:.6}m; paid state identical before authorized follow-up melt");
        // Actual game virtual melt along the derived hit direction must still
        // reach genuine positive E97 mass and confirm the ordinary receipt.
        world.resource_scope(|world,mut ice:Mut<IceWorld>|world.resource_scope(|world,mut ledger:Mut<Ledger>|{
            let grid=world.resource::<PlanetGrid>();let values=world.resource::<Balancing>();let v=ice.volume_mut().unwrap();
            let original=v.sample(grid,dir).unwrap().remaining_m;
            let thermal=ThermalHit{family:ToolFamily::Plasma,energy_uj:8_000_000_000};
            let (report,receipt)=v.process(grid,values,&mut ledger,&[VolumeHit{surface:SurfaceHit{cause:Cause::Player(PlayerId::HOST),shape:HitShape::Disc{center:dir,radius_m:0.065},max_area_m2:None,thermal:Some(thermal)},thermal}]).unwrap();
            assert!(receipt.is_some()&&!report.deltas.is_empty());
            assert!(v.sample(grid,dir).unwrap().remaining_m<original);
        }));
    }

}
