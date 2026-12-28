//! E247 CPU witness: real tracked balancing -> tool cadence/reach -> fine frost
//! authority -> receipt-only economy. This is not a native render/performance
//! acceptance, a network replay proof, or a new source of gameplay constants.
//! cargo test --locked --example forest_tool_budget_cpu -- --nocapture
//! cargo run --locked --example forest_tool_budget_cpu
#[path = "../src/forest_planet/preview_economy.rs"]
mod economy;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
use bevy::math::DVec3;
use economy::{ForestEconomy, HeatPulse};
use serde::Deserialize;
use std::{collections::BTreeMap, f64::consts::PI, path::PathBuf, time::Instant};
use thaw::{FINE_FACE_RESOLUTION, FrostSurface};

#[derive(Deserialize)]
struct TrackedBalance {
    welt: WorldBalance,
    wirtschaft: MoneyBalance,
    werkzeuge: BTreeMap<String, ToolBalance>,
}
#[derive(Deserialize)]
struct WorldBalance {
    radius_m: f64,
}
#[derive(Deserialize)]
struct MoneyBalance {
    startgeld: f64,
    geld_pro_m2: f64,
}
#[derive(Deserialize)]
struct ToolBalance {
    preis: f64,
    reichweite_m: f64,
    m2_pro_s: Option<f64>,
    breite_m: Option<f64>,
    intervall_s: Option<f64>,
}
fn asset_root() -> PathBuf {
    std::env::var_os("FOREST_ASSET_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"))
}
fn tracked() -> TrackedBalance {
    let source = std::fs::read_to_string(asset_root().join("balancing.toml"))
        .expect("tracked balancing.toml; set FOREST_ASSET_ROOT for staged assets");
    toml::from_str(&source).expect("valid tracked balance")
}
fn economy(sandbox: bool) -> ForestEconomy {
    ForestEconomy::load(&asset_root(), sandbox).expect("real tracked tool catalog")
}
fn new_surface(cfg: &TrackedBalance) -> FrostSurface {
    FrostSurface::new(cfg.welt.radius_m, FINE_FACE_RESOLUTION).expect("fine canonical frost")
}
fn near(a: f64, b: f64, e: f64) {
    assert!((a - b).abs() <= e, "{a} != {b} (tolerance {e})");
}
fn choose(e: &mut ForestEconomy, index: usize) {
    e.purchase(index).unwrap();
    assert!(e.select(index));
}
fn offers(e: &mut ForestEconomy, steps: &[f64], distance: f32) -> Vec<HeatPulse> {
    let in_reach = distance <= e.selected().reach_m;
    steps
        .iter()
        .flat_map(|&dt| e.tick_heat(dt, true, in_reach))
        .collect()
}
fn receipt(
    s: &mut FrostSurface,
    e: &mut ForestEconomy,
    p: HeatPulse,
    dir: DVec3,
) -> (f64, usize, u64) {
    // The preview adapter's explicit reach gate already validated contact;
    // the canonical frost field alone determines what is actually newly free.
    let d = s
        .apply_budgeted_disc(dir, p.radius_m as f64, p.budget_m2)
        .unwrap();
    assert!(d.newly_thawed_m2 >= 0.0 && d.newly_thawed_m2 <= p.budget_m2);
    let count = d.changed_cells;
    let len = postcard::to_stdvec(&d).unwrap().len();
    e.record_area(d.newly_thawed_m2);
    (d.newly_thawed_m2, len, count)
}
fn fresh_hit_minimum(p: HeatPulse, received: f64) {
    assert!(
        received >= p.budget_m2 * 0.99,
        "fresh pulse spent {received} < 99% of {}",
        p.budget_m2
    );
}
fn move_on_surface(center: DVec3, offset: f64, radius: f64) -> DVec3 {
    let center = center.normalize();
    let tangent = if center.cross(DVec3::Z).length_squared() > 0.01 {
        center.cross(DVec3::Z).normalize()
    } else {
        center.cross(DVec3::X).normalize()
    };
    center * (offset / radius).cos() + tangent * (offset / radius).sin()
}

