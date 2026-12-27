//! E40: lokale GLB-Modelle. Ein Slot verändert ausschließlich Darstellung.
use bevy::{
    gltf::GltfAssetLabel,
    prelude::*,
    world_serialization::{WorldAsset, WorldAssetRoot, WorldInstanceReady},
};
use std::collections::{BTreeMap, HashMap};

use crate::world_origin::MainCamera;

/// Stabiler Schlüssel der Spielart und Pfad relativ zu assets/. Der Slot ist
/// ein vorhandener reiner Darstellungs-Root, keine replizierte Ressource.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(Transform, Visibility)]
pub struct ModelSlot {
    pub key: &'static str,
    pub path: &'static str,
    lod: [Option<(&'static str, f32)>; 2],
    scale: Vec3,
}
impl ModelSlot {
    pub const fn new(key: &'static str, path: &'static str) -> Self {
        Self {
            key,
            path,
            lod: [None; 2],
            scale: Vec3::ONE,
        }
    }

    /// Die grobe Variante hat denselben Ursprung und dieselben benannten
    /// Anker. Hysterese verhindert ständiges Tauschen an der Schwelle.
    pub const fn with_lod(mut self, path: &'static str, distance_m: f32) -> Self {
        assert!(distance_m.is_finite() && distance_m > 0.);
        let index = if let Some((_, first)) = self.lod[0] {
            assert!(self.lod[1].is_none() && distance_m > first);
            1
        } else {
            0
        };
        self.lod[index] = Some((path, distance_m));
        self
    }

    /// Reine Darstellungs-Skalierung der importierten Instanz, nicht des Blockouts.
    pub const fn with_scale(mut self, scale: Vec3) -> Self {
        self.scale = scale;
        self
    }

    fn desired(self, distance: f32, current: Option<&str>) -> &'static str {
        // A visible LOD2 has already crossed both boundaries.
        let level = self
            .lod
            .iter()
            .position(|entry| entry.is_some_and(|(path, _)| Some(path) == current));
        let mut selected = self.path;
        for (index, (path, threshold)) in self.lod.into_iter().flatten().enumerate() {
            let passed = level.is_some_and(|old| old >= index);
            if distance > threshold * if passed { 0.85 } else { 1.15 } {
                selected = path;
            }
        }
        selected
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
    // Scene(0) may load successfully but contain only empty anchors.
    drawable: HashMap<AssetId<WorldAsset>, bool>,
}
impl ModelRegistry {
    pub fn scene(&mut self, server: &AssetServer, path: &'static str) -> Handle<WorldAsset> {
        self.assets
            .entry(path)
            .or_insert_with(|| server.load(GltfAssetLabel::Scene(0).from_asset(path)))
            .clone()
    }

    fn ready_scene(
        &mut self,
        server: &AssetServer,
        worlds: &Assets<WorldAsset>,
        path: &'static str,
    ) -> Option<Handle<WorldAsset>> {
        let handle = self.scene(server, path);
        if !server.is_loaded_with_dependencies(handle.id()) {
            return None;
        }
        let world = worlds.get(&handle)?;
        let valid = self.drawable.entry(handle.id()).or_insert_with(|| {
            let valid = has_drawable_primitive(world);
            if !valid {
                warn!("Model {path}#Scene0 has no drawable GLB mesh/material pair; retaining fallback.");
            }
            valid
        });
        (*valid).then_some(handle)
    }

    pub fn cached_count(&self) -> usize {
        self.assets.len()
    }
}

fn has_drawable_primitive(scene: &WorldAsset) -> bool {
    scene
        .world
        .try_query::<(&Mesh3d, &MeshMaterial3d<StandardMaterial>)>()
        .is_some_and(|mut q| q.iter(&scene.world).next().is_some())
}

fn forget_changed_geometry(
    mut events: MessageReader<AssetEvent<WorldAsset>>,
    mut registry: ResMut<ModelRegistry>,
) {
    for &event in events.read() {
        if let AssetEvent::Modified { id } | AssetEvent::Removed { id } = event {
            registry.drawable.remove(&id);
        }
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
            .add_systems(
                Update,
                (forget_changed_geometry, initialize, queue_models).chain(),
            )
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
    worlds: Res<Assets<WorldAsset>>,
    mut registry: ResMut<ModelRegistry>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut slots: Query<(
        Entity,
        Ref<ModelSlot>,
        &mut Binding,
        Option<&GlobalTransform>,
        Option<&Children>,
    )>,
    fallback: Query<(), With<ModelFallback>>,
    mut wrappers: Query<&mut Transform, With<ImportedModel>>,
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
        // A live adjustment to art scale must not respawn the GLB, rescale
        // gameplay/fallback, or get lost if its hidden replacement is pending.
        if slot.is_changed() {
            for (child, _) in [binding.shown, binding.pending].into_iter().flatten() {
                if let Ok(mut tr) = wrappers.get_mut(child)
                    && tr.scale != slot.scale
                {
                    tr.scale = slot.scale;
                }
            }
        }
        let distance = eye
            .zip(transform)
            .map_or(0.0, |(eye, tr)| eye.distance(tr.translation()));
        let path = slot.desired(distance, binding.shown.map(|x| x.1));

        if binding.shown.is_some_and(|x| x.1 == path) {
            // The camera crossed back over the hysteresis band before the
            // queued instance became visible. Never flash the obsolete LOD.
            if let Some((old, _)) = binding.pending.take() {
                commands.entity(old).try_despawn();
            }
            continue;
        }
        let candidate = registry
            .ready_scene(&server, &worlds, path)
            .map(|handle| (path, handle))
            .or_else(|| {
                // A missing/unusable LOD must not keep an available base hidden.
                if path != slot.path && binding.shown.is_none() {
                    registry
                        .ready_scene(&server, &worlds, slot.path)
                        .map(|h| (slot.path, h))
                } else {
                    None
                }
            });
        if let Some((old, old_path)) = binding.pending {
            if candidate
                .as_ref()
                .is_some_and(|(path, _)| *path == old_path)
            {
                continue;
            }
            commands.entity(old).try_despawn();
            binding.pending = None;
        }
        let Some((path, handle)) = candidate else {
            continue;
        };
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
    fn anchors_or_unpaired_components_do_not_replace_the_fallback() {
        let mut scene = WorldAsset::new(World::new());
        scene
            .world
            .spawn((Name::new(anchor::NOZZLE), Transform::default()));
        assert!(!has_drawable_primitive(&scene));
        // A mesh on one node and a material on another still draw nothing.
        let primitive = scene.world.spawn(Mesh3d::default()).id();
        scene
            .world
            .spawn(MeshMaterial3d::<StandardMaterial>::default());
        assert!(!has_drawable_primitive(&scene));
        scene
            .world
            .entity_mut(primitive)
            .insert(MeshMaterial3d::<StandardMaterial>::default());
        assert!(has_drawable_primitive(&scene));
    }

    #[test]
    fn reversing_before_ready_keeps_the_same_near_model_and_updates_only_art_scale() {
        use bevy::asset::{AssetApp, AssetPlugin};
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<WorldAsset>()
            .add_plugins(RegistryPlugin);
        let slot = ModelSlot::new("reference", "near.glb").with_lod("far.glb", 100.);
        let game_pose = Transform::from_xyz(8., 7., 6.);
        let root = app.world_mut().spawn((slot, game_pose, ModelReady)).id();
        let fallback = app
            .world_mut()
            .spawn((
                ChildOf(root),
                ModelFallback,
                Visibility::Hidden,
                Transform::IDENTITY,
            ))
            .id();
        let shown = app
            .world_mut()
            .spawn((
                ChildOf(root),
                ImportedModel {
                    slot: root,
                    path: slot.path,
                },
                Transform::IDENTITY,
                Visibility::Inherited,
            ))
            .id();
        let pending = app
            .world_mut()
            .spawn((
                ChildOf(root),
                ImportedModel {
                    slot: root,
                    path: "far.glb",
                },
                Transform::IDENTITY,
                Visibility::Hidden,
            ))
            .id();
        app.world_mut().entity_mut(root).insert(Binding {
            key: Some(slot.key),
            shown: Some((shown, slot.path)),
            pending: Some((pending, "far.glb")),
        });
        app.world_mut()
            .spawn((MainCamera, GlobalTransform::IDENTITY));

        app.update();
        assert!(app.world().get_entity(pending).is_err());
        assert_eq!(
            app.world().get::<Binding>(root).unwrap().shown,
            Some((shown, slot.path))
        );
        assert!(app.world().get::<Binding>(root).unwrap().pending.is_none());
        let new_scale = Vec3::new(1.5, 2., 0.75);
        app.world_mut()
            .entity_mut(root)
            .insert(slot.with_scale(new_scale));
        app.update();
        assert_eq!(
            app.world().get::<Transform>(shown).unwrap().scale,
            new_scale
        );
        assert_eq!(app.world().get::<Transform>(root), Some(&game_pose));
        assert_eq!(
            app.world().get::<Transform>(fallback),
            Some(&Transform::IDENTITY)
        );
        assert_eq!(
            app.world().get::<Visibility>(fallback),
            Some(&Visibility::Hidden)
        );
        assert!(app.world().get::<ModelReady>(root).is_some());
        // No unnecessary reload/respawn, even after changing scale.
        assert_eq!(app.world().resource::<ModelRegistry>().cached_count(), 0);
    }

    #[test]
    fn two_boundaries_hold_and_allow_direct_jumps() {
        let slot = ModelSlot::new("x", "a")
            .with_lod("b", 10.)
            .with_lod("c", 20.);
        for (distance, current, expected) in [
            (24., "a", "c"),
            (18., "c", "c"),
            (16., "c", "b"),
            (10., "c", "b"),
            (8., "c", "a"),
            (22., "b", "b"),
            (24., "b", "c"),
        ] {
            assert_eq!(slot.desired(distance, Some(current)), expected);
        }
    }

    #[test]
    fn lod_bleibt_im_hysteresebereich_stabil() {
        let slot = ModelSlot::new("x", "base.glb").with_lod("lod.glb", 100.);
        assert_eq!(slot.desired(108., Some("base.glb")), "base.glb");
        assert_eq!(slot.desired(116., Some("base.glb")), "lod.glb");
        assert_eq!(slot.desired(90., Some("lod.glb")), "lod.glb");
        assert_eq!(slot.desired(84., Some("lod.glb")), "base.glb");
    }
}
