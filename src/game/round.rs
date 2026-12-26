//! Start einer Runde: Startplätze, Spieler und Entwicklungsoptionen.

use crate::{
    balancing::Balancing,
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{Players, Role, RoundSetup, SimSet, TickHits, types::*},
};
use bevy::{math::DVec3, prelude::*};

/// Abstand der Startplätze zur Grenze zwischen den beiden Startfeldern.
const START_TO_EDGE_M: f64 = 4.0;
const START_GAP_M: f64 = 3.0;

/// Startplatz nahe der Grenze zweier regulärer Sechsecke, Blick zur Grenze und
/// auf das Eis vor den Füßen. Der Gast steht ein paar Meter daneben.
pub fn spawn_pose(grid: &PlanetGrid, player: PlayerId) -> PlayerPose {
    let home = grid
        .ids()
        .find(|&id| grid.neighbors(id).len() == 6)
        .unwrap_or_default();
    let corners = grid.corners(home);
    let (a, b) = (corners[0], corners[1]);
    let edge = (a + b).normalize();
    let along = (b - a).normalize();
    let center = grid.center(home);
    let inward = (center - edge * center.dot(edge)).normalize();
    let side = START_GAP_M * f64::from(player.0);
    let up = (edge + (inward * START_TO_EDGE_M + along * side) / grid.radius()).normalize();
    let ahead = (-inward + up * inward.dot(up)).normalize();
    PlayerPose {
        pos: up * grid.radius(),
        look: (ahead - up * 5.0).normalize(),
    }
}

/// `--demo` bzw. `EISPLANET_DEMO=1`: das Startfeld ist fast fertig, damit sich
/// ein Abschluss schnell vorführen lässt. Reguläre Startwerte bleiben unberührt.
fn demo_requested() -> bool {
    std::env::args().any(|arg| arg == "--demo")
        || std::env::var("EISPLANET_DEMO").is_ok_and(|v| v == "1")
}

#[derive(Resource, Default)]
struct DemoDone(bool);

fn setup_round(
    grid: Res<PlanetGrid>,
    role: Res<Role>,
    mut players: ResMut<Players>,
    mut done: ResMut<DemoDone>,
) {
    // Der Gast bekommt den Spielerstand mit dem Snapshot.
    if *role != Role::Guest {
        players.join(PlayerId::HOST, spawn_pose(&grid, PlayerId::HOST));
    }
    done.0 = false;
}

/// Taut das Startfeld in wenigen Ticks bis knapp unter die Abschlussmarke auf:
/// erst den Innenkreis, dann Reste, deren Kreise ganz im Feld liegen.
fn demo_field(
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    values: Res<Balancing>,
    mut done: ResMut<DemoDone>,
    mut hits: ResMut<TickHits>,
) {
    const MARGIN: f64 = 0.0002;
    const DAB_M: f64 = 0.3;
    if done.0 {
        return;
    }
    let hex = grid.hex_at(spawn_pose(&grid, PlayerId::HOST).pos);
    let goal = grid.area_m2(hex) * (values.welt.abschluss_prozent / 100.0 - MARGIN);
    let mut missing = goal - ice.thawed_m2(hex);
    if ice.is_complete(hex) || missing < 0.5 {
        done.0 = true;
        return;
    }
    let mut hit = |center: DVec3, radius_m: f64| {
        let area = std::f64::consts::PI * radius_m * radius_m;
        hits.0.push(SurfaceHit {
            cause: Cause::Dev,
            shape: HitShape::Disc { center, radius_m },
            max_area_m2: Some(area.min(missing)),
        });
        missing -= area;
        missing > 0.0
    };
    if ice.thawed_m2(hex) < 0.5 * goal {
        let center = grid.center(hex);
        let edge = grid
            .neighbors(hex)
            .iter()
            .map(|&n| center.angle_between(grid.center(n)) * 0.5 * grid.radius())
            .fold(f64::INFINITY, f64::min);
        hit(center, edge * 0.99);
        return;
    }
    let (x, y) = grid.basis(hex);
    let reach = DAB_M * 1.1 / grid.radius();
    let mut any = false;
    for spot in ice.remaining_ice(&grid, hex, DAB_M) {
        let inside = (0..6).all(|i| {
            let (sin, cos) = (f64::from(i) * std::f64::consts::FRAC_PI_3).sin_cos();
            grid.hex_at_from(hex, spot + (x * cos + y * sin) * reach) == hex
        });
        if inside {
            any = true;
            if !hit(spot, DAB_M) {
                break;
            }
        }
    }
    done.0 = !any;
}

pub struct RoundPlugin;

impl Plugin for RoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DemoDone>()
            .add_systems(RoundSetup, setup_round);
        if demo_requested() {
            app.add_systems(FixedUpdate, demo_field.in_set(SimSet::Tools));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startplaetze_liegen_nahe_der_grenze_im_selben_feld() {
        let grid = PlanetGrid::new(1_000.0, 20_000.0);
        let host = spawn_pose(&grid, PlayerId::HOST);
        let guest = spawn_pose(&grid, PlayerId::GUEST);
        assert_eq!(grid.hex_at(host.pos), grid.hex_at(guest.pos));
        assert!((host.pos.distance(guest.pos) - START_GAP_M).abs() < 0.1);
        let ahead = host.pos
            + (host.look - host.pos.normalize() * host.look.dot(host.pos.normalize())).normalize()
                * 8.0;
        assert_ne!(grid.hex_at(host.pos), grid.hex_at(ahead));
        assert!(host.look.dot(host.pos) < 0.0);
    }
}

#[cfg(test)]
#[path = "koop_test.rs"]
mod koop_test;
