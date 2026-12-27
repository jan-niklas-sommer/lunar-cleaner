//! E111 controlled CPU playtest and balance probe. Real generated world,
//! E100 thermal emissions, E97 geometry/volume, E101 ledger and actual
//! purchase transaction. Not an input/render/network or human timing test.

use crate::{
    balancing::{
        Balancing,
        strata::{MaterialId, ToolFamily, WorldProfile, WorldSeed},
    },
    economy::{
        ledger::{BuyError, Ledger},
        volume::{VolumeAccounting, VolumeReceipt},
    },
    game::home_base::HomeBase,
    planet::{
        depth_store::{Baseline, Column, DepthCell, Layer, Region},
        excavation::{ExcavationWorld, ThermalRules, VolumeHit, melt_cell},
        grid::PlanetGrid,
        patch::{CELL_M, CELLS_PER_M2, PatchKey},
        volume_round::VolumeRound,
    },
    session::{
        TICK_HZ,
        types::{Cause, HexId, HitShape, OrderId, PlayerId, SurfaceHit},
    },
    tools::{
        breath,
        thermal::{self, ThermalHit, ToolEmission},
    },
};
use bevy::math::DVec3;
use std::time::Instant;

fn values_profile(seed: u64, tiny: bool) -> (Balancing, WorldProfile) {
    let (mut values, settings) =
        Balancing::parse_with_strata(include_str!("../../assets/balancing.toml"))
            .expect("bundled settings");
    let mut settings = settings.expect("volume profile");
    if tiny {
        values.welt.radius_m = 12.0;
        values.welt.hex_ziel_m2 = 100.0;
        settings.relief.start_korridor_radius_m = 1.0;
        settings.relief.start_uebergang_m = 2.0;
    }
    let profile = settings.freeze(WorldSeed(seed), &values.welt).unwrap();
    (values, profile)
}

fn fixture(seed: u64, tiny: bool) -> (Balancing, PlanetGrid, HomeBase, VolumeRound) {
    let (values, profile) = values_profile(seed, tiny);
    let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
    let home = HomeBase::preview(&grid, &values.homebase);
    let volume = VolumeRound::new(profile, &grid, &home).unwrap();
    (values, grid, home, volume)
}

fn surface_hit(
    center: DVec3,
    radius_m: f64,
    cause: Cause,
    thermal: ThermalHit,
    cap: Option<f64>,
) -> VolumeHit {
    VolumeHit {
        surface: SurfaceHit {
            cause,
            shape: HitShape::Disc { center, radius_m },
            thermal: Some(thermal),
            max_area_m2: cap,
        },
        thermal,
    }
}

/// Fresh, non-overlapping points on the accessible flat starter snow.
/// Controlled targets, not a simulated walking trajectory; their spacing
/// is less than ordinary walking distance between breath impulses.
fn starter_targets(grid: &PlanetGrid, home: &HomeBase, volume: &VolumeRound) -> Vec<DVec3> {
    let step = if home.enabled { 0.23 } else { 0.18 }; // test path only
    let mut out = Vec::new();
    if home.enabled {
        // Outside the actual ramp, within the frozen flat starter radius.
        // A 24×24 patch (~5m across), both players can work distinct sites.
        for z in 0..24 {
            for x in 0..24 {
                let p = home
                    .point(DVec3::new(
                        (f64::from(x) - 11.5) * step,
                        0.0,
                        home.ramp_front_z() - 2.0 - f64::from(z) * step,
                    ))
                    .normalize();
                out.push(p);
            }
        }
    } else {
        let d = volume.relief.start_direction();
        let x = d.any_orthonormal_vector();
        let y = d.cross(x);
        let boundary = volume.relief.start_radius_m() - 0.12;
        let cells = (boundary / step).floor() as i32;
        let mut points = Vec::new();
        for j in -cells..=cells {
            for i in -cells..=cells {
                let p = (d + (x * f64::from(i) + y * f64::from(j)) * (step / grid.radius()))
                    .normalize();
                if p.distance(d) * grid.radius() < boundary {
                    points.push((i * i + j * j, i, j, p));
                }
            }
        }
        points.sort_unstable_by_key(|&(r, x, y, _)| (r, x, y));
        out.extend(points.into_iter().map(|(_, _, _, p)| p));
    }
    out
}

