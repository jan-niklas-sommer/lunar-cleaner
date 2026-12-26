//! E40: lokale GLB-Modelle. Ein Slot verändert ausschließlich Darstellung.
use bevy::{
    gltf::GltfAssetLabel,
    prelude::*,
    world_serialization::{WorldAsset, WorldAssetRoot, WorldInstanceReady},
};
use std::collections::BTreeMap;

use crate::world_origin::MainCamera;

/// Stabiler Schlüssel der Spielart und Pfad relativ zu assets/. Der Slot ist
/// ein vorhandener reiner Darstellungs-Root, keine replizierte Ressource.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(Transform, Visibility)]
pub struct ModelSlot {
    pub key: &'static str,
    pub path: &'static str,
    lod: Option<(&'static str, f32)>,
    scale: Vec3,
}
impl ModelSlot {
    pub const fn new(key: &'static str, path: &'static str) -> Self {
        Self {
            key,
            path,
            lod: None,
            scale: Vec3::ONE,
        }
    }

    /// Die grobe Variante hat denselben Ursprung und dieselben benannten
    /// Anker. Hysterese verhindert ständiges Tauschen an der Schwelle.
    pub const fn with_lod(mut self, path: &'static str, distance_m: f32) -> Self {
        self.lod = Some((path, distance_m));
        self
    }

    /// Reine Darstellungs-Skalierung der importierten Instanz, nicht des Blockouts.
    pub const fn with_scale(mut self, scale: Vec3) -> Self {
        self.scale = scale;
        self
    }

    fn desired(self, distance: f32, current: Option<&str>) -> &'static str {
        match self.lod {
            Some((lod, d)) if distance > d * if current == Some(lod) { 0.85 } else { 1.15 } => lod,
            _ => self.path,
        }
    }
}

/// Nur vorhandene Blockout-Kinder eines ModelSlot markieren, niemals den Slot
/// selbst oder eine notwendige Effektdarstellung. Beim Laden bleiben sie sichtbar.
#[derive(Component, Debug, Clone, Copy)]
pub struct ModelFallback;

/// Erst gesetzt, wenn tatsächlich ein importiertes Modell sichtbar geworden ist.
#[derive(Component, Debug, Clone, Copy)]
pub struct ModelReady;

/// Gleiche GLB-Geometrie der Bauvorschau, aber gemeinsames transparentes Material.
#[derive(Component)]
pub struct ModelTint(pub Handle<StandardMaterial>);

#[derive(Component)]
struct ImportedModel {
    slot: Entity,
    path: &'static str,
}
#[derive(Component, Default)]
struct Binding {
    key: Option<&'static str>,
    shown: Option<(Entity, &'static str)>,
    pending: Option<(Entity, &'static str)>,
}

/// AssetServer lädt jedes einzelne GLB einmal. WorldAsset-Instanzen referenzieren
/// dieselben Mesh-/Materialhandles, statt Meshes oder Materialien zu duplizieren.
#[derive(Resource, Default)]
pub struct ModelRegistry {
    assets: BTreeMap<&'static str, Handle<WorldAsset>>,
}
impl ModelRegistry {
    pub fn scene(&mut self, server: &AssetServer, path: &'static str) -> Handle<WorldAsset> {
        self.assets
            .entry(path)
            .or_insert_with(|| server.load(GltfAssetLabel::Scene(0).from_asset(path)))
            .clone()
    }

    pub fn cached_count(&self) -> usize {
        self.assets.len()
    }
}

/// Entspricht den benannten leeren Knoten in assets/models/registry/README.md.
/// Knoten können in Unterbaugruppen liegen; deren lokaler Ursprung ist zugleich
/// ihr Drehpunkt. Keine Spielgeometrie oder Bewegung aus ihnen ableiten.
pub mod anchor {
    pub const GROUND: &str = "Ground";
    pub const GRIP_R: &str = "Grip_R";
    pub const GRIP_L: &str = "Grip_L";
    pub const NOZZLE: &str = "Nozzle";
    pub const NOZZLE_PIVOT: &str = "NozzlePivot";
    pub const SEAT_DRIVER: &str = "Seat_Driver";
    pub const SEAT_HELPER: &str = "Seat_Helper";
    pub const CAMERA: &str = "Camera";
    pub const EFFECT: &str = "Effect";
}

pub struct RegistryPlugin;
impl Plugin for RegistryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ModelRegistry>()
            .add_systems(Update, (initialize, queue_models).chain())
            .add_observer(imported);
    }
}

fn initialize(mut commands: Commands, slots: Query<Entity, (With<ModelSlot>, Without<Binding>)>) {
    for entity in &slots {
        commands.entity(entity).insert(Binding::default());
    }
}

