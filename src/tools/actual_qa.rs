//! E100 QA only: actual 30-Hz host action, shop purchase, locomotion,
//! hand emitters / finite projectile flight, E97 raster/depth and E101
//! receipts. No duplicate heat formulas or nominal width estimates.
//! No window/GPU/audio, no real-time playtime or affordability claim.
use crate::{
    balancing::{
        Balancing,
        strata::{MaterialId, WorldProfile, WorldSeed},
    },
    economy::ledger::{Ledger, LedgerPlugin},
    game::home_base::HomeBase,
    planet::{
        depth_store::{Baseline, DepthCell, Region},
        excavation::ExcavationWorld,
        grid::PlanetGrid,
        ice::{IcePlugin, IceWorld},
        patch::{CELL_M, PatchKey},
        surface_query::{DepthSurface, support_radius},
        volume_round::VolumeRound,
    },
    projectiles::Projectiles,
    session::{
        GameState, Outbox, Players, Role, SessionPlugin, TICK_HZ, TickHits, TickVolume,
        begin_volume_session, types::*,
    },
    shop::{Inventory, ShopPlugin},
    tools::use_tool::travel,
};
use bevy::{
    math::{DVec2, DVec3},
    prelude::*,
    state::app::StatesPlugin,
};
use std::time::{Duration, Instant};

const SEED: WorldSeed = WorldSeed(42);
const HELD_TICKS: u32 = 60;
const KEYS: [&str; 14] = [
    "atem",
    "feuerstock",
    "feuerzeug",
    "sturmfeuerzeug",
    "bunsenbrenner",
    "unkrautbrenner",
    "doppel_unkrautbrenner",
    "flammenwerfer",
    "grosser_flammenwerfer",
    "lava_gun",
    "lavawerfer",
    "plasmapistole",
    "plasmagewehr",
    "plasmawerfer",
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Site {
    Starter,
    Natural,
}
#[derive(Clone, Copy)]
struct Plan {
    feet_dir: DVec3,
    heading: DVec3,
    side: DVec3,
    target_dir: DVec3,
    initial_layers: u32,
}
fn actual_profile() -> (Balancing, WorldProfile) {
    let (b, s) = Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
    let p = s
        .expect("bundled volume profile")
        .freeze(SEED, &b.welt)
        .unwrap();
    (b, p)
}

fn aim_distance(b: &Balancing, key: &str) -> f64 {
    (b.werkzeuge[key].reichweite_m * 0.65).clamp(0.10, 6.)
}

/// Natural geology can have real stepped thickness even over a flat relief
/// bed. Check the same authoritative support and actual initial ray that the
/// ordinary short tool will use; do not measure an impossible pose/aim.
fn valid_natural_aim(
    grid: &PlanetGrid,
    v: &VolumeRound,
    d: DVec3,
    heading: DVec3,
    b: &Balancing,
) -> bool {
    let surface = DepthSurface::new(grid, v);
    let Ok(floor) = support_radius(&surface, d, b.homebase.collision_radius_m) else {
        return false;
    };
    let Some(center_r) = v.outer_radius(grid, d) else {
        return false;
    };
    if floor - center_r > 0.08 {
        return false;
    }
    let col = v.strata.column_at(&v.relief, d);
    let eye = d * (floor + b.bewegung.augenhoehe_m);
    for key in ["atem", "grosser_flammenwerfer", "lava_gun", "plasmagewehr"] {
        let goal = travel(d, heading, aim_distance(b, key), grid.radius());
        let Some(radius) = v.outer_radius(grid, goal) else {
            return false;
        };
        if key == "atem" {
            // The very short Breath footprint must actually be on the
            // same natural column regime, with room for its real 2s cut.
            if v.strata.column_at(&v.relief, goal) != col || (floor - radius).abs() > 0.09 {
                return false;
            }
            let h = heading
                .reject_from_normalized(goal)
                .normalize_or(goal.any_orthonormal_vector());
            let side = goal.cross(h).normalize();
            for vector in [h, -h, side, -side] {
                let p = travel(goal, vector, 0.10, grid.radius());
                if v.strata.column_at(&v.relief, p) != col
                    || v.outer_radius(grid, p)
                        .is_none_or(|r| (floor - r).abs() > 0.10)
                {
                    return false;
                }
            }
        }
        let aim = (goal * radius - eye).normalize();
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: d * floor,
                look: aim,
            },
        );
        let p = players.get_mut(PlayerId::HOST).unwrap();
        p.tool = key.into();
        p.using_tool = true;
        p.aim_from = eye;
        p.aim = aim;
        let Some(hit) = super::use_tool::tool_aim_on_surface(p, b, &surface).and_then(|a| a.target)
        else {
            return false;
        };
        let reach = b.werkzeuge[key].reichweite_m;
        if hit.distance_m > reach * 0.90 {
            return false;
        }
        if key == "atem"
            && (hit.contact != crate::planet::surface_query::ContactKind::Surface
                || super::use_tool::arc_m(hit.point, goal, grid.radius()) > 0.03)
        {
            return false;
        }
    }
    true
}

