//! Sichtbare, rein dekorative Handwerkzeuge. Modellursprung ist der rechte Griff.

mod trim_mips;

use super::{
    animation::{ToolAnimationPlugin, ToolMotion},
    grip::{ego_origin, held_pitch, partner_origin},
    heavy,
    registry::{ModelFallback, ModelSlot},
};
use crate::{
    input::{CameraMode, InputMode},
    player::{avatar::Avatar, controller::View},
    session::{GameState, LocalPlayer, Players, types::PlayerId},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{math::DVec3, prelude::*, transform::TransformSystems};

pub const RIGHT_GRIP: Vec3 = Vec3::new(0.25, -0.28, -0.45);

#[derive(Clone, Copy, Debug)]
pub struct ToolModelSpec {
    pub asset: &'static str,
    /// Zwei weitere Modelle mit aufsteigenden Wechselabständen in Metern.
    pub partner_lods: Option<[(&'static str, f32); 2]>,
    pub left_grip: Option<Vec3>,
    /// Dekorative Austritte in Modellkoordinaten, keine Spielmechanik.
    pub outlets: [Option<Vec3>; 2],
}

impl ToolModelSpec {
    pub const fn with_partner_lods(
        mut self,
        lod1: (&'static str, f32),
        lod2: (&'static str, f32),
    ) -> Self {
        self.partner_lods = Some([lod1, lod2]);
        self
    }

    fn slot(self, local: bool) -> ModelSlot {
        let file = self.asset.rsplit('/').next().unwrap();
        let stem = file.strip_suffix(".glb").unwrap_or(file);
        let key = stem.strip_suffix("_lod0").unwrap_or(stem);
        let slot = ModelSlot::new(key, self.asset);
        match (local, self.partner_lods) {
            (false, Some([(path1, d1), (path2, d2)])) => {
                slot.with_lod(path1, d1).with_lod(path2, d2)
            }
            _ => slot,
        }
    }
}

pub fn model_spec(key: &str) -> Option<ToolModelSpec> {
    let (asset, left, outlets) = match key {
        "atem" => return None,
        "feuerstock" => (
            "models/e226/feuerstock_lod0.glb",
            Some(Vec3::new(-0.18, 0.02, -0.04)),
            [Some(Vec3::new(-0.13, 0.022, -0.043)), None],
        ),
        "feuerzeug" => (
            "models/e226/feuerzeug_lod0.glb",
            None,
            [Some(Vec3::new(0.0, 0.083, -0.045)), None],
        ),
        "sturmfeuerzeug" => (
            "models/e226/sturmfeuerzeug_lod0.glb",
            None,
            [Some(Vec3::new(0.0, 0.083, -0.045)), None],
        ),
        "bunsenbrenner" => (
            "models/e226/bunsenbrenner_lod0.glb",
            None,
            [Some(Vec3::new(0.0, 0.045, -0.20)), None],
        ),
        "unkrautbrenner" => (
            "models/e226/unkrautbrenner_lod0.glb",
            None,
            [Some(Vec3::new(0.0, 0.04, -0.48)), None],
        ),
        "doppel_unkrautbrenner" => (
            "models/e226/doppel_unkrautbrenner_lod0.glb",
            Some(Vec3::new(-0.16, 0.04, -0.25)),
            [
                Some(Vec3::new(-0.15, 0.04, -0.48)),
                Some(Vec3::new(0.15, 0.04, -0.48)),
            ],
        ),
        _ => return heavy::heavy_spec(key),
    };
    Some(ToolModelSpec {
        asset,
        partner_lods: match key {
            "feuerstock" => Some([
                ("models/e226/feuerstock_lod1.glb", 5.),
                ("models/e226/feuerstock_lod2.glb", 14.),
            ]),
            "feuerzeug" => Some([
                ("models/e226/feuerzeug_lod1.glb", 4.),
                ("models/e226/feuerzeug_lod2.glb", 12.),
            ]),
            "sturmfeuerzeug" => Some([
                ("models/e226/sturmfeuerzeug_lod1.glb", 5.),
                ("models/e226/sturmfeuerzeug_lod2.glb", 16.),
            ]),
            "bunsenbrenner" => Some([
                ("models/e226/bunsenbrenner_lod1.glb", 6.),
                ("models/e226/bunsenbrenner_lod2.glb", 20.),
            ]),
            "unkrautbrenner" => Some([
                ("models/e226/unkrautbrenner_lod1.glb", 10.),
                ("models/e226/unkrautbrenner_lod2.glb", 32.),
            ]),
            "doppel_unkrautbrenner" => Some([
                ("models/e226/doppel_unkrautbrenner_lod1.glb", 10.),
                ("models/e226/doppel_unkrautbrenner_lod2.glb", 32.),
            ]),
            _ => None,
        },
        left_grip: left,
        outlets,
    })
}

/// Das sichtbare Modell im Welt-/Kameraraum, auch für Effekte nutzbar.
#[derive(Component)]
pub struct ToolMount {
    pub player: PlayerId,
    pub key: String,
    pub(super) ego: bool,
}

#[derive(Component)]
pub struct EgoToolMount;

/// Nach diesem Set liegen lokale Grifftransformation und Partnerwerkzeug fest.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ToolModelSet;

#[derive(Resource)]
struct FallbackArt {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

pub struct ToolModelsPlugin;
impl Plugin for ToolModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ToolAnimationPlugin)
            .add_systems(Update, trim_mips::prepare)
            .add_systems(Startup, prepare_fallback)
            .add_systems(
                PostUpdate,
                (sync_mounts, animate_striker)
                    .chain()
                    .in_set(ToolModelSet)
                    .after(super::animation::ToolMotionSet)
                    .before(TransformSystems::Propagate)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

fn prepare_fallback(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(FallbackArt {
        mesh: meshes.add(Cuboid::new(0.08, 0.10, 0.18)),
        material: materials.add(StandardMaterial {
            base_color: Color::srgb(0.22, 0.31, 0.38),
            perceptual_roughness: 0.65,
            ..default()
        }),
    });
}

fn sync_mounts(
    mut commands: Commands,
    players: Res<Players>,
    me: Res<LocalPlayer>,
    mode: Res<CameraMode>,
    input: Res<InputMode>,

    origin: Res<WorldOrigin>,
    camera: Single<&Transform, (With<MainCamera>, Without<ToolMount>)>,
    motion: Res<ToolMotion>,
    avatars: Query<(&Avatar, &AbsolutePosition, &Transform), Without<ToolMount>>,
    art: Res<FallbackArt>,
    mut existing: Query<
        (Entity, &ToolMount, &mut AbsolutePosition, &mut Transform),
        (Without<MainCamera>, Without<Avatar>),
    >,
) {
    let wanted = |p: &crate::session::PlayerState| {
        if !p.connected || p.vehicle.is_some() {
            return None;
        }
        let spec = model_spec(&p.tool)?;
        let ego = p.id == me.0 && *mode == CameraMode::Walk;
        if ego && *input != InputMode::Play {
            return None;
        }
        let view = View::new(p.pose.pos, p.pose.look, DVec3::Z);
        let animation = motion.pose(p.id);
        let (pos, rotation) = if ego {
            (
                origin.absolute(camera.translation)
                    + (camera.rotation * ego_origin(&p.tool, animation)).as_dvec3(),
                camera.rotation * animation.rotate,
            )
        } else if let Some((_, avatar_pos, avatar)) =
            avatars.iter().find(|(a, _, _)| a.player == p.id)
        {
            let relative = Quat::from_rotation_x(held_pitch(spec, view.pitch as f32)) * animation.rotate;
            let local = partner_origin(&p.tool, spec, relative, animation);
            (
                avatar_pos.0 + (avatar.rotation * local).as_dvec3(),
                avatar.rotation * relative,
            )
        } else {
            // A visible Avatar normally exists before the world tool. No
            // floating eye-attached prop while the actor is still loading.
            return None;
        };
        let transform =
            Transform::from_translation(render_translation(pos, origin.0)).with_rotation(rotation);
        Some((spec, ego, pos, transform))
    };

    for (entity, tool, mut position, mut transform) in &mut existing {
        let w = players
            .get(tool.player)
            .and_then(|p| (tool.key == p.tool).then(|| wanted(p)).flatten());
        if let Some((_, _, pos, next)) = w.filter(|x| x.1 == tool.ego) {
            position.0 = pos;
            *transform = next;
        } else {
            commands.entity(entity).despawn();
        }
    }

    for p in &players.0 {
        let Some((spec, ego, pos, transform)) = wanted(p) else {
            continue;
        };
        if existing
            .iter()
            .any(|(_, model, _, _)| model.player == p.id && model.key == p.tool && model.ego == ego)
        {
            continue;
        }
        let mut entity = commands.spawn((
            Name::new(if ego {
                "EgoToolMount".to_owned()
            } else {
                format!("Handmodell {}", p.tool)
            }),
            ToolMount {
                player: p.id,
                key: p.tool.clone(),
                ego,
            },
            // Auch im freien Kameramodus bleibt das eigene Werkzeug auf LOD0.
            spec.slot(p.id == me.0),
            AbsolutePosition(pos),
            transform,
            Visibility::Inherited,
            DespawnOnExit(GameState::Playing),
            children![(
                ModelFallback,
                Mesh3d(art.mesh.clone()),
                MeshMaterial3d(art.material.clone()),
                Transform::from_xyz(0.0, 0.015, -0.06),
            )],
        ));
        if ego {
            entity.insert(EgoToolMount);
        }
    }
}

/// Der gerenderte Schlagteil, nicht die Spielphysik. Das GLB-Gelenk liegt
/// im rechten Griffzentrum; nur ein bestätigter Schlag lässt es eintauchen.
fn animate_striker(
    motion: Res<ToolMotion>,
    owners: Query<&ToolMount>,
    parents: Query<&ChildOf>,
    mut nodes: Query<(Entity, &Name, &mut Transform), Without<ToolMount>>,
) {
    for (entity, name, mut transform) in &mut nodes {
        if !matches!(name.as_str(), "Joint_Strike" | "Joint_Dial") {
            continue;
        }
        let mut parent = entity;
        for _ in 0..12 {
            let Ok(edge) = parents.get(parent) else {
                break;
            };
            parent = edge.parent();
            if let Ok(tool) = owners.get(parent) {
                if tool.key == "feuerzeug" && name.as_str() == "Joint_Dial" {
                    transform.rotation = Quat::from_rotation_x(motion.dial_angle(tool.player));
                } else if tool.key == "feuerstock" && name.as_str() == "Joint_Strike" {
                    transform.translation = Vec3::new(motion.pose(tool.player).strike_x, 0.0, 0.0);
                }
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nur_partner_erhalten_weitere_stufen_bei_stabilem_schluessel() {
        let mut spec = ToolModelSpec {
            asset: "models/example/lange_bezeichnung.glb",
            partner_lods: None,
            left_grip: None,
            outlets: [None; 2],
        };
        assert_eq!(spec.slot(false), spec.slot(true));
        assert_eq!(spec.slot(false).key, "lange_bezeichnung");

        spec.asset = "models/e226/lange_bezeichnung_lod0.glb";
        let lod1 = "models/e226/lange_bezeichnung_lod1.glb";
        let lod2 = "models/e226/lange_bezeichnung_lod2.glb";
        let spec = spec.with_partner_lods((lod1, 5.0), (lod2, 15.0));
        let base = ModelSlot::new("lange_bezeichnung", spec.asset);
        assert_eq!(spec.slot(true), base);
        assert_eq!(
            spec.slot(false),
            base.with_lod(lod1, 5.0).with_lod(lod2, 15.0)
        );
    }

    #[test]
    fn echte_fruehe_modelle_binden_stabile_ids_und_nur_partner_lods() {
        for key in [
            "sturmfeuerzeug",
            "bunsenbrenner",
            "unkrautbrenner",
            "doppel_unkrautbrenner",
        ] {
            let spec = model_spec(key).expect("registriertes Handmodell");
            let [(medium, near), (far, distant)] =
                spec.partner_lods.expect("zwei Distanzwechsel am Partner");
            assert!(near > 0. && distant > near);
            for (i, path) in [spec.asset, medium, far].into_iter().enumerate() {
                assert_eq!(path, format!("models/e226/{key}_lod{i}.glb"));
            }
            let local = ModelSlot::new(key, spec.asset);
            assert_eq!(spec.slot(true), local);
            assert_eq!(
                spec.slot(false),
                local.with_lod(medium, near).with_lod(far, distant)
            );
        }
    }

    #[test]
    fn alle_sichtbaren_werkzeuge_und_anker() {
        let values =
            crate::balancing::Balancing::parse(include_str!("../../assets/balancing.toml"))
                .unwrap();
        assert_eq!(
            values
                .werkzeuge
                .keys()
                .filter(|k| model_spec(k).is_some())
                .count(),
            13
        );
        assert!(model_spec("atem").is_none());
        let dual = model_spec("doppel_unkrautbrenner").unwrap();
        assert!(dual.left_grip.is_some() && dual.outlets.iter().all(Option::is_some));
    }
}