fn synchronize_guest(
    host: &mut VolumeRound,
    grid: &PlanetGrid,
    guest: &mut VolumeRound,
    ledger: &Ledger,
) -> Ledger {
    // E103 owns wire sequencing/framing; here use actual successful host
    // absolute tile/field update API, then serialize the existing Ledger.
    // No guest simulation or payout.
    let keys = std::mem::take(&mut host.net_dirty);
    let mut fields = std::mem::take(&mut host.net_dirty_fields);
    let tiles: Vec<_> = keys
        .into_iter()
        .map(|key| {
            fields.insert(key.hex);
            (key, host.excavation.depth().snapshot_patch(key))
        })
        .collect();
    let ledgers: Vec<_> = fields
        .into_iter()
        .map(|hex| (hex, host.excavation.field(hex).unwrap().clone()))
        .collect();
    let baseline = guest.strata.baseline(grid, &guest.relief);
    guest
        .excavation
        .install_replica_update(grid, &baseline, &guest.rules, &tiles, &ledgers)
        .unwrap();
    let bytes = postcard::to_stdvec(ledger).unwrap();
    postcard::from_bytes(&bytes).unwrap()
}

fn assert_guest(host: &VolumeRound, guest: &VolumeRound, ledger: &Ledger, guest_ledger: &Ledger) {
    assert_eq!(
        host.excavation.field_ledgers().collect::<Vec<_>>(),
        guest.excavation.field_ledgers().collect::<Vec<_>>()
    );
    let keys: Vec<_> = host.excavation.depth().changed_keys().collect();
    assert_eq!(
        keys,
        guest.excavation.depth().changed_keys().collect::<Vec<_>>()
    );
    for key in keys {
        assert_eq!(
            host.excavation.depth().snapshot_patch(key),
            guest.excavation.depth().snapshot_patch(key)
        );
    }
    assert_eq!(host.removed_m3().to_bits(), guest.removed_m3().to_bits());
    assert_eq!(ledger.money.to_bits(), guest_ledger.money.to_bits());
    assert_eq!(ledger.earned.to_bits(), guest_ledger.earned.to_bits());
    assert_eq!(ledger.completed, guest_ledger.completed);
}

#[derive(Debug)]
struct FirstBuy {
    seconds: f64,
    pulses: usize,
    earned: f64,
    volume_m3: f64,
    cpu_ms: f64,
    flame_seconds: Option<f64>,
    purchase_price: f64,
}

/// Purchases must be reachable before the first rare material is needed:
/// no money from the three rare materials, field bonuses or automatic rest.
fn ordinary_stock_only(receipt: &VolumeReceipt) {
    assert_eq!(receipt.auto_money, 0.0);
    assert_eq!(receipt.bonus_money, 0.0);
    for id in [MaterialId::Crystal, MaterialId::Ancient, MaterialId::Alien] {
        assert_eq!(receipt.materials[id.index()].direct_m3, 0.0, "early {id:?}");
    }
}

/// Ask the actual ledger on every tick; no copy of its rounding/price policy.
fn purchase_when_ready(ledger: &mut Ledger, order: OrderId, price: f64) -> bool {
    let before = ledger.money;
    match ledger.buy(order, price) {
        Ok(()) => {
            assert_eq!(ledger.money.to_bits(), (before - price).max(0.0).to_bits());
            true
        }
        Err(BuyError::NotEnoughMoney) => {
            assert_eq!(ledger.money.to_bits(), before.to_bits());
            false
        }
        result => panic!("unexpected purchase result for {order:?}: {result:?}"),
    }
}

