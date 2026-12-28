//! E244 actual native entry ECS/asset proof, without GPU. The same renderer
//! and GLB world instance loader used by the globe entry run in one App.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_decor_entry.rs"]
mod global_decor_entry;
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_runtime.rs"]
mod global_decor_runtime;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
#[path = "../src/forest_planet/global_masonry.rs"]
mod global_masonry;
#[path = "../src/forest_planet/global_streaming_render.rs"]
mod global_streaming_render;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_global_layout.rs"]
mod preview_global_layout;
#[path = "../src/forest_planet/preview_global_roads.rs"]
mod preview_global_roads;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
fn main() {}
#[cfg(test)]
mod integration {
    use super::*;
    use bevy::{
        animation::AnimationPlugin, asset::AssetPlugin, gltf::GltfPlugin, image::ImagePlugin,
        math::DVec3, mesh::MeshPlugin, prelude::*, transform::TransformPlugin,
        world_serialization::WorldSerializationPlugin,
    };
    use global_decor_entry::*;
    use global_decor_render::{DecorApproachStep, DecorIdentity, DecorMaterials, DecorScene};
    use global_decor_stream::{DecorId, DecorSettings};
    use global_streaming_render::*;
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_streaming_mesh::LocalFrame;
    use std::{path::PathBuf, sync::Arc, time::Duration};
    use streaming::StreamingSettings;
    use terrain::ForestTerrain;
    // CPU-only same Bevy conversion as PbrPlugin's private glTF extension.
    // Actual GLB loader owns source materials and labels; no fake handles,
    // no default painted mesh substitution, no RenderApp/GPU initialization.
    #[derive(Clone)]
    struct CpuGltfPbr;
    impl bevy::gltf::extensions::GltfExtensionHandler for CpuGltfPbr {
        fn dyn_clone(&self) -> Box<dyn bevy::gltf::extensions::ErasedGltfExtensionHandler> {
            Box::new(self.clone())
        }
        fn on_root(
            &mut self,
            ctx: &mut bevy::asset::LoadContext<'_>,
            _: &bevy::gltf::gltf::Gltf,
            _: &bevy::gltf::GltfLoaderSettings,
        ) {
            ctx.add_labeled_asset(
                format!("{}/std", bevy::gltf::GltfAssetLabel::DefaultMaterial),
                bevy::pbr::gltf::standard_material_from_gltf_material(
                    &bevy::gltf::GltfMaterial::default(),
                ),
            );
        }
        fn on_material(
            &mut self,
            ctx: &mut bevy::asset::LoadContext<'_>,
            _: &bevy::gltf::gltf::Material,
            _: Handle<bevy::gltf::GltfMaterial>,
            mat: &bevy::gltf::GltfMaterial,
            label: &str,
        ) {
            ctx.add_labeled_asset(
                format!("{label}/std"),
                bevy::pbr::gltf::standard_material_from_gltf_material(mat),
            );
        }
        fn on_spawn_mesh_and_material(
            &mut self,
            ctx: &mut bevy::asset::LoadContext<'_>,
            _: &bevy::gltf::gltf::Primitive,
            _: &bevy::gltf::gltf::Mesh,
            _: &bevy::gltf::gltf::Material,
            e: &mut bevy::ecs::world::EntityWorldMut,
            label: &str,
        ) {
            e.insert(MeshMaterial3d(
                ctx.get_label_handle::<StandardMaterial>(format!("{label}/std")),
            ));
        }
    }
    #[derive(Resource, Default)]
    struct Preparation(bool);
    fn ready_geometry(world: &World, scene: Entity, _: &DecorScene) -> bool {
        if !world.resource::<Preparation>().0 {
            return false;
        }
        let assets = world.resource::<Assets<Mesh>>();
        let materials = world.resource::<Assets<StandardMaterial>>();
        let images = world.resource::<Assets<Image>>();
        let mut stack = vec![scene];
        let mut count = 0;
        while let Some(e) = stack.pop() {
            if let Some(h) = world.get::<Mesh3d>(e) {
                count += 1;
                if !assets.get(&h.0).is_some_and(|m| m.count_vertices() > 0)
                    || !world
                        .get::<MeshMaterial3d<StandardMaterial>>(e)
                        .is_some_and(|m| {
                            materials.get(&m.0).is_some_and(|m| {
                                let mut all = true;
                                bevy::asset::VisitAssetDependencies::visit_dependencies(
                                    m,
                                    &mut |id| {
                                        all &= id.try_typed::<Image>().ok().is_some_and(|img| {
                                            images.get(img).is_some_and(|img| {
                                                img.texture_descriptor.size.width > 0
                                                    && img.texture_descriptor.size.height > 0
                                            })
                                        });
                                    },
                                );
                                all
                            })
                        })
                {
                    return false;
                }
            }
            if let Some(children) = world.get::<Children>(e) {
                stack.extend(children.iter());
            }
        }
        count > 0
    }
    fn frame(t: &ForestTerrain, q: DVec3) -> LocalFrame {
        LocalFrame::from_radial(t.ground_position(q).unwrap(), q).unwrap()
    }
    #[test]
    fn actual_entry_two_observers_assets_revision_rebase_and_unload() {
        let root = std::env::var_os("FOREST_DECOR_ASSET_ROOT")
            .or_else(|| std::env::var_os("FOREST_ASSET_ROOT"))
            .map(PathBuf::from)
            .expect("verified staged GLBs");
        let terrain = Arc::new(ForestTerrain::new(42, 2000.).unwrap());
        let layout =
            Arc::new(ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap());
        let home = *layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let q = home.direction;
        let peer = layout
            .villages()
            .iter()
            .min_by(|a, b| a.direction.dot(q).total_cmp(&b.direction.dot(q)))
            .unwrap()
            .direction;
        let first_view = GlobalEntryView::new(q, Some(peer), frame(&terrain, q)).unwrap();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin {
                file_path: root.to_string_lossy().into_owned(),
                ..default()
            },
            TransformPlugin,
            WorldSerializationPlugin,
            MeshPlugin,
            ImagePlugin::default(),
            AnimationPlugin,
            GltfPlugin::default(),
            GlobalDecorEntryPlugin,
        ));
        app.init_asset::<StandardMaterial>()
            .register_type::<MeshMaterial3d<StandardMaterial>>()
            .register_type::<Mesh3d>()
            .register_type::<Name>()
            .register_type::<Transform>()
            .register_type::<GlobalTransform>()
            .register_type::<ChildOf>()
            .register_type::<Children>()
            .register_type::<Visibility>()
            .register_type::<InheritedVisibility>()
            .register_type::<ViewVisibility>()
            .register_type::<bevy::camera::primitives::Aabb>()
            .register_type::<bevy::gltf::GltfExtras>()
            .register_type::<bevy::gltf::GltfSceneExtras>()
            .register_type::<bevy::gltf::GltfSceneName>()
            .register_type::<bevy::gltf::GltfMeshExtras>()
            .register_type::<bevy::gltf::GltfMeshName>()
            .register_type::<bevy::gltf::GltfMaterialExtras>()
            .register_type::<bevy::gltf::GltfMaterialName>()
            .register_type::<bevy::animation::AnimationTargetId>()
            .register_type::<bevy::animation::AnimatedBy>()
            .register_type::<AnimationPlayer>()
            .init_resource::<Preparation>();
        app.world_mut()
            .resource_mut::<bevy::gltf::extensions::GltfExtensionHandlers>()
            .0
            .write_blocking()
            .push(Box::new(CpuGltfPbr));
        // RenderPlugin normally registers the preregistered real ImageLoader.
        // Explicit CPU registration is required for external PNG dependencies.
        app.register_asset_loader(bevy::image::ImageLoader::new(
            bevy::image::CompressedImageFormats::NONE,
        ));
        app.finish();
        app.cleanup();
        let (surface, step) = {
            let mut m = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
            (
                GlobalStreamMaterials {
                    earth: m.add(StandardMaterial::default()),
                    water: m.add(StandardMaterial::default()),
                },
                m.add(StandardMaterial::default()),
            )
        };
        let sentinel = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(Mesh::from(Cuboid::new(1., 1., 1.)));
        let mats = DecorMaterials {
            cube: sentinel.clone(),
            step,
        };
        let stream = StreamingSettings {
            near_m: 60.,
            mid_m: 110.,
            far_m: 175.,
            lod_hysteresis_m: 8.,
            retain_hysteresis_m: 20.,
            max_resident_chunks: 80,
            max_query_chunks: 400,
            max_loads_per_update: 8,
            max_lod_updates_per_update: 8,
            ..default()
        };
        let mut decor = DecorSettings::globe_preview();
        decor.vegetation.max_resident = 12;
        decor.villages.max_resident = 1;
        decor.roads.max_resident = 24;
        let budget = GlobalStreamBudget {
            max_builds_per_tick: 5,
            max_stages_per_tick: 5,
            max_activation_groups_per_tick: 5,
            inline_builds: true,
        };
        GlobalDecorEntry::install(
            app.world_mut(),
            15,
            terrain.clone(),
            layout.clone(),
            stream,
            decor,
            budget,
            first_view,
            surface.clone(),
            mats.clone(),
            ready_geometry,
        )
        .unwrap();
        assert!(
            GlobalDecorEntry::install(
                app.world_mut(),
                16,
                terrain.clone(),
                layout.clone(),
                stream,
                decor,
                budget,
                first_view,
                surface,
                mats,
                ready_geometry
            )
            .is_err()
        );
        app.update();
        let key = {
            let entry = app.world().resource::<GlobalDecorEntry>();
            assert!(entry.status().error.is_none(), "{:?}", entry.status().error);
            assert_eq!(entry.decor().visible_roots(), 0);
            assert!(!entry.local_ready(8.));
            entry.pending_presentation().unwrap().unwrap().key
        };
        // Exercise the caller revision handshake after building the exact joined road geometry. Habitat material itself is a native caller gate.
        let patch = app
            .world()
            .resource::<GlobalDecorEntry>()
            .pending_presentation()
            .unwrap()
            .unwrap();
        assert!(patch.layout.roads.len() > 0 && patch.layout.villages.len() > 0);
        let road =
            preview_global_roads::road_mesh(&terrain, &layout, &patch.layout, patch.frame).unwrap();
        assert!(road.count_vertices() > 0);
        assert!(
            app.world_mut()
                .resource_mut::<GlobalDecorEntry>()
                .acknowledge_presentation(key)
        );
        // At least one real WorldInstance was instantiated while the caller
        // gate is held closed. Loaded is not the same as visible/ready.
        let mut hidden_loaded = false;
        for _ in 0..400 {
            app.update();
            let w = app.world_mut();
            let mut query = w.query::<(
                Entity,
                &DecorScene,
                &bevy::world_serialization::WorldAssetRoot,
                &bevy::world_serialization::WorldInstance,
            )>();
            hidden_loaded = query.iter(w).any(|(e, _, h, i)| {
                w.resource::<AssetServer>()
                    .is_loaded_with_dependencies(h.0.id())
                    && w.resource::<bevy::world_serialization::WorldInstanceSpawner>()
                        .instance_is_ready(**i)
                    && w.get::<Visibility>(e) == Some(&Visibility::Hidden)
            });
            assert_eq!(w.resource::<GlobalDecorEntry>().decor().visible_roots(), 0);
            if hidden_loaded {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            hidden_loaded,
            "expected actual hidden loaded GLB instance before gate"
        );
        app.world_mut().resource_mut::<Preparation>().0 = true;
        fn settle(app: &mut App, both: bool) {
            for _ in 0..1800 {
                app.update();
                let e = app.world().resource::<GlobalDecorEntry>();
                assert!(e.status().error.is_none(), "{:?}", e.status().error);
                assert!(e.stream().active_count() <= 80 && e.stream().staged_count() <= 80);
                assert!(e.decor().resident_roots() <= 16);
                if e.status().local_terrain_ready
                    && (!both || e.peer_terrain_ready() == Some(true))
                    && e.decor().visible_roots() > 0
                    && e.decor().pending_scenes() == 0
                    && e.stream().active_count() == e.stream().state().resident_count()
                    && e.stream().staged_count() == 0
                    && e.stream().stats().pending_logical_loads == 0
                    && e.stream().stats().pending_logical_lod_changes == 0
                {
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let w = app.world_mut();
            let mut query = w.query::<(
                Entity,
                &Name,
                &DecorScene,
                &bevy::world_serialization::WorldAssetRoot,
            )>();
            for (scene, name, desc, h) in query.iter(w) {
                let mut stack = vec![scene];
                let mut meshes = 0;
                let mut missing_mesh = 0;
                let mut missing_material = 0;
                while let Some(e) = stack.pop() {
                    if let Some(h) = w.get::<Mesh3d>(e) {
                        meshes += 1;
                        if !w
                            .resource::<Assets<Mesh>>()
                            .get(&h.0)
                            .is_some_and(|m| m.count_vertices() > 0)
                        {
                            missing_mesh += 1;
                        }
                        if !w
                            .get::<MeshMaterial3d<StandardMaterial>>(e)
                            .is_some_and(|h| {
                                w.resource::<Assets<StandardMaterial>>().get(&h.0).is_some()
                            })
                        {
                            missing_material += 1;
                        }
                    }
                    if let Some(children) = w.get::<Children>(e) {
                        stack.extend(children.iter());
                    }
                }
                eprintln!(
                    "E244_PENDING {:?} {name:?} vis={:?} load={:?} inst={:?} meshes={meshes} missing_mesh={missing_mesh} missing_material={missing_material}",
                    desc,
                    w.get::<Visibility>(scene),
                    w.resource::<AssetServer>().get_load_states(h.0.id()),
                    w.get::<bevy::world_serialization::WorldInstance>(scene)
                        .map(|i| w
                            .resource::<bevy::world_serialization::WorldInstanceSpawner>()
                            .instance_is_ready(**i))
                );
            }
            let e = app.world().resource::<GlobalDecorEntry>();
            panic!(
                "real assets did not settle: {:?} visible={} pending={} stream={:?}",
                e.status().error,
                e.decor().visible_roots(),
                e.decor().pending_scenes(),
                e.stream().stats()
            );
        }
        settle(&mut app, true);
        let (before, old_mesh, old_entity, old_roots, old_owned) = {
            let world = app.world();
            let e = world.resource::<GlobalDecorEntry>();
            assert!(e.local_ready(8.));
            assert!(e.peer_terrain_ready() == Some(true));
            let cell = e.stream().state().grid().cell_for(q).unwrap();
            let ent = e.stream().active_entities(cell).unwrap().0;
            let roots = e
                .decor()
                .residents()
                .filter(|x| !matches!(x.id(), DecorId::Road(_)))
                .map(|x| (x.id(), e.decor().root(x.id()).unwrap()))
                .collect::<Vec<_>>();
            let step_count = roots
                .iter()
                .flat_map(|(_, root)| {
                    world
                        .get::<Children>(*root)
                        .into_iter()
                        .flat_map(|x| x.iter())
                })
                .filter(|x| world.get::<DecorApproachStep>(*x).is_some())
                .count();
            assert!(step_count > 0);
            println!(
                "E244_ENTRY_ACTUAL loaded={} roots={} steps={} active_chunks={}",
                e.decor().visible_roots(),
                roots.len(),
                step_count,
                e.stream().active_count()
            );
            (
                e.stream().stats().total_built,
                world.get::<Mesh3d>(ent).unwrap().0.id(),
                ent,
                roots,
                e.stream().stats().owned_mesh_assets,
            )
        };
        // Same observer, origin rebase (not a new world/terrain tessellation).
        let rebased = GlobalEntryView::new(
            q,
            Some(peer),
            frame(&terrain, q)
                .with_origin(frame(&terrain, q).origin_body() + DVec3::new(900., 20., 10.))
                .unwrap(),
        )
        .unwrap();
        app.world_mut()
            .resource_mut::<GlobalDecorEntry>()
            .set_view(rebased)
            .unwrap();
        assert!(!app.world().resource::<GlobalDecorEntry>().local_ready(8.));
        app.update();
        {
            let w = app.world();
            let e = w.resource::<GlobalDecorEntry>();
            assert_eq!(w.get::<Mesh3d>(old_entity).unwrap().0.id(), old_mesh);
            assert_eq!(e.stream().stats().total_built, before);
            assert_eq!(e.stream().stats().owned_mesh_assets, old_owned);
            assert_eq!(e.decor().presentation_key(), Some(key));
            assert!(
                old_roots
                    .iter()
                    .all(|(id, root)| e.decor().root(*id) == Some(*root))
            );
            assert!(e.pending_presentation().unwrap().is_none());
        }
        // Swap local/peer, actually evict old region by dropping old peer.
        let next = GlobalEntryView::new(peer, None, frame(&terrain, peer)).unwrap();
        app.world_mut()
            .resource_mut::<GlobalDecorEntry>()
            .set_view(next)
            .unwrap();
        app.update();
        assert!(
            !app.world_mut()
                .resource_mut::<GlobalDecorEntry>()
                .acknowledge_presentation(key)
        );
        let new_key = app
            .world()
            .resource::<GlobalDecorEntry>()
            .pending_presentation()
            .unwrap()
            .unwrap()
            .key;
        assert_ne!(key, new_key);
        app.world_mut()
            .resource_mut::<GlobalDecorEntry>()
            .acknowledge_presentation(new_key);
        settle(&mut app, false);
        {
            let w = app.world();
            let e = w.resource::<GlobalDecorEntry>();
            assert!(e.peer_terrain_ready().is_none());
            assert!(
                old_roots
                    .iter()
                    .all(|(_, root)| w.get_entity(*root).is_err())
            );
            assert!(w.get_entity(old_entity).is_err());
            assert!(w.resource::<Assets<Mesh>>().get(old_mesh).is_none());
        }
        GlobalDecorEntry::uninstall(app.world_mut()).unwrap();
        assert!(!app.world().contains_resource::<GlobalDecorEntry>());
        let w = app.world_mut();
        assert_eq!(
            w.query_filtered::<Entity, With<DecorIdentity>>()
                .iter(w)
                .count(),
            0
        );
        assert_eq!(
            w.query_filtered::<Entity, With<GlobalStreamChunkPart>>()
                .iter(w)
                .count(),
            0
        );
        assert!(w.resource::<Assets<Mesh>>().get(&sentinel).is_some());
    }
}
