//! E44: import original transport models; joints follow the replicated fleet.
use crate::{
    models::registry::ModelSlot,
    session::GameState,
    session::types::VehicleId,
    vehicles::fleet::{Fleet, Vehicle, VehicleKind},
};
use bevy::prelude::*;

/// A visual-only ancestor of the imported nodes; never part of replicated simulation.
#[derive(Component, Clone, Copy)]
pub struct VehicleModel(pub VehicleId);

pub fn slot(vehicle: &Vehicle) -> impl Bundle {
    let (key, path, far) = match vehicle.kind {
        VehicleKind::GKlasse => (
            "g_klasse",
            "models/transport/g_klasse.glb",
            "models/transport/g_klasse_lod.glb",
        ),
        VehicleKind::Cessna => (
            "cessna",
            "models/transport/cessna.glb",
            "models/transport/cessna_lod.glb",
        ),
        _ => unreachable!("transport model must be a transport"),
    };
    (
        ModelSlot::new(key, path).with_lod(far, 100.0),
        VehicleModel(vehicle.id),
        Transform::default(),
        Visibility::default(),
    )
}

/// Descendant lookup supports both LODs and the registry's scene container.
pub(super) fn vehicle_id(
    entity: Entity,
    parents: &Query<&ChildOf>,
    models: &Query<&VehicleModel>,
) -> Option<VehicleId> {
    let mut entity = entity;
    for _ in 0..24 {
        if let Ok(model) = models.get(entity) {
            return Some(model.0);
        }
        entity = parents.get(entity).ok()?.parent();
    }
    None
}

pub struct TransportModelsPlugin;
impl Plugin for TransportModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, animate.run_if(in_state(GameState::Playing)));
    }
}

fn animate(
    time: Res<Time>,
    fleet: Res<Fleet>,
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
        let radius = match v.kind {
            VehicleKind::GKlasse => 0.43,
            VehicleKind::Cessna => {
                if name.ends_with("_N") {
                    0.23
                } else {
                    0.26
                }
            }
            _ => continue,
        };
        if name.starts_with("Joint_Wheel_") {
            if v.kind != VehicleKind::Cessna || !v.flying {
                transform.rotate_local_x((-v.speed as f32 / radius) * time.delta_secs());
            }
        } else if name.starts_with("Joint_Steer_") {
            let turn = if v.kind == VehicleKind::Cessna && v.flying {
                0.0
            } else {
                v.intent.steer
            };
            transform.rotation = Quat::from_rotation_y(-turn * 0.42);
        } else if name == "Joint_Propeller"
            && v.kind == VehicleKind::Cessna
            && (v.driver.is_some() || v.flying)
        {
            transform.rotate_local_z(-(12.0 + v.speed.abs() as f32 * 0.4) * time.delta_secs());
        }
    }
}