fn first_buy(seed: u64, tiny: bool, players: usize) -> FirstBuy {
    let clock = Instant::now();
    let (values, grid, home, mut host) = fixture(seed, tiny);
    let mut guest = VolumeRound::new(host.profile.clone(), &grid, &home).unwrap();
    let mut ledger = Ledger::default();
    ledger.money = values.wirtschaft.startgeld;
    ledger
        .buy(
            OrderId {
                player: PlayerId::HOST,
                seq: 1,
            },
            values.werkzeuge["atem"].preis,
        )
        .unwrap();
    let atem = &values.werkzeuge["atem"];
    let next = values
        .werkzeuge
        .iter()
        .filter(|(k, _)| k.as_str() != "atem")
        .min_by(|a, b| a.1.preis.total_cmp(&b.1.preis))
        .unwrap();
    assert_eq!(next.0.as_str(), "feuerstock");
    let ToolEmission::Pulse {
        hit: thermal,
        interval_s,
    } = thermal::tool_emission(&values, &host.profile, "atem").unwrap()
    else {
        panic!("Atem soll ein Impuls bleiben")
    };
    let interval_ticks = (interval_s * TICK_HZ).round() as u64;
    assert!(
        (interval_s * TICK_HZ - interval_ticks as f64).abs() < 1e-8,
        "bench uses integral breath interval"
    );
    let radius = breath::pulse_radius_m(atem) + CELL_M * std::f64::consts::FRAC_1_SQRT_2;
    let cap = Some(breath::pulse_area_m2(atem));
    let targets = starter_targets(&grid, &home, &host);
    let mut counter = 0;
    let mut guest_ledger = ledger.clone();
    for tick in 0..(90.0 * TICK_HZ) as u64 {
        let mut hits = Vec::new();
        if tick % interval_ticks == 0 {
            for i in 0..players {
                let target = *targets
                    .get(counter)
                    .expect("starter fixture exhausted before purchase");
                let material = host.sample(&grid, target).unwrap().material;
                assert_eq!(
                    material,
                    Some(MaterialId::Snow),
                    "controlled fresh snow target {counter}"
                );
                counter += 1;
                let who = if i == 0 {
                    PlayerId::HOST
                } else {
                    PlayerId::GUEST
                };
                hits.push(surface_hit(
                    target,
                    radius,
                    Cause::Player(who),
                    thermal,
                    cap,
                ));
            }
        }
        let (report, receipt) = host.process(&grid, &values, &mut ledger, &hits).unwrap();
        if !hits.is_empty() {
            assert!(
                report
                    .heat
                    .values()
                    .all(|h| h.offered_uj == h.applied_uj + h.blocked_uj + h.ground_uj)
            );
            if let Some(r) = receipt {
                ordinary_stock_only(&r);
            }
            // Deliver actual absolute state every five pulses to a separate
            // guest store, with the frozen host profile.
            if counter == players || counter % (5 * players) == 0 {
                guest_ledger = synchronize_guest(&mut host, &grid, &mut guest, &ledger);
                assert_guest(&host, &guest, &ledger, &guest_ledger);
            }
        }
        let order = OrderId {
            player: if players == 2 {
                PlayerId::GUEST
            } else {
                PlayerId::HOST
            },
            seq: 2,
        };
        if purchase_when_ready(&mut ledger, order, next.1.preis) {
            assert_eq!(ledger.buy(order, next.1.preis), Err(BuyError::Duplicate));
            guest_ledger = synchronize_guest(&mut host, &grid, &mut guest, &ledger);
            assert_guest(&host, &guest, &ledger, &guest_ledger);
            let seconds = (tick + 1) as f64 / TICK_HZ;
            let mut result = FirstBuy {
                seconds,
                pulses: counter,
                earned: ledger.earned,
                volume_m3: host.removed_m3(),
                cpu_ms: clock.elapsed().as_secs_f64() * 1000.0,
                flame_seconds: None,
                purchase_price: next.1.preis,
            };
            println!(
                "E111 first-buy seed={seed} grid={} players={players} t_sim={:.3}s pulses={} earned={:.8} direct_m3={:.9} cpu_ms={:.3} patches={} host_guest_equal=true",
                grid.len(),
                result.seconds,
                result.pulses,
                result.earned,
                result.volume_m3,
                result.cpu_ms,
                host.excavation.depth().stats().patches
            );
            if !tiny {
                result.flame_seconds = Some(unlock_flame(
                    &values,
                    &grid,
                    &mut host,
                    &mut guest,
                    &mut ledger,
                    &targets,
                    counter,
                    players,
                    seed,
                ));
                let spent = atem.preis + next.1.preis + values.werkzeuge["feuerzeug"].preis;
                assert!(
                    (ledger.money - (values.wirtschaft.startgeld + ledger.earned - spent)).abs()
                        < 1e-8
                );
                if players == 1 {
                    verify_paid_flame_on_generated_veins(
                        &values,
                        &grid,
                        &mut host,
                        &mut ledger,
                        seed,
                    );
                }
            }
            return result;
        }
    }
    panic!("no first purchase within controlled 90 seconds");
}

