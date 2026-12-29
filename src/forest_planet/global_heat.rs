//! Host-only adaptation of actual spherical woodland terrain, the selected
//! catalog interaction and the single canonical frost/economy authorities.
//! Body-space coordinates are independent of streaming LOD/render origin.
use crate::{
    preview_economy::{ForestEconomy, HeatPulse},
    terrain::ForestTerrain,
    thaw::{BeforeTiles, FrostSurface, ThawDelta},
};
use bevy::math::DVec3;

// Numerical sampling, not game balancing. Same 12 mm step as local terrain
// picking; refinement returns the first sampled outside-to-inside crossing.
const TERRAIN_STEP_M: f64 = 0.012;
const MAX_TERRAIN_SAMPLES: usize = 5000;
const REFINEMENT_STEPS: usize = 16;
const CONTACT_TIE_M: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundContact {
    pub point: DVec3,
    pub direction: DVec3,
    pub distance_m: f64,
}

/// Local-only evidence for a canonical ground contact. The catalog pulse is
/// unchanged; only the trusted standing camera may extend the floor sweep.
/// Private evidence prevents other consumers from supplying an arbitrary reach.
#[derive(Clone, Copy, Debug)]
pub struct GroundReachWitness(ReachProof);

#[derive(Clone, Copy, Debug)]
enum ReachProof {
    Nominal,
    Standing {
        id: &'static str,
        nominal_m: f32,
        eye_height_m: f64,
        origin: DVec3,
        forward: DVec3,
    },
}

impl GroundReachWitness {
    pub(crate) const fn nominal() -> Self {
        Self(ReachProof::Nominal)
    }

    /// Only call after the authoritative first-contact/blocker query. The
    /// derivation accepts no caller-supplied effective distance. It cannot
    /// provide an object contact or be serialized into transport commands.
    pub(crate) fn for_contact(
        selected_id: &str,
        pulse: HeatPulse,
        contact: GroundContact,
        eye_height_m: Option<f64>,
        origin: DVec3,
        forward: DVec3,
    ) -> Option<Self> {
        if contact.distance_m <= f64::from(pulse.reach_m) {
            let nominal = Self::nominal();
            return nominal.validates(pulse, contact).then_some(nominal);
        }
        let id = match selected_id {
            "atem" => "atem",
            "feuerstock" => "feuerstock",
            _ => return None,
        };
        let witness = Self(ReachProof::Standing {
            id,
            nominal_m: pulse.reach_m,
            eye_height_m: eye_height_m?,
            origin,
            forward,
        });
        witness.validates(pulse, contact).then_some(witness)
    }

    /// Recompute the checked effective ground envelope, and ensure the
    /// reported contact lies on the same downward camera ray. The receipt
    /// still carries the original nominal tool budget/reach/cadence.
    pub fn validates(self, pulse: HeatPulse, contact: GroundContact) -> bool {
        let base = f64::from(pulse.reach_m);
        if !base.is_finite()
            || base <= 0.
            || !contact.distance_m.is_finite()
            || contact.distance_m < 0.
            || !contact.point.is_finite()
            || !contact.direction.is_finite()
        {
            return false;
        }
        match self.0 {
            ReachProof::Nominal => contact.distance_m <= base,
            ReachProof::Standing {
                id,
                nominal_m,
                eye_height_m,
                origin,
                forward,
            } => {
                if nominal_m.to_bits() != pulse.reach_m.to_bits()
                    || !matches!(id, "atem" | "feuerstock")
                    || !eye_height_m.is_finite()
                    || eye_height_m < 0.
                    || contact.distance_m <= base
                {
                    return false;
                }
                let (Some(up), Some(ray), Some(radial)) =
                    (unit(origin), unit(forward), unit(contact.point))
                else {
                    return false;
                };
                if -up.dot(ray) <= 0. {
                    return false;
                }
                let reach = standing_ground_reach(id, base, eye_height_m, origin, forward);
                contact.distance_m <= reach
                    && (origin + ray * contact.distance_m - contact.point).length() <= 1e-8
                    && (radial - contact.direction).length() <= 1e-8
            }
        }
    }
}

