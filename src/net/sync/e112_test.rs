//! E112 compact-geometry endgame acceptance. Same 4,842 hex COUNT as E90,
//! real generated stratigraphy / masks / wallet / signed ray / victory and
//! actual local TCP, with a reproducible 4,841-completed fixture instead of
//! pretending to play through 50 km² in one test. Not an E90-size benchmark.
use super::*;
use crate::{
    balancing::strata::{MaterialId, WorldSeed},
    economy::{
        ledger::{Ledger, LedgerPlugin},
        volume::VolumeReceipt,
    },
    input::HudLines,
    planet::{
        depth_store::{Baseline, Column, DepthCell, Region},
        excavation::{ExcavationWorld, FieldLedger, VolumeDelta},
        ice::IcePlugin,
        patch::{CELL_M, PATCH_CELLS, PATCH_M, PatchBits, PatchKey},
        strata::InitialField,
    },
    planet_map::PlanetMap,
    save::{
        depth::Envelope,
        format_v4::{self, SaveSnapshot, SavedWorld, VolumeSave},
    },
    shop::Inventory,
    tools::{
        thermal::{self, ToolEmission},
        use_tool::ground_target_world,
    },
    vehicles::fleet::Fleet,
    victory::{Victory, VictoryPlugin},
};
use bevy::{
    math::{DVec2, DVec3},
    state::app::StatesPlugin,
};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

