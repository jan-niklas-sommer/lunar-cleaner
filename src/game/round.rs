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
pub(crate) fn demo_requested() -> bool {
    std::env::args().any(|arg| arg == "--demo")
        || std::env::var("EISPLANET_DEMO").is_ok_and(|v| v == "1")
}

#[derive(Resource, Default)]
struct DemoDone {
    finished: bool,
    previous_m2: Option<f64>,
}

fn setup_round(
    grid: Res<PlanetGrid>,
    role: Res<Role>,
    base: Option<Res<super::home_base::HomeBase>>,
    mut players: ResMut<Players>,
    mut done: ResMut<DemoDone>,
) {
    // Der Gast bekommt den Spielerstand mit dem Snapshot.
    if *role != Role::Guest {
        let spawn = if !demo_requested() {
            base.as_ref()
                .map(|b| b.spawn(&grid, &players, PlayerId::HOST))
                .unwrap_or_else(|| spawn_pose(&grid, PlayerId::HOST))
        } else {
            spawn_pose(&grid, PlayerId::HOST)
        };
        players.join(PlayerId::HOST, spawn);
    }
    *done = DemoDone::default();
}

/// Tatsächliches Atemziel beim unveränderten Startblick der Entwicklungsrunde.
/// Dieses Stück bleibt bis zum ersten manuellen Atemzug ausdrücklich vereist.
fn demo_aim(grid: &PlanetGrid, values: &Balancing) -> DVec3 {
    let pose = spawn_pose(grid, PlayerId::HOST);
    let sample = crate::session::PlayerState {
        id: PlayerId::HOST,
        connected: true,
        pose,
        tool: "atem".into(),
        using_tool: true,
        aim_from: pose.pos.normalize() * (grid.radius() + values.bewegung.augenhoehe_m),
        aim: pose.look,
        vehicle: None,
        motion: MotionState::default(),
    };
    crate::tools::use_tool::ground_target(&sample, values, grid.radius())
        .map_or(pose.pos.normalize(), |target| target.point)
}

/// Plant höchstens wenige große, möglichst nicht überlappende Scheiben pro
/// Tick. Erst im kleinen Rest werden feinere Stellen gesucht. Der Blick am
/// Start bleibt ausgespart, und die Feldkanten begrenzen alle Scheiben.
fn demo_hits(grid: &PlanetGrid, ice: &IceWorld, values: &Balancing) -> Vec<SurfaceHit> {
    use crate::planet::patch::{CELL_M, CELLS_PER_M2};
    let hex = grid.hex_at(spawn_pose(grid, PlayerId::HOST).pos);
    let Some(breath) = values.werkzeuge.get("atem") else {
        return Vec::new();
    };
    let pulse_m2 = crate::tools::breath::pulse_area_m2(breath);
    let pulse_radius =
        crate::tools::breath::pulse_radius_m(breath) + CELL_M * std::f64::consts::FRAC_1_SQRT_2;
    let reserve_m = pulse_radius + 2.0 * CELL_M;
    let reserve = demo_aim(grid, values);
    let goal = grid.area_m2(hex) * values.welt.abschluss_prozent / 100.0 - pulse_m2 * 0.5;
    let mut missing = goal - ice.thawed_m2(hex);
    if ice.is_complete(hex) || missing < 1.0 / CELLS_PER_M2 {
        return Vec::new();
    }
    let center = grid.center(hex);
    let edges: Vec<_> = grid
        .neighbors(hex)
        .iter()
        .map(|&n| (center - grid.center(n)).normalize())
        .collect();
    // Abstand zur nächsten Grosskreiskante bzw. zum reservierten Atemfleck.
    let clearance = |p: DVec3| {
        let edge = edges
            .iter()
            .map(|n| p.dot(*n).clamp(0.0, 1.0).asin() * grid.radius())
            .fold(f64::INFINITY, f64::min);
        let spot = p.angle_between(reserve) * grid.radius() - reserve_m;
        // Der projizierte Scheibenradius ist minimal kleiner als der Bogenradius.
        0.98 * edge.min(spot)
    };
    let hit = |p: DVec3, radius_m: f64, area_m2: f64| SurfaceHit {
        cause: Cause::Dev,
        shape: HitShape::Disc {
            center: p,
            radius_m,
        },
        thermal: None,
        max_area_m2: Some(area_m2),
    };
    if ice.thawed_m2(hex) == 0.0 {
        let radius = clearance(center);
        if radius > CELL_M {
            return vec![hit(
                center,
                radius,
                (std::f64::consts::PI * radius * radius).min(missing),
            )];
        }
    }

    const BATCH: usize = 24;
    let mut result = Vec::new();
    for spacing in [8.0, 2.0, 0.4] {
        let min_radius = if spacing >= 2.0 {
            (spacing * 0.15_f64).min((missing / std::f64::consts::PI).sqrt())
        } else {
            CELL_M * 0.4
        };
        let mut candidates: Vec<_> = ice
            .remaining_ice(grid, hex, spacing)
            .into_iter()
            .map(|point| (point, clearance(point).min(spacing * 2.0)))
            .filter(|(_, r)| *r >= min_radius)
            .collect();
        candidates.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
        let mut chosen: Vec<(DVec3, f64)> = Vec::new();
        for (point, radius) in candidates {
            // Überlappungen innerhalb eines Ticks vermeiden; Rest wird im
            // Folgetick mit dem tatsächlich freigelegten Budget geplant.
            if chosen
                .iter()
                .any(|&(p, r)| p.angle_between(point) * grid.radius() < r + radius)
            {
                continue;
            }
            let area = (std::f64::consts::PI * radius * radius)
                .max(1.0 / CELLS_PER_M2)
                .min(missing);
            result.push(hit(point, radius, area));
            chosen.push((point, radius));
            missing -= area;
            if missing < 1.0 / CELLS_PER_M2 || result.len() >= BATCH {
                return result;
            }
        }
        // Solange brauchbare große Kreise übrig sind, nicht feinere suchen.
        if !result.is_empty() {
            break;
        }
    }
    result
}