/// Local server/runtime output, not a guest command or serialized receipt.
#[derive(Debug)]
pub struct GlobalHeatReceipt {
    pub contact: GroundContact,
    pub pulse: HeatPulse,
    pub ground_reach: GroundReachWitness,
    pub delta: ThawDelta,
    pub before: BeforeTiles,
    /// Actual selected immutable catalog index and exact live wallet evidence
    /// captured at the single payout, not reconstructed from a budget or rate.
    pub tool_index: usize,
    pub paid_after_m2: f64,
    pub credited_euros: f64,
}

#[derive(Debug, Default)]
pub struct GlobalHeatTick {
    pub contact: Option<GroundContact>,
    pub receipts: Vec<GlobalHeatReceipt>,
    /// If one pulse is rejected by the canonical frost work cap, retain all
    /// prior successful receipts. The rejected offer cannot be replayed.
    pub rejected: Option<String>,
}

impl GlobalHeatTick {
    pub fn newly_thawed_m2(&self) -> f64 {
        self.receipts.iter().map(|r| r.delta.newly_thawed_m2).sum()
    }
}

fn unit(p: DVec3) -> Option<DVec3> {
    let scale = p.abs().max_element();
    if !p.is_finite() || !(scale > 0.) {
        return None;
    }
    Some((p / scale).normalize())
}

fn clearance(
    terrain: &ForestTerrain,
    frost: &FrostSurface,
    thickness_m: f64,
    p: DVec3,
) -> Option<f64> {
    let r = p.length();
    let ground = terrain.ground_radius_m(p)?;
    let snow = if thickness_m == 0. {
        0.
    } else {
        thickness_m * f64::from(frost.frost_at(p)?) / 255.
    };
    let d = r - (ground + snow);
    d.is_finite().then_some(d)
}