/// Continue from the confirmed first purchase, not seeded money. Real
/// E100 strike interval alternates 7/8 fixed ticks; each target is a fresh
/// separate disc. Firezeug is the first hand family positive for all eight
/// materials with this profile.
fn unlock_flame(
    values: &Balancing,
    grid: &PlanetGrid,
    host: &mut VolumeRound,
    guest: &mut VolumeRound,
    ledger: &mut Ledger,
    targets: &[DVec3],
    mut counter: usize,
    players: usize,
    seed: u64,
) -> f64 {
    let tool = &values.werkzeuge["feuerstock"];
    let next = &values.werkzeuge["feuerzeug"];
    let ToolEmission::Pulse {
        hit: offer,
        interval_s,
    } = thermal::tool_emission(values, &host.profile, "feuerstock").unwrap()
    else {
        panic!("Spark must stay discrete")
    };
    let radius = (tool.breite_m.unwrap() / 2.0).max(
        (tool.m2_pro_s.unwrap() * interval_s / std::f64::consts::PI).sqrt()
            + CELL_M * std::f64::consts::FRAC_1_SQRT_2,
    );
    let mut pulse = 0u64;
    let mut due = 0u64;
    let start_earned = ledger.earned;
    let start_counter = counter;
    let clock = Instant::now();
    for tick in 0..(TICK_HZ * 90.0) as u64 {
        let mut hits = Vec::new();
        if tick == due {
            for i in 0..players {
                let target = *targets
                    .get(counter)
                    .expect("fixture fresh spark sites exhausted");
                assert_eq!(
                    host.sample(grid, target).unwrap().material,
                    Some(MaterialId::Snow)
                );
                counter += 1;
                let who = if i == 0 {
                    PlayerId::HOST
                } else {
                    PlayerId::GUEST
                };
                hits.push(surface_hit(
                    target,
                    radius,
                    Cause::Player(who),
                    offer,
                    Some(tool.m2_pro_s.unwrap() * interval_s),
                ));
            }
            pulse += 1;
            due = (pulse as f64 * interval_s * TICK_HZ).ceil() as u64;
        }
        let (_, receipt) = host.process(grid, values, ledger, &hits).unwrap();
        if let Some(r) = receipt {
            ordinary_stock_only(&r);
        }
        if !hits.is_empty() && (pulse % 5 == 0 || pulse == 1) {
            let readback = synchronize_guest(host, grid, guest, ledger);
            assert_guest(host, guest, ledger, &readback);
        }
        let order = OrderId {
            player: if players == 2 {
                PlayerId::GUEST
            } else {
                PlayerId::HOST
            },
            seq: 3,
        };
        if purchase_when_ready(ledger, order, next.preis) {
            let readback = synchronize_guest(host, grid, guest, ledger);
            assert_guest(host, guest, ledger, &readback);
            let seconds = (tick + 1) as f64 / TICK_HZ;
            println!(
                "E111 flame-unlock seed={seed} grid={} players={players} after_first_s={seconds:.3} strike_pulses={} new_income={:.8} cpu_ms={:.3} host_guest_equal=true",
                grid.len(),
                counter - start_counter,
                ledger.earned - start_earned,
                clock.elapsed().as_secs_f64() * 1000.0
            );
            return seconds;
        }
    }
    panic!("failed to reach affordable all-material Flame within 90 controlled seconds");
}

#[test]
fn tiny_generated_world_solo_and_duo_first_purchase_with_replica() {
    let solo = first_buy(42, true, 1);
    let duo = first_buy(42, true, 2);
    assert!(solo.seconds <= 60.0);
    assert!(duo.seconds <= solo.seconds);
    assert!(solo.earned + 1e-9 >= solo.purchase_price && duo.earned + 1e-9 >= duo.purchase_price);
    assert!(solo.volume_m3 > 0.0 && duo.volume_m3 > 0.0);
}

