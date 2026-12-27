//! E110 isolated real forest sound review. A frozen seed chooses actual
//! E104/E107 candidates; E97's checked heat transaction clears all three real
//! masks. No NatureTints, model, event, audio request or money is injected.
//! Native sinks and a process-only PCM recorder observe production ambience.
use crate::{
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily},
    },
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::CameraMode,
    planet::{
        biomes::{Biome, BiomeSampler, NatureManifest},
        excavation::VolumeHit,
        grid::PlanetGrid,
        ice::IceWorld,
        nature_view::{NatureTints, review_candidate},
        regrowth::{
            Candidate, ExclusionZones, GrowthKind, GrowthStage, Habitat, RegrowthEvaluator,
            RegrowthSampler, ReviewGrowthSite,
        },
        volume_round::VolumeRound,
        volume_view::review_volume_surface_ready,
    },
    player::controller::LocalBody,
    session::{GameState, LocalPlayer, Players, Role, RoundInfo, SnapshotEpoch, types::*},
    tools::{
        thermal::{MICRO_HEAT_PER_UNIT, ThermalHit},
        use_tool::travel,
    },
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{
    audio::{AudioSinkPlayback, SpatialAudioSink},
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Instant,
};

const SEED: u64 = 42;
const MIN_TREES: usize = 3;
#[derive(Clone, Debug)]
struct Tree {
    candidate: Candidate,
    site: ReviewGrowthSite,
    habitat: Habitat,
    biome: Biome,
    key: String,
    clear_m: f64,
}
#[derive(Clone, Debug)]
struct Plan {
    trees: Vec<Tree>,
    listener: DVec3,
    away: DVec3,
    look: DVec3,
}

