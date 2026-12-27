//! E106 native scanner acceptance. Installed only by an explicit review PNG
//! request, in a disposable profile. No inventory, wallet or depth writes:
//! controlled scene preparation uses the authoritative E97/E101 transaction.
//! Its accelerated heat/teleport are not normal progression timing claims.
use crate::{
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily},
    },
    economy::ledger::Ledger,
    input::{CameraMode, InputMode},
    planet::{
        depth_store::{Baseline, Column, DepthCell},
        excavation::{VolumeHit, melt_cell},
        grid::PlanetGrid,
        ice::IceWorld,
        patch::{Outline, PatchKey, Rows},
        volume_round::VolumeRound,
    },
    player::controller::LocalBody,
    session::{GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SnapshotEpoch, types::*},
    shop::{Inventory, PurchaseFeedback},
    tools::thermal::{MICRO_HEAT_PER_UNIT, ThermalHit},
    ui::ice_scanner as scan,
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{
    ecs::message::Messages,
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    math::DVec3,
    prelude::*,
    window::PrimaryWindow,
};

const WIDTH: f64 = 1.15; // controlled test disc; not a game/tool configuration
const FUND_RADIUS: f64 = 5.8;
const FUND_LIMIT: usize = 16;

#[derive(Resource, Default)]
pub(super) struct ScannerReview {
    started: bool,
    failed: bool,
    target: Option<Plan>,
    funding: Vec<DVec3>,
    funded: usize,
    prepared: bool,
    last_buy: u32,
    map_open: u32,
    map_press: u32,
    map_release: bool,
    last_log: u32,
    weak_start: Option<(u32, f64, f64)>,
    weak_confirmed: bool,
    weak_hit: bool,
    guest_logged: bool,
}
#[derive(Clone, Debug)]
struct Plan {
    dir: DVec3,
    hex: HexId,
    area: f64,
    count: u64,
    column: Column,
}

pub(crate) fn install(app: &mut App, case: &str) {
    if case.starts_with("scanner:") {
        app.init_resource::<ScannerReview>();
    }
}
fn travel(dir: DVec3, v: DVec3, m: f64, r: f64) -> DVec3 {
    let v = (v - dir * dir.dot(v)).normalize_or(dir.any_orthonormal_vector());
    let a = m / r;
    (dir * a.cos() + v * a.sin()).normalize()
}