fn plan(
    grid: &PlanetGrid,
    v: &VolumeRound,
    home: &HomeBase,
    site: Site,
    key: &str,
    b: &Balancing,
) -> Plan {
    let (dir, heading) = match site {
        Site::Starter => {
            // Outside the actual station footprint, inside the flattened
            // cap even for the largest ordinary impact disc.
            let d = travel(home.anchor, home.right(), 18., grid.radius());
            (d, home.forward.reject_from_normalized(d).normalize())
        }
        Site::Natural => {
            // Same actual seed-derived deep, layered dry area for each
            // representative. No prepared raw cells or changed profile.
            let cut = v.profile.strata.relief.start_korridor_radius_m
                + v.profile.strata.relief.start_uebergang_m
                + 45.;
            let sea = v.profile.radius_m + v.profile.strata.relief.kueste_hoehe_m;
            let mut selected = None;
            'find: for h in grid.ids() {
                let center = grid.center(h);
                if center.distance(home.anchor) * grid.radius() < cut {
                    continue;
                }
                let (u, w) = grid.basis(h);
                for (x, y) in [
                    (0., 0.),
                    (2., 0.),
                    (-2., 0.),
                    (0., 2.),
                    (0., -2.),
                    (4., 4.),
                    (-4., -4.),
                ] {
                    let d = grid.from_local(h, DVec2::new(x, y));
                    let Some(r) = v.relief.sample(d) else {
                        continue;
                    };
                    if r.ground_radius_m < sea + 0.5 || r.normal.dot(d) < 0.98 {
                        continue;
                    }
                    let col = v.strata.column_at(&v.relief, d);
                    if col.total_depth_mm() < 4000
                        || col.layers().len() < 3
                        || !col
                            .layers()
                            .iter()
                            .any(|l| l.material == MaterialId::Glacier as u8)
                    {
                        continue;
                    }
                    for h in [u, -u, w, -w] {
                        let heading = h
                            .reject_from_normalized(d)
                            .normalize_or(d.any_orthonormal_vector());
                        if valid_natural_aim(grid, v, d, heading, b) {
                            selected = Some((d, heading));
                            break 'find;
                        }
                    }
                }
            }

            selected.expect("actual seed42 natural layered test site")
        }
    };
    let side = heading.cross(dir).normalize();
    // Common stationary aiming rule: 65% reach, capped at 6 m so
    // short tools are used within range and long shots hit the same local
    // physical site. This is not a claimed maximum-width/long-range test.
    let target_m = aim_distance(b, key);
    let target_dir = travel(dir, heading, target_m, grid.radius());
    let initial_layers = v.strata.column_at(&v.relief, target_dir).total_depth_mm();
    Plan {
        feet_dir: dir,
        heading,
        side,
        target_dir,
        initial_layers,
    }
}
#[derive(Default)]
struct Observed {
    offered_uj: u128,
    hits: u64,
    receipts: u64,
    settle_ticks: u32,
    direct: [f64; 8],
    auto: [f64; 8],
    positive_cells: u64,
    residual_only_cells: u64,
    fully_cleared_cells: u64,
    area_m2: f64,
    max_removed_mm: u32,
    lateral_m: f64,
    longitudinal_m: f64,
    earned: f64,
    volume_m3: f64,
    elapsed_ms: f64,
    purchase_debit: f64,
}
impl Observed {
    fn add_tick(&mut self, world: &World, held: bool) {
        let hits = world.resource::<TickHits>();
        for h in &hits.0 {
            assert_eq!(h.cause, Cause::Player(PlayerId::HOST));
            let thermal = h
                .thermal
                .expect("actual production emitter must supply frozen heat profile");
            assert!(thermal.energy_uj > 0);
            self.hits += 1;
            self.offered_uj += u128::from(thermal.energy_uj);
        }
        let tick = world.resource::<TickVolume>();
        if tick.receipt.is_some() {
            self.receipts += 1;
        }
        for d in &tick.deltas {
            assert_eq!(d.cause, Cause::Player(PlayerId::HOST));
            assert!(
                !d.completed,
                "local emitter comparison must not auto-complete a field"
            );
            if d.direct_mm_cells.iter().any(|n| *n > 0) {
                assert!(
                    tick.receipt.is_some(),
                    "actual paid removal needs a confirmed volume receipt"
                );
            }
            for m in MaterialId::ALL {
                self.direct[m.index()] += d.direct_m3(m);
                self.auto[m.index()] += d.auto_m3(m);
            }
        }
        if !held {
            self.settle_ticks += 1;
        }
    }
}