/// Measured *coarse generated samples*, explicitly not all planetary mass.
fn generated_mix(seed: u64, tiny: bool) {
    let (values, grid, home, world) = fixture(seed, tiny);
    let mut by_zone = [[0u128; 8]; 2];
    let mut columns = [0u32; 2];
    let mut max_mm = [0u32; 2];
    let mut rare_columns = [0u32; 2];
    let mut richest_rare = (0u64, HexId(0));
    for hex in grid.ids().step_by(if tiny { 1 } else { 13 }) {
        let dir = grid.center(hex);
        let zone = usize::from(dir.y.abs() >= world.profile.strata.verteilung.polar_start_abs_y);
        let col = world.strata.column_at(&world.relief, dir);
        columns[zone] += 1;
        max_mm[zone] = max_mm[zone].max(col.total_depth_mm());
        let mats = col.material_mm(DepthCell::UNCHANGED);
        for (i, n) in mats.into_iter().enumerate() {
            by_zone[zone][i] += u128::from(n);
        }
        if mats[MaterialId::Alien.index()] > 0
            || mats[MaterialId::Ancient.index()] > 0
            || mats[MaterialId::Crystal.index()] > 0
        {
            rare_columns[zone] += 1;
        }
        let rare_mm = mats[MaterialId::Alien.index()]
            + mats[MaterialId::Ancient.index()]
            + mats[MaterialId::Crystal.index()];
        if rare_mm > richest_rare.0 {
            richest_rare = (rare_mm, hex);
        }
    }
    for zone in 0..2 {
        assert!(columns[zone] > 0);
        let mean = by_zone[zone].iter().sum::<u128>() as f64 / f64::from(columns[zone]) / 1000.0;
        println!(
            "E111 coarse-mix seed={seed} grid={} zone={} samples={} mean_m={mean:.5} max_mm={} rare_columns={} material_mm_samples={:?}",
            grid.len(),
            if zone == 0 { "temperate" } else { "polar" },
            columns[zone],
            max_mm[zone],
            rare_columns[zone],
            by_zone[zone]
        );
    }
    // Exact initial field integral (E96 hierarchy; no world scan). This
    // separates actual sampled fields from the TOML hypothetical column
    // economics. "Rare" chosen by coarse sample then integrated exactly.
    let baseline = world.strata.baseline(&grid, &world.relief);
    let mut seen = std::collections::BTreeSet::new();
    for (label, hex) in [
        ("start", grid.hex_at(home.anchor)),
        ("pole", grid.hex_at(DVec3::Y)),
        ("rare-rich-sample", richest_rare.1),
    ] {
        if !seen.insert(hex) {
            continue;
        }
        let clock = Instant::now();
        let initial = baseline.initial_field(hex);
        assert!(initial.cells > 0);
        let area = grid.area_m2(hex) / initial.cells as f64;
        let m3: [f64; 8] = std::array::from_fn(|i| initial.mm_cells[i] as f64 * area / 1000.0);
        let total: f64 = m3.iter().sum();
        let direct_full: f64 = MaterialId::ALL
            .into_iter()
            .map(|mat| m3[mat.index()] * world.profile.material(mat).erloes_pro_m3)
            .sum();
        let auto_volume = total * (1.0 - world.profile.abschluss_prozent / 100.0);
        let auto_cap = if world.profile.strata.rest_bezahlen {
            auto_volume * world.profile.strata.rest_basis_erloes_pro_m3
        } else {
            0.0
        };
        let max_tariff = MaterialId::ALL
            .into_iter()
            .map(|mat| world.profile.material(mat).erloes_pro_m3)
            .fold(0.0, f64::max);
        // Conservative lower bound, even if all automatic volume happens to
        // be most expensive rare ice. Real actual direct receipt is >= this.
        let min_direct = (direct_full - auto_volume * max_tariff).max(0.0);
        let first_bonus = values.wirtschaft.bonus_grundwert;
        let last_bonus = first_bonus + values.wirtschaft.bonus_anstieg * (grid.len() - 1) as f64;
        println!(
            "E111 exact-field seed={seed} grid={} region={label} hex={} cells={} volume_m3={total:.6} full_direct={direct_full:.4} min_direct_bound={min_direct:.4} auto_cap={auto_cap:.4} first_bonus={first_bonus:.2} late_bonus={last_bonus:.2} late_bonus_share_full={:.6} late_bonus_share_upper={:.6} integration_ms={:.3} material_m3={m3:?}",
            grid.len(),
            hex.0,
            initial.cells,
            last_bonus / (direct_full + last_bonus),
            last_bonus / (min_direct + last_bonus),
            clock.elapsed().as_secs_f64() * 1000.0
        );
        assert!(total > 0.0 && direct_full > 0.0 && auto_cap <= auto_volume * max_tariff + 1e-8);
    }
}

fn total_emission(
    values: &Balancing,
    profile: &WorldProfile,
    key: &str,
    seconds: u64,
) -> ThermalHit {
    match thermal::tool_emission(values, profile, key).unwrap() {
        ToolEmission::Continuous(rate) => rate.over_ticks(0, seconds * TICK_HZ as u64).unwrap(),
        ToolEmission::Pulse { hit, interval_s }
        | ToolEmission::Projectile {
            hit, interval_s, ..
        } => {
            // Full offers whose configured intervals fit in test window.
            let count = (seconds as f64 / interval_s).floor() as u64;
            ThermalHit {
                family: hit.family,
                energy_uj: hit.energy_uj.checked_mul(count).unwrap(),
            }
        }
    }
}