#[derive(Resource, Default)]
struct FinalHits(Vec<SurfaceHit>);
fn inject_final_hits(mut incoming: ResMut<FinalHits>, mut hits: ResMut<TickHits>) {
    hits.0.append(&mut incoming.0);
}
fn app() -> App {
    let mut a = App::new();
    a.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        SessionPlugin,
        SyncPlugin,
        IcePlugin,
        LedgerPlugin,
        VictoryPlugin,
    ))
    .init_resource::<Toasts>()
    .init_resource::<HudLines>()
    .init_resource::<PlanetMap>()
    .init_resource::<FinalHits>()
    .replicate::<Inventory>("bestand")
    .replicate::<Fleet>("flotte")
    // Real historical save registry, although the fixture does not need
    // all their rendering/simulation plugins.
    .replicate::<crate::projectiles::Projectiles>("projektile")
    .replicate::<crate::automation::robots::Robots>("roboter")
    .replicate::<crate::automation::drivers::Helpers>("helfer")
    .replicate::<crate::supply::placement::Buildings>("bauten")
    .replicate::<crate::supply::gas::GasNetwork>("gas")
    .replicate::<crate::supply::solar::PowerNetwork>("strom")
    .add_systems(FixedUpdate, inject_final_hits.in_set(SimSet::Tools));
    a.finish();
    a.cleanup();
    a
}
fn settings(radius: f32, goal: f64) -> (Balancing, crate::balancing::strata::WorldProfile) {
    let (mut values, strata) =
        Balancing::parse_with_strata(include_str!("../../../assets/balancing.toml")).unwrap();
    values.welt.radius_m = radius;
    values.welt.hex_ziel_m2 = goal;
    let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
    (values, profile)
}
static FILE_ID: AtomicU64 = AtomicU64::new(0);
struct FixtureFile(PathBuf);
impl FixtureFile {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "eisplanet-e112-{}-{}.eis",
            std::process::id(),
            FILE_ID.fetch_add(1, Ordering::Relaxed)
        ));
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .unwrap();
        Self(path)
    }
    fn write(&self, bytes: &[u8]) {
        let mut f = OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&self.0)
            .unwrap();
        f.write_all(bytes).unwrap();
        f.sync_all().unwrap();
    }
}
impl Drop for FixtureFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Avoid computing each exact generated starting field twice in fixture setup.
/// The map is *only* real generated InitialField results; every later disk
/// or network staging pass regenerates independently with the real baseline.
struct ExactTotals<'a, B> {
    baseline: &'a B,
    fields: &'a BTreeMap<HexId, InitialField>,
}
impl<B: Baseline> Baseline for ExactTotals<'_, B> {
    fn column(&self, key: PatchKey, x: u8, y: u8) -> Column {
        self.baseline.column(key, x, y)
    }
    fn uniform(&self, key: PatchKey, r: Region) -> Option<Column> {
        self.baseline.uniform(key, r)
    }
    fn initial_field_totals(&self, h: HexId) -> Option<(u64, [u128; 8])> {
        self.fields.get(&h).map(|p| (p.cells, p.mm_cells))
    }
}
#[derive(Clone, Copy)]
struct Cell {
    key: PatchKey,
    x: u8,
    y: u8,
    total: u32,
    rare: bool,
}
impl Cell {
    fn direction(self, grid: &PlanetGrid) -> DVec3 {
        grid.from_local(
            self.key.hex,
            DVec2::new(
                f64::from(i32::from(self.key.x) * PATCH_CELLS as i32 + i32::from(self.x)) + 0.5,
                f64::from(i32::from(self.key.y) * PATCH_CELLS as i32 + i32::from(self.y)) + 0.5,
            ) * CELL_M,
        )
    }
}
fn cells_in_field(grid: &PlanetGrid, last: HexId, base: &impl Baseline) -> Vec<Cell> {
    let lo = grid
        .corners(last)
        .iter()
        .map(|&d| grid.to_local(last, d))
        .fold(DVec2::splat(f64::INFINITY), DVec2::min);
    let hi = grid
        .corners(last)
        .iter()
        .map(|&d| grid.to_local(last, d))
        .fold(DVec2::splat(f64::NEG_INFINITY), DVec2::max);
    let mut cells = Vec::new();
    for x in (lo.x / PATCH_M).floor() as i16 - 1..=(hi.x / PATCH_M).ceil() as i16 + 1 {
        for y in (lo.y / PATCH_M).floor() as i16 - 1..=(hi.y / PATCH_M).ceil() as i16 + 1 {
            let key = PatchKey { hex: last, x, y };
            let Ok(mask) = ExcavationWorld::valid_mask(grid, key) else {
                continue;
            };
            for (y, row) in mask.into_iter().enumerate() {
                let mut bits = row;
                while bits != 0 {
                    let x = bits.trailing_zeros() as u8;
                    bits &= bits - 1;
                    let col = base.column(key, x, y as u8);
                    cells.push(Cell {
                        key,
                        x,
                        y: y as u8,
                        total: col.total_depth_mm(),
                        rare: col
                            .layers()
                            .iter()
                            .any(|l| l.material == MaterialId::Alien as u8),
                    });
                }
            }
        }
    }
    cells
}
#[derive(Clone, Copy)]
struct FinalField {
    last: HexId,
    rare: DVec3,
    targets: [DVec3; 2],
}
fn all_full_field_totals(
    grid: &PlanetGrid,
    profile: &crate::balancing::strata::WorldProfile,
    relief: &crate::planet::relief::ReliefWorld,
) -> BTreeMap<HexId, InitialField> {
    let ids = grid.ids().collect::<Vec<_>>();
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let chunk = ids.len().div_ceil(workers);
    // Each worker is the same frozen E96 generator with its own local
    // column cache. No sampled or estimated mass, no global cell matrix.
    std::thread::scope(|scope| {
        let jobs = ids
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    let strata = crate::planet::strata::StrataWorld::new(profile).unwrap();
                    let base = strata.baseline(grid, relief);
                    part.iter()
                        .map(|&h| (h, base.initial_field(h)))
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        jobs.into_iter()
            .flat_map(|job| job.join().unwrap())
            .collect()
    })
}
fn field_masks(grid: &PlanetGrid, last: HexId) -> Vec<(PatchKey, PatchBits)> {
    let lo = grid
        .corners(last)
        .iter()
        .map(|&d| grid.to_local(last, d))
        .fold(DVec2::splat(f64::INFINITY), DVec2::min);
    let hi = grid
        .corners(last)
        .iter()
        .map(|&d| grid.to_local(last, d))
        .fold(DVec2::splat(f64::NEG_INFINITY), DVec2::max);
    let mut out = Vec::new();
    for x in (lo.x / PATCH_M).floor() as i16 - 1..=(hi.x / PATCH_M).ceil() as i16 + 1 {
        for y in (lo.y / PATCH_M).floor() as i16 - 1..=(hi.y / PATCH_M).ceil() as i16 + 1 {
            let k = PatchKey { hex: last, x, y };
            if let Ok(mask) = ExcavationWorld::valid_mask(grid, k) {
                out.push((k, mask));
            }
        }
    }
    out
}
fn mask_cells(key: PatchKey, mask: &PatchBits, base: &impl Baseline) -> Vec<Cell> {
    let mut cells = Vec::new();
    for (y, row) in mask.iter().copied().enumerate() {
        let mut bits = row;
        while bits != 0 {
            let x = bits.trailing_zeros() as u8;
            bits &= bits - 1;
            let col = base.column(key, x, y as u8);
            cells.push(Cell {
                key,
                x,
                y: y as u8,
                total: col.total_depth_mm(),
                rare: col
                    .layers()
                    .iter()
                    .any(|l| l.material == MaterialId::Alien as u8),
            });
        }
    }
    cells
}
fn full_patch_cut(
    grid: &PlanetGrid,
    last: HexId,
    initial: &InitialField,
    base: &impl Baseline,
    excavation: &mut ExcavationWorld,
) -> (FinalField, [u128; 8]) {
    use crate::planet::depth_store::DepthStore;
    let empty = DepthStore::new();
    // Exact per-patch clipped masses; bounded by one field's sparse patch
    // masks (~few MiB on E90), never one record per 16M physical cells.
    let mut measured = Vec::new();
    let mut rare_patch = None;
    for (k, mask) in field_masks(grid, last) {
        let t = empty.measure_mask(k, &mask, base).unwrap();
        if rare_patch.is_none()
            && t.cells > 100
            && t.initial_mm_cells[MaterialId::Alien.index()] > 0
        {
            rare_patch = Some((k, mask));
        }
        measured.push((
            k,
            mask,
            t.initial_mm_cells.iter().sum::<u128>(),
            u64::from(t.cells),
        ));
    }
    assert_eq!(measured.iter().map(|t| t.3).sum::<u64>(), initial.cells);
    assert_eq!(
        measured.iter().map(|t| t.2).sum::<u128>(),
        initial.mm_cells.iter().sum::<u128>()
    );
    let (rare_key, rare_mask) = rare_patch.expect("full generator rare patch");
    let cells = mask_cells(rare_key, &rare_mask, base);
    let rare = cells
        .iter()
        .find(|c| c.rare && c.total > 0)
        .copied()
        .unwrap();
    let rare_dir = rare.direction(grid);
    let mut targets = Vec::<Cell>::new();
    for c in cells {
        if c.total == 0 || c.direction(grid).distance(rare_dir) * grid.radius() < 0.08 {
            continue;
        }
        if targets
            .first()
            .is_some_and(|p| p.direction(grid).distance(c.direction(grid)) * grid.radius() < 0.08)
        {
            continue;
        }
        targets.push(c);
        if targets.len() == 2 {
            break;
        }
    }
    assert_eq!(targets.len(), 2);
    let sum = initial.mm_cells.iter().sum::<u128>();
    let target_removed = (sum * 98).div_ceil(100) - 1;
    let preserved = [rare, targets[0], targets[1]];
    let mut remain =
        sum - target_removed - preserved.iter().map(|c| u128::from(c.total)).sum::<u128>();
    let mut removed = [0u128; 8];
    for (key, mut mask, mut mass, _) in measured {
        if key == rare_key {
            for c in preserved {
                mask[usize::from(c.y)] &= !(1u64 << c.x);
                mass -= u128::from(c.total);
            }
        }
        if remain >= mass {
            remain -= mass;
            continue;
        }
        if remain > 0 {
            // At most one boundary patch needs explicit cell iteration.
            // Every later patch is bulk FINISHED in the adaptive store.
            for c in mask_cells(key, &mask, base) {
                let keep = remain.min(u128::from(c.total)) as u32;
                if keep == 0 {
                    continue;
                }
                remain -= u128::from(keep);
                mask[usize::from(c.y)] &= !(1u64 << c.x);
                if keep < c.total {
                    let mut part = [0; 64];
                    part[usize::from(c.y)] = 1u64 << c.x;
                    let mm = c.total - keep;
                    let d = excavation
                        .depth_mut()
                        .edit_mask(key, &part, base, |_, _, _| DepthCell {
                            removed_mm: mm,
                            residual_heat_uj: 0,
                        })
                        .unwrap();
                    for (a, b) in removed.iter_mut().zip(d.removed_mm_cells()) {
                        *a += b;
                    }
                }
            }
        }
        let d = excavation
            .depth_mut()
            .edit_mask(key, &mask, base, |_, _, _| DepthCell::FINISHED)
            .unwrap();
        for (a, b) in removed.iter_mut().zip(d.removed_mm_cells()) {
            *a += b;
        }
    }
    assert_eq!(remain, 0);
    assert_eq!(removed.iter().sum::<u128>(), target_removed);
    assert!(initial.mm_cells[MaterialId::Alien.index()] > removed[MaterialId::Alien.index()]);
    (
        FinalField {
            last,
            rare: rare_dir,
            targets: [targets[0].direction(grid), targets[1].direction(grid)],
        },
        removed,
    )
}
fn compact_cut(
    grid: &PlanetGrid,
    last: HexId,
    initial: &InitialField,
    base: &impl Baseline,
    excavation: &mut ExcavationWorld,
) -> (FinalField, [u128; 8]) {
    let cells = cells_in_field(grid, last, base);
    assert_eq!(cells.len() as u64, initial.cells);
    let rare = cells.iter().position(|c| c.rare && c.total > 0).unwrap();
    let rare_dir = cells[rare].direction(grid);
    let mut targets = Vec::new();
    for (i, c) in cells.iter().enumerate() {
        if i == rare || c.total == 0 || c.direction(grid).distance(rare_dir) * grid.radius() < 0.08
        {
            continue;
        }
        if targets.first().is_some_and(|&other: &usize| {
            cells[other].direction(grid).distance(c.direction(grid)) * grid.radius() < 0.08
        }) {
            continue;
        }
        targets.push(i);
        if targets.len() == 2 {
            break;
        }
    }
    assert_eq!(targets.len(), 2);
    let sum: u128 = initial.mm_cells.iter().sum();
    let target_removed = (sum * 98).div_ceil(100) - 1;
    let mut remain = sum - target_removed;
    let mut keep = BTreeMap::new();
    // Keep a genuine rare column and two separate physically aimable
    // columns intact; reserve the exact extra mass to 98%-minus-1 mm.
    for i in [rare, targets[0], targets[1]] {
        let n = cells[i].total;
        remain = remain.checked_sub(u128::from(n)).unwrap();
        keep.insert(i, n);
    }
    for (i, c) in cells.iter().enumerate() {
        if remain == 0 {
            break;
        }
        if keep.contains_key(&i) || c.total == 0 {
            continue;
        }
        let n = remain.min(u128::from(c.total)) as u32;
        remain -= u128::from(n);
        keep.insert(i, n);
    }
    assert_eq!(remain, 0);
    let mut finished = BTreeMap::<PatchKey, PatchBits>::new();
    let mut cuts = Vec::new();
    for (i, c) in cells.iter().enumerate() {
        let kept = keep.get(&i).copied().unwrap_or(0);
        if c.total == 0 {
            continue;
        }
        if kept == 0 {
            finished.entry(c.key).or_insert([0; 64])[usize::from(c.y)] |= 1u64 << c.x;
        } else if kept < c.total {
            let mut mask = [0; 64];
            mask[usize::from(c.y)] = 1u64 << c.x;
            cuts.push((c.key, mask, c.total - kept));
        }
    }
    let mut removed = [0u128; 8];
    for (key, mask) in finished {
        let d = excavation
            .depth_mut()
            .edit_mask(key, &mask, base, |_, _, _| DepthCell::FINISHED)
            .unwrap();
        for (a, b) in removed.iter_mut().zip(d.removed_mm_cells()) {
            *a += b;
        }
    }
    for (key, mask, mm) in cuts {
        let d = excavation
            .depth_mut()
            .edit_mask(key, &mask, base, |_, _, _| DepthCell {
                removed_mm: mm,
                residual_heat_uj: 0,
            })
            .unwrap();
        for (a, b) in removed.iter_mut().zip(d.removed_mm_cells()) {
            *a += b;
        }
    }
    assert_eq!(removed.iter().sum::<u128>(), target_removed);
    assert!(initial.mm_cells[MaterialId::Alien.index()] > removed[MaterialId::Alien.index()]);

    (
        FinalField {
            last,
            rare: rare_dir,
            targets: [
                cells[targets[0]].direction(grid),
                cells[targets[1]].direction(grid),
            ],
        },
        removed,
    )
}