fn depth_max(baseline: &impl Baseline, key: PatchKey, r: Region, cell: DepthCell) -> u32 {
    if cell != DepthCell::FINISHED {
        return cell.removed_mm;
    }
    if let Some(col) = baseline.uniform(key, r) {
        return col.total_depth_mm();
    }
    // Exact fallback: only actual edited cells, never global grid.
    let mut max = 0;
    for y in r.y..r.y + r.size {
        for x in r.x..r.x + r.size {
            max = max.max(baseline.column(key, x, y).total_depth_mm());
        }
    }
    max
}
fn observe_raster(world: &World, p: Plan, site: Site, o: &mut Observed) {
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume().unwrap();
    let baseline = v.strata.baseline(grid, &v.relief);
    let mut lateral = [f64::INFINITY, f64::NEG_INFINITY];
    let mut longitudinal = lateral;
    for key in v.excavation.depth().changed_keys() {
        assert!(!v.excavation.is_complete(key.hex));
        let valid = ExcavationWorld::valid_mask(grid, key).unwrap();
        let field = v
            .excavation
            .field(key.hex)
            .expect("actual changed field ledger");
        v.excavation.depth().visit_changed_regions(key, |r, cell| {
            let count = u64::from(r.size).pow(2);
            if cell.removed_mm == 0 {
                assert!(
                    cell.residual_heat_uj > 0,
                    "stored changed cell must be actual heat/removal"
                );
                o.residual_only_cells += count;
                return;
            }
            // Exact coverage from stored changed regions, no nominal shape.
            let mask = if r.size == 64 {
                u64::MAX
            } else {
                ((1u64 << r.size) - 1) << r.x
            };
            assert!(
                valid[r.y as usize..(r.y + r.size) as usize]
                    .iter()
                    .all(|b| b & mask == mask),
                "actual edit covers invalid field cells"
            );
            o.positive_cells += count;
            o.area_m2 += count as f64 * field.reference_cell_area_m2;
            if cell == DepthCell::FINISHED {
                o.fully_cleared_cells += count;
            }
            o.max_removed_mm = o.max_removed_mm.max(depth_max(&baseline, key, r, cell));
            let (gx, gy) = r.global_xy(key);
            // Project the whole actual edited cell rectangles into common
            // reference-metre tangent axes. At the 1.6m patch bound the
            // Lambert arc/chord difference is sub-mm. This width is a
            // measured occupied bounding span, not a nominal nozzle width.
            for x in [gx, gx + i32::from(r.size)] {
                for y in [gy, gy + i32::from(r.size)] {
                    let d = grid.from_local(key.hex, DVec2::new(x as f64, y as f64) * CELL_M);
                    if site == Site::Starter {
                        assert!(
                            d.distance(v.relief.start_direction()) * grid.radius()
                                < v.profile.strata.relief.start_korridor_radius_m + 0.03,
                            "starter comparison left common frozen starter cap"
                        );
                    }
                    let lat = d.dot(p.side) * grid.radius();
                    let lon = d.dot(p.heading) * grid.radius();
                    lateral[0] = lateral[0].min(lat);
                    lateral[1] = lateral[1].max(lat);
                    longitudinal[0] = longitudinal[0].min(lon);
                    longitudinal[1] = longitudinal[1].max(lon);
                }
            }
        });
    }
    if o.positive_cells > 0 {
        o.lateral_m = lateral[1] - lateral[0];
        o.longitudinal_m = longitudinal[1] - longitudinal[0];
    }
    o.volume_m3 = v.removed_m3();
    o.earned = world.resource::<Ledger>().earned;
    assert!(o.auto.iter().all(|v| *v == 0.));
    let paid = o.direct.iter().sum::<f64>();
    assert!(
        (paid - o.volume_m3).abs() <= 1e-8 * (1. + paid.abs()),
        "actual E97 depth ledger and E101 direct receipts differ: {} vs {}",
        o.volume_m3,
        paid
    );
    assert!(
        (o.earned
            - MaterialId::ALL
                .into_iter()
                .map(|m| o.direct[m.index()] * v.profile.material(m).erloes_pro_m3)
                .sum::<f64>())
        .abs()
            <= 1e-7 * (1. + o.earned.abs()),
        "actual direct wallet mismatch"
    );
    v.accounting
        .validate_wallet(world.resource::<Ledger>(), world.resource::<Balancing>())
        .unwrap();
}
fn one_tick(app: &mut App, p: Plan, active: bool) {
    // Genuine Outbox→session→movement→Tools→Thaw/ledger fixed schedule.
    // Aim at the actual current outer surface from the current host eye,
    // rather than reusing a stale spherical radius after removal.
    let (look, eye) = {
        let w = app.world();
        let actor = w.resource::<Players>().get(PlayerId::HOST).unwrap();
        let grid = w.resource::<PlanetGrid>();
        let v = w.resource::<IceWorld>().volume().unwrap();
        let eye = actor.pose.pos
            + actor.pose.pos.normalize() * w.resource::<Balancing>().bewegung.augenhoehe_m;
        let target = p.target_dir * v.outer_radius(grid, p.target_dir).expect("actual target");
        ((target - eye).normalize(), eye)
    };
    {
        let w = app.world_mut();
        let mut out = w.resource_mut::<Outbox>();
        out.push(ActionKind::Walk(WalkIntent {
            look,
            enabled: true,
            ..default()
        }));
        out.push(ActionKind::UseTool {
            active,
            from: eye,
            aim: look,
        });
    }
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f64(1.0 / TICK_HZ));
    app.world_mut().run_schedule(FixedUpdate);
}
fn qa_app(original: &Balancing, profile: &WorldProfile) -> (App, Balancing) {
    let mut values = original.clone();
    // Explicit isolated PURCHASE budget only, so actual shop and validated
    // wallet remain usable. All material/tool rates, intervals and prices
    // unchanged; this is not a progression or funding measurement.
    values.wirtschaft.startgeld = values
        .werkzeuge
        .values()
        .map(|t| t.preis)
        .fold(0., f64::max)
        + 10.;

    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        SessionPlugin,
        LedgerPlugin,
        ShopPlugin,
        IcePlugin,
    ));
    super::breath::e100_raster_qa_install(&mut app);
    crate::heat_tools::e100_raster_qa_install(&mut app);
    crate::projectiles::e100_raster_qa_install(&mut app);
    app.finish();
    app.cleanup();
    begin_volume_session(
        app.world_mut(),
        Role::Solo,
        PlayerId::HOST,
        values.clone(),
        profile.clone(),
    )
    .unwrap();
    app.world_mut()
        .insert_resource(State::new(GameState::Playing));
    (app, values)
}