fn queue_models(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut registry: ResMut<ModelRegistry>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut slots: Query<(
        Entity,
        &ModelSlot,
        &mut Binding,
        Option<&GlobalTransform>,
        Option<&Children>,
    )>,
    fallback: Query<(), With<ModelFallback>>,
) {
    let eye = camera.iter().next().map(GlobalTransform::translation);
    for (entity, slot, mut binding, transform, children) in &mut slots {
        if binding.key != Some(slot.key) {
            for old in [binding.shown.take(), binding.pending.take()]
                .into_iter()
                .flatten()
            {
                commands.entity(old.0).try_despawn();
            }
            for child in children.into_iter().flat_map(|c| c.iter()) {
                if fallback.get(child).is_ok() {
                    commands.entity(child).insert(Visibility::Inherited);
                }
            }
            commands.entity(entity).remove::<ModelReady>();
            binding.key = Some(slot.key);
        }
        let distance = eye
            .zip(transform)
            .map_or(0.0, |(eye, tr)| eye.distance(tr.translation()));
        let path = slot.desired(distance, binding.shown.map(|x| x.1));

        if binding.shown.is_some_and(|x| x.1 == path) || binding.pending.is_some() {
            continue;
        }
        let handle = registry.scene(&server, path);
        if !server.is_loaded_with_dependencies(handle.id()) {
            // Fehlendes GLB: keine Instanz anlegen, Blockout bleibt unverändert.
            // AssetServer meldet den Grund einmal pro Pfad.
            // Bei einem fehlenden LOD zusätzlich das eigentliche Modell laden.
            if path != slot.path && binding.shown.is_none() {
                let base = registry.scene(&server, slot.path);
                if server.is_loaded_with_dependencies(base.id()) {
                    let child = commands
                        .spawn((
                            Name::new(slot.key),
                            ImportedModel {
                                slot: entity,
                                path: slot.path,
                            },
                            WorldAssetRoot(base),
                            Transform::from_scale(slot.scale),
                            Visibility::Hidden,
                            ChildOf(entity),
                        ))
                        .id();
                    binding.pending = Some((child, slot.path));
                }
            }
            continue;
        }
        let child = commands
            .spawn((
                Name::new(slot.key),
                ImportedModel { slot: entity, path },
                WorldAssetRoot(handle),
                Transform::from_scale(slot.scale),
                Visibility::Hidden,
                ChildOf(entity),
            ))
            .id();
        binding.pending = Some((child, path));
    }
}

/// Der fertig instanziierte GLB-Teil und der alte sichtbare Teil werden im
/// selben Deferred-Schritt getauscht. Nie zwei sichtbare deckungsgleiche Häute.
fn imported(
    ready: On<WorldInstanceReady>,
    imported: Query<&ImportedModel>,
    mut slots: Query<(&mut Binding, &Children, Option<&ModelTint>)>,
    children_query: Query<&Children>,
    mesh_materials: Query<(), With<MeshMaterial3d<StandardMaterial>>>,
    fallback: Query<(), With<ModelFallback>>,
    mut commands: Commands,
) {
    let Ok(imported) = imported.get(ready.entity) else {
        return;
    };
    let Ok((mut binding, children, tint)) = slots.get_mut(imported.slot) else {
        return;
    };
    if binding.pending != Some((ready.entity, imported.path)) {
        return;
    }
    if let Some((old, _)) = binding.shown.take() {
        commands.entity(old).try_despawn();
    }
    binding.pending = None;
    binding.shown = Some((ready.entity, imported.path));
    for child in children.iter() {
        if fallback.get(child).is_ok() {
            commands.entity(child).insert(Visibility::Hidden);
        }
    }
    if let Some(tint) = tint {
        for node in children_query.iter_descendants(ready.entity) {
            if mesh_materials.get(node).is_ok() {
                commands.entity(node).insert(MeshMaterial3d(tint.0.clone()));
            }
        }
    }
    commands.entity(ready.entity).insert(Visibility::Inherited);
    commands.entity(imported.slot).insert(ModelReady);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lod_bleibt_im_hysteresebereich_stabil() {
        let slot = ModelSlot::new("x", "base.glb").with_lod("lod.glb", 100.);
        assert_eq!(slot.desired(108., Some("base.glb")), "base.glb");
        assert_eq!(slot.desired(116., Some("base.glb")), "lod.glb");
        assert_eq!(slot.desired(90., Some("lod.glb")), "lod.glb");
        assert_eq!(slot.desired(84., Some("lod.glb")), "base.glb");
    }
}
