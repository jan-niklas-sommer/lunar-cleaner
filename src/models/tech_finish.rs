//! E151: original decorative optical trim follows the existing game state.
//! No simulation, raycasts, damage or economy writes. The imported material
//! remains immutable; a finite cache owns one active variant per source asset.

use crate::{
    automation::robots::Robots,
    balancing::Balancing,
    heat_tools::{Flame, rendered_flame_active},
    models::{
        animation::{ToolMotion, ToolMotionSet},
        bots::RobotModelId,
        early::{ToolModelSet, ToolMount},
        registry::{ModelReady, ModelSlot, ModelTint},
        supply::BuildingVisualId,
    },
    session::{GameState, Players, types::BuildKind},
    supply::{
        gas::GasFlow,
        placement::Buildings,
        solar::{PowerNetwork, SolarFlow},
    },
    tools::use_tool::ToolFrame,
};
use bevy::{gltf::GltfMaterialName, prelude::*};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tone {
    Warm,
    Plasma,
    Teal,
    Authored,
}
impl Tone {
    fn parse(name: &str) -> Option<Self> {
        if matches!(name, "Glow" | "Plasma" | "Lava") {
            return Some(Self::Authored);
        }
        if !name.starts_with("E151_Optical") {
            return None;
        }
        let suffix = name.rsplit('_').next()?;
        match suffix {
            "Warm" => Some(Self::Warm),
            "Plasma" => Some(Self::Plasma),
            "Teal" => Some(Self::Teal),
            _ => None,
        }
    }