fn equip(app: &mut App, p: Plan, values: &Balancing, key: &str) -> f64 {
    let price = values.werkzeuge[key].preis;
    let feet = {
        let g = app.world().resource::<PlanetGrid>();
        let v = app.world().resource::<IceWorld>().volume().unwrap();
        p.feet_dir
            * support_radius(
                &DepthSurface::new(g, v),
                p.feet_dir,
                values.homebase.collision_radius_m,
            )
            .unwrap()
    };
    app.world_mut().resource_mut::<Players>().join(
        PlayerId::HOST,
        PlayerPose {
            pos: feet,
            look: p.heading,
        },
    );
    let before = app.world().resource::<Ledger>().money;
    // Real purchase / equip; Atem is already unlocked by normal setup.
    app.world_mut()
        .resource_mut::<Outbox>()
        .push(if key == "atem" {
            ActionKind::SelectTool(key.into())
        } else {
            ActionKind::Buy {
                item: ItemKey {
                    category: Category::Werkzeug,
                    key: key.into(),
                },
                at: feet,
            }
        });
    one_tick(app, p, false);
    let selected = app
        .world()
        .resource::<Players>()
        .get(PlayerId::HOST)
        .unwrap();
    assert_eq!(selected.tool, key, "actual host purchase/equip");
    assert!(app.world().resource::<Inventory>().tools.contains(key));
    let debit = before - app.world().resource::<Ledger>().money;
    assert!(
        (debit - if key == "atem" { 0. } else { price }).abs() < 1e-7,
        "real test purchase debit"
    );
    debit
}