/// Real first ten direct thermal entries. Cadence partition and reach are
/// verified for every entry; two fresh canonical receipts exercise pole/face
/// and cube seam positions. Report actual bounded local costs, not FPS.
fn catalog_witness() {
    let cfg = tracked();
    let first = economy(false);
    assert_eq!(first.tools()[0].id, "atem");
    near(first.tools()[0].area_per_s, 0.01, 1e-12); // E247 acceptance reference, not a balance source.
    assert_eq!(first.tools().iter().filter(|t| t.supported).count(), 10);
    for i in 0..10 {
        let mut a = economy(true);
        let mut b = economy(true);
        choose(&mut a, i);
        choose(&mut b, i);
        let tool = a.selected().clone();
        let raw = cfg.werkzeuge.get(&tool.id).unwrap();
        let actual_rate = raw.m2_pro_s.unwrap();
        near(tool.price, raw.preis, 1e-10);
        near(tool.area_per_s, actual_rate, 1e-10);
        near(tool.reach_m as f64, raw.reichweite_m as f32 as f64, 1e-10);
        let interval = raw.intervall_s.unwrap_or(tool.pulse_s as f64);
        let count = (1.0 / interval - 1e-6).ceil() as usize;
        let out_a = offers(&mut a, &[0.01; 100], tool.reach_m);
        let out_b = offers(&mut b, &[0.11, 0.24, 0.31, 0.34], tool.reach_m);
        assert_eq!(out_a, out_b, "partition changed offers for {}", tool.id);
        assert_eq!(out_a.len(), count);
        let pulse = out_a[0];
        // Continuous offers use the adapter's fixed numerical 0.05s step;
        // the exposed pulse_s is f32, therefore compare within f32 rounding.
        near(pulse.budget_m2, actual_rate * interval, 2e-6);
        assert!(out_a.iter().all(|p| *p == pulse));
        near(out_a.iter().map(|p| p.budget_m2).sum(), actual_rate, 2e-5);
        let expected = (pulse.budget_m2 / PI).sqrt() as f32;
        let radius = raw
            .breite_m
            .map(|w| (w as f32 * 0.5).max(expected))
            .unwrap_or(expected);
        near(pulse.radius_m as f64, radius as f64, 1e-10);
        near(pulse.reach_m as f64, raw.reichweite_m as f32 as f64, 1e-10);

        // All thermal tools can be selected in explicitly free sandbox.
        let mut reach_gate = economy(true);
        choose(&mut reach_gate, i);
        assert!(offers(&mut reach_gate, &[1.0], tool.reach_m + 0.001).is_empty());
        assert!(reach_gate.area() == 0.0);
        // A missed aim does not bank heat and a subsequent legitimate hit
        // uses the ordinary configured cadence, not a queued burst.
        let later = offers(&mut reach_gate, &[1.0], tool.reach_m);
        assert_eq!(later, out_a);
        let mut s = new_surface(&cfg);
        let mut actual = 0.;
        let mut changed = 0;
        let mut delta_bytes = 0;
        let started = Instant::now();
        for center in [DVec3::Y, DVec3::ONE.normalize()] {
            let (new, bytes, cells) = receipt(&mut s, &mut a, pulse, center);
            fresh_hit_minimum(pulse, new);
            actual += new;
            changed += cells;
            delta_bytes += bytes;
        }
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.;
        near(s.thawed_area_m2(), actual, 1e-8);
        near(a.area(), actual, 1e-8);
        // Sandbox purchases cost nothing; receipts are still the only income.
        near(
            a.balance(),
            cfg.wirtschaft.startgeld + actual * cfg.wirtschaft.geld_pro_m2,
            1e-7,
        );
        println!(
            "FOREST_TOOL id={} offers/s={} budget_m2={:.8} reach_m={:.3} radius_m={:.5} 2_fresh_area_m2={actual:.8} fresh_fill={:.4}% changed_cells={changed} sparse_tiles={} scalar_bytes={} delta_bytes={delta_bytes} cpu_ms_two_fresh={elapsed_ms:.3}",
            tool.id,
            count,
            pulse.budget_m2,
            pulse.reach_m,
            pulse.radius_m,
            100. * actual / (2. * pulse.budget_m2),
            s.stored_tiles(),
            s.allocated_frost_bytes()
        );
        // Explicitly unsupported catalog projectiles must not masquerade as
        // thermal purchases or produce offers for this isolated demo.
        if i == 9 {
            for j in 10..a.tools().len() {
                assert!(!a.tools()[j].supported);
                assert!(a.purchase(j).is_err());
                assert!(!a.select(j));
            }
        }
    }
}