/// Pick real nearby dry candidates from the frozen habitat and real manifest.
/// The test never changes weights, kind selectors, scale or ground positions.
fn plan(world: &World) -> Result<Plan, String> {
    let grid = world.resource::<PlanetGrid>();
    let home = world.resource::<HomeBase>();
    let volume = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("volume missing")?;
    let profile = &volume.profile;
    let manifest = world.resource::<NatureManifest>();
    let biomes = BiomeSampler::new(profile, &profile.strata.biome)?;
    let sampler = RegrowthSampler::new(
        profile.seed.decoration(),
        grid.radius(),
        profile.strata.bewuchs.clone(),
    )?;
    let evaluator = RegrowthEvaluator::new(grid, volume, Some(home), &sampler);
    let zones = ExclusionZones::default();
    let radius = grid.radius();
    let sea = radius + profile.strata.relief.kueste_hoehe_m;
    let start =
        profile.strata.relief.start_korridor_radius_m + profile.strata.relief.start_uebergang_m;
    // The independently rendered seed42 grove (HexId 852 / pine_b) is a
    // useful neighborhood reference. Still derive every individual species,
    // footprint, position and clear mask from the frozen world below.
    let grove_reference =
        DVec3::new(3.1430826701811037, 1187.2157551954408, 1613.6731864190438).normalize();
    let mut fields = grid
        .ids()
        .filter_map(|hex| {
            let d = grid.center(hex);
            let s = volume.relief.sample(d)?;
            let weights = biomes.weights(&s);
            let forest = weights.weight(Biome::Conifer) + weights.weight(Biome::Fungal);
            let distance = home.anchor.distance(d) * radius;
            (forest > 0.14 && distance > start + 35. && s.ground_radius_m > sea + 0.4).then_some((
                -forest * 4000. + distance * 0.15 + d.distance(grove_reference) * radius * 0.75,
                hex,
            ))
        })
        .collect::<Vec<_>>();
    fields.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_, hex) in fields.into_iter().take(36) {
        let mut trees = Vec::new();
        for c in sampler.candidates(grid, hex)? {
            if home.anchor.distance(c.direction) * radius < start + 55. {
                continue;
            }
            let Some(relief) = volume.relief.sample(c.direction) else {
                continue;
            };
            if relief.ground_radius_m < sea + 0.45 {
                continue;
            }
            let weights = biomes.weights(&relief);
            let biome = weights.choose(c.selector);
            if !matches!(biome, Biome::Conifer | Biome::Fungal) {
                continue;
            }
            let hw = biomes.habitat(&weights);
            let model = |i| manifest.variant(i, biome, c.selector);
            let habitat = Habitat {
                weights: hw.kinds,
                density: hw.density,
                clear_radius_m: std::array::from_fn(|i| model(i).footprint_radius_m),
                heights_m: std::array::from_fn(|i| model(i).height_m),
            };
            let Some(site) = evaluator.review_site(c, habitat, &zones)? else {
                continue;
            };
            let sample = volume.sample(grid, c.direction)?;
            if site.kind != GrowthKind::Tree
                || site.model_height_m < 1.2
                || sample.remaining_m < 0.24
                || sample.remaining_m > site.model_height_m * 0.85 + 2.0
            {
                continue;
            }
            let clear_m = (site.required_clear_ref_m + 1.0).max(3.2);
            if clear_m > 7.2 {
                continue;
            }
            let a = c.direction.any_orthonormal_vector();
            let b = c.direction.cross(a).normalize();
            if !(0..8).all(|i| {
                let angle = f64::from(i) * std::f64::consts::TAU / 8.;
                volume
                    .relief
                    .ground_radius(travel(
                        c.direction,
                        a * angle.cos() + b * angle.sin(),
                        clear_m,
                        radius,
                    ))
                    .is_some_and(|ground| ground > sea + 0.2)
            }) {
                continue;
            }
            trees.push(Tree {
                candidate: c,
                site,
                habitat,
                biome,
                key: model(GrowthKind::Tree.index()).key.clone(),
                clear_m,
            });
        }
        // A compact real cluster, not merely three unrelated trees within a
        // 180m diameter. Separate crowns and permit a dry viewpoint outside
        // the clearing masks, within 90m of every selected audible source.
        for anchor in &trees {
            let mut close = trees
                .iter()
                .filter(|t| {
                    t.candidate.id != anchor.candidate.id
                        && t.site.ground_pos.distance(anchor.site.ground_pos) < 24.
                })
                .collect::<Vec<_>>();
            close.sort_by(|a, b| {
                a.site
                    .ground_pos
                    .distance_squared(anchor.site.ground_pos)
                    .total_cmp(&b.site.ground_pos.distance_squared(anchor.site.ground_pos))
                    .then(a.candidate.id.cmp(&b.candidate.id))
            });
            let mut selected = vec![anchor.clone()];
            for t in close {
                if selected.iter().all(|other| {
                    other.site.ground_pos.distance(t.site.ground_pos)
                        > (other.site.clearance_radius_m + t.site.clearance_radius_m + 1.2).max(5.)
                }) {
                    selected.push(t.clone());
                    if selected.len() == MIN_TREES {
                        break;
                    }
                }
            }
            if selected.len() != MIN_TREES {
                continue;
            }
            let center =
                selected.iter().map(|t| t.site.ground_pos).sum::<DVec3>() / MIN_TREES as f64;
            let direction = center.normalize();
            let look = center
                + direction * selected.iter().map(|t| t.site.model_height_m).sum::<f64>()
                    / (MIN_TREES as f64 * 2.0);
            let a = direction.any_orthonormal_vector();
            let b = direction.cross(a).normalize();
            for i in 0..12 {
                let angle = f64::from(i) * std::f64::consts::TAU / 12.;
                let heading = a * angle.cos() + b * angle.sin();
                let listener = travel(direction, heading, 18., radius);
                let Ok(on) = volume.sample(grid, listener) else {
                    continue;
                };
                if on.normal.dot(listener) < 0.98
                    || on.remaining_m < 0.24
                    || on.ground_radius_m < sea + 0.2
                    || selected
                        .iter()
                        .any(|t| t.candidate.direction.distance(listener) * radius < t.clear_m + 3.)
                {
                    continue;
                }
                let eye = listener * (on.outer_radius_m + 1.8);
                if selected
                    .iter()
                    .any(|t| t.site.ground_pos.distance(eye) > 55.)
                {
                    continue;
                }
                let away = travel(direction, heading, 145., radius);
                let Ok(off) = volume.sample(grid, away) else {
                    continue;
                };
                if off.normal.dot(away) < 0.96
                    || off.remaining_m < 0.24
                    || off.ground_radius_m < sea + 0.2
                    || home.anchor.distance(away) * radius < start + 15.
                    || selected
                        .iter()
                        .any(|t| t.site.ground_pos.distance(away * off.outer_radius_m) < 115.)
                {
                    continue;
                }
                return Ok(Plan {
                    trees: selected,
                    listener,
                    away,
                    look,
                });
            }
        }
    }
    Err("no bounded real three-tree forest with safe near/far listener sites".into())
}