fn measure_interval(app: &mut App, p: Plan) -> Observed {
    let start_tick = app
        .world()
        .resource::<IceWorld>()
        .volume()
        .unwrap()
        .simulation_tick;
    let mut o = Observed { ..default() };
    for _ in 0..HELD_TICKS {
        one_tick(app, p, true);
        assert!(
            app.world()
                .resource::<Players>()
                .get(PlayerId::HOST)
                .unwrap()
                .using_tool
        );
        o.add_tick(app.world(), true);
    }
    // Real release and only already-launched flight completion. No extra
    // held time or new shot permitted; note tail ticks separately.
    one_tick(app, p, false);
    o.add_tick(app.world(), false);
    for _ in 0..180 {
        if app.world().resource::<Projectiles>().flying.is_empty() {
            break;
        }
        one_tick(app, p, false);
        o.add_tick(app.world(), false);
    }
    assert!(
        app.world().resource::<Projectiles>().flying.is_empty(),
        "actual game shot did not terminate"
    );
    assert!(
        !app.world()
            .resource::<Players>()
            .get(PlayerId::HOST)
            .unwrap()
            .using_tool
    );
    assert_eq!(
        app.world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .simulation_tick
            - start_tick,
        u64::from(HELD_TICKS + o.settle_ticks)
    );
    o
}

fn run(original: &Balancing, profile: &WorldProfile, key: &str, site: Site) -> Observed {
    let start = Instant::now();
    let (mut app, values) = qa_app(original, profile);
    let p = {
        let w = app.world();
        let g = w.resource::<PlanetGrid>();
        let v = w.resource::<IceWorld>().volume().unwrap();
        plan(g, v, w.resource::<HomeBase>(), site, key, &values)
    };
    let debit = equip(&mut app, p, &values, key);
    assert_eq!(
        app.world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .removed_m3(),
        0.
    );
    let mut o = measure_interval(&mut app, p);
    o.purchase_debit = debit;
    observe_raster(app.world(), p, site, &mut o);
    o.elapsed_ms = start.elapsed().as_secs_f64() * 1000.;
    let materials = MaterialId::ALL
        .into_iter()
        .map(|m| format!("{}={:.9}", m.key(), o.direct[m.index()]))
        .collect::<Vec<_>>()
        .join(" ");
    println!(
        "E100_ACTUAL site={site:?} tool={key} seed={} held_ticks={HELD_TICKS} hz={TICK_HZ} release_tail_ticks={} initial_target_mm={} purchase_debit={:.2} hits={} offered_uj={} receipts={} positive_cells={} residual_only_cells={} cleared_cells={} actual_area_m2={:.6} actual_lateral_span_m={:.6} actual_longitudinal_span_m={:.6} max_removed_mm={} volume_m3={:.9} earned={:.9} cpu_ms={:.1} material_direct_m3 {materials}",
        SEED.0,
        o.settle_ticks,
        p.initial_layers,
        o.purchase_debit,
        o.hits,
        o.offered_uj,
        o.receipts,
        o.positive_cells,
        o.residual_only_cells,
        o.fully_cleared_cells,
        o.area_m2,
        o.lateral_m,
        o.longitudinal_m,
        o.max_removed_mm,
        o.volume_m3,
        o.earned,
        o.elapsed_ms
    );
    assert!(
        o.hits > 0 && o.offered_uj > 0,
        "actual emitter did not hit on {site:?} {key}"
    );
    assert!(
        o.receipts > 0 && o.positive_cells > 0 && o.max_removed_mm > 0 && o.volume_m3 > 0.0,
        "actual ordinary emitter removed no volume on {site:?} {key}"
    );
    assert!(o.lateral_m > 0. && o.longitudinal_m > 0.);
    o
}