fn overlap_and_first_purchase() {
    let cfg = tracked();
    let mut e = economy(false);
    let mut s = new_surface(&cfg);
    let initial_balance = cfg.wirtschaft.startgeld - e.tools()[0].price;
    near(e.balance(), initial_balance, 1e-10);
    let target = e.tools()[1].price;
    near(target, 0.30, 1e-10); // tracked acceptance price
    assert!(e.purchase(1).is_err());
    let beat = e.selected().pulse_s as f64;
    let pulse = e.tick_heat(beat, true, true)[0];
    near(pulse.budget_m2, 0.01, 1e-12);
    let base = DVec3::new(1., 1., 0.65).normalize();
    let (a, _, _) = receipt(&mut s, &mut e, pulse, base);
    fresh_hit_minimum(pulse, a);
    let bank = e.balance();
    let repeat = e.tick_heat(beat, true, true)[0];
    let (r, _, _) = receipt(&mut s, &mut e, repeat, base);
    assert_eq!(r, 0.);
    near(e.balance(), bank, 1e-12);
    // Move by about one-third of the actual breath diameter; natural overlap.
    let q = move_on_surface(base, pulse.radius_m as f64 * 0.72, cfg.welt.radius_m);
    let overlap = e.tick_heat(beat, true, true)[0];
    let (b, _, _) = receipt(&mut s, &mut e, overlap, q);
    assert!(b > 0.0 && b < a);
    near(s.thawed_area_m2(), a + b, 1e-9);
    near(e.area(), a + b, 1e-9);
    near(
        e.balance(),
        initial_balance + (a + b) * cfg.wirtschaft.geld_pro_m2,
        1e-9,
    );
    let mut pulses = 3;
    let fresh_spacing = 2.2 * pulse.radius_m as f64;
    let mut last_balance = e.balance();
    let max_steps = ((target - initial_balance) / (pulse.budget_m2 * cfg.wirtschaft.geld_pro_m2))
        .ceil() as usize
        + 12;
    // No synthetic record_area credits: every price cent comes from moving
    // to actual untouched frost and the returned canonical area receipt.
    while e.balance() < target {
        assert!(e.purchase(1).is_err());
        assert!(
            pulses < max_steps,
            "first upgrade not reached with actual receipts"
        );
        let hit = e.tick_heat(beat, true, true)[0];
        let center = move_on_surface(base, fresh_spacing * pulses as f64, cfg.welt.radius_m);
        last_balance = e.balance();
        let (new, _, _) = receipt(&mut s, &mut e, hit, center);
        fresh_hit_minimum(hit, new);
        pulses += 1;
    }
    let ready = e.balance();
    assert!(last_balance < target && ready >= target);
    near(e.area(), s.thawed_area_m2(), 1e-8);
    println!(
        "FOREST_FIRST_UPGRADE pulses={pulses} elapsed_s={:.3} breath_repeat=0 overlap_new_m2={b:.8} actual_total_m2={:.8} balance_before_last={last_balance:.8} balance_before_buy={ready:.8} price={target:.2}",
        pulses as f64 * beat,
        e.area()
    );
    assert_eq!(e.purchase(1), Ok(true));
    near(e.balance(), ready - target, 1e-9);
    let after = e.balance();
    assert_eq!(e.purchase(1), Ok(false));
    near(e.balance(), after, 1e-12);
    assert!(e.select(1));
    assert_eq!(e.selected().id, "feuerstock");
    // A diameter-constrained tool has more available cap area than one pulse
    // budget. The second actual pulse at the same target may still earn new
    // credit, but repeating after the cap is exhausted pays exactly zero.
    let mut partial = economy(true);
    choose(&mut partial, 1);
    let mut small = new_surface(&cfg);
    let step = partial.selected().pulse_s as f64;
    let decision = partial.tick_heat(step, true, true)[0];
    let theta = decision.radius_m as f64 / cfg.welt.radius_m;
    let cap = 4.0 * PI * cfg.welt.radius_m.powi(2) * (theta * 0.5).sin().powi(2);
    assert!(cap > decision.budget_m2);
    let (a, _, _) = receipt(&mut small, &mut partial, decision, base);
    fresh_hit_minimum(decision, a);
    let mut count = 1;
    loop {
        let next = partial.tick_heat(step, true, true)[0];
        let before = partial.balance();
        let (new, _, _) = receipt(&mut small, &mut partial, next, base);
        count += 1;
        assert!(count <= (cap / decision.budget_m2).ceil() as usize + 3);
        if new == 0.0 {
            near(partial.balance(), before, 1e-12);
            break;
        }
        assert!(new <= decision.budget_m2);
    }
    near(partial.area(), small.thawed_area_m2(), 1e-9);
    assert!(partial.area() <= cap && partial.area() >= cap * 0.99);
    println!(
        "FOREST_LIMITED_CAP id={} exhausted_pulses={count} area_m2={:.8} duplicate_area=0",
        partial.selected().id,
        partial.area()
    );
}