fn heat(volume: &VolumeRound, area: f64) -> Result<ThermalHit, String> {
    // Same conservative accelerator principle as E105 actual grove review.
    let worst = |f| {
        MaterialId::ALL
            .into_iter()
            .map(|m| {
                let p = volume.profile.material(m);
                p.waerme_pro_m3 / p.efficiency(f)
            })
            .fold(0., f64::max)
    };
    let family = ToolFamily::ALL
        .into_iter()
        .filter(|&f| {
            MaterialId::ALL
                .into_iter()
                .all(|m| volume.profile.material(m).efficiency(f) > 0.)
        })
        .min_by(|&a, &b| worst(a).total_cmp(&worst(b)))
        .ok_or("no common thermal family")?;
    let raw = (area
        * volume.profile.strata.verteilung.max_saeule_m
        * worst(family)
        * 1.35
        * MICRO_HEAT_PER_UNIT as f64)
        .ceil();
    if !(raw.is_finite() && raw > 0. && raw < u64::MAX as f64) {
        return Err("forest fixture heat overflow".into());
    }
    Ok(ThermalHit {
        family,
        energy_uj: raw as u64,
    })
}
fn verify_release(world: &World, p: &Plan, released: bool) -> Result<(), String> {
    let grid = world.resource::<PlanetGrid>();
    let volume = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("volume missing")?;
    let sampler = RegrowthSampler::new(
        volume.profile.seed.decoration(),
        grid.radius(),
        volume.profile.strata.bewuchs.clone(),
    )?;
    let mut evaluator =
        RegrowthEvaluator::new(grid, volume, Some(world.resource::<HomeBase>()), &sampler);
    for t in &p.trees {
        let g = evaluator.evaluate(t.candidate, t.habitat, &ExclusionZones::default())?;
        if released {
            let g = g.ok_or("actual tree footprint did not clear")?;
            if g.stage != GrowthStage::Released
                || g.kind != GrowthKind::Tree
                || g.ground_pos.distance(t.site.ground_pos) > 1e-8
                || g.scale != t.site.scale
            {
                return Err("actual released tree identity/scale/anchor changed".into());
            }
        } else if g.is_some_and(|g| g.stage == GrowthStage::Released) {
            return Err("test chose already released tree".into());
        }
    }
    Ok(())
}
fn clear(world: &mut World, p: &Plan) -> Result<(), String> {
    verify_release(world, p, false)?;
    let before = world.resource::<IceWorld>().volume().unwrap().removed_m3();
    let earned_before = world.resource::<Ledger>().earned;
    world.resource_scope(|world,mut ice:Mut<IceWorld>|world.resource_scope(|world,mut ledger:Mut<Ledger>| {
        let grid=world.resource::<PlanetGrid>(); let values=world.resource::<Balancing>();
        let v=ice.volume_mut().ok_or("volume missing")?;
        let mut hits=Vec::new();
        for t in &p.trees {
            let thermal=heat(v,std::f64::consts::PI*t.clear_m*t.clear_m)?;
            hits.push(VolumeHit{surface:SurfaceHit{cause:Cause::Dev,shape:HitShape::Disc{center:t.candidate.direction,radius_m:t.clear_m},max_area_m2:None,thermal:Some(thermal)},thermal});
        }
        let (report,receipt)=v.process(grid,values,&mut ledger,&hits)?;
        if receipt.is_none() || report.deltas.is_empty() || v.removed_m3()<=before {return Err("no actual checked vegetation clearing receipt".to_owned());}
        info!("ICE_FOREST_CLEARED actual_mask_count={} deltas={} removed_delta_m3={:.9} earned_delta={:.9}",hits.len(),report.deltas.len(),v.removed_m3()-before,ledger.earned-earned_before);
        Ok(())
    }))?;
    verify_release(world, p, true)
}