#[test]
fn actual_30hz_all_fourteen_shop_emitters_raster_in_same_starter_seed() {
    let (b, p) = actual_profile();
    assert_eq!(b.werkzeuge.len(), KEYS.len());
    let results = KEYS
        .into_iter()
        .map(|k| (k, run(&b, &p, k, Site::Starter)))
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(results.len(), 14);
    for o in results.values() {
        assert!(
            o.max_removed_mm <= p.starter_total_mm(),
            "starter test changed a deeper non-starter cell"
        );
    }
    // Actual measured footprint distinctions, not comparisons of catalogue
    // width settings. A broad flame and large impact must not be reduced to
    // the same tiny footprint as an early point/narrow beam tool.
    assert!(results["grosser_flammenwerfer"].lateral_m > 2. * results["lava_gun"].lateral_m);
    assert!(results["plasmawerfer"].area_m2 > results["feuerstock"].area_m2);
    assert!(results["atem"].volume_m3 < results["grosser_flammenwerfer"].volume_m3);
}

#[test]
fn actual_30hz_representative_emitters_raster_in_same_natural_layered_seed() {
    let (b, p) = actual_profile();
    // Independent actual deep profile at the same generated site; no
    // starter-depth cap and no accelerated cut in the measured interval.
    let results = ["atem", "grosser_flammenwerfer", "lava_gun", "plasmagewehr"]
        .into_iter()
        .map(|k| (k, run(&b, &p, k, Site::Natural)))
        .collect::<std::collections::BTreeMap<_, _>>();
    assert!(results["grosser_flammenwerfer"].lateral_m > results["lava_gun"].lateral_m);
    assert!(results["lava_gun"].max_removed_mm > results["atem"].max_removed_mm);
    // Harder material capability separately covered by the existing
    // 14×8 exact homogeneous E97 kernel and actual material scanner/audio
    // fixtures; the natural untouched site reports exactly whatever sorts
    // its actual emissions reached in these two seconds, including zeros.
}