fn partition_frost_witness() {
    let cfg = tracked();
    // Two frame partitions must produce identical canonical receipts and
    // snapshots when the same scheduled pulse target sequence is applied.
    for i in [0, 1, 2] {
        let mut a = economy(true);
        let mut b = economy(true);
        choose(&mut a, i);
        choose(&mut b, i);
        let reach = a.selected().reach_m;
        let aa = offers(&mut a, &[0.01; 100], reach);
        let bb = offers(&mut b, &[0.21, 0.29, 0.5], reach);
        assert_eq!(aa, bb);
        let mut sa = new_surface(&cfg);
        let mut sb = new_surface(&cfg);
        for (index, (pa, pb)) in aa.into_iter().zip(bb).enumerate() {
            // Fixed pulse-index sequence, not a render frame timestamp.
            let offset = pa.radius_m as f64 * 0.65 * index as f64;
            let center = move_on_surface(DVec3::new(1.0, 1.0, 0.0), offset, cfg.welt.radius_m);
            let (da, _, _) = receipt(&mut sa, &mut a, pa, center);
            let (db, _, _) = receipt(&mut sb, &mut b, pb, center);
            assert_eq!(da.to_bits(), db.to_bits());
        }
        assert_eq!(sa.snapshot(), sb.snapshot());
        assert_eq!(a.area().to_bits(), b.area().to_bits());
        near(a.balance(), b.balance(), 1e-12);
        println!(
            "FOREST_TOOL_PARTITION id={} identical_snapshot=true area_m2={:.8}",
            a.selected().id,
            a.area()
        );
    }
}
fn main() {
    catalog_witness();
    overlap_and_first_purchase();
    partition_frost_witness();
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_tracked_catalog_first_ten() {
        catalog_witness();
    }
    #[test]
    fn actual_first_purchase_and_no_repeat_reward() {
        overlap_and_first_purchase();
    }
    #[test]
    fn actual_frame_partition_reproduces_canonical_state() {
        partition_frost_witness();
    }
}