/// Entwicklungsoption: Startfeld bis knapp vor den Abschluss vorbereiten.
/// Spielsysteme und Netzcode verarbeiten weiterhin identische echte Treffer.
fn demo_field(
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    values: Res<Balancing>,
    mut done: ResMut<DemoDone>,
    mut hits: ResMut<TickHits>,
) {
    if done.finished {
        return;
    }
    let hex = grid.hex_at(spawn_pose(&grid, PlayerId::HOST).pos);
    let before = ice.thawed_m2(hex);
    if done.previous_m2.is_some_and(|old| before <= old) {
        warn!("Demo-Vorbereitung stagniert; Startfeld bleibt spielbar");
        done.finished = true;
        return;
    }
    done.previous_m2 = Some(before);
    let planned = demo_hits(&grid, &ice, &values);
    if planned.is_empty() {
        done.finished = true;
    }
    hits.0.extend(planned);
}

pub struct RoundPlugin;

impl Plugin for RoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DemoDone>()
            .add_systems(RoundSetup, setup_round.after(super::home_base::setup_base));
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
    #[test]
    fn demo_bleibt_mit_standardwerten_einen_atemzug_vor_abschluss() {
        use crate::planet::patch::CELL_M;
        let values = Balancing::try_load().unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        let home = grid.hex_at(spawn_pose(&grid, PlayerId::HOST).pos);
        let goal = grid.area_m2(home) * values.welt.abschluss_prozent / 100.0;
        let target = demo_aim(&grid, &values);
        let breath = values.werkzeuge.get("atem").unwrap();
        let budget = crate::tools::breath::pulse_area_m2(breath);
        let start = std::time::Instant::now();
        let mut rounds = 0;
        for _ in 0..180 {
            let hits = demo_hits(&grid, &ice, &values);
            if hits.is_empty() {
                break;
            }
            assert!(hits.len() <= 24);
            let before = ice.thawed_m2(home);
            ice.apply(&grid, &hits);
            rounds += 1;
            assert!(ice.thawed_m2(home) > before, "Demo-Fortschritt stagniert");
            assert!(
                !ice.is_complete(home),
                "Demo darf das Feld nicht abschliessen"
            );
        }
        let missing = goal - ice.thawed_m2(home);
        assert!(
            missing > 0.0 && missing <= budget,
            "{rounds} Ticks, Abstand {missing} m²"
        );
        assert!(
            ice.is_ice(&grid, target),
            "Der erste anvisierte Atemfleck muss vereist bleiben"
        );
        assert!(
            (ice.total_thawed_m2() - ice.thawed_m2(home)).abs() < 1e-8,
            "Demo soll nur Startfeld vorbereiten"
        );
        let delta = ice.apply(
            &grid,
            &[SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: target,
                    radius_m: crate::tools::breath::pulse_radius_m(breath)
                        + CELL_M * std::f64::consts::FRAC_1_SQRT_2,
                },
                thermal: None,
                max_area_m2: Some(budget),
            }],
        );
        assert!(ice.is_complete(home), "Der erste Atemzug muss abschliessen");
        assert_eq!(delta.iter().filter(|d| d.completed).count(), 1);
        println!(
            "Demofeld mit Standardradius in {rounds} Vorbereitungsticks / {:?}, erster Atemzug schließt ab",
            start.elapsed()
        );
    }
}

#[cfg(test)]
#[path = "koop_test.rs"]
mod koop_test;