#[derive(Debug)]
struct HardResult {
    center: DVec3,
    prep_m3: f64,
    prep_mm: u32,
    center_delta_mm: u32,
    hits: u64,
    offered_uj: u128,
    receipts: u64,
    crystal_m3: f64,
    total_m3: f64,
    earned_delta: f64,
}
fn crystal_case(original: &Balancing, profile: &WorldProfile, key: &str) -> HardResult {
    let (mut app, values) = qa_app(original, profile);
    let (center, prepared_side) =
        crate::planet::ice_review::e100_raster_qa_prepare(app.world_mut(), MaterialId::Crystal)
            .unwrap();
    // E110 found and prepared a true uniform local material disc. Use the
    // same physical short-tool stance for BOTH tools inside that disc,
    // not the farther E110 audio-camera stance.
    let p = {
        let w = app.world();
        let g = w.resource::<PlanetGrid>();
        let v = w.resource::<IceWorld>().volume().unwrap();
        let outward = (prepared_side - center * prepared_side.dot(center)).normalize();
        let d = travel(center, outward, 0.30, g.radius());
        let heading = (center - d * center.dot(d)).normalize();
        let actual = v.sample(g, center).unwrap();
        assert_eq!(actual.material, Some(MaterialId::Crystal));
        assert_eq!(v.sample(g, d).unwrap().material, Some(MaterialId::Crystal));
        Plan {
            feet_dir: d,
            heading,
            side: heading.cross(d).normalize(),
            target_dir: center,
            initial_layers: v.strata.column_at(&v.relief, center).total_depth_mm(),
        }
    };
    let debit = equip(&mut app, p, &values, key);
    let (before_m3, before_earned, before_center) = {
        let w = app.world();
        let v = w.resource::<IceWorld>().volume().unwrap();
        let sample = v.sample(w.resource::<PlanetGrid>(), center).unwrap();
        assert_eq!(sample.material, Some(MaterialId::Crystal));
        (
            v.removed_m3(),
            w.resource::<Ledger>().earned,
            sample.removed_m,
        )
    };
    let mut o = measure_interval(&mut app, p);
    o.purchase_debit = debit;
    let w = app.world();
    let v = w.resource::<IceWorld>().volume().unwrap();
    let after_center = v
        .sample(w.resource::<PlanetGrid>(), center)
        .unwrap()
        .removed_m;
    let total = v.removed_m3() - before_m3;
    let earned = w.resource::<Ledger>().earned - before_earned;
    let direct = o.direct.iter().sum::<f64>();
    assert!(o.auto.iter().all(|n| *n == 0.));
    assert!(
        (total - direct).abs() < 1e-8 * (1. + direct.abs()),
        "only true post-prep direct volume"
    );
    assert!(
        (earned
            - MaterialId::ALL
                .into_iter()
                .map(|m| o.direct[m.index()] * v.profile.material(m).erloes_pro_m3)
                .sum::<f64>())
        .abs()
            < 1e-7 * (1. + earned.abs()),
        "only true post-prep direct material income"
    );
    v.accounting
        .validate_wallet(w.resource::<Ledger>(), w.resource::<Balancing>())
        .unwrap();
    assert!(
        o.hits > 0 && o.offered_uj > 0,
        "actual ordinary tool must hit crystal test site"
    );
    let r = HardResult {
        center,
        prep_m3: before_m3,
        prep_mm: (before_center * 1000.).round() as u32,
        center_delta_mm: ((after_center - before_center) * 1000.).round() as u32,
        hits: o.hits,
        offered_uj: o.offered_uj,
        receipts: o.receipts,
        crystal_m3: o.direct[MaterialId::Crystal.index()],
        total_m3: total,
        earned_delta: earned,
    };
    println!(
        "E100_CRYSTAL tool={key} seed={} held_ticks={HELD_TICKS} hz={TICK_HZ} release_tail_ticks={} purchase_debit={debit:.2} prep_m3={:.9} prep_mm={} hits={} offered_uj={} postprep_receipts={} actual_center_delta_mm={} crystal_direct_m3={:.9} postprep_total_m3={:.9} postprep_earned={:.9}",
        SEED.0,
        o.settle_ticks,
        r.prep_m3,
        r.prep_mm,
        r.hits,
        r.offered_uj,
        r.receipts,
        r.center_delta_mm,
        r.crystal_m3,
        r.total_m3,
        r.earned_delta
    );
    r
}
#[test]
fn actual_30hz_exposed_generated_crystal_blocks_breath_but_accepts_plasma() {
    let (b, p) = actual_profile();
    let weak = crystal_case(&b, &p, "atem");
    let strong = crystal_case(&b, &p, "plasmapistole");
    assert_eq!(weak.center, strong.center);
    assert_eq!(weak.prep_mm, strong.prep_mm);
    assert!((weak.prep_m3 - strong.prep_m3).abs() < 1e-9);
    assert!(weak.prep_mm > 0 && weak.prep_m3 > 0.);
    // The Breath hit OFFER was real, but hard crystal consumes none and
    // creates no actual removal or paid receipt. Never substitute hit
    // count or a guessed potential for the true E97/E101 response.
    assert_eq!(weak.center_delta_mm, 0);
    assert_eq!(weak.receipts, 0);
    assert_eq!(weak.crystal_m3, 0.);
    assert!(weak.total_m3.abs() < 1e-10 && weak.earned_delta.abs() < 1e-10);
    assert!(strong.center_delta_mm > 0 && strong.crystal_m3 > 0. && strong.receipts > 0);
    assert!(strong.total_m3 > 0. && strong.earned_delta > 0.);
}