/// Earliest ground contact within the actual configured reach. A trusted
/// scene hit may truncate search; equal-distance solids win. Embedded
/// cameras, invalid rays and unsupported long sweeps fail closed. This is
/// the fixed earth sampler plus the authoritative scalar radial snow offset,
/// not a guessed chunk mesh plane or a selected chart. A radial offset is the
/// conservative envelope of normal extruded snow; the earth remains fixed.
pub fn first_ground_contact(
    terrain: &ForestTerrain,
    frost: &FrostSurface,
    thickness_m: f64,
    origin: DVec3,
    forward: DVec3,
    reach_m: f64,
    scene_blocker_m: Option<f64>,
) -> Option<GroundContact> {
    if terrain.radius_m().to_bits() != frost.radius_m().to_bits()
        || !thickness_m.is_finite()
        || thickness_m < 0.
        || !origin.is_finite()
        || !reach_m.is_finite()
        || reach_m <= 0.
    {
        return None;
    }
    let ray = unit(forward)?;
    let stop = match scene_blocker_m {
        Some(d) if d.is_finite() && d >= 0. => reach_m.min((d - CONTACT_TIE_M).max(0.)),
        Some(_) => return None,
        None => reach_m,
    };
    if stop <= 0.
        || !(origin + ray * stop).is_finite()
        || clearance(terrain, frost, thickness_m, origin)? <= 0.
    {
        return None;
    }
    let samples = (stop / TERRAIN_STEP_M).ceil() as usize;
    if samples == 0 || samples > MAX_TERRAIN_SAMPLES {
        return None;
    }
    let mut lo = 0.;
    for i in 1..=samples {
        let hi = if i == samples {
            stop
        } else {
            i as f64 * TERRAIN_STEP_M
        };
        if clearance(terrain, frost, thickness_m, origin + ray * hi)? > 0. {
            lo = hi;
            continue;
        }
        let mut hi = hi;
        for _ in 0..REFINEMENT_STEPS {
            let mid = (lo + hi) * 0.5;
            if clearance(terrain, frost, thickness_m, origin + ray * mid)? > 0. {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let point = origin + ray * hi;
        return Some(GroundContact {
            point,
            direction: unit(point)?,
            distance_m: hi,
        });
    }
    None
}

/// E278 parity: only close gestures can lean toward the ground from standing.
/// The trusted stance height is capped at standing height; jumping adds no
/// reach. The caller must scan scene occluders through this entire envelope,
/// but no object contact may use the extended distance.
pub fn standing_ground_reach(
    id: &str,
    reach: f64,
    eye_height_m: f64,
    origin: DVec3,
    forward: DVec3,
) -> f64 {
    if !matches!(id, "atem" | "feuerstock")
        || !eye_height_m.is_finite()
        || !reach.is_finite()
        || reach <= 0.
    {
        return reach;
    }
    let (Some(up), Some(ray)) = (unit(origin), unit(forward)) else {
        return reach;
    };
    if -up.dot(ray) <= 0. {
        return reach;
    }
    let rise = (eye_height_m.min(1.68) - 0.43).max(0.);
    (reach + rise).hypot(rise)
}

/// Call only from the host's accepted simulation/input step. Reach, cadence,
/// ownership, sandbox purchasing, footprint and budget all come from its
/// existing ForestEconomy, not an incoming command. A miss still advances
/// the economy's cooldown and releases continuous carry. One authoritative
/// frost mutation and one economy record per accepted pulse; a consumer may
/// partition the witness before invoking this again (after each individual
/// pulse if the scene requires contemporaneous after-state).
pub fn tick_global_heat(
    terrain: &ForestTerrain,
    frost: &mut FrostSurface,
    economy: &mut ForestEconomy,
    thickness_m: f64,
    dt_s: f64,
    holding: bool,
    origin: DVec3,
    forward: DVec3,
    scene_blocker_m: Option<f64>,
) -> Result<GlobalHeatTick, String> {
    tick_global_heat_with_receipt(
        terrain,
        frost,
        economy,
        thickness_m,
        dt_s,
        holding,
        origin,
        forward,
        scene_blocker_m,
        |_, _| {},
    )
}

/// Optional synchronous per-pulse observer sees the exact authoritative
/// after-state and its prior scalar witness, before a later overlapping
/// pulse changes anything. The observer never receives a mutable authority
/// or a guest-generated budget.
pub fn tick_global_heat_with_receipt(
    terrain: &ForestTerrain,
    frost: &mut FrostSurface,
    economy: &mut ForestEconomy,
    thickness_m: f64,
    dt_s: f64,
    holding: bool,
    origin: DVec3,
    forward: DVec3,
    scene_blocker_m: Option<f64>,
    on_receipt: impl FnMut(&FrostSurface, &GlobalHeatReceipt),
) -> Result<GlobalHeatTick, String> {
    tick_global_heat_at_reach(
        terrain,
        frost,
        economy,
        thickness_m,
        dt_s,
        holding,
        origin,
        forward,
        scene_blocker_m,
        None,
        on_receipt,
    )
}

/// Opt-in local E278 parity. The trusted scene query MUST have scanned the
/// entire output of `standing_ground_reach`, not merely the catalog reach.
/// This is ground-only: the caller still rejects distant object contacts.
/// Pulse is unchanged (catalog reach/radius/budget/cooldown stay exact).
pub fn tick_global_heat_with_standing_receipt(
    terrain: &ForestTerrain,
    frost: &mut FrostSurface,
    economy: &mut ForestEconomy,
    thickness_m: f64,
    dt_s: f64,
    holding: bool,
    origin: DVec3,
    forward: DVec3,
    scene_blocker_m: Option<f64>,
    eye_height_m: f64,
    on_receipt: impl FnMut(&FrostSurface, &GlobalHeatReceipt),
) -> Result<GlobalHeatTick, String> {
    if !eye_height_m.is_finite() || eye_height_m < 0. {
        return Err("invalid trusted eye height".into());
    }
    tick_global_heat_at_reach(
        terrain,
        frost,
        economy,
        thickness_m,
        dt_s,
        holding,
        origin,
        forward,
        scene_blocker_m,
        Some(eye_height_m),
        on_receipt,
    )
}

fn tick_global_heat_at_reach(
    terrain: &ForestTerrain,
    frost: &mut FrostSurface,
    economy: &mut ForestEconomy,
    thickness_m: f64,
    dt_s: f64,
    holding: bool,
    origin: DVec3,
    forward: DVec3,
    scene_blocker_m: Option<f64>,
    eye_height_m: Option<f64>,
    mut on_receipt: impl FnMut(&FrostSurface, &GlobalHeatReceipt),
) -> Result<GlobalHeatTick, String> {
    if terrain.radius_m().to_bits() != frost.radius_m().to_bits() {
        return Err("terrain/frost reference radius mismatch".into());
    }
    if !thickness_m.is_finite() || thickness_m < 0. {
        return Err("invalid nominal snow thickness".into());
    }
    // Keep the existing per-substep path allocation-free. Only these two
    // exact catalog IDs have a stance envelope.
    let selected_id = match economy.selected().id.as_str() {
        "atem" => "atem",
        "feuerstock" => "feuerstock",
        _ => "",
    };
    let reach = |base: f64| {
        eye_height_m.map_or(base, |height| {
            standing_ground_reach(selected_id, base, height, origin, forward)
        })
    };
    let selected_reach = reach(f64::from(economy.selected().reach_m));
    let contact = first_ground_contact(
        terrain,
        frost,
        thickness_m,
        origin,
        forward,
        selected_reach,
        scene_blocker_m,
    );
    let offers = economy.tick_heat(dt_s, holding, contact.is_some());
    let mut out = GlobalHeatTick {
        contact,
        ..Default::default()
    };
    if contact.is_none() {
        return Ok(out);
    }
    for (i, pulse) in offers.into_iter().enumerate() {
        let pulse_reach = reach(f64::from(pulse.reach_m));
        // Snow may retreat past reach or reveal another point on an angled ray.
        let current = if i == 0 {
            contact
        } else {
            first_ground_contact(
                terrain,
                frost,
                thickness_m,
                origin,
                forward,
                pulse_reach,
                scene_blocker_m,
            )
        };
        let Some(contact) = current else { continue };
        // Defensive consistency; normally selected reach is identical.
        if contact.distance_m > pulse_reach {
            continue;
        }
        let Some(ground_reach) = GroundReachWitness::for_contact(
            selected_id,
            pulse,
            contact,
            eye_height_m,
            origin,
            forward,
        ) else {
            continue;
        };
        match frost.apply_budgeted_disc_with_before(
            contact.direction,
            f64::from(pulse.radius_m),
            pulse.budget_m2,
        ) {
            Ok((delta, before)) => {
                let before_balance=economy.balance();
                economy.record_area(delta.newly_thawed_m2);
                let receipt = GlobalHeatReceipt {
                    contact,
                    pulse,
                    ground_reach,
                    delta,
                    before,
                    tool_index:economy.selected_index(),
                    paid_after_m2:economy.area(),
                    credited_euros:economy.balance()-before_balance,
                };
                on_receipt(frost, &receipt);
                out.receipts.push(receipt);
            }
            Err(error) => {
                out.rejected = Some(error);
                break;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thaw::FINE_FACE_RESOLUTION;
    use std::path::PathBuf;

    fn economy(sandbox: bool) -> ForestEconomy {
        let assets = std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
        ForestEconomy::load(&assets, sandbox).expect("actual tracked balancing.toml")
    }
    fn setup() -> (ForestTerrain, FrostSurface) {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let frost = FrostSurface::new(terrain.radius_m(), FINE_FACE_RESOLUTION).unwrap();
        (terrain, frost)
    }
    fn radial_origin(t: &ForestTerrain, d: DVec3, height: f64) -> DVec3 {
        t.ground_position(d).unwrap() + d.normalize() * height
    }
    #[test]
    fn actual_spherical_contact_snow_thickness_reach_and_blockers() {
        let (t, mut f) = setup();
        for d in [
            DVec3::X,
            DVec3::Y,
            DVec3::NEG_Y,
            DVec3::new(1., 0., 1.),
            DVec3::new(1., 1., 1.),
        ] {
            let origin = radial_origin(&t, d, 0.6);
            let fresh = first_ground_contact(&t, &f, 0.15, origin, -d, 0.5, None).unwrap();
            assert!((fresh.distance_m - 0.45).abs() < 3e-7);
            assert!(first_ground_contact(&t, &f, 0.15, origin, -d, 0.44, None).is_none());
            assert!(first_ground_contact(&t, &f, 0.15, origin, -d, 0.5, Some(0.45)).is_none());
            assert!(first_ground_contact(&t, &f, 0.15, origin, d, 0.5, None).is_none());
            assert!(
                first_ground_contact(&t, &f, 0.15, radial_origin(&t, d, 0.1), -d, 0.5, None)
                    .is_none()
            );
            f.apply_disc(d, 0.2, 255).unwrap();
            assert!(first_ground_contact(&t, &f, 0.15, origin, -d, 0.5, None).is_none());
            let clear = first_ground_contact(&t, &f, 0.15, origin, -d, 0.7, None).unwrap();
            assert!((clear.distance_m - 0.6).abs() < 3e-7);
            let earth = first_ground_contact(&t, &f, 0., origin, -d, 0.7, None).unwrap();
            assert_eq!(clear, earth);
        }
    }

    #[test]
    fn host_receipts_exact_repeat_overlap_and_unchanged_earth() {
        let (t, mut f) = setup();
        let mut e = economy(false);
        let directions = [
            DVec3::X,
            DVec3::Y,
            DVec3::NEG_Y,
            DVec3::new(1., 0., 1.),
            DVec3::new(1., 1., 1.),
        ];
        let before_earth = directions.map(|d| t.sample(d).unwrap());
        for d in directions {
            let origin = radial_origin(&t, d, 0.35);
            let before = e.area();
            let fresh =
                tick_global_heat(&t, &mut f, &mut e, 0.15, 1., true, origin, -d, None).unwrap();
            assert!(fresh.rejected.is_none());
            assert_eq!(fresh.receipts.len(), 1);
            let r = &fresh.receipts[0];
            assert!((r.pulse.budget_m2 - 0.01).abs() < 1e-12);
            assert!((0.0099..=0.01).contains(&r.delta.newly_thawed_m2));
            assert_eq!(r.before.len(), r.delta.changed_tiles.len());
            assert_eq!(
                e.area().to_bits(),
                (before + r.delta.newly_thawed_m2).to_bits()
            );
            let again =
                tick_global_heat(&t, &mut f, &mut e, 0.15, 1., true, origin, -d, None).unwrap();
            assert_eq!(again.newly_thawed_m2(), 0.);
            assert_eq!(
                e.area().to_bits(),
                (before + r.delta.newly_thawed_m2).to_bits()
            );
        }
        assert_eq!(before_earth, directions.map(|d| t.sample(d).unwrap()));
        assert!((f.thawed_area_m2() - e.area()).abs() < 1e-10);
        let old = f.snapshot();
        let area = e.area();
        let origin = radial_origin(&t, DVec3::Z, 0.35);
        for (dir, blocker) in [(DVec3::Z, None), (-DVec3::Z, Some(0.1)), (DVec3::NAN, None)] {
            let miss =
                tick_global_heat(&t, &mut f, &mut e, 0.15, 1., true, origin, dir, blocker).unwrap();
            assert!(miss.receipts.is_empty());
        }
        assert_eq!(f.snapshot(), old);
        assert_eq!(e.area(), area);
        assert!(
            tick_global_heat(
                &t,
                &mut f,
                &mut e,
                f64::NAN,
                1.,
                true,
                origin,
                -DVec3::Z,
                None
            )
            .is_err()
        );
        assert_eq!(f.snapshot(), old);
    }

    #[test]
    fn actual_catalog_cadence_observer_and_sandbox_no_extra_budget() {
        let (t, mut a) = setup();
        let (_, mut b) = setup();
        let mut first = economy(true);
        let mut second = economy(true);
        assert!(first.purchase(8).unwrap());
        assert!(second.purchase(8).unwrap());
        assert!(first.select(8));
        assert!(second.select(8));
        let d = DVec3::new(1., 1., 1.);
        let origin = radial_origin(&t, d, 0.35);
        let mut expected = a.clone();
        let mut observed = 0;
        let single = tick_global_heat_with_receipt(
            &t,
            &mut a,
            &mut first,
            0.15,
            0.2,
            true,
            origin,
            -d,
            None,
            |after, r| {
                // Verify every changed cell against the actual state before this
                // pulse. Replay only to a proof replica, never the active authority.
                for tile in &r.delta.changed_tiles {
                    let edge = after.tile_edge();
                    let c = crate::thaw::FrostCell {
                        face: tile.key.face,
                        x: tile.key.x * edge,
                        y: tile.key.y * edge,
                    };
                    assert_eq!(r.before.frost_cell(c), expected.frost_cell(c));
                }
                expected.merge_delta(&r.delta).unwrap();
                assert_eq!(expected.snapshot(), after.snapshot());
                observed += 1;
            },
        )
        .unwrap();
        assert_eq!(observed, single.receipts.len());
        assert!(observed > 1);
        for _ in 0..4 {
            tick_global_heat(&t, &mut b, &mut second, 0.15, 0.05, true, origin, -d, None).unwrap();
        }
        assert_eq!(a.snapshot(), b.snapshot());
        assert_eq!(first.area().to_bits(), second.area().to_bits());
        assert!(first.area() > 0.);
        for r in single.receipts {
            assert!(r.delta.newly_thawed_m2 <= r.pulse.budget_m2);
        }
    }
}
