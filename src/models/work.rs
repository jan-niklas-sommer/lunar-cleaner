//! E45: vehicle art follows the host state; no effect produces thaw or reward.
use crate::{
    balancing::Balancing,
    models::{
        registry::ModelSlot,
        transport::{VehicleArtSet, VehicleModel, animate_cabin, vehicle_id},
    },
    planet::grid::PlanetGrid,
    session::GameState,
    vehicles::{
        fleet::{Fleet, Vehicle, VehicleKind},
        gearbox::RoadGearboxes,
    },
};
use bevy::prelude::*;

/// Radius of the *visual* E226 tire, not a change to the driving simulation.
pub(crate) const UNIMOG_VISUAL_WHEEL_RADIUS_M: f32 = 0.70;

pub fn slot(vehicle: &Vehicle) -> impl Bundle {
    let (key, path, mid, far, mid_distance, far_distance) = match vehicle.kind {
        VehicleKind::Unimog => (
            "unimog",
            "models/e226/unimog_lod0.glb",
            "models/e226/unimog_lod1.glb",
            "models/e226/unimog_lod2.glb",
            42.0,
            132.0,
        ),
        VehicleKind::Hovercraft => (
            "hovercraft",
            "models/e226/hovercraft_lod0.glb",
            "models/e226/hovercraft_lod1.glb",
            "models/e226/hovercraft_lod2.glb",
            65.0,
            195.0,
        ),
        VehicleKind::Raumschiff => (
            "raumschiff",
            "models/e226/raumschiff_lod0.glb",
            "models/e226/raumschiff_lod1.glb",
            "models/e226/raumschiff_lod2.glb",
            135.0,
            405.0,
        ),
        _ => unreachable!("work model must be a work vehicle"),
    };
    (
        ModelSlot::new(key, path)
            .with_lod(mid, mid_distance)
            .with_lod(far, far_distance),
        VehicleModel(vehicle.id),
        Transform::default(),
        Visibility::default(),
    )
}

/// Driver/helper slot, measured pelvis above the vehicle reference point. Both roles share one seat.
pub fn seat_anchor(kind: VehicleKind) -> Vec3 {
    match kind {
        VehicleKind::GKlasse => Vec3::new(-0.34, 1.26, -0.25),
        VehicleKind::Cessna => Vec3::new(-0.32, 1.55, -0.65),
        VehicleKind::Unimog => Vec3::new(-0.52, 1.85, -1.50),
        VehicleKind::Hovercraft => Vec3::new(-0.60, 1.46, -1.80),
        VehicleKind::Raumschiff => Vec3::new(-0.65, 2.25, -5.20),
    }
}
pub struct WorkModelsPlugin;
impl Plugin for WorkModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            animate
                .in_set(VehicleArtSet)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

fn animate(
    time: Res<Time>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    fleet: Res<Fleet>,
    road: Res<RoadGearboxes>,
    parents: Query<&ChildOf>,
    models: Query<&VehicleModel>,
    mut joints: Query<(Entity, &Name, &mut Transform)>,
) {
    for (entity, name, mut transform) in &mut joints {
        let name = name.as_str();
        if !name.starts_with("Joint_") {
            continue;
        }
        let Some(v) = vehicle_id(entity, &parents, &models).and_then(|id| fleet.all.get(&id))
        else {
            continue;
        };
        let (base, count) = match v.kind {
            VehicleKind::Unimog => (5.0, 9.0),
            VehicleKind::Hovercraft => (10.0, 9.0),
            VehicleKind::Raumschiff => (20.0, 11.0),
            _ => continue,
        };
        if animate_cabin(
            name,
            &mut transform,
            v,
            &values,
            &road,
            &grid,
            time.delta_secs(),
        ) {
            continue;
        }
        let width = v.width_m(&values) as f32;
        // The ship telescopes into its belly bay while climbing; no visible work in flight.
        let ship = v.kind == VehicleKind::Raumschiff;
        let tilt = if ship {
            let ceiling = v.settings(&values).flughoehe_m.unwrap_or(60.0);
            (((v.pos.length() - grid.radius() - 5.0) / (ceiling - 5.0).max(1.0)) * 3.0)
                .clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let retract = if ship && (v.intent.fly || v.flying) {
            (tilt + 0.15).min(1.0)
        } else {
            0.0
        };
        let span = width * (1.0 - retract) + 3.3 * retract;
        if name.starts_with("Joint_Beam_") {
            if ship {
                transform.scale.x = span / base;
            } else {
                transform.translation.x = if name.ends_with("_R") {
                    (span - base) * 0.5
                } else {
                    (base - span) * 0.5
                };
            }
        } else if let Some(i) = name
            .strip_prefix("Joint_Nozzle_")
            .and_then(|s| s.parse::<f32>().ok())
        {
            transform.translation.x = ((i + 0.5) / count - 0.5) * span;
            if ship {
                transform.rotation = Quat::from_rotation_x(retract * std::f32::consts::FRAC_PI_2);
            }
        } else if name.starts_with("Joint_Wheel_") && v.kind == VehicleKind::Unimog {
            transform
                .rotate_local_x(-v.speed as f32 / UNIMOG_VISUAL_WHEEL_RADIUS_M * time.delta_secs());
        } else if name.starts_with("Joint_Steer_") && v.kind == VehicleKind::Unimog {
            transform.rotation = Quat::from_rotation_y(-v.intent.steer * 0.42);
        } else if name == "Joint_Propeller"
            && v.kind == VehicleKind::Hovercraft
            && (v.driver.is_some() || v.speed.abs() > 0.05)
        {
            transform.rotate_local_z(-(16.0 + v.speed.abs() as f32 * 0.6) * time.delta_secs());
        } else if ship && name.starts_with("Joint_Engine_") {
            transform.rotation = Quat::from_rotation_x(-tilt * std::f32::consts::FRAC_PI_2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anchors_are_above_decks() {
        for kind in [
            VehicleKind::GKlasse,
            VehicleKind::Cessna,
            VehicleKind::Unimog,
            VehicleKind::Hovercraft,
            VehicleKind::Raumschiff,
        ] {
            let p = seat_anchor(kind);
            assert!(p.is_finite() && p.y > 1.0 && p.z < 0.0);
        }
    }
}
