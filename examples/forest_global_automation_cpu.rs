//! E268 headless ForestSurfaceV1 supply and actual frost receipt harness.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_supply.rs"]
mod global_supply;
#[path = "../src/forest_planet/global_automation.rs"]
mod global_automation;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
fn main() {}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::DVec3;
    use global_automation::*;
    use global_supply::*;
    use std::path::Path;
    use terrain::ForestTerrain;
    use thaw::{FINE_FACE_RESOLUTION, FrostSurface};

    const SOURCE: &str = include_str!("../assets/balancing.toml");

    fn ground(terrain: &ForestTerrain, m: f64) -> DVec3 {
        terrain.ground_position(DVec3::new(m / terrain.radius_m(), 1.0, 0.0)).unwrap()
    }

    #[test]
    fn actual_spherical_supply_shared_budget_rotation_and_storage() {
        let terrain = ForestTerrain::new(42, 2000.0).unwrap();
        let settings = SupplySettings::from_toml(SOURCE).unwrap();
        let mut supply = GlobalSupply::new(settings.clone(), terrain.radius_m()).unwrap();
        let player = ground(&terrain, 0.0);
        let mut purchases = Vec::new();
        // Actual ground anchors; the full native footprint/scene witness is a
        // separate integration gate, not claimed by this CPU fixture.
        supply.reveal_confirmed(GasFieldId(0), player).unwrap();
        let mut buy = |supply: &mut GlobalSupply, seq, kind, metres| {
            let quote = supply.quote(player, ground(&terrain, metres), kind, |p, _, _| {
                terrain.ground_position(p).is_some_and(|g| g.distance(p) < 1e-6)
            }).unwrap();
            supply.confirm_purchase(quote, OrderId { player: 0, seq }, player, |p, _, _| {
                terrain.ground_position(p).is_some_and(|g| g.distance(p) < 1e-6)
            }, |order, euros| {
                purchases.push((order, euros)); // host transaction fixture, not a second wallet
                Ok(())
            }).unwrap()
        };
        let source = buy(&mut supply, 1, BuildKind::Gasanschluss { field: GasFieldId(0) }, 0.0);
        let pipe = buy(&mut supply, 2, BuildKind::Pipeline { from: source }, 10.0);
        let store = buy(&mut supply, 3, BuildKind::Speicher, 20.0);
        let solar = buy(&mut supply, 4, BuildKind::Solarzelle { speicher: store }, 30.0);
        assert_eq!(purchases.len(), 4);
        let demands = [
            ServiceRequest { consumer: ConsumerId::Vehicle(0), ground: player,
                need: ServiceNeed::GasLitres(settings.gas_l_pro_s * 2.0) },
            ServiceRequest { consumer: ConsumerId::Vehicle(1), ground: ground(&terrain, 10.0),
                need: ServiceNeed::GasLitres(settings.gas_l_pro_s * 2.0) },
        ];
        let first = supply.tick(1, 1.0, 1.0, &demands).unwrap();
        assert_eq!(first.grants.len(), 1);
        assert!(first.gas_flow.contains(&source));
        assert!(first.gas_flow.contains(&pipe));
        assert!(first.solar_flow.contains(&solar));
        let (_, first_consumer, first_amount) = supply.consume_grant(first.grants.into_iter().next().unwrap()).unwrap();
        assert_eq!(first_amount, ServiceNeed::GasLitres(settings.gas_l_pro_s));
        let second = supply.tick(2, 1.0, 1.0, &demands).unwrap();
        let (_, second_consumer, second_amount) = supply.consume_grant(second.grants.into_iter().next().unwrap()).unwrap();
        assert_ne!(first_consumer, second_consumer);
        assert_eq!(second_amount, first_amount); // two taps do not mint twice the source flow
        assert!(supply.tick(2, 1.0, 1.0, &demands).is_err());
        let stock = supply.stored_kwh(store).unwrap();
        let energy = supply.tick(3, 1.0, 0.0, &[ServiceRequest {
            consumer: ConsumerId::Vehicle(0), ground: ground(&terrain, 20.0),
            need: ServiceNeed::PowerKwh(stock),
        }]).unwrap();
        let (_, _, ServiceNeed::PowerKwh(actual)) = supply.consume_grant(energy.grants.into_iter().next().unwrap()).unwrap()
        else { panic!("no actual energy grant") };
        assert_eq!(actual, stock);
        assert_eq!(supply.stored_kwh(store), Some(0.0));
    }

    #[test]
    fn real_frost_job_receipt_requires_ground_motion_and_operator_permit() {
        let terrain = ForestTerrain::new(42, 2000.0).unwrap();
        let mut frost = FrostSurface::new(terrain.radius_m(), FINE_FACE_RESOLUTION).unwrap();
        let mut economy = preview_economy::ForestEconomy::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"), false,
        ).unwrap();
        let settings = RobotSettings::from_toml(SOURCE).unwrap();
        let width = settings.profile(RobotKind::Small).breite_m;
        let mut robots = GlobalAutomation::new(settings, &frost).unwrap();
        let a = frost.cell_at(ground(&terrain, 0.0)).unwrap();
        let b = frost.cell_at(ground(&terrain, 1.0)).unwrap();
        let start = terrain.ground_position(frost.cell_direction(a).unwrap()).unwrap();
        let id = robots.buy_robot(
            RobotKind::Small, start, OrderId { player: 0, seq: 1 },
            |_, _| true, |_, _| Ok(()), // isolated accepted-purchase witness
        ).unwrap();
        robots.assign(id, &frost, vec![a,b]).unwrap();
        let movement = |_, _, _, direction, _| terrain.ground_position(direction);
        assert!(robots.advance(1, 1.0, &frost, &[], movement).unwrap().is_empty());
        assert_eq!(robots.robots()[&id].activity, RobotActivity::WaitingSupply);
        let permit = [WorkPermit { robot: id, seconds: 1.0 }];
        assert!(robots.advance(2, 1.0, &frost, &permit, |_,_,_,_,_| None).unwrap().is_empty());
        assert_eq!(robots.robots()[&id].activity, RobotActivity::Blocked);
        let mut offers = robots.advance(3, 1.0, &frost, &permit, movement).unwrap();
        assert_eq!(offers.len(), 1);
        assert!(robots.advance(4, 1.0, &frost, &permit, movement).is_err());
        let offer = offers.pop().unwrap();
        let budget = offer.budget_m2();
        assert_eq!(offer.radius_m(), width * 0.5);
        // Here the real FrostSurface and one existing economy are the
        // canonical receipt owner. The production session must supply its
        // own equivalent atomic handler; automation never credits area.
        let delta = robots.dispatch_once(offer, |work| {
            let delta = frost.apply_budgeted_disc(
                work.center(), work.radius_m(), work.budget_m2(),
            ).map_err(|e| e.to_string())?;
            economy.record_area(delta.newly_thawed_m2);
            Ok(delta)
        }).unwrap();
        assert!(delta.newly_thawed_m2 > 0.0 && delta.newly_thawed_m2 <= budget + 1e-9);
        assert!((economy.area() - frost.thawed_area_m2()).abs() < 1e-8);
        assert_eq!(robots.robots()[&id].last_confirmed_m2, delta.newly_thawed_m2);
        robots.pause(id, true).unwrap();
        assert!(robots.advance(4, 1.0, &frost, &permit, movement).unwrap().is_empty());
        robots.pause(id, false).unwrap();
        robots.cancel(id).unwrap();
        assert!(robots.advance(5, 1.0, &frost, &permit, movement).unwrap().is_empty());
    }
}