/// Same controlled 1m² homogeneous column comparison, exact E97 per-cell
/// kernel, actual E100 budget. Not an assertion of beam/vehicle geometry.
fn homogeneous_volume(profile: &WorldProfile, material: MaterialId, hit: ThermalHit) -> f64 {
    let thickness = (profile.material(material).dicke_max_m * 1000.0).round() as u32;
    let col = Column::new(vec![Layer {
        material: material as u8,
        depth_mm: thickness,
    }])
    .unwrap();
    let count = CELLS_PER_M2 as u64;
    let area = 1.0 / CELLS_PER_M2;
    let rules = ThermalRules::from_profile(profile)
        .unwrap()
        .for_cell_area(area)
        .unwrap();
    let base = hit.energy_uj / count;
    let tail = hit.energy_uj % count;
    let low = melt_cell(&col, DepthCell::UNCHANGED, hit.family, base, &rules).unwrap();
    let high = melt_cell(
        &col,
        DepthCell::UNCHANGED,
        hit.family,
        base + u64::from(tail > 0),
        &rules,
    )
    .unwrap();
    let removed = |state: DepthCell| col.total_depth_mm() - col.remaining_mm(state);
    let mm_cells =
        u64::from(removed(low.next)) * (count - tail) + u64::from(removed(high.next)) * tail;
    mm_cells as f64 * area / 1000.0
}

#[test]
fn frozen_material_paths_and_real_tool_specialization() {
    let (values, profile) = values_profile(42, false);
    let mut order: Vec<_> = values.werkzeuge.iter().collect();
    order.sort_by(|a, b| a.1.preis.total_cmp(&b.1.preis));
    let rules = ThermalRules::from_profile(&profile)
        .unwrap()
        .for_cell_area(1.0 / CELLS_PER_M2)
        .unwrap();
    for material in MaterialId::ALL {
        let (key, tool) = order
            .iter()
            .find(|(key, _)| {
                profile
                    .material(material)
                    .efficiency(ToolFamily::for_tool_key(key).unwrap())
                    > 0.0
            })
            .unwrap();
        let thermal = total_emission(&values, &profile, key, 60);
        let col = Column::new(vec![Layer {
            material: material as u8,
            depth_mm: 1000,
        }])
        .unwrap();
        // One finest cell receives a nonzero offer; the real layer kernel
        // must eventually move even when the cheapest family is slow.
        let result = melt_cell(
            &col,
            DepthCell::UNCHANGED,
            thermal.family,
            thermal.energy_uj,
            &rules,
        )
        .unwrap();
        assert_ne!(result.next, DepthCell::UNCHANGED);
        println!(
            "E111 reachable material={} earliest_tool={} price={:.2} efficiency={:.4}",
            material.key(),
            key,
            tool.preis,
            profile.material(material).efficiency(thermal.family)
        );
        // Current central profile guarantees a cheap hand-tool path for
        // even hard materials, before expensive lava/plasma specialization.
        assert!(tool.preis <= values.werkzeuge["bunsenbrenner"].preis);
    }
    let seconds = 2;
    for (key, _) in &order {
        let offer = total_emission(&values, &profile, key, seconds);
        let exact: Vec<_> = MaterialId::ALL
            .into_iter()
            .map(|mat| homogeneous_volume(&profile, mat, offer))
            .collect();
        println!(
            "E111 specialization tool={key} seconds={seconds} heat_uj={} exact_m3_by_material={exact:?}",
            offer.energy_uj
        );
        assert!(exact.iter().all(|n| n.is_finite() && *n >= 0.0));
    }
    let cheap = total_emission(&values, &profile, "feuerzeug", seconds);
    let specialized = total_emission(&values, &profile, "plasmagewehr", seconds);
    for mat in [
        MaterialId::Black,
        MaterialId::Crystal,
        MaterialId::Ancient,
        MaterialId::Alien,
    ] {
        assert!(
            homogeneous_volume(&profile, mat, specialized)
                > homogeneous_volume(&profile, mat, cheap)
        );
    }
}