fn place(world: &mut World, dir: DVec3, look: DVec3) -> Result<(), String> {
    let grid = world.resource::<PlanetGrid>();
    let volume = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("missing volume")?;
    let feet = dir
        * volume
            .outer_radius(grid, dir)
            .ok_or("actual ground support missing")?;
    let eye = feet + dir * world.resource::<Balancing>().bewegung.augenhoehe_m;
    let pose = PlayerPose {
        pos: feet,
        look: (look - eye).normalize(),
    };
    let id = world.resource::<LocalPlayer>().0;
    let mut players = world.resource_mut::<Players>();
    let me = players.get_mut(id).ok_or("local player missing")?;
    me.pose = pose;
    me.motion.reset();
    me.using_tool = false;
    me.vehicle = None;
    *world.resource_mut::<CameraMode>() = CameraMode::Walk;
    let epoch = world.resource::<SnapshotEpoch>().0;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    Ok(())
}
fn listener(world: &mut World, expected: DVec3) -> Option<DVec3> {
    let me = world
        .resource::<Players>()
        .get(world.resource::<LocalPlayer>().0)?;
    if !me.connected
        || !me.motion.grounded
        || me.vehicle.is_some()
        || me.using_tool
        || me.pose.pos.normalize().distance(expected) * world.resource::<PlanetGrid>().radius()
            > 0.6
    {
        return None;
    }
    let grid = world.resource::<PlanetGrid>();
    let floor = world
        .resource::<IceWorld>()
        .volume()?
        .outer_radius(grid, me.pose.pos.normalize())?;
    if (me.pose.pos.length() - floor).abs() > 0.2 {
        return None;
    }
    let feet = me.pose.pos;
    let mut q = world.query_filtered::<&Transform, With<MainCamera>>();
    let cam = q.single(world).ok()?;
    let eye = world.resource::<WorldOrigin>().absolute(cam.translation);
    (eye.distance(feet) < 3.).then_some(eye)
}
fn actual_trees(world: &World, eye: DVec3) -> Vec<DVec3> {
    let mut trees = world
        .resource::<NatureTints>()
        .fields
        .values()
        .flatten()
        .filter(|t| {
            t.kind == GrowthKind::Tree
                && t.stage == GrowthStage::Released
                && matches!(t.biome, Biome::Conifer | Biome::Fungal)
                && t.ground_pos.distance_squared(eye) < 90. * 90.
        })
        .map(|t| t.ground_pos)
        .collect::<Vec<_>>();
    trees.sort_by(|a, b| a.distance_squared(eye).total_cmp(&b.distance_squared(eye)));
    trees.truncate(12);
    trees
}
fn root_ready(world: &World, eye: DVec3) -> bool {
    review_volume_surface_ready(world, world.resource::<PlanetGrid>().hex_at(eye))
}
fn models_ready(world: &World, p: &Plan) -> bool {
    p.trees.iter().all(|t| {
        review_candidate(world, t.candidate.id).is_some_and(|actual| {
            actual.growth.kind == GrowthKind::Tree
                && actual.growth.stage == GrowthStage::Released
                && actual.biome == t.biome
                && actual.model_key == t.key
                && actual.growth.ground_pos.distance(t.site.ground_pos) < 1e-8
                && actual.mesh_parts > 0
                && actual.inherited_visible
        })
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Setup,
    Before,
    Clearing,
    Listen,
    Away,
    Finish,
}
#[derive(Resource)]
struct Review {
    phase: Phase,
    boot: Instant,
    path: PathBuf,
    plan: Option<Plan>,
    since: f64,
    ready: Option<f64>,
    eligible: Option<f64>,
    wind_at: Option<f64>,
    call_at: Option<f64>,
    last_pos: BTreeMap<Entity, f64>,
    wind_advanced: bool,
    call_advanced: bool,
    call_count: u32,
    before_png: bool,
    active_png: bool,
    final_png: bool,
    prepared_m3: f64,
    prepared_earned: f64,
    min_trees: usize,
}
impl Review {
    fn transition(&mut self, phase: Phase, now: f64) {
        self.phase = phase;
        self.since = now;
        self.ready = None;
    }
}
fn picture(world: &mut World, path: &Path) -> Result<(), String> {
    if path.exists() {
        return Err("nonfresh forest review PNG".into());
    }
    world
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path.to_owned()));
    Ok(())
}
fn written(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| m.len() > 1024)
}
fn forest_sink_count(world: &mut World) -> usize {
    let mut q = world.query::<(&Name, &SpatialAudioSink)>();
    q.iter(world)
        .filter(|(n, s)| {
            n.as_str().starts_with("Audio audio/ice_layers/forest_")
                && !s.is_muted()
                && !s.is_paused()
                && s.volume().to_linear() > 0.001
                && s.position().as_secs_f64() > 0.
        })
        .count()
}
fn observe(
    world: &mut World,
    r: &mut Review,
    trees: &[DVec3],
    now: f64,
    frame: u32,
) -> Result<(), String> {
    let center = trees.iter().copied().sum::<DVec3>() / trees.len().max(1) as f64;
    let mut q = world.query::<(Entity, &Name, &SpatialAudioSink, &AbsolutePosition)>();
    for (entity, name, sink, source) in q.iter(world) {
        let name = name.as_str();
        let wind = name == "Audio audio/ice_layers/forest_wind.wav";
        let call = name.starts_with("Audio audio/ice_layers/forest_call_");
        let pos = sink.position().as_secs_f64();
        let gain = sink.volume().to_linear();
        if !(wind || call) || sink.is_paused() || sink.is_muted() || gain <= 0.001 || pos <= 0. {
            continue;
        }
        let matched = if wind {
            source.0.distance(center) < 1.0
        } else {
            trees.iter().any(|&t| source.0.distance(t) < 1e-6)
        };
        // Nature streaming can add a genuine tree between the collector and
        // this observer in the same frame; a moving average updates on the
        // following frame. Only a genuinely matched advancing wind sink
        // qualifies. Every individual call must match a real tree exactly.
        if !matched && wind {
            continue;
        }
        if !matched {
            return Err(format!(
                "actual forest call source not matched to a released tree {name} {:?}",
                source.0
            ));
        }
        let old = r.last_pos.insert(entity, pos);
        if old.is_none() {
            info!(
                "ICE_FOREST_LIVE_SINK frame={frame} {name} gain={gain:.6} position_s={pos:.4} source={:?} source_matches_actual_trees=true",
                source.0
            );
            if wind {
                r.wind_at.get_or_insert(now);
            } else {
                r.call_at.get_or_insert(now);
                r.call_count += 1;
            }
        }
        if old.is_some_and(|old| pos > old + 0.002) {
            if wind {
                r.wind_advanced = true;
            } else {
                r.call_advanced = true;
            }
        }
    }
    Ok(())
}
pub(super) fn install(app: &mut App) {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let path = std::env::var_os("EISPLANET_REVIEW_PNG").map(PathBuf::from);
    if !args.iter().any(|a| a == "--volume")
        || args
            .iter()
            .filter(|a| a.as_str() != "--volume")
            .map(String::as_str)
            .collect::<Vec<_>>()
            != ["--solo"]
        || std::env::var("EISPLANET_REVIEW_FRAMES").as_deref() != Ok("6000")
        || path.as_ref().is_none_or(|p| {
            p.exists()
                || !p.parent().is_some_and(|d| d.is_dir())
                || p.with_file_name("view-before.png").exists()
                || p.with_file_name("view-active.png").exists()
        })
    {
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            error!("ICE_FOREST_FAILED require fresh isolated volume Solo review");
            exit.write(AppExit::error());
        });
        return;
    }
    app.insert_resource(Review {
        phase: Phase::Setup,
        boot: Instant::now(),
        path: path.unwrap(),
        plan: None,
        since: 0.,
        ready: None,
        eligible: None,
        wind_at: None,
        call_at: None,
        last_pos: BTreeMap::new(),
        wind_advanced: false,
        call_advanced: false,
        call_count: 0,
        before_png: false,
        active_png: false,
        final_png: false,
        prepared_m3: 0.,
        prepared_earned: 0.,
        min_trees: usize::MAX,
    });
}
fn step(world: &mut World, r: &mut Review, frame: u32, now: f64) -> Result<(), String> {
    if r.boot.elapsed().as_secs_f64() > 70. {
        return Err("native forest wall timeout".into());
    }
    if r.phase == Phase::Setup {
        if frame < 40 || !super::capture_ready() {
            return Ok(());
        }
        if world.resource::<RoundInfo>().seed != SEED {
            crate::session::begin_new_solo(world, SEED)?;
            return Ok(());
        }
        let p = plan(world)?;
        verify_release(world, &p, false)?;
        for t in &p.trees {
            info!(
                "ICE_FOREST_PLANNED seed={SEED} id={:?} biome={} model={} actual_ground={:?} scaled_height_m={:.4} clear_m={:.4}",
                t.candidate.id,
                t.biome.key(),
                t.key,
                t.site.ground_pos,
                t.site.model_height_m,
                t.clear_m
            );
        }
        place(world, p.listener, p.look)?;
        r.plan = Some(p);
        r.transition(Phase::Before, now);
        return Ok(());
    }
    let p = r.plan.clone().ok_or("forest plan missing")?;
    let before = r.path.with_file_name("view-before.png");
    let active = r.path.with_file_name("view-active.png");
    match r.phase {
        Phase::Before => {
            let Some(eye) = listener(world, p.listener) else {
                return Ok(());
            };
            if !root_ready(world, eye) {
                return Ok(());
            }
            if actual_trees(world, eye).len() >= MIN_TREES || forest_sink_count(world) > 0 {
                return Err("forest sound before actual thaw".into());
            }
            let ready = *r.ready.get_or_insert(now);
            if now - ready >= 1.0 && !r.before_png {
                info!(
                    "ICE_FOREST_BEFORE grounded=true released_trees_below_threshold=true forest_sinks=0 seconds={:.3}",
                    now - ready
                );
                picture(world, &before)?;
                r.before_png = true;
            }
            if r.before_png && written(&before) {
                r.transition(Phase::Clearing, now);
            }
        }
        Phase::Clearing => {
            clear(world, &p)?;
            r.prepared_m3 = world.resource::<IceWorld>().volume().unwrap().removed_m3();
            r.prepared_earned = world.resource::<Ledger>().earned;
            // Same actual ice-supported listener position, not a flying view.
            place(world, p.listener, p.look)?;
            r.transition(Phase::Listen, now);
        }
        Phase::Listen => {
            let Some(eye) = listener(world, p.listener) else {
                if r.eligible.is_some() {
                    return Err("listener lost grounded support during playback".into());
                }
                return Ok(());
            };
            let trees = actual_trees(world, eye);
            if trees.len() < MIN_TREES {
                if r.eligible.is_some() {
                    return Err("actual released tree set vanished during listen".into());
                }
                return Ok(());
            }
            let eligible = *r.eligible.get_or_insert_with(|| {
                info!(
                    "ICE_FOREST_ELIGIBLE grounded=true unseated=true trees={} eye={eye:?}",
                    trees.len()
                );
                now
            });
            r.min_trees = r.min_trees.min(trees.len());
            observe(world, r, &trees, now, frame)?;
            if r.call_count > 1 {
                return Err("multiple calls in bounded first-call review window".into());
            }
            if let Some(call) = r.call_at {
                if !(3.75..=7.0).contains(&(call - eligible)) {
                    return Err(format!(
                        "first real nature call delay {:.3}s outside 4-6s+native latency",
                        call - eligible
                    ));
                }
            }
            if now - eligible > 7.5 && (!r.wind_advanced || !r.call_advanced) {
                return Err("actual wind or first spatial call did not advance".into());
            }
            if r.wind_advanced
                && r.call_advanced
                && !r.active_png
                && models_ready(world, &p)
                && root_ready(world, eye)
            {
                picture(world, &active)?;
                r.active_png = true;
                info!(
                    "ICE_FOREST_ACTIVE_PICTURE actual_tree_models={} grounded=true",
                    p.trees.len()
                );
            }
            if r.active_png && written(&active) && now - eligible >= 8.0 {
                let delay = r.call_at.ok_or("missing call start")? - eligible;
                info!(
                    "ICE_FOREST_LISTEN_RESULT actual_released_trees={} real_wind_advanced=true real_call_advanced=true call_count={} first_call_delay_s={delay:.3} grounded=true sources_match=true",
                    r.min_trees, r.call_count
                );
                place(world, p.away, p.look)?;
                r.transition(Phase::Away, now);
                info!("ICE_FOREST_LEFT grounded_destination=true review_relocation_m=145");
            } else if now - eligible > 10.2 {
                return Err(
                    "native tree model/active screenshot not ready within measured forest window"
                        .into(),
                );
            }
        }
        Phase::Away => {
            let Some(eye) = listener(world, p.away) else {
                return Ok(());
            };
            let trees = actual_trees(world, eye);
            let sinks = forest_sink_count(world);
            if trees.len() >= MIN_TREES {
                return Err("away point still satisfies forest gate".into());
            }
            if now - r.since >= 2.0 && sinks > 0 {
                return Err("forest spatial voices linger after departure".into());
            }
            if now - r.since < 2.0 || !root_ready(world, eye) {
                return Ok(());
            }
            let same =
                (world.resource::<IceWorld>().volume().unwrap().removed_m3() - r.prepared_m3).abs()
                    < 1e-9
                    && (world.resource::<Ledger>().earned - r.prepared_earned).abs() < 1e-9;
            if !same {
                return Err("mass/economy changed during passive forest audio".into());
            }
            info!(
                "ICE_FOREST_RESULT real_tree_count={} grounded_unseated=true actual_wind=true actual_call=true no_early_forest=true no_stale_forest=true no_extra_mass_or_income=true",
                r.min_trees
            );
            picture(world, &r.path)?;
            r.final_png = true;
            r.transition(Phase::Finish, now);
        }
        Phase::Finish => {
            if r.final_png && written(&r.path) {
                info!(
                    "ICE_FOREST_NATIVE_COMPLETE path_bytes={}",
                    r.path.metadata().unwrap().len()
                );
                world.write_message(AppExit::Success);
            } else if now - r.since > 5. {
                return Err("native final forest PNG timeout".into());
            }
        }
        Phase::Setup => unreachable!(),
    }
    Ok(())
}
pub(super) fn frame(world: &mut World, frame: u32) {
    if *world.resource::<Role>() != Role::Solo
        || *world.resource::<State<GameState>>().get() != GameState::Playing
        || !crate::session::volume_requested()
    {
        return;
    }
    if !world.contains_resource::<Review>() {
        return;
    }
    let now = world.resource::<Time<Real>>().elapsed_secs_f64();
    world.resource_scope(|world, mut r: Mut<Review>| {
        if let Err(e) = step(world, &mut r, frame, now) {
            error!("ICE_FOREST_FAILED {e}");
            world.write_message(AppExit::error());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::balancing::strata::WorldSeed;
    #[test]
    fn real_forest_three_actual_seeded_tree_masks_clear_with_checked_ledger() {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(SEED), &values.welt)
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
        let p = plan(&world).unwrap();
        assert_eq!(p.trees.len(), MIN_TREES);
        let again = plan(&world).unwrap();
        assert_eq!(p.listener, again.listener);
        assert_eq!(p.away, again.away);
        assert_eq!(
            p.trees.iter().map(|t| t.candidate.id).collect::<Vec<_>>(),
            again
                .trees
                .iter()
                .map(|t| t.candidate.id)
                .collect::<Vec<_>>()
        );
        verify_release(&world, &p, false).unwrap();
        clear(&mut world, &p).unwrap();
        verify_release(&world, &p, true).unwrap();
        assert!(world.resource::<IceWorld>().volume().unwrap().removed_m3() > 0.);
        // Nature proof is exact simulation only here; the native review must
        // independently observe emitted tints and actual spatial sink/PCM.
    }
}