/// Enumerate only the small requested disc via the real raster and verify its
/// column and single-hex denominator. Never do a planetary fine-cell search.
fn uniform_disc(grid: &PlanetGrid, v: &VolumeRound, dir: DVec3) -> Option<Plan> {
    let baseline = v.strata.baseline(grid, &v.relief);
    let at = v.excavation.sample_at(grid, &baseline, dir).ok()?;
    let hex = at.key.hex;
    let col = at.baseline.clone();
    if at.cell != DepthCell::UNCHANGED
        || at.exposed() != Some(MaterialId::Snow)
        || col.layers().last()?.depth_mm < 2
        || !col
            .layers()
            .iter()
            .any(|l| l.material == MaterialId::Crystal as u8)
    {
        return None;
    }
    // Avoid a narrow, slanted wall before attempting exact controlled depth.
    if v.relief.sample(dir)?.normal.dot(dir) < 0.98 {
        return None;
    }
    let outline = Outline::disc(dir, WIDTH, grid.radius())?;
    // Most candidates are rejected from five cheap samples before building Rows.
    let tangent = dir.any_orthonormal_vector();
    let side = dir.cross(tangent);
    for heading in [tangent, -tangent, side, -side] {
        let d = travel(dir, heading, WIDTH, grid.radius());
        if grid.hex_at(d) != hex || v.strata.column_at(&v.relief, d) != col {
            return None;
        }
    }
    let mut count = 0u64;
    let mut valid = true;
    let rows = Rows::of_hex(grid, hex);
    for h in outline.hexes(grid) {
        let foreign;
        let raster = if h == hex {
            &rows
        } else {
            foreign = Rows::of_hex(grid, h);
            &foreign
        };
        for piece in outline.raster(grid, h, raster) {
            piece.for_each_patch(None, |x, y, bits| {
                if !valid {
                    return;
                }
                if h != hex && bits.iter().any(|&b| b != 0) {
                    valid = false;
                    return;
                }
                let key = PatchKey { hex: h, x, y };
                for (cy, &row) in bits.iter().enumerate() {
                    let mut row = row;
                    while row != 0 {
                        let cx = row.trailing_zeros() as u8;
                        row &= row - 1;
                        count += 1;
                        if baseline.column(key, cx, cy as u8) != col {
                            valid = false;
                            return;
                        }
                    }
                }
            });
        }
    }
    if !valid || count == 0 || rows.cells() == 0 {
        return None;
    }
    Some(Plan {
        dir,
        hex,
        area: grid.area_m2(hex) / rows.cells() as f64,
        count,
        column: col,
    })
}
fn target(grid: &PlanetGrid, v: &VolumeRound) -> Option<Plan> {
    // Actual E106 global sample coordinates: try the nominal position and a
    // few metre shifts to find an intact uniform crystal-bearing snow patch.
    for i in 0..scan::MAP_WIDTH * scan::MAP_HEIGHT {
        let d = scan::global_direction(i)?;
        let c = v.strata.column_at(&v.relief, d);
        if !c
            .layers()
            .iter()
            .any(|l| l.material == MaterialId::Crystal as u8)
        {
            continue;
        }
        let u = d.any_orthonormal_vector();
        let w = d.cross(u);
        for (x, y) in [
            (0., 0.),
            (2., 0.),
            (-2., 0.),
            (0., 2.),
            (0., -2.),
            (2., 2.),
            (-2., -2.),
        ] {
            let at = travel(travel(d, u, x, grid.radius()), w, y, grid.radius());
            if let Some(plan) = uniform_disc(grid, v, at) {
                return Some(plan);
            }
        }
    }
    None
}
fn funding_centers(grid: &PlanetGrid, v: &VolumeRound, avoid: Option<DVec3>) -> Vec<DVec3> {
    // Rank actual frozen samples by valuable remaining layers. One bounded
    // disc at a time; earn exactly what the real cut removes, not this estimate.
    let mut ranked = (0..scan::MAP_WIDTH * scan::MAP_HEIGHT)
        .filter_map(|i| {
            let d = scan::global_direction(i)?;
            if avoid.is_some_and(|p| p.distance(d) * grid.radius() < FUND_RADIUS + WIDTH + 3.)
                || d.distance(v.relief.start_direction()) * grid.radius()
                    < v.profile.strata.relief.start_korridor_radius_m
                        + v.profile.strata.relief.start_uebergang_m
                        + FUND_RADIUS
            {
                return None;
            }
            let baseline = v.strata.baseline(grid, &v.relief);
            let c = v.excavation.sample_at(grid, &baseline, d).ok()?;
            let estimate: f64 = c
                .baseline
                .remaining_layers(c.cell)
                .iter()
                .map(|l| {
                    let material = MaterialId::try_from(l.material).expect("generated layer");
                    f64::from(l.depth_mm) / 1000. * v.profile.material(material).erloes_pro_m3
                })
                .sum();
            Some((estimate, i, d))
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut out: Vec<DVec3> = vec![];
    for (_, _, d) in ranked {
        if out
            .iter()
            .all(|p| p.distance(d) * grid.radius() > 2. * FUND_RADIUS + 4.)
        {
            out.push(d);
            if out.len() == FUND_LIMIT {
                break;
            }
        }
    }
    out
}
fn book_heat(
    world: &mut World,
    dir: DVec3,
    radius: f64,
    thermal: ThermalHit,
    label: &str,
) -> Result<(), String> {
    let local = world.resource::<LocalPlayer>().0;
    world.resource_scope(|world,mut ice:Mut<IceWorld>|world.resource_scope(|world,mut ledger:Mut<Ledger>|{
        let grid=world.resource::<PlanetGrid>();
        let values=world.resource::<Balancing>();
        let volume=ice.volume_mut().ok_or("review requires volume")?;
        let hit=VolumeHit{surface:SurfaceHit{cause:Cause::Player(local),
            shape:HitShape::Disc{center:dir,radius_m:radius},thermal:Some(thermal),max_area_m2:None},thermal};
        let before=ledger.earned;
        let (report,receipt)=volume.process(grid,values,&mut ledger,&[hit])?;
        info!("REVIEW SCANNER actual {label} family={:?} energy_uj={} deltas={} receipt={} earned_delta={:.8} earned={:.8} m3={:.8}",
            thermal.family,thermal.energy_uj,report.deltas.len(),receipt.is_some(),ledger.earned-before,ledger.earned,volume.removed_m3());
        if receipt.is_none(){return Err(format!("no confirmed actual mass for {label}"));}
        Ok(())
    }))
}
fn thin_offer(v: &VolumeRound, p: &Plan, crystal: bool) -> Result<(u32, ThermalHit), String> {
    let wanted = if crystal {
        p.column
            .layers()
            .iter()
            .rev()
            .take_while(|l| l.material != MaterialId::Crystal as u8)
            .map(|l| l.depth_mm)
            .sum()
    } else {
        p.column.layers().last().ok_or("empty column")?.depth_mm - 1
    };
    let rules = v.rules.for_cell_area(p.area)?;
    let family = ToolFamily::Plasma; // explicit accelerator for this fixture
    // Find minimal per-cell offer with the real E97 melt_cell function.
    // Equal-area cells in the verified single field share the equal budget.
    let mut hi = 1u64;
    let removed = |u| {
        melt_cell(&p.column, DepthCell::UNCHANGED, family, u, &rules)
            .map(|m| m.next.removed_mm)
            .map_err(|e| e.to_string())
    };
    while removed(hi)? < wanted {
        hi = hi.checked_mul(2).ok_or("heat budget overflow")?;
    }
    let mut lo = 0u64;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if removed(mid)? < wanted {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if removed(lo)? != wanted {
        return Err("no exact integer millimetre offer".into());
    }
    let thermal = ThermalHit {
        family,
        energy_uj: lo.checked_mul(p.count).ok_or("disc heat overflow")?,
    };
    Ok((wanted, thermal))
}
fn thin_or_crystal(world: &mut World, p: &Plan, crystal: bool) -> Result<(), String> {
    let (wanted, thermal) = thin_offer(
        world
            .resource::<IceWorld>()
            .volume()
            .ok_or("review requires volume")?,
        p,
        crystal,
    )?;
    book_heat(
        world,
        p.dir,
        WIDTH,
        thermal,
        if crystal {
            "expose crystal"
        } else {
            "1 mm snow"
        },
    )?;
    let grid = world.resource::<PlanetGrid>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("review requires volume")?;
    let b = v.strata.baseline(grid, &v.relief);
    let c = v.excavation.sample_at(grid, &b, p.dir)?;
    if c.cell.removed_mm != wanted
        || c.exposed()
            != Some(if crystal {
                MaterialId::Crystal
            } else {
                MaterialId::Snow
            })
    {
        return Err(format!("nonmatching actual layer after heat: {:?}", c.cell));
    }
    let layers = c.baseline.remaining_layers(c.cell);
    info!(
        "REVIEW SCANNER exact prepared hex={} cells={} area_per_cell={:.9} removed_mm={} active={:?} remaining_layers_bottom_up={layers:?}",
        p.hex.0,
        p.count,
        p.area,
        c.cell.removed_mm,
        c.exposed()
    );
    Ok(())
}
fn fund(world: &mut World, r: &mut ScannerReview) -> Result<(), String> {
    let d = *r
        .funding
        .get(r.funded)
        .ok_or("bounded actual funding exhausted")?;
    let thermal = {
        let p = &world
            .resource::<IceWorld>()
            .volume()
            .ok_or("review requires volume")?
            .profile;
        let worst = MaterialId::ALL
            .into_iter()
            .map(|m| {
                let s = p.material(m);
                s.waerme_pro_m3 / s.efficiency(ToolFamily::Plasma)
            })
            .fold(0., f64::max);
        let units = std::f64::consts::PI
            * FUND_RADIUS.powi(2)
            * p.strata.verteilung.max_saeule_m
            * worst
            * 1.35;
        let raw = (units * MICRO_HEAT_PER_UNIT as f64).ceil();
        if !raw.is_finite() || !(1.0..u64::MAX as f64).contains(&raw) {
            return Err("funding heat overflow".into());
        }
        ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: raw as u64,
        }
    };
    book_heat(
        world,
        d,
        FUND_RADIUS,
        thermal,
        "funding (accelerated real cut)",
    )?;
    r.funded += 1;
    Ok(())
}
fn pose(world: &mut World, dir: DVec3, aim_at: DVec3, volume: bool) -> Result<(), String> {
    let grid = world.resource::<PlanetGrid>();
    let radius = if volume {
        world
            .resource::<IceWorld>()
            .volume()
            .ok_or("volume missing")?
            .outer_radius(grid, dir)
            .ok_or("surface missing")?
    } else {
        grid.radius()
    };
    let target_radius = if volume {
        world
            .resource::<IceWorld>()
            .volume()
            .ok_or("volume missing")?
            .outer_radius(grid, aim_at)
            .ok_or("aimed column missing")?
    } else {
        grid.radius()
    };
    let feet = dir * radius;
    let eye = feet + dir * world.resource::<Balancing>().bewegung.augenhoehe_m;
    let look = (aim_at * target_radius - eye).normalize();
    let p = PlayerPose { pos: feet, look };
    let id = world.resource::<LocalPlayer>().0;
    if let Some(me) = world.resource_mut::<Players>().get_mut(id) {
        me.pose = p;
        me.motion.reset();
        me.vehicle = None;
    }
    *world.resource_mut::<CameraMode>() = CameraMode::Walk;
    let epoch = world.resource::<SnapshotEpoch>().0;
    world.resource_mut::<LocalBody>().review_snap(p, epoch);
    Ok(())
}
fn buy(world: &mut World, level: usize) {
    let id = world.resource::<LocalPlayer>().0;
    let at = world
        .resource::<Players>()
        .get(id)
        .map(|p| p.pose.pos)
        .unwrap_or(DVec3::Y);
    let key = scan::KEYS[level - 1];
    world.resource_mut::<Outbox>().push(ActionKind::Buy {
        item: ItemKey {
            category: Category::Ausruestung,
            key: key.into(),
        },
        at,
    });
    info!(
        "REVIEW SCANNER real Outbox request role={:?} player={id:?} key={key} current_level={level}",
        world.resource::<Role>()
    );
}
fn key(world: &mut World, code: KeyCode, character: &str, state: ButtonState) {
    let win = {
        let mut q = world.query_filtered::<Entity, With<PrimaryWindow>>();
        q.single(world).ok()
    };
    if let Some(window) = win {
        world
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: code,
                logical_key: Key::Character(character.into()),
                state,
                text: None,
                repeat: false,
                window,
            });
    }
}
fn log(world: &mut World, frame: u32, target: Option<DVec3>, case: &str) {
    let cam = {
        let mut q = world.query_filtered::<&Transform, With<MainCamera>>();
        q.single(world).ok().copied()
    };
    let level = scan::level(world.resource::<Inventory>());
    let ledger = world.resource::<Ledger>();
    let role = world.resource::<Role>();
    let players = world.resource::<Players>();
    let id = world.resource::<LocalPlayer>().0;
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume();
    let aim = v.and_then(|v| {
        cam.and_then(|c| {
            scan::direction(
                grid,
                v,
                world.resource::<WorldOrigin>().absolute(c.translation),
                c.forward().as_dvec3(),
            )
        })
    });
    let current = v.and_then(|v| {
        aim.and_then(|a| {
            scan::read(
                grid,
                v,
                a,
                players.get(id).map_or("atem", |p| p.tool.as_str()),
                level,
            )
        })
    });
    let aimed_gap = aim.zip(target).map(|(a, t)| a.distance(t) * grid.radius());
    info!(
        "REVIEW SCANNER frame={frame} case={case} role={role:?} mode={:?} level={level} money={:.8} earned={:.8} volume_m3={:?} legacy={} aim_gap_m={aimed_gap:?} actual_reading={current:?} using_tool={} wallet_receipts={:?} map_overlay={:?}",
        world.resource::<InputMode>(),
        ledger.money,
        ledger.earned,
        v.map(|v| v.removed_m3()),
        v.is_none(),
        players.get(id).is_some_and(|p| p.using_tool),
        world.resource::<PurchaseFeedback>().0,
        crate::planet_map::review_material_overlay(world)
    );
}
fn run(world: &mut World, r: &mut ScannerReview, frame: u32, case: &str) -> Result<(), String> {
    if frame < 20 || *world.resource::<State<GameState>>().get() != GameState::Playing {
        return Ok(());
    }
    let role = *world.resource::<Role>();
    let pair = matches!(case, "scanner:host" | "scanner:guest");
    if (case == "scanner:host" && role != Role::Host)
        || (case == "scanner:guest" && role != Role::Guest)
        || (!pair && role != Role::Solo)
    {
        return Ok(());
    }
    let legacy = case == "scanner:legacy";
    if !r.started {
        if legacy == world.resource::<IceWorld>().volume().is_some() {
            return Err(
                "wrong world mode: use --solo alone for legacy, --volume --solo/--host for volume"
                    .into(),
            );
        }
        r.started = true;
        if !pair && !legacy {
            let seed = std::env::var("EISPLANET_REVIEW_SEED")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(42u64);
            if world.resource::<RoundInfo>().seed != seed {
                crate::session::begin_new_solo(world, seed)?;
            }
            info!(
                "REVIEW SCANNER disposable solo seed={seed}; controlled actual heat and camera (not progression timing)"
            );
        }
        return Ok(());
    }
    let level = scan::level(world.resource::<Inventory>());
    if legacy {
        if !r.prepared {
            let grid = world.resource::<PlanetGrid>();
            let start = world
                .resource::<Players>()
                .get(world.resource::<LocalPlayer>().0)
                .ok_or("no local")?
                .pose
                .pos
                .normalize();
            let d = travel(start, start.any_orthonormal_vector(), 42., grid.radius());
            let a = travel(d, d.any_orthonormal_vector(), 0.20, grid.radius());
            pose(world, d, a, false)?;
            r.prepared = true;
        }
    } else if pair {
        let connected = world
            .resource::<Players>()
            .0
            .iter()
            .filter(|p| p.connected)
            .count();
        if connected >= 2 {
            let v = world
                .resource::<IceWorld>()
                .volume()
                .ok_or("paired volume missing")?;
            let price = scan::price(v, scan::KEYS[0]).ok_or("scanner price missing")?;
            if case == "scanner:host" && r.funding.is_empty() {
                r.funding = funding_centers(world.resource::<PlanetGrid>(), v, None);
            }
            if level == 1
                && world.resource::<Ledger>().money < price
                && case == "scanner:host"
                && frame % 15 == 0
            {
                fund(world, r)?;
            }
            if level == 1
                && world.resource::<Ledger>().money >= price
                && case == "scanner:guest"
                && frame.saturating_sub(r.last_buy) > 45
            {
                buy(world, 1);
                r.last_buy = frame;
            }
            if level >= 2 && !r.guest_logged {
                info!(
                    "REVIEW SCANNER PAIR confirmed role={role:?} same_level={level} money={:.8} earned={:.8} receipt={:?}",
                    world.resource::<Ledger>().money,
                    world.resource::<Ledger>().earned,
                    world.resource::<PurchaseFeedback>().0.get(&PlayerId::GUEST)
                );
                r.guest_logged = true;
            }
        }
    } else {
        let map = matches!(case, "scanner:map" | "scanner:locked-map");
        let weak = case == "scanner:weak";
        let target_level = match case {
            "scanner:thin" => 3,
            "scanner:map" => 5,
            _ => 1,
        };
        if !r.prepared {
            if !map {
                let grid = world.resource::<PlanetGrid>();
                let v = world
                    .resource::<IceWorld>()
                    .volume()
                    .ok_or("volume missing")?;
                let p = target(grid, v)
                    .ok_or("no actual snow/crystal uniform disc in bounded samples")?;
                thin_or_crystal(world, &p, weak)?;
                r.target = Some(p);
            }
            let v = world
                .resource::<IceWorld>()
                .volume()
                .ok_or("volume missing")?;
            if target_level > 1 {
                r.funding = funding_centers(
                    world.resource::<PlanetGrid>(),
                    v,
                    r.target.as_ref().map(|p| p.dir),
                );
            }
            r.prepared = true;
        }
        if level < target_level && frame.saturating_sub(r.last_buy) > 15 {
            let v = world
                .resource::<IceWorld>()
                .volume()
                .ok_or("volume missing")?;
            let price = scan::price(v, scan::KEYS[level - 1]).ok_or("scanner price missing")?;
            if world.resource::<Ledger>().money < price {
                fund(world, r)?;
            } else {
                buy(world, level);
            }
            r.last_buy = frame;
        }
        if let Some(ref p) = r.target {
            // Stay inside the physically cut disc, slightly offset to avoid
            // vertical look singularity. Query actual bed/slab for both ends.
            let feet = travel(
                p.dir,
                p.dir.any_orthonormal_vector(),
                0.22,
                world.resource::<PlanetGrid>().radius(),
            );
            pose(world, feet, p.dir, true)?;
            if weak && frame > 70 {
                if r.weak_start.is_none() {
                    r.weak_start = Some((
                        frame,
                        world.resource::<Ledger>().earned,
                        world.resource::<IceWorld>().volume().unwrap().removed_m3(),
                    ));
                }
                let (start, earned, removed) = r.weak_start.unwrap();
                if frame - start < 150 {
                    let id = world.resource::<LocalPlayer>().0;
                    if world
                        .resource::<crate::session::TickHits>()
                        .0
                        .iter()
                        .any(|h| {
                            h.cause == Cause::Player(id)
                                && h.thermal.is_some_and(|t| t.family == ToolFamily::Breath)
                        })
                    {
                        r.weak_hit = true;
                    }

                    let id = world.resource::<LocalPlayer>().0;
                    let me = world
                        .resource::<Players>()
                        .get(id)
                        .ok_or("no local player")?;
                    let from = me.pose.pos
                        + me.pose.pos.normalize()
                            * world.resource::<Balancing>().bewegung.augenhoehe_m;
                    let aim = me.pose.look;
                    world.resource_mut::<Outbox>().push(ActionKind::UseTool {
                        active: true,
                        from,
                        aim,
                    });
                } else if !r.weak_confirmed {
                    let now = world.resource::<Ledger>().earned;
                    let mass = world.resource::<IceWorld>().volume().unwrap().removed_m3();
                    if !r.weak_hit {
                        return Err("no actual host breath pulse observed".into());
                    }
                    if now != earned || mass != removed {
                        return Err("ineffective breath changed money or mass on crystal".into());
                    }
                    let id = world.resource::<LocalPlayer>().0;
                    let me = world
                        .resource::<Players>()
                        .get(id)
                        .ok_or("no local player")?;
                    let from = me.pose.pos
                        + me.pose.pos.normalize()
                            * world.resource::<Balancing>().bewegung.augenhoehe_m;
                    let aim = me.pose.look;
                    world.resource_mut::<Outbox>().push(ActionKind::UseTool {
                        active: false,
                        from,
                        aim,
                    });
                    info!(
                        "REVIEW SCANNER weak breath actual action window no mass or receipt; earned={now:.8} m3={mass:.8}"
                    );
                    r.weak_confirmed = true;
                }
            }
        }
        if map && level >= target_level && frame > 60 {
            if r.map_open == 0 {
                key(world, KeyCode::KeyM, "m", ButtonState::Pressed);
                r.map_open = frame;
            } else if frame == r.map_open + 1 {
                key(world, KeyCode::KeyM, "m", ButtonState::Released);
            } else if frame > r.map_open + 15
                && *world.resource::<InputMode>() == InputMode::Map
                && r.map_press == 0
            {
                // Same legitimate keyboard path with and without permission.
                if case == "scanner:map" {
                    let grid = world.resource::<PlanetGrid>();
                    let v = world
                        .resource::<IceWorld>()
                        .volume()
                        .ok_or("volume missing")?;
                    let samples = scan::global_map(v, grid, level)
                        .ok_or("actual global map unavailable at lvl5")?;
                    let mut counts = [0usize; 8];
                    for mm in samples.iter().flatten() {
                        for (i, n) in mm.iter().enumerate() {
                            if *n > 0 {
                                counts[i] += 1;
                            }
                        }
                    }
                    let rare = samples
                        .iter()
                        .enumerate()
                        .filter_map(|(i, mm)| {
                            let max = mm.as_ref()?.iter().rposition(|n| *n > 0)?;
                            Some((max, i))
                        })
                        .max();
                    if let Some((_, i)) = rare {
                        let d = scan::global_direction(i).unwrap();
                        let h = grid.hex_at(d);
                        world
                            .resource_mut::<crate::planet_map::PlanetMap>()
                            .focus_hex(h);
                    }
                    info!(
                        "REVIEW SCANNER map permission actual samples={} valid={} occurrence_counts={counts:?}",
                        samples.len(),
                        samples.iter().flatten().count()
                    );
                } else {
                    let grid = world.resource::<PlanetGrid>();
                    let v = world
                        .resource::<IceWorld>()
                        .volume()
                        .ok_or("volume missing")?;
                    if scan::global_map(v, grid, level).is_some() {
                        return Err("global sample leaked before unlock".into());
                    }
                    info!(
                        "REVIEW SCANNER locked map: no global samples available at level {level}; sending V anyway"
                    );
                }
                key(world, KeyCode::KeyV, "v", ButtonState::Pressed);
                r.map_press = frame;
            } else if r.map_press != 0 && frame > r.map_press && !r.map_release {
                key(world, KeyCode::KeyV, "v", ButtonState::Released);
                r.map_release = true;
            }
        }
    }
    if frame.saturating_sub(r.last_log) >= 60 {
        log(world, frame, r.target.as_ref().map(|p| p.dir), case);
        r.last_log = frame;
    }
    Ok(())
}
pub(crate) fn frame(world: &mut World, frame: u32, case: &str) {
    world.resource_scope(|world, mut r: Mut<ScannerReview>| {
        if r.failed {
            return;
        }
        if let Err(e) = run(world, &mut r, frame, case) {
            warn!("REVIEW SCANNER FAILED case={case}: {e}");
            r.failed = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::WorldSeed,
        game::home_base::HomeBase,
        tools::{
            breath,
            thermal::{self, ToolEmission},
        },
    };

    #[test]
    fn native_scanner_plan_real_uniform_cut_and_ineffective_breath_preflight() {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let world = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let plan = target(&grid, &world).expect("bounded native real Snow/Crystal disc in seed 42");
        println!(
            "E106 native plan: hex={} raster_cells={} cell_area_m2={:.9} baseline={:?}",
            plan.hex.0,
            plan.count,
            plan.area,
            plan.column.layers()
        );
        for crystal in [false, true] {
            let mut world = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
            let mut ledger = Ledger::default();
            let (want, heat) = thin_offer(&world, &plan, crystal).unwrap();
            let h = VolumeHit {
                surface: SurfaceHit {
                    cause: Cause::Player(PlayerId::HOST),
                    shape: HitShape::Disc {
                        center: plan.dir,
                        radius_m: WIDTH,
                    },
                    max_area_m2: None,
                    thermal: Some(heat),
                },
                thermal: heat,
            };
            let (_, receipt) = world.process(&grid, &values, &mut ledger, &[h]).unwrap();
            assert!(receipt.is_some() && ledger.earned > 0.0);
            let baseline = world.strata.baseline(&grid, &world.relief);
            let c = world
                .excavation
                .sample_at(&grid, &baseline, plan.dir)
                .unwrap();
            assert_eq!(c.cell.removed_mm, want);
            let current = if crystal {
                MaterialId::Crystal
            } else {
                MaterialId::Snow
            };
            assert_eq!(c.exposed(), Some(current));
            let reading = scan::read(&grid, &world, plan.dir, "atem", 3).unwrap();
            assert_eq!(reading.material, Some(current));
            if !crystal {
                assert_eq!(reading.layers[0], (MaterialId::Snow, 0.001));
                assert!(
                    reading
                        .layers
                        .iter()
                        .any(|(m, _)| *m == MaterialId::Crystal)
                );
            } else {
                let before = (
                    ledger.money.to_bits(),
                    ledger.earned.to_bits(),
                    world.removed_m3().to_bits(),
                );
                let ToolEmission::Pulse { hit: offer, .. } =
                    thermal::tool_emission(&values, &profile, "atem").unwrap()
                else {
                    panic!("breath is a pulse")
                };
                let tool = &values.werkzeuge["atem"];
                let h = VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::HOST),
                        shape: HitShape::Disc {
                            center: plan.dir,
                            radius_m: breath::pulse_radius_m(tool)
                                + crate::planet::patch::CELL_M * std::f64::consts::FRAC_1_SQRT_2,
                        },
                        max_area_m2: Some(breath::pulse_area_m2(tool)),
                        thermal: Some(offer),
                    },
                    thermal: offer,
                };
                let (report, receipt) = world.process(&grid, &values, &mut ledger, &[h]).unwrap();
                assert!(receipt.is_none());
                let energy = report.heat[&Cause::Player(PlayerId::HOST)];
                assert_eq!(energy.blocked_uj, u128::from(offer.energy_uj));
                assert_eq!(
                    (
                        ledger.money.to_bits(),
                        ledger.earned.to_bits(),
                        world.removed_m3().to_bits()
                    ),
                    before
                );
                println!(
                    "E106 actual preflight on Crystal: blocked={} micro-SWE, unchanged wallet/depth",
                    energy.blocked_uj
                );
            }
        }
    }
}