/// Continue only AFTER the recorded purchases on this wallet/world. Inspect enough
/// actual generated E96 cells to find a covered vein of each rare kind. Use a
/// controlled, cell-centred disc and grouped E100 heat offers for cheap CPU
/// evaluation. This tests material access and actual E97 -> E101 payment, not
/// travel/cooldown time, native beam width or farming yield per minute.
fn verify_paid_flame_on_generated_veins(
    values: &Balancing,
    grid: &PlanetGrid,
    host: &mut VolumeRound,
    wallet: &mut Ledger,
    seed: u64,
) {
    let offer = total_emission(values, &host.profile, "feuerzeug", 60);
    let mut used = std::collections::BTreeSet::new();
    for rare in [MaterialId::Crystal, MaterialId::Ancient, MaterialId::Alien] {
        let baseline = host.strata.baseline(grid, &host.relief);
        let (hex, direction) = grid
            .ids()
            .filter(|hex| !used.contains(hex))
            .find_map(|hex| {
                let d = grid.from_local(hex, bevy::math::DVec2::splat(CELL_M * 0.5));
                let column = host.excavation.sample_at(grid, &baseline, d).unwrap();
                (column.cell == DepthCell::UNCHANGED
                    && column.exposed() != Some(rare)
                    && column.baseline.material_mm(column.cell)[rare.index()] > 0)
                    .then_some((hex, d))
            })
            .unwrap_or_else(|| panic!("no covered {rare:?} vein in seed {seed}"));
        used.insert(hex);
        let cost = host.profile.material(rare).erloes_pro_m3;
        let mut earned_from_rare = 0.0;
        for _ in 0..64 {
            let hit = surface_hit(
                direction,
                CELL_M * 0.48,
                Cause::Player(PlayerId::HOST),
                offer,
                None,
            );
            let (_, receipt) = host.process(grid, values, wallet, &[hit]).unwrap();
            if let Some(receipt) = receipt {
                assert!(receipt.completed.is_empty());
                let part = &receipt.materials[rare.index()];
                if part.direct_m3 > 0.0 {
                    assert!(part.direct_money > 0.0);
                    assert!((part.direct_money - part.direct_m3 * cost).abs() < 1e-9);
                    assert_eq!(part.auto_m3, 0.0);
                    println!(
                        "E111 earned-flame seed={seed} hex={} material={} direct_m3={:.9} direct_money={:.9}",
                        hex.0,
                        rare.key(),
                        part.direct_m3,
                        part.direct_money
                    );
                    earned_from_rare = part.direct_money;
                    break;
                }
            }
        }
        assert!(
            earned_from_rare > 0.0,
            "paid flame never earned from generated {rare:?}; seed={seed}, hex={hex:?}"
        );
    }
}

/// Controlled rare-last-column scenario: a normal 3m glacier over a 40mm
/// alien seam (configured material range), tiny real field geometry. The
/// E100 high-output flame works over the fixed disc until E97 closes 98%;
/// E101 pays according to host's direct amounts and capped local rest.
struct RareRest;
impl Baseline for RareRest {
    fn column(&self, _: PatchKey, _: u8, _: u8) -> Column {
        Column::new(vec![
            Layer {
                material: MaterialId::Alien as u8,
                depth_mm: 40,
            },
            Layer {
                material: MaterialId::Glacier as u8,
                depth_mm: 3000,
            },
        ])
        .unwrap()
    }
    fn uniform(&self, key: PatchKey, r: Region) -> Option<Column> {
        Some(self.column(key, r.x, r.y))
    }
}
#[derive(Debug)]
struct RestOutcome {
    tick: u64,
    earned: f64,
    direct: f64,
    auto: f64,
    bonus: f64,
    completed: u32,
    removed: [u128; 8],
    alien_auto_m3: f64,
}