fn prefill(world: &mut World) -> FinalField {
    let started = Instant::now();
    let result = world.resource_scope(|world, mut ice: Mut<IceWorld>| {
        world.resource_scope(|world, mut ledger: Mut<Ledger>| {
            let grid = world.resource::<PlanetGrid>();
            let values = world.resource::<Balancing>();
            assert_eq!(grid.len(), 4842);
            let v = ice.volume_mut().unwrap();
            let base = v.strata.baseline(grid, &v.relief);
            let fields: BTreeMap<_, _> = if grid.radius() >= 1000. {
                all_full_field_totals(grid, &v.profile, &v.relief)
            } else {
                grid.ids().map(|h| (h, base.initial_field(h))).collect()
            };
            println!(
                "E112 R{} complete generated initial-field sums {:.3}s",
                grid.radius(),
                started.elapsed().as_secs_f64()
            );
            let last = fields
                .iter()
                .find(|(_, f)| f.mm_cells[MaterialId::Alien.index()] > 0 && f.cells > 1000)
                .map(|(h, _)| *h)
                .expect("generated world must contain an actual Alien seam");
            let initial = &fields[&last];
            assert!(initial.mm_cells.iter().sum::<u128>() > 0);
            let (final_field, removed) = if grid.radius() >= 1000. {
                full_patch_cut(grid, last, initial, &base, &mut v.excavation)
            } else {
                compact_cut(grid, last, initial, &base, &mut v.excavation)
            };
            let exact = ExactTotals {
                baseline: &base,
                fields: &fields,
            };
            let mut history = Vec::with_capacity(grid.len());
            for (&hex, f) in &fields {
                let completed = hex != last;
                let amounts = if completed { f.mm_cells } else { removed };
                let entry = FieldLedger {
                    initial_mm_cells: f.mm_cells,
                    removed_mm_cells: amounts,
                    valid_count: f.cells,
                    reference_cell_area_m2: grid.area_m2(hex) / f.cells as f64,
                    completed,
                };
                // Validated actual material ledgers; no invented mass or bonus
                // and no allocation of historical per-cell state for closed fields.
                v.excavation
                    .install_field_ledger(grid, &exact, hex, entry.clone())
                    .unwrap();
                history.push(VolumeDelta {
                    hex,
                    cause: Cause::Dev,
                    direct_mm_cells: amounts,
                    auto_mm_cells: [0; 8],
                    hex_removed_mm_cells: amounts,
                    initial_mm_cells: f.mm_cells,
                    reference_cell_area_m2: entry.reference_cell_area_m2,
                    completed,
                });
            }
            v.excavation.validate_restored(&base, &v.rules).unwrap();
            v.accounting
                .book(&mut ledger, 1, &history, values, &v.profile)
                .unwrap()
                .unwrap();
            v.simulation_tick = 1;
            assert_eq!(ledger.completed, 4841);
            assert_eq!(v.excavation.completed_count(), 4841);
            assert!(!v.excavation.is_complete(last));
            assert!(v.excavation.progress(last) < 0.98 && v.excavation.progress(last) > 0.979999);
            drop(base);
            let changed = v.excavation.depth().changed_keys().collect::<Vec<_>>();
            v.mark_received(changed, fields.keys().copied());
            final_field
        })
    });
    println!(
        "E112 generated 4841 precompleted + last setup {:.3}s",
        started.elapsed().as_secs_f64()
    );
    result
}
fn capture(world: &World) -> VolumeSave {
    let v = world.resource::<IceWorld>().volume().unwrap();
    VolumeSave::from_excavation(&v.profile, &v.excavation, &v.accounting, v.simulation_tick)
        .unwrap()
}
fn compare(host: &World, guest: &World, last: FinalField) {
    assert_eq!(capture(host), capture(guest));
    let g = guest.resource::<PlanetGrid>();
    let h = host.resource::<PlanetGrid>();
    assert_eq!((h.radius(), h.len()), (g.radius(), g.len()));
    let hi = host.resource::<IceWorld>();
    let gi = guest.resource::<IceWorld>();
    assert_eq!(
        hi.volume().unwrap().outer_radius(h, last.rare),
        gi.volume().unwrap().outer_radius(g, last.rare)
    );
    assert_eq!(
        postcard::to_stdvec(host.resource::<Ledger>()).unwrap(),
        postcard::to_stdvec(guest.resource::<Ledger>()).unwrap()
    );
    assert_eq!(
        host.resource::<Victory>().won,
        guest.resource::<Victory>().won
    );
    assert_eq!(
        host.resource::<Victory>().final_money.to_bits(),
        guest.resource::<Victory>().final_money.to_bits()
    );
}
fn prepare_host(radius: f32, goal: f64) -> (App, FinalField) {
    let mut h = app();
    let (values, profile) = settings(radius, goal);
    begin_volume_session(h.world_mut(), Role::Host, PlayerId::HOST, values, profile).unwrap();
    h.world_mut().run_schedule(StateTransition);
    let spawn = home_base::spawn_for(h.world(), PlayerId::HOST);
    h.world_mut()
        .resource_mut::<Inventory>()
        .tools
        .extend(["atem".into(), "plasmagewehr".into()]);
    h.world_mut()
        .resource_mut::<Players>()
        .join(PlayerId::HOST, spawn);
    let final_field = prefill(h.world_mut());
    (h, final_field)
}
fn connect_host(h: &mut App) -> (String, String) {
    let transport = Transport::host(0).unwrap();
    let args = (
        format!("127.0.0.1:{}", transport.local_port().unwrap()),
        transport.invite_code().unwrap(),
    );
    h.world_mut()
        .resource_mut::<NetLink>()
        .replace(Some(transport));
    args
}
fn join(address: String, code: String) -> App {
    let mut g = app();
    let (local, _) = settings(100., 50.);
    g.world_mut().insert_resource(local);
    g.world_mut()
        .resource_mut::<NetRequests>()
        .0
        .push(NetRequest::Join { address, code });
    handle_requests(g.world_mut());
    g
}
fn pump(h: &mut App, g: &mut App) {
    h.world_mut().increment_change_tick();
    host_receive(h.world_mut());
    host_send(h.world_mut());
    if g.world().resource::<NetLink>().guest.depth.has_staging() {
        // Both App worlds share this test thread. Ensure the real socket
        // Staging ACK was observed by the host *before* a potentially long
        // synchronous guest validation monopolizes this test thread. In
        // separate real processes the host keeps polling concurrently.
        let started = Instant::now();
        while !h
            .world()
            .resource::<NetLink>()
            .host
            .depth
            .staging_confirmed_for_test()
        {
            assert!(
                started.elapsed() < Duration::from_secs(8),
                "host did not receive actual staging credit"
            );
            host_receive(h.world_mut());
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    let menu = !is_playing(g.world());
    guest_receive(g.world_mut(), menu);
    g.world_mut().run_schedule(StateTransition);
    std::thread::sleep(Duration::from_millis(2));
}
fn wait_pair(h: &mut App, g: &mut App, done: impl FnMut(&App, &App) -> bool) {
    wait_pair_for(h, g, Duration::from_secs(90), done)
}
fn wait_pair_for(
    h: &mut App,
    g: &mut App,
    limit: Duration,
    mut done: impl FnMut(&App, &App) -> bool,
) {
    let start = Instant::now();
    while !done(h, g) {
        assert!(
            start.elapsed() < limit,
            "E112 sync timeout: {:?}/{:?}",
            h.world().resource::<NetStatus>(),
            g.world().resource::<NetStatus>()
        );
        pump(h, g);
    }
}
fn assert_last_reachable(world: &World, f: FinalField) {
    let grid = world.resource::<PlanetGrid>();
    let ice = world.resource::<IceWorld>();
    assert_eq!(
        grid.ids()
            .filter(|&h| !ice.is_complete(h))
            .collect::<Vec<_>>(),
        [f.last]
    );
    let marks = ice.remaining_ice(grid, f.last, 2.0);
    assert!(!marks.is_empty());
    assert!(
        marks.iter().all(|d| ice.is_ice(grid, *d)),
        "every compass marker must point to a real remaining column"
    );
    let v = ice.volume().unwrap();
    assert!(v.sample(grid, f.rare).unwrap().remaining_m > 0.0);
    assert!(
        v.sample(grid, f.rare).unwrap().outer_radius_m
            > v.sample(grid, f.rare).unwrap().ground_radius_m
    );
}
fn confirmed_hits(world: &mut World, f: FinalField) -> Vec<SurfaceHit> {
    let values = world.resource::<Balancing>().clone();
    let profile = world
        .resource::<IceWorld>()
        .volume()
        .unwrap()
        .profile
        .clone();
    let ToolEmission::Projectile { hit, .. } =
        thermal::tool_emission(&values, &profile, "plasmagewehr").unwrap()
    else {
        panic!("actual projectile heat profile")
    };
    let targets = [PlayerId::HOST, PlayerId::GUEST]
        .into_iter()
        .zip(f.targets)
        .map(|(id, dir)| {
            let r = world
                .resource::<IceWorld>()
                .volume()
                .unwrap()
                .outer_radius(world.resource::<PlanetGrid>(), dir)
                .unwrap();
            (id, dir, r)
        })
        .collect::<Vec<_>>();
    for &(id, dir, r) in &targets {
        let pose = PlayerPose {
            pos: dir * r,
            look: -dir,
        };
        let mut players = world.resource_mut::<Players>();
        if players.get(id).is_none() {
            players.join(id, pose);
        }
        let p = players.get_mut(id).unwrap();
        p.pose = pose;
        p.connected = true;
        p.tool = "plasmagewehr".into();
        p.aim = -dir;
        p.aim_from = dir * (r + values.bewegung.augenhoehe_m);
        p.motion.reset();
    }
    targets
        .into_iter()
        .map(|(id, dir, r)| {
            let p = world.resource::<Players>().get(id).unwrap();
            let contact = ground_target_world(
                p,
                &values,
                world.resource::<PlanetGrid>(),
                world.resource::<IceWorld>(),
            )
            .expect("real finite ray onto last field");
            assert!(contact.point.distance(dir) * profile.radius_m < 0.005);
            assert!((contact.hit_point.length() - r).abs() < 0.01);
            // Controlled one-cell footprint for exact last-mm acceptance, real
            // ray/thermal profile and normal production Thaw/Wallet systems.
            SurfaceHit {
                cause: Cause::Player(id),
                shape: HitShape::Disc {
                    center: contact.point,
                    radius_m: 0.011,
                },
                max_area_m2: None,
                thermal: Some(hit),
            }
        })
        .collect()
}
fn finish(h: &mut App, f: FinalField) -> VolumeReceipt {
    assert_last_reachable(h.world(), f);
    let before = h
        .world()
        .resource::<Ledger>()
        .next_bonus(h.world().resource::<Balancing>());
    let hits = confirmed_hits(h.world_mut(), f);
    h.world_mut().resource_mut::<FinalHits>().0 = hits.clone();
    h.world_mut().run_schedule(FixedUpdate);
    let world = h.world();
    assert!(world.resource::<IceWorld>().all_complete());
    assert_eq!(world.resource::<Ledger>().completed, 4842);
    assert_eq!(
        world.resource::<Ledger>().last_bonus,
        Some((f.last, before))
    );
    assert!(world.resource::<Victory>().won);
    assert_eq!(
        world.resource::<Victory>().final_money.to_bits(),
        world.resource::<Ledger>().money.to_bits()
    );
    let tick = world.resource::<TickVolume>();
    assert!(
        tick.deltas
            .iter()
            .any(|d| d.cause == Cause::Player(PlayerId::HOST)
                && d.direct_mm_cells.iter().sum::<u128>() > 0)
    );
    assert!(
        tick.deltas
            .iter()
            .any(|d| d.cause == Cause::Player(PlayerId::GUEST)
                && d.direct_mm_cells.iter().sum::<u128>() > 0)
    );
    let receipt = tick.receipt.clone().unwrap();
    assert_eq!(receipt.completed, [(f.last, before)]);
    let alien = receipt.materials[MaterialId::Alien.index()];
    assert!(alien.auto_m3 > 0.0);
    let cap = world
        .resource::<IceWorld>()
        .volume()
        .unwrap()
        .profile
        .strata
        .rest_basis_erloes_pro_m3;
    assert!(alien.auto_money <= alien.auto_m3 * cap + 1e-8);
    assert!(
        world
            .resource::<IceWorld>()
            .remaining_ice(world.resource::<PlanetGrid>(), f.last, 2.0)
            .is_empty()
    );
    let money = world.resource::<Ledger>().money.to_bits();
    // Exactly the same final heat offered again via production phase,
    // a closed field neither pays nor produces another win.
    h.world_mut().resource_mut::<FinalHits>().0 = hits;
    h.world_mut().run_schedule(FixedUpdate);
    assert_eq!(h.world().resource::<Ledger>().money.to_bits(), money);
    assert!(h.world().resource::<TickVolume>().receipt.is_none());
    assert!(h.world().resource::<TickThaw>().0.is_empty());
    receipt
}
fn loaded_app(path: &Path, role: Role) -> App {
    let mut a = app();
    let (local, _) = settings(100., 50.);
    a.world_mut().insert_resource(local);
    save::load(a.world(), path)
        .unwrap()
        .install(a.world_mut(), role);
    a.world_mut().run_schedule(StateTransition);
    a
}

#[test]
#[ignore = "E112 compact physical radius, same 4842-field count; explicit endgame acceptance"]
fn e112_last_rare_field_victory_save_rejoin_and_legacy() {
    let start = Instant::now();
    let (mut host, f) = prepare_host(40., 4.);
    assert_last_reachable(host.world(), f);
    // Construct an independent test save for the rest tariff OFF variant
    // using the exact precompleted direct-only history and same profile
    // except the explicitly chosen payment policy.
    let mut unpaid = capture(host.world());
    unpaid.profile.strata.rest_bezahlen = false;
    let unpaid_file = FixtureFile::new();
    let body = format_v4::encode_payload(&SaveSnapshot {
        balancing: host.world().resource::<Balancing>().clone(),
        states: Replication::encode_persistent(host.world()),
        world: SavedWorld::Volume(unpaid),
    })
    .unwrap();
    let mut bytes = Envelope::for_payload(4, &body).unwrap().header().to_vec();
    bytes.extend(body);
    unpaid_file.write(&bytes);
    let (address, code) = connect_host(&mut host);
    let mut guest = join(address, code);
    let begin = Instant::now();
    wait_pair(&mut host, &mut guest, |_, g| {
        g.world().resource::<NetLink>().guest.ready
    });
    compare(host.world(), guest.world(), f);
    assert_last_reachable(guest.world(), f);
    let near_bytes = host.world().resource::<NetLink>().host.depth.bytes;
    let near_s = begin.elapsed().as_secs_f64();
    let paid = finish(&mut host, f);
    wait_pair(&mut host, &mut guest, |_, g| {
        g.world().resource::<Victory>().won
    });
    // Host continued its actual fixed simulation through one repeat tick;
    // heartbeat/catchup synchronizes the tick as well as economic state.
    let expected = capture(host.world());
    wait_pair(&mut host, &mut guest, |_, g| capture(g.world()) == expected);
    compare(host.world(), guest.world(), f);
    let won_file = FixtureFile::new();
    save::save(host.world(), &won_file.0).unwrap();
    let saved_size = fs::metadata(&won_file.0).unwrap().len();
    guest.world_mut().resource_mut::<NetLink>().replace(None);
    host.world_mut().resource_mut::<NetLink>().replace(None);
    let begin = Instant::now();
    let mut resumed = loaded_app(&won_file.0, Role::Host);
    let load_s = begin.elapsed().as_secs_f64();
    assert!(resumed.world().resource::<Victory>().won);
    assert_eq!(capture(resumed.world()), expected);
    assert!(resumed.world().resource::<TickThaw>().0.is_empty());
    assert!(resumed.world().resource::<TickVolume>().receipt.is_none());
    let (address, code) = connect_host(&mut resumed);
    let mut replacement = join(address, code);
    let begin = Instant::now();
    wait_pair(&mut resumed, &mut replacement, |_, g| {
        g.world().resource::<NetLink>().guest.ready
    });
    compare(resumed.world(), replacement.world(), f);
    assert!(
        replacement
            .world()
            .resource::<TickVolume>()
            .receipt
            .is_none()
    );
    assert!(replacement.world().resource::<Victory>().won);
    let rejoin_bytes = resumed.world().resource::<NetLink>().host.depth.bytes;
    let rejoin_s = begin.elapsed().as_secs_f64();
    // Independently load the same pre-final generated state with automatic
    // rest payment disabled. Actual last two hits must give same direct
    // quantities, one identical final bonus, but exactly zero auto income.
    let mut disabled = loaded_app(&unpaid_file.0, Role::Solo);
    let unpaid = finish(&mut disabled, f);
    assert_eq!(unpaid.auto_money, 0.0);
    assert_eq!(unpaid.direct_money.to_bits(), paid.direct_money.to_bits());
    assert_eq!(unpaid.bonus_money.to_bits(), paid.bonus_money.to_bits());
    assert_eq!(
        unpaid.materials[MaterialId::Alien.index()]
            .auto_m3
            .to_bits(),
        paid.materials[MaterialId::Alien.index()].auto_m3.to_bits()
    );
    assert!(paid.auto_money > 0.0);

    // Independent historical file still starts in the old area mode,
    // notwithstanding local divergent TOML and the completed volume round.
    let old = FixtureFile::new();
    old.write(include_bytes!("../../../tests/fixtures/e102/legacy-v3.eis"));
    let legacy = loaded_app(&old.0, Role::Solo);
    assert!(legacy.world().resource::<IceWorld>().volume().is_none());
    let old_fp = legacy.world().resource::<IceWorld>().encode();
    let old_wallet = postcard::to_stdvec(legacy.world().resource::<Ledger>()).unwrap();
    let migrated = FixtureFile::new();
    save::save(legacy.world(), &migrated.0).unwrap();
    let legacy2 = loaded_app(&migrated.0, Role::Solo);
    assert!(legacy2.world().resource::<IceWorld>().volume().is_none());
    assert_eq!(legacy2.world().resource::<IceWorld>().encode(), old_fp);
    assert_eq!(
        postcard::to_stdvec(legacy2.world().resource::<Ledger>()).unwrap(),
        old_wallet
    );
    println!(
        "E112 compact R40/4m2/4842 fields: near join {near_s:.3}s/{near_bytes} bytes; final save {saved_size} B, load {load_s:.3}s; won rejoin {rejoin_s:.3}s/{rejoin_bytes} bytes; paid direct {:.9}, capped auto {:.9}, bonus {:.9}, actual rare auto {:.9}m3; unpaid auto 0. Total {:.3}s",
        paid.direct_money,
        paid.auto_money,
        paid.bonus_money,
        paid.materials[MaterialId::Alien.index()].auto_m3,
        start.elapsed().as_secs_f64()
    );
}

/// A last 2%-plus-one-mm patch under an actual enabled HomeBase deck is
/// discoverable and reachable from the real slab support height. The
/// handheld/projectile aim intentionally queries the ice below structures.
#[test]
fn e112_last_ice_under_station_deck_is_discoverable_and_reachable() {
    use crate::game::home_base::HomeBase;
    let mut host = app();
    let (values, profile) = settings(100., 25.);
    begin_volume_session(
        host.world_mut(),
        Role::Solo,
        PlayerId::HOST,
        values,
        profile,
    )
    .unwrap();
    host.world_mut().run_schedule(StateTransition);
    let spawn = home_base::spawn_for(host.world(), PlayerId::HOST);
    assert!(host.world().resource::<HomeBase>().enabled);
    host.world_mut()
        .resource_mut::<Inventory>()
        .tools
        .extend(["atem".into(), "plasmagewehr".into()]);
    host.world_mut()
        .resource_mut::<Players>()
        .join(PlayerId::HOST, spawn);
    let (last, target) = host
        .world_mut()
        .resource_scope(|world, mut ice: Mut<IceWorld>| {
            world.resource_scope(|world, mut ledger: Mut<Ledger>| {
                let grid = world.resource::<PlanetGrid>();
                let values = world.resource::<Balancing>();
                let v = ice.volume_mut().unwrap();
                let base = v.strata.baseline(grid, &v.relief);
                let last = grid.hex_at(spawn.pos.normalize());
                let initial = base.initial_field(last);
                let cells = cells_in_field(grid, last, &base);
                let chosen = cells
                    .iter()
                    .filter(|c| c.total > 0)
                    .min_by(|a, b| {
                        a.direction(grid)
                            .distance_squared(spawn.pos.normalize())
                            .total_cmp(&b.direction(grid).distance_squared(spawn.pos.normalize()))
                    })
                    .copied()
                    .unwrap();
                let dir = chosen.direction(grid);
                assert!(dir.distance(spawn.pos.normalize()) * grid.radius() < 0.03);
                let sum: u128 = initial.mm_cells.iter().sum();
                let target_removed = (sum * 98).div_ceil(100) - 1;
                let mut remain = sum - target_removed - u128::from(chosen.total);
                let mut remove = BTreeMap::<PatchKey, PatchBits>::new();
                let mut one_partial = None;
                for c in cells {
                    if (c.key, c.x, c.y) == (chosen.key, chosen.x, chosen.y) || c.total == 0 {
                        continue;
                    }
                    if remain >= u128::from(c.total) {
                        remain -= u128::from(c.total);
                        continue;
                    }
                    if remain > 0 {
                        let mut m = [0; 64];
                        m[usize::from(c.y)] = 1u64 << c.x;
                        one_partial = Some((c.key, m, c.total - remain as u32));
                        remain = 0;
                    } else {
                        remove.entry(c.key).or_insert([0; 64])[usize::from(c.y)] |= 1u64 << c.x;
                    }
                }
                assert_eq!(remain, 0);
                let mut removed = [0u128; 8];
                for (k, m) in remove {
                    let d = v
                        .excavation
                        .depth_mut()
                        .edit_mask(k, &m, &base, |_, _, _| DepthCell::FINISHED)
                        .unwrap();
                    for (a, b) in removed.iter_mut().zip(d.removed_mm_cells()) {
                        *a += b;
                    }
                }
                if let Some((k, m, mm)) = one_partial {
                    let d = v
                        .excavation
                        .depth_mut()
                        .edit_mask(k, &m, &base, |_, _, _| DepthCell {
                            removed_mm: mm,
                            residual_heat_uj: 0,
                        })
                        .unwrap();
                    for (a, b) in removed.iter_mut().zip(d.removed_mm_cells()) {
                        *a += b;
                    }
                }
                assert_eq!(removed.iter().sum::<u128>(), target_removed);
                let entry = FieldLedger {
                    initial_mm_cells: initial.mm_cells,
                    removed_mm_cells: removed,
                    valid_count: initial.cells,
                    reference_cell_area_m2: grid.area_m2(last) / initial.cells as f64,
                    completed: false,
                };
                v.excavation
                    .install_field_ledger(grid, &base, last, entry.clone())
                    .unwrap();
                v.accounting
                    .book(
                        &mut ledger,
                        1,
                        &[VolumeDelta {
                            hex: last,
                            cause: Cause::Dev,
                            direct_mm_cells: removed,
                            auto_mm_cells: [0; 8],
                            hex_removed_mm_cells: removed,
                            initial_mm_cells: initial.mm_cells,
                            reference_cell_area_m2: entry.reference_cell_area_m2,
                            completed: false,
                        }],
                        values,
                        &v.profile,
                    )
                    .unwrap()
                    .unwrap();
                v.simulation_tick = 1;
                (last, dir)
            })
        });
    let (pos, thermal, reach) = {
        let world = host.world();
        let v = world.resource::<IceWorld>().volume().unwrap();
        let grid = world.resource::<PlanetGrid>();
        let base = world.resource::<HomeBase>();
        let values = world.resource::<Balancing>();
        let old = spawn.pos.normalize();
        let terrain = v.outer_radius(grid, target).unwrap() - grid.radius();
        let old_terrain = v.outer_radius(grid, old).unwrap() - grid.radius();
        let floor = base.support_floor_on_terrain(
            old,
            target,
            spawn.pos.length() - grid.radius(),
            old_terrain,
            terrain,
        );
        assert!(
            floor > terrain + 0.1,
            "actual elevated platform over remaining starter ice"
        );
        let marks = world.resource::<IceWorld>().remaining_ice(grid, last, 2.);
        assert!(
            !marks.is_empty()
                && marks
                    .iter()
                    .all(|d| world.resource::<IceWorld>().is_ice(grid, *d))
        );
        let ToolEmission::Projectile { hit, .. } =
            thermal::tool_emission(values, &v.profile, "plasmagewehr").unwrap()
        else {
            panic!("plasma projectile")
        };
        (
            target * (grid.radius() + floor),
            hit,
            values.werkzeuge["plasmagewehr"].reichweite_m,
        )
    };
    let eye_height = host.world().resource::<Balancing>().bewegung.augenhoehe_m;
    {
        let mut players = host.world_mut().resource_mut::<Players>();
        let p = players.get_mut(PlayerId::HOST).unwrap();
        p.pose = PlayerPose { pos, look: -target };
        p.aim = -target;
        p.aim_from = pos + target * eye_height;
        p.tool = "plasmagewehr".into();
        p.motion.reset();
    }
    let dir = {
        let world = host.world();
        let contact = ground_target_world(
            world.resource::<Players>().get(PlayerId::HOST).unwrap(),
            world.resource::<Balancing>(),
            world.resource::<PlanetGrid>(),
            world.resource::<IceWorld>(),
        )
        .expect("real reachable ice below deck");
        assert!(contact.point.distance(target) * 100. < 0.005);
        assert!(contact.distance_m <= reach);
        contact.point
    };
    let bonus = host
        .world()
        .resource::<Ledger>()
        .next_bonus(host.world().resource::<Balancing>());
    host.world_mut().resource_mut::<FinalHits>().0 = vec![SurfaceHit {
        cause: Cause::Player(PlayerId::HOST),
        shape: HitShape::Disc {
            center: dir,
            radius_m: 0.011,
        },
        thermal: Some(thermal),
        max_area_m2: None,
    }];
    host.world_mut().run_schedule(FixedUpdate);
    let w = host.world();
    let g = w.resource::<PlanetGrid>();
    let ice = w.resource::<IceWorld>();
    assert!(ice.is_complete(last));
    assert!(ice.remaining_ice(g, last, 2.).is_empty());
    assert_eq!(w.resource::<Ledger>().last_bonus, Some((last, bonus)));
    assert_eq!(w.resource::<Ledger>().completed, 1);
    assert!(!w.resource::<Victory>().won);
}

/// Long, explicit full E90 world-size acceptance. Actual exact generated
/// 4,841 completed field ledgers and sparse near-last cut, a real TCP guest
/// semantic staging pass, actual last-field victory. The optional full
/// V4 save/load/rejoin repeats several minutes of exact field validation.
#[test]
#[ignore = "E112 full R2000 near-end stage; deliberate multi-minute run, no global raster"]
fn e112_e90_full() {
    let began = Instant::now();
    let (mut h, f) = prepare_host(2000., 10000.);
    assert_eq!(h.world().resource::<PlanetGrid>().radius(), 2000.);
    assert_last_reachable(h.world(), f);
    let setup_s = began.elapsed().as_secs_f64();
    let (address, code) = connect_host(&mut h);
    let mut g = join(address, code);
    let start = Instant::now();
    wait_pair_for(&mut h, &mut g, Duration::from_secs(900), |_, g| {
        g.world().resource::<NetLink>().guest.ready
    });
    compare(h.world(), g.world(), f);
    assert_last_reachable(g.world(), f);
    let near_s = start.elapsed().as_secs_f64();
    let near_bytes = h.world().resource::<NetLink>().host.depth.bytes;
    println!(
        "E112 FULL R2000/10,000m²/4842 setup {setup_s:.3}s; validated near-end real TCP join {near_s:.3}s/{near_bytes} bytes"
    );
    let receipt = finish(&mut h, f);
    wait_pair_for(&mut h, &mut g, Duration::from_secs(900), |_, g| {
        g.world().resource::<Victory>().won
    });
    let exact = capture(h.world());
    wait_pair_for(&mut h, &mut g, Duration::from_secs(900), |_, g| {
        capture(g.world()) == exact
    });
    compare(h.world(), g.world(), f);
    println!(
        "E112 FULL final victory: direct {:.9}, capped auto {:.9}, last bonus {:.9}, actual rare auto {:.9}m³",
        receipt.direct_money,
        receipt.auto_money,
        receipt.bonus_money,
        receipt.materials[MaterialId::Alien.index()].auto_m3
    );
    if std::env::var("EISPLANET_E112_FULL_ROUNDTRIP").is_ok_and(|v| v == "1") {
        let file = FixtureFile::new();
        let start = Instant::now();
        save::save(h.world(), &file.0).unwrap();
        let save_s = start.elapsed().as_secs_f64();
        let bytes = fs::metadata(&file.0).unwrap().len();
        g.world_mut().resource_mut::<NetLink>().replace(None);
        h.world_mut().resource_mut::<NetLink>().replace(None);
        let start = Instant::now();
        let mut h = loaded_app(&file.0, Role::Host);
        let load_s = start.elapsed().as_secs_f64();
        assert_eq!(capture(h.world()), exact);
        assert!(h.world().resource::<TickVolume>().receipt.is_none());
        let (addr, code) = connect_host(&mut h);
        let mut g = join(addr, code);
        let start = Instant::now();
        wait_pair_for(&mut h, &mut g, Duration::from_secs(900), |_, g| {
            g.world().resource::<NetLink>().guest.ready
        });
        compare(h.world(), g.world(), f);
        assert!(g.world().resource::<TickVolume>().receipt.is_none());
        println!(
            "E112 FULL save {save_s:.3}s/{bytes} B, load {load_s:.3}s, won rejoin {:.3}s/{} bytes",
            start.elapsed().as_secs_f64(),
            h.world().resource::<NetLink>().host.depth.bytes
        );
    } else {
        println!(
            "E112 FULL optional repeated full-size disk save/load/rejoin not requested; compact test proves same logic, full-size measures near-end stage and final victory"
        );
    }
}

// Separate explicitly opted-in export for the native Guest staging/Cancel
// review. Do not mix with the old CPU full-roundtrip fixture: in Review mode
// the normal default slot is deliberately forbidden, and an empty precreated
// .eis file would fail the isolated-save permission check. Use the actual
// E234 process bootstrap/lease and a fresh, reserved contained output instead.
const NATIVE_EXPORT_ENV: &str = "EISPLANET_REVIEW_E112_NATIVE_EXPORT";
const NATIVE_EXPORT_TEST: &str = "net::sync::e112_test::e112_native_near_end_export";
const NATIVE_EXPORT_PROFILE: &str = "e112-export-profile";
const NATIVE_EXPORT_DIR: &str = "e112-native-fullworld";
const NATIVE_EXPORT_FILE: &str = "near-end.eis";

fn native_export_request(
    opt_in: Option<&std::ffi::OsStr>,
    marked_root: Option<&std::ffi::OsStr>,
    profiles: [Option<&std::ffi::OsStr>; 3],
    args: &[std::ffi::OsString],
) -> Result<PathBuf, String> {
    use std::{ffi::OsStr, path::Component};
    if opt_in != Some(OsStr::new("1")) {
        return Err(format!(
            "E112 export requires explicit {NATIVE_EXPORT_ENV}=1"
        ));
    }
    let root =
        PathBuf::from(marked_root.ok_or("E112 export requires explicit EISPLANET_TEST_WORLD")?);
    if !root.is_absolute()
        || root
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err("E112 export requires an absolute local marked root".into());
    }
    #[cfg(windows)]
    if !matches!(root.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
    {
        return Err("E112 export refuses UNC/device/network paths".into());
    }
    let expected_profile = root.join(NATIVE_EXPORT_PROFILE);
    // All three explicitly assigned, same dedicated profile. In particular do
    // not inherit LOCALAPPDATA, APPDATA or XDG_DATA_HOME from a normal game.
    if profiles
        .iter()
        .any(|p| p.map(Path::new) != Some(expected_profile.as_path()))
    {
        return Err("E112 export requires its own dedicated profile under the marked root".into());
    }
    // bootstrap() holds a process-wide Context/lease. Never allow this ignored
    // test to run with other libtest tests, even when someone passes --ignored.
    let only = [
        NATIVE_EXPORT_TEST,
        "--ignored",
        "--exact",
        "--nocapture",
        "--test-threads=1",
    ];
    if args.len() != only.len()
        || only.iter().any(|required| {
            args.iter()
                .filter(|a| a.as_os_str() == OsStr::new(*required))
                .count()
                != 1
        })
    {
        return Err(
            "E112 export must be the sole, exact ignored test in a dedicated process".into(),
        );
    }
    Ok(root)
}

/// Additional freshness conditions for this fixture only. We examine metadata
/// on the explicit local path (no payload or settings read) and require its own
/// empty export profile. Reject linked parents before enumerating that profile.
/// This is NOT a substitute for E234 preflight, mode, containment or OS lease.
fn native_export_not_linked(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    true
}

fn native_export_require_absent(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(_) => Err("E112 export destination already exists; use a fresh marked root".into()),
        Err(_) => Err("E112 export destination could not be checked".into()),
    }
}

fn native_export_fresh_profile(root: &Path) -> Result<(), String> {
    let profile = root.join(NATIVE_EXPORT_PROFILE);
    // Do not enumerate a caller-supplied link/reparse point or copied profile.
    for path in profile.ancestors() {
        let meta =
            fs::symlink_metadata(path).map_err(|_| "E112 export local profile parent missing")?;
        if !meta.is_dir() || !native_export_not_linked(&meta) {
            return Err("E112 export profile is not a real local directory".into());
        }
    }
    let marker = fs::symlink_metadata(root.join(crate::test_world::ROOT_MARKER))
        .map_err(|_| "E112 export requires the E234 test-world marker")?;
    if !marker.is_file() || !native_export_not_linked(&marker) {
        return Err("E112 export requires a regular E234 marker".into());
    }
    // Only check emptiness, never inspect any existing profile content. The
    // real bootstrap validates marker format, canonical containment, personal
    // directories, hardlinks, fresh profile and mode before claiming its lease.
    if fs::read_dir(&profile)
        .map_err(|_| "E112 export profile cannot be checked")?
        .next()
        .is_some()
    {
        return Err("E112 export profile must not have been claimed/used before".into());
    }
    native_export_require_absent(&root.join(NATIVE_EXPORT_DIR))
}

fn native_export_target(
    ctx: &crate::test_world::Context,
    requested_root: &Path,
) -> Result<PathBuf, String> {
    if ctx.mode() != crate::test_world::Mode::Review
        || ctx.root() != Some(requested_root)
        || ctx.data_root() != Some(requested_root.join(NATIVE_EXPORT_PROFILE).as_path())
    {
        return Err("E112 export requires its explicitly bootstrapped Review context".into());
    }
    let path = requested_root
        .join(NATIVE_EXPORT_DIR)
        .join(NATIVE_EXPORT_FILE);
    if ctx.default_slot().as_ref() == Some(&path) {
        return Err("E112 export cannot use the default save slot".into());
    }
    ctx.check_save_path(&path, true)?;
    Ok(path)
}

fn native_export_reserve(
    ctx: &crate::test_world::Context,
    root: &Path,
) -> Result<(PathBuf, fs::File), String> {
    let path = native_export_target(ctx, root)?;
    let folder = path.parent().ok_or("E112 export parent missing")?;
    native_export_require_absent(folder)?;
    // Reserve the entire directory atomically. An empty .eis reservation would
    // violate E234's existing save-kind checks; instead keep a create-new
    // guard in the new directory, plus the real process-wide profile lease.
    fs::create_dir(folder).map_err(|_| "E112 export output directory not newly created")?;
    ctx.check_save_path(&path, true)?;
    let mut guard = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(folder.join(".e112-export-claim"))
        .map_err(|_| "E112 export guard could not be created exclusively")?;
    guard
        .write_all(b"E112_NATIVE_NEAR_END_EXPORT_V1\n")
        .and_then(|_| guard.sync_all())
        .map_err(|_| "E112 export guard not durable")?;
    native_export_require_absent(&path)?;
    // The guard/directory survive success or failure. Never retry by replacing
    // another fixture; the caller must explicitly prepare a new marked root.
    Ok((path, guard))
}

#[test]
#[ignore = "E112 native R2000 near-end isolated save export; exact opt-in Review bootstrap, multi-minute CPU, no GPU/network"]
fn e112_native_near_end_export() {
    let opt_in = std::env::var_os(NATIVE_EXPORT_ENV);
    let marked_root = std::env::var_os(crate::test_world::ROOT_ENV);
    let profiles = ["LOCALAPPDATA", "APPDATA", "XDG_DATA_HOME"].map(std::env::var_os);
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let root = native_export_request(
        opt_in.as_deref(),
        marked_root.as_deref(),
        profiles.each_ref().map(|p| p.as_deref()),
        &args,
    )
    .unwrap();
    native_export_fresh_profile(&root).unwrap();
    // The review-prefixed explicit env flag is recognized by E234 preflight:
    // unmarked, Demo or Sandbox starts fail BEFORE the real OS lease/claim.
    // This is the same bootstrap used by main, not a fabricated Context or the
    // unleased test_world::fixture helper. Keep its process lease to exit.
    let ctx = crate::test_world::bootstrap().expect("actual E234 Review bootstrap");
    assert_eq!(ctx.mode(), crate::test_world::Mode::Review);
    assert_eq!(
        crate::test_world::active().mode(),
        crate::test_world::Mode::Review
    );
    let (path, _create_new_guard) = native_export_reserve(&ctx, &root).unwrap();

    // Same exact E96/E97 generated mass, deterministic rare remaining field,
    // E101 paid history as the previous genuine full R2000 near-end fixture.
    // A prepared development history, not an ordinary play-through or funds
    // injected into a user's game. No final shot, no transport, no GPU/window.
    let (mut h, last) = prepare_host(2000., 10_000.);
    h.world_mut().insert_resource(ctx.clone());
    let w = h.world();
    let grid = w.resource::<PlanetGrid>();
    let ice = w.resource::<IceWorld>();
    let volume = ice.volume().unwrap();
    let ledger = w.resource::<Ledger>();
    assert_eq!((grid.radius(), grid.len()), (2000., 4842));
    assert_eq!(volume.profile.seed.0, 42);
    assert_eq!(ice.completed_count(), 4841);
    assert_eq!(ledger.completed, 4841);
    assert!(!w.resource::<Victory>().won);
    assert_eq!(*w.resource::<Role>(), Role::Host);
    assert!(!w.resource::<NetLink>().is_host() && !w.resource::<NetLink>().is_guest());
    assert!(w.resource::<Players>().get(PlayerId::GUEST).is_none());
    assert_eq!(
        crate::test_world::for_world(w).mode(),
        crate::test_world::Mode::Review
    );
    assert_last_reachable(w, last);
    let expected = capture(w);
    let expected_states = Replication::encode_persistent(w);
    let expected_balancing = postcard::to_stdvec(w.resource::<Balancing>()).unwrap();

    // Real save::save independently re-generates every exact field baseline,
    // validates profile/patch/wallet/cross-resource semantics and atomically
    // writes EISTEST1 V4. No hand-assembled envelope/magic or semantic bypass.
    ctx.check_save_path(&path, true).unwrap();
    native_export_require_absent(&path).unwrap();
    save::save(w, &path)
        .expect("production isolated V4 save including exact full semantic validation");
    ctx.check_save_path(&path, false).unwrap();
    let mut file = fs::File::open(&path).unwrap();
    let len = file.metadata().unwrap().len();
    let (header, bytes) = crate::save::depth::read_envelope_for(
        &mut file,
        len,
        &[4],
        crate::save::depth::SaveKind::Isolated,
    )
    .unwrap();
    assert_eq!(header.version, 4);
    let reopened = format_v4::decode_payload(&bytes).unwrap();
    let SavedWorld::Volume(actual) = reopened.world else {
        panic!("expected actual volume save")
    };
    assert_eq!(actual, expected);
    assert_eq!(reopened.states, expected_states);
    assert_eq!(
        postcard::to_stdvec(&reopened.balancing).unwrap(),
        expected_balancing
    );
    // No second full baseline computation needed here: actual save above did
    // semantic validation, then we re-read and compare its checked payload.
    // The native Host will independently run real save::load next time.
    assert!(!w.resource::<Victory>().won);
    assert_eq!(capture(w), expected);
    assert_eq!(Replication::encode_persistent(w), expected_states);
    println!(
        "E112 NATIVE EXPORT PASS path={NATIVE_EXPORT_DIR}/{NATIVE_EXPORT_FILE} kind=EISTEST1 version={} bytes={len} checksum={:016x} seed=42 radius=2000 fields=4842 completed=4841 last_field={} last_fraction={:.12} removed_m3={:.9} wallet={:.9} earned={:.9} receipt_seq={:?} exact_encoded_profile_tiles_account_and_states=true no_network=true no_gpu=true won=false",
        header.version,
        header.digest,
        last.last.0,
        ice.progress(last.last),
        volume.removed_m3(),
        ledger.money,
        ledger.earned,
        volume.accounting.last_seq()
    );
}

#[test]
fn e112_native_export_invocation_fails_closed_without_marked_opt_in_and_exact_filter() {
    use std::ffi::{OsStr, OsString};
    let root = std::env::temp_dir().join("e112-not-created-for-invocation-test");
    let profile = root.join(NATIVE_EXPORT_PROFILE);
    let profiles = [Some(profile.as_os_str()); 3];
    let args = [
        NATIVE_EXPORT_TEST,
        "--ignored",
        "--exact",
        "--nocapture",
        "--test-threads=1",
    ]
    .map(OsString::from);
    let request =
        |flag, mark, profiles, args: &[OsString]| native_export_request(flag, mark, profiles, args);
    assert_eq!(
        request(
            Some(OsStr::new("1")),
            Some(root.as_os_str()),
            profiles,
            &args
        )
        .unwrap(),
        root
    );
    assert!(request(None, Some(root.as_os_str()), profiles, &args).is_err());
    assert!(
        request(
            Some(OsStr::new("0")),
            Some(root.as_os_str()),
            profiles,
            &args
        )
        .is_err()
    );
    assert!(request(Some(OsStr::new("1")), None, profiles, &args).is_err());
    assert!(
        request(
            Some(OsStr::new("1")),
            Some(OsStr::new("relative-root")),
            profiles,
            &args
        )
        .is_err()
    );
    assert!(
        request(
            Some(OsStr::new("1")),
            Some(root.as_os_str()),
            [None, profiles[1], profiles[2]],
            &args
        )
        .is_err()
    );
    for missing in 0..args.len() {
        let mut bad = args.to_vec();
        bad.remove(missing);
        assert!(
            request(
                Some(OsStr::new("1")),
                Some(root.as_os_str()),
                profiles,
                &bad
            )
            .is_err()
        );
    }
    let mut extra = args.to_vec();
    extra.push("e112_e90_full".into());
    assert!(
        request(
            Some(OsStr::new("1")),
            Some(root.as_os_str()),
            profiles,
            &extra
        )
        .is_err()
    );
}

#[test]
fn e112_native_export_freshness_guards_reject_unmarked_or_reused_without_writing_save() {
    use crate::test_world::{Context, Mode, ROOT_MARKER, fixture::Fixture};
    // Test-owned E234 fixture only for the read-only guard checks, never used
    // to bootstrap/reserve/save the full world (the exporter above uses real lease).
    let f = Fixture::new(Mode::Review);
    let profile = f.root.join(NATIVE_EXPORT_PROFILE);
    fs::create_dir(&profile).unwrap();
    assert!(native_export_fresh_profile(&f.root).is_ok());
    assert!(native_export_target(&Context::default(), &f.root).is_err());
    assert!(
        native_export_target(&f.context(), &f.root).is_err(),
        "different profile, even a marked one, is refused"
    );
    let existing = f.root.join(NATIVE_EXPORT_DIR);
    fs::create_dir(&existing).unwrap();
    let sentinel = existing.join(NATIVE_EXPORT_FILE);
    fs::write(&sentinel, b"untouched fixture sentinel").unwrap();
    assert!(native_export_fresh_profile(&f.root).is_err());
    assert!(native_export_require_absent(&sentinel).is_err());
    assert_eq!(fs::read(&sentinel).unwrap(), b"untouched fixture sentinel");
    fs::remove_file(f.root.join(ROOT_MARKER)).unwrap();
    assert!(native_export_fresh_profile(&f.root).is_err());
    assert_eq!(fs::read(&sentinel).unwrap(), b"untouched fixture sentinel");
    // No output directory, guard or save was created by either refusal.
    assert!(!existing.join(".e112-export-claim").exists());
    assert!(fs::read_dir(&profile).unwrap().next().is_none());
}