    fn emission(self, base: LinearRgba) -> LinearRgba {
        match self {
            // The new plasma is cyan, not the legacy violet. Increase only
            // radiance, retaining each GLB's emissive chromaticity.
            Self::Authored => LinearRgba::rgb(base.red * 2.4, base.green * 2.4, base.blue * 2.4),
            Self::Warm => LinearRgba::rgb(2.4, 0.62, 0.10),
            Self::Plasma => LinearRgba::rgb(0.65, 0.24, 2.4),
            Self::Teal => LinearRgba::rgb(0.10, 1.15, 0.92),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Owner {
    Tool(Entity),
    Robot(Entity),
    Supply(Entity),
}

#[derive(Component)]
struct TechLamp {
    owner: Owner,
    off: Handle<StandardMaterial>,
    on: Handle<StandardMaterial>,
    active: bool,
}

#[derive(Resource, Default)]
struct Variants {
    active: HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>,
    review: bool,
}
impl Variants {
    fn get(
        &mut self,
        source: &Handle<StandardMaterial>,
        tone: Tone,
        materials: &mut Assets<StandardMaterial>,
    ) -> Option<Handle<StandardMaterial>> {
        if let Some(h) = self.active.get(&source.id()) {
            return Some(h.clone());
        }
        let mut next = materials.get(source.id())?.clone();
        next.emissive = tone.emission(next.emissive);
        let h = materials.add(next);
        self.active.insert(source.id(), h.clone());
        Some(h)
    }
}

pub struct TechFinishPlugin;
impl Plugin for TechFinishPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Variants {
            review: std::env::var("EISPLANET_REVIEW_TECH").as_deref() == Ok("1")
                && std::env::var_os("EISPLANET_REVIEW_PNG").is_some(),
            ..default()
        })
        .add_systems(Update, attach.run_if(in_state(GameState::Playing)))
        .add_systems(
            PostUpdate,
            animate
                .after(ToolMotionSet)
                .after(ToolModelSet)
                .after(ToolFrame::View)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

fn attach(
    mut commands: Commands,
    mut variants: ResMut<Variants>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mesh: Query<(Entity, &GltfMaterialName, &MeshMaterial3d<StandardMaterial>), Without<TechLamp>>,
    parents: Query<&ChildOf>,
    owners: Query<(
        Option<&ToolMount>,
        Option<&RobotModelId>,
        Option<&BuildingVisualId>,
        Has<ModelReady>,
        Has<ModelTint>,
        Option<&ModelSlot>,
    )>,
) {
    for (entity, name, mat) in &mesh {
        let Some(tone) = Tone::parse(&name.0) else {
            continue;
        };
        let mut current = entity;
        let mut owner = None;
        for _ in 0..24 {
            if let Ok((tool, robot, building, ready, tint, slot)) = owners.get(current) {
                if tint
                    || (tone == Tone::Authored
                        && slot
                            .is_some_and(|s| tool.is_none() || !s.path.starts_with("models/e226/")))
                {
                    break;
                }
                if tool.is_some() || robot.is_some() || building.is_some() {
                    if ready && (tone != Tone::Authored || slot.is_some()) {
                        owner = if tool.is_some() {
                            Some(Owner::Tool(current))
                        } else if robot.is_some() {
                            Some(Owner::Robot(current))
                        } else {
                            Some(Owner::Supply(current))
                        };
                    }
                    break;
                }
            }
            let Ok(edge) = parents.get(current) else {
                break;
            };
            current = edge.parent();
        }
        let Some(owner) = owner else { continue };
        let Some(on) = variants.get(&mat.0, tone, &mut materials) else {
            continue;
        };
        commands.entity(entity).insert(TechLamp {
            owner,
            off: mat.0.clone(),
            on,
            active: false,
        });
        if variants.review {
            info!(
                "E151 trim:{:?} bound {:?} cached={}",
                name.0,
                owner,
                variants.active.len()
            );
        }
    }
}

/// Read the same owner that already drives each associated visible model.
/// For continuous tools, read the actual world-aware rendered flame. Projectile
/// flash uses the confirmed visual-motion event, never a held button.
fn animate(
    variants: Res<Variants>,
    players: Res<Players>,
    flames: Query<(&Flame, &Visibility)>,
    values: Res<Balancing>,
    motion: Res<ToolMotion>,
    tools: Query<&ToolMount>,
    owners: Query<&RobotModelId>,
    robots: Res<Robots>,
    building_owners: Query<&BuildingVisualId>,
    buildings: Res<Buildings>,
    gas: Res<GasFlow>,
    solar: Res<SolarFlow>,
    power: Res<PowerNetwork>,
    mut lamps: Query<(
        &GltfMaterialName,
        &mut TechLamp,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    // All details of one physical owner read one state, not one simulation per lens.
    let mut states = HashMap::<Entity, bool>::new();
    for (name, mut lamp, mut material) in &mut lamps {
        let root = match lamp.owner {
            Owner::Tool(e) | Owner::Robot(e) | Owner::Supply(e) => e,
        };
        let active = *states.entry(root).or_insert_with(|| match lamp.owner {
            Owner::Tool(entity) => {
                let Ok(mount) = tools.get(entity) else {
                    return false;
                };
                let Some(p) = players.get(mount.player) else {
                    return false;
                };
                if !p.connected || p.vehicle.is_some() || p.tool != mount.key {
                    return false;
                }
                let Some(setting) = values.werkzeuge.get(&p.tool) else {
                    return false;
                };
                if setting.projektil.is_some() {
                    return motion.pose(p.id).shot_flash > 0.0;
                }
                rendered_flame_active(&flames, p.id)
            }
            Owner::Robot(entity) => owners
                .get(entity)
                .ok()
                .and_then(|id| robots.all.get(&id.0))
                .is_some_and(|r| r.working),
            Owner::Supply(entity) => building_owners
                .get(entity)
                .ok()
                .and_then(|id| {
                    let b = buildings.all.get(&id.0)?;
                    Some(match b.kind {
                        BuildKind::Gasanschluss { .. } | BuildKind::Pipeline { .. } => {
                            gas.0.contains(&id.0)
                        }
                        BuildKind::Solarzelle { .. } => solar.0.contains(&id.0),
                        BuildKind::Speicher => {
                            power.delivered_kwh.get(&id.0).is_some_and(|&n| n > 0.)
                                || solar.0.iter().any(|cell| {
                                    buildings.all.get(cell).is_some_and(|b| {
                                        b.kind == BuildKind::Solarzelle { speicher: id.0 }
                                    })
                                })
                        }
                    })
                })
                .unwrap_or(false),
        });
        if active != lamp.active {
            lamp.active = active;
            if variants.review {
                info!(
                    "E151 state:{:?} owner={:?} active={active}",
                    name.0, lamp.owner
                );
            }
        }
        let want = if active { &lamp.on } else { &lamp.off };
        if material.0 != *want {
            material.0 = want.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_optical_semantics_are_dynamic() {
        assert_eq!(Tone::parse("E151_OpticalStrip_Teal"), Some(Tone::Teal));
        assert_eq!(Tone::parse("E151_OpticalRing_Plasma"), Some(Tone::Plasma));
        assert_eq!(Tone::parse("E151_OpticalCore_Warm"), Some(Tone::Warm));
        assert_eq!(Tone::parse("E154_HeatFinish"), None);
        assert_eq!(Tone::parse("Vehicle Cabin Trim Seal"), None);
        assert_eq!(Tone::parse("E151_Passive_plasma"), None);
    }
    #[test]
    fn e226_lights_preserve_authored_color_and_exclude_gauges() {
        let cyan = LinearRgba::rgb(0.25, 1., 0.5);
        for name in ["Glow", "Lava", "Plasma"] {
            let tone = Tone::parse(name).unwrap();
            assert_eq!(tone.emission(cyan), LinearRgba::rgb(0.6, 2.4, 1.2));
        }
        for name in ["Fuel", "Screen", "Lamp", "Paint"] {
            assert_eq!(Tone::parse(name), None);
        }
    }

    #[test]
    fn active_material_cache_is_immutable_and_bounded() {
        let mut materials = Assets::<StandardMaterial>::default();
        let off = materials.add(StandardMaterial {
            emissive: LinearRgba::BLACK,
            metallic: 0.62,
            ..default()
        });
        let mut variants = Variants::default();
        let a = variants.get(&off, Tone::Warm, &mut materials).unwrap();
        let b = variants.get(&off, Tone::Warm, &mut materials).unwrap();
        assert_eq!(a, b);
        assert_eq!(variants.active.len(), 1);
        assert_eq!(materials.get(&off).unwrap().emissive, LinearRgba::BLACK);
        assert_eq!(
            materials.get(&a).unwrap().emissive,
            Tone::Warm.emission(LinearRgba::BLACK)
        );
        assert_eq!(materials.get(&a).unwrap().metallic, 0.62);
    }
}