fn rare_rest(enabled: bool) -> RestOutcome {
    let (values, mut profile) = values_profile(42, false);
    profile.strata.rest_bezahlen = enabled;
    let grid = PlanetGrid::new(1.0, 1.0);
    let target = HexId(0);
    let center = grid.center(target);
    let radius = grid
        .corners(target)
        .iter()
        .map(|d| d.distance(center) * grid.radius())
        .fold(0.0, f64::max)
        * 1.12;
    let rules = ThermalRules::from_profile(&profile).unwrap();
    let ToolEmission::Continuous(rate) =
        thermal::tool_emission(&values, &profile, "grosser_flammenwerfer").unwrap()
    else {
        panic!("continuous burner")
    };
    let mut world = ExcavationWorld::new(profile.abschluss_prozent).unwrap();
    let mut wallet = Ledger::default();
    let mut accounting = VolumeAccounting::default();
    let mut alien_auto = 0.0;
    for tick in 0..(TICK_HZ as u64 * 180) {
        let hit = surface_hit(
            center,
            radius,
            Cause::Player(PlayerId::HOST),
            rate.at_tick(tick),
            None,
        );
        let seq = accounting.last_seq().unwrap_or(0) + 1;
        let mut receipt: Option<VolumeReceipt> = None;
        let report = world
            .apply_checked(&grid, &RareRest, &rules, &[hit], |r| {
                receipt = accounting.book(&mut wallet, seq, &r.deltas, &values, &profile)?;
                Ok(())
            })
            .unwrap();
        if let Some(receipt) = receipt {
            let alien = receipt.materials[MaterialId::Alien.index()];
            alien_auto += alien.auto_m3;
            assert!(
                alien.auto_money <= alien.auto_m3 * profile.strata.rest_basis_erloes_pro_m3 + 1e-9
            );
            if !enabled {
                assert_eq!(receipt.auto_money, 0.0);
            }
        }
        if world.is_complete(target) {
            assert_eq!(
                report
                    .deltas
                    .iter()
                    .filter(|d| d.hex == target && d.completed)
                    .count(),
                1
            );
            let delta = report
                .deltas
                .iter()
                .find(|d| d.hex == target && d.completed)
                .unwrap();
            let initial: u128 = delta.initial_mm_cells.iter().sum();
            let auto: u128 = delta.auto_mm_cells.iter().sum();
            // The threshold is defined for THIS field's mass, not all touched
            // neighbours combined. Integer mm-cells avoid rounded m³ here.
            assert!(
                auto > 0 && auto * 100 <= initial * 2,
                "98% finish gave away {auto}/{initial} mm-cells before they were due"
            );
            let field = world.field(target).unwrap();
            assert_eq!(field.removed_mm_cells, field.initial_mm_cells);
            assert!(world.depth().changed_keys_in_hex(target).next().is_none());
            assert!(
                alien_auto > 0.0,
                "rare seam should have entered automatic remainder"
            );
            let prior = wallet.money.to_bits();
            assert!(
                accounting
                    .book(&mut wallet, seq, &report.deltas, &values, &profile)
                    .unwrap()
                    .is_none()
            );
            assert!(
                accounting
                    .book(&mut wallet, seq + 1, &report.deltas, &values, &profile)
                    .is_err()
            );
            assert_eq!(wallet.money.to_bits(), prior);
            let (direct, auto, bonus) = accounting.income_totals();
            let out = RestOutcome {
                tick,
                earned: wallet.earned,
                direct,
                auto,
                bonus,
                completed: wallet.completed,
                removed: field.removed_mm_cells,
                alien_auto_m3: alien_auto,
            };
            println!(
                "E111 rare-rest enabled={enabled} tick={} sim_s={:.3} earned={:.8} direct={:.8} auto={:.8} bonus={:.8} fields={} alien_auto_m3={:.9} same_seq_noop=true fresh_seq_rejected=true",
                tick,
                (tick + 1) as f64 / TICK_HZ,
                out.earned,
                direct,
                auto,
                bonus,
                out.completed,
                alien_auto
            );
            return out;
        }
    }
    panic!("rare-rest controlled field closure timed out");
}

#[test]
fn auto_rare_rest_capped_disabled_and_never_duplicate_bonus() {
    let paid = rare_rest(true);
    let unpaid = rare_rest(false);
    assert_eq!(paid.tick, unpaid.tick);
    assert_eq!(paid.removed, unpaid.removed);
    assert_eq!(paid.direct.to_bits(), unpaid.direct.to_bits());
    assert_eq!(paid.bonus.to_bits(), unpaid.bonus.to_bits());
    assert_eq!(paid.completed, unpaid.completed);
    assert_eq!(paid.alien_auto_m3.to_bits(), unpaid.alien_auto_m3.to_bits());
    assert!(paid.auto > 0.0 && unpaid.auto == 0.0);
    assert!((paid.earned - unpaid.earned - paid.auto).abs() < 1e-7);
}

#[test]
#[ignore = "E111 full E90 seeds and tiny comparison: --ignored --nocapture"]
fn e90_multiseed_balance_probe() {
    for seed in [42, 43, 44] {
        generated_mix(seed, false);
        let solo = first_buy(seed, false, 1);
        let duo = first_buy(seed, false, 2);
        assert!(solo.seconds <= 60.0 && duo.seconds <= solo.seconds);
        assert!(
            duo.seconds >= solo.seconds * 0.40,
            "pair cadence unexpectedly exploits economy"
        );
        assert!(
            solo.flame_seconds.unwrap() <= 90.0
                && duo.flame_seconds.unwrap() <= solo.flame_seconds.unwrap()
        );
        generated_mix(seed, true);
    }
}
