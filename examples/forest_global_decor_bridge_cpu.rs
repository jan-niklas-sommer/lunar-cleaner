//! The existing terrain renderer remains a real independent resource; no GPU.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_decor_bridge.rs"]
mod global_decor_bridge;
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_runtime.rs"]
mod global_decor_runtime;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
#[path = "../src/forest_planet/global_masonry.rs"]
mod global_masonry;
#[path = "../src/forest_planet/global_materials.rs"]
mod global_materials;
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
    use global_decor_bridge::*;
    use global_decor_render::{DecorApproachStep, DecorIdentity, DecorMaterials, DecorScene};
    use global_decor_stream::DecorSettings;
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
    fn actual_selected_residents_match_old_filtered_chart() {
        use global_decor_stream::{DecorAnchor, GlobalDecorStream};
        use preview_global_layout::{PatchBasis, PatchBounds, PublishedPatchAnchors, project_patch, project_published_patch};
        use terrain::{ForestTerrainSettings, SelectedPlanetRecipe};
        use bevy::math::DVec2;
        use std::{collections::BTreeSet, time::Instant};
        for version in [None, Some(2)] {
            let settings = ForestLayoutSettings::default();
            let terrain = match version {
                None => ForestTerrain::new(42,2000.).unwrap(),
                Some(version) => ForestTerrain::with_selected_recipe(42,2000.,ForestTerrainSettings::default(),
                    SelectedPlanetRecipe { size_id:1,version,face_resolution:262_144,
                        graph_face_side:settings.graph_face_side,village_count:settings.village_count,
                        additional_links:settings.additional_links,vegetation_subdivisions:settings.vegetation_subdivisions,
                        biome_version:terrain::biome::BIOME_RECIPE_VERSION }).unwrap(),
            };
            let layout = ForestLayout::new(&terrain,settings).unwrap();
            let settings = DecorSettings::globe_preview();
            let mut stream = GlobalDecorStream::new(&layout,&terrain,settings).unwrap();
            let home = layout.villages().iter().find(|v|v.is_homebase).unwrap().direction;
            let mut villages = BTreeSet::new();
            for q in [home,PatchBasis::new(home,2000.).unwrap().direction(DVec2::new(18.,0.)).unwrap(),
                DVec3::Y,DVec3::new(1.,1.,1.)] {
                let delta=stream.update(&layout,&terrain,q).unwrap();
                for v in delta.unloaded_villages {villages.remove(&v);}
                for v in delta.loaded_villages {villages.insert(v.village);}
                let anchors=PublishedPatchAnchors {
                    vegetation:stream.residents().filter_map(|r|match &r.anchor {
                        DecorAnchor::Vegetation(v)=>Some((v.id,*v)), _=>None }).collect(),
                    roads:stream.residents().filter_map(|r|match &r.anchor {
                        DecorAnchor::Road(v)=>Some((v.id,*v)), _=>None }).collect(), villages:villages.clone(),
                };
                let basis=PatchBasis::new(q,2000.).unwrap();
                let bounds=PatchBounds::symmetric(settings.presentation_extent_m(2000.)).unwrap();
                let mut old_times=Vec::new();let mut new_times=Vec::new();
                for _ in 0..3 {
                    let start=Instant::now();
                    let mut full=project_patch(&layout,&terrain,basis,bounds).unwrap();
                    let generated=full.vegetation.len();
                    full.vegetation.retain(|v| anchors.vegetation.contains_key(&v.anchor.id));
                    full.roads.retain(|r| anchors.roads.contains_key(&r.id));
                    full.villages.retain(|v| anchors.villages.contains(&v.anchor.id));
                    old_times.push(start.elapsed().as_secs_f64()*1000.);
                    let start=Instant::now();
                    let actual=project_published_patch(&layout,&terrain,basis,bounds,&anchors).unwrap();
                    new_times.push(start.elapsed().as_secs_f64()*1000.);
                    assert_eq!(actual,full);
                    println!("resident={} generated={} roads={} villages={} cells={}",
                        actual.vegetation.len(),generated,actual.roads.len(),actual.villages.len(),actual.source_cells.len());
                }
                old_times.sort_by(f64::total_cmp);new_times.sort_by(f64::total_cmp);
                println!("version={version:?} median old={:.3}ms new={:.3}ms",old_times[1],new_times[1]);
                let mut malformed=PublishedPatchAnchors {
                    vegetation:anchors.vegetation.clone(),roads:anchors.roads.clone(),villages:anchors.villages.clone(),
                };
                if let Some(id)=malformed.vegetation.keys().next().copied() {
                    malformed.vegetation.get_mut(&id).unwrap().direction=DVec3::ZERO;
                    assert!(project_published_patch(&layout,&terrain,basis,bounds,&malformed).is_err());
                }
                let foreign=ForestTerrain::new(96,2000.).unwrap();
                assert!(project_published_patch(&layout,&foreign,basis,bounds,&anchors).is_err());
            }
        }
    }

    #[test]
    fn actual_existing_stream_decor_joined_revisions_and_rebase() {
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
        let first_frame = frame(&terrain, q);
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
            GlobalStreamingRenderPlugin,
            global_materials::GlobeMaterials,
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

        let mut renderer =
            GlobalStreamRender::new(15, terrain.clone(), stream, first_frame, surface, budget)
                .unwrap();
        renderer.set_observers(&[q, peer]).unwrap();
        app.world_mut().insert_resource(renderer);
        GlobalDecorBridge::install(app.world_mut(), &layout, &terrain, decor, mats.clone())
            .unwrap();
        assert!(
            GlobalDecorBridge::install(app.world_mut(), &layout, &terrain, decor, mats).is_err()
        );
        assert!(
            !app.world()
                .contains_resource::<global_streaming_render::GlobalStreamExclusiveClaim>()
        );
        // Before the existing stream advances no decor readiness is published.
        assert!(
            GlobalDecorBridge::tick_existing(
                app.world_mut(),
                &layout,
                &terrain,
                q,
                first_frame,
                ready_geometry
            )
            .is_err()
        );
        fn tick(
            app: &mut App,
            l: &ForestLayout,
            t: &ForestTerrain,
            q: DVec3,
            f: LocalFrame,
        ) -> global_decor_runtime::DecorRuntimeTick {
            app.update();
            let before = app.world().resource::<GlobalStreamRender>().stats().ticks;
            let tick =
                GlobalDecorBridge::tick_existing(app.world_mut(), l, t, q, f, ready_geometry)
                    .unwrap();
            assert_eq!(
                app.world().resource::<GlobalStreamRender>().stats().ticks,
                before,
                "bridge re-ticked existing stream"
            );
            tick
        }
        let first = tick(&mut app, &layout, &terrain, q, first_frame);
        assert!(first.road_patch_changed && first.habitat_patch_changed);
        let b = app.world().resource::<GlobalDecorBridge>();
        assert_eq!(b.decor().visible_roots(), 0);
        assert!(b.support().buildings().count() > 0);
        assert!(!b.local_ready(q, first_frame, 8.));
        let patch = b.pending_presentation(&layout, &terrain).unwrap().unwrap();
        let original = b.decor().project_presentation(&layout, &terrain).unwrap().unwrap();
        assert_eq!(patch.layout, original.layout);
        assert_eq!(patch.frame, original.frame);
        assert_eq!(patch.key, original.key);
        let initial = b.project_current_single(&layout, &terrain).unwrap().unwrap();
        assert_eq!(initial.layout, original.layout);
        let mut foreign_settings = terrain.settings();
        foreign_settings.moisture_wavelength_m *= 1.1;
        let foreign = ForestTerrain::with_settings(42, 2000., foreign_settings).unwrap();
        assert!(b.project_current_single(&layout, &foreign).is_err());
        let key = patch.key;
        assert!(patch.layout.roads.len() > 0 && patch.layout.vegetation.len() > 0);
        assert_eq!(
            patch
                .layout
                .roads
                .iter()
                .map(|r| r.id)
                .collect::<std::collections::BTreeSet<_>>(),
            b.decor().roads().map(|r| r.id).collect()
        );
        let mut road =
            preview_global_roads::road_mesh(&terrain, &layout, &patch.layout, patch.frame).unwrap();
        assert!(road.count_vertices() > 0);
        let bridge = app.world().resource::<GlobalDecorBridge>();
        assert_eq!(bridge.applied_presentation(), None);
        // Existing real painter writes actual habitat image and joined road UVs.
        let mut painter_state =
            bevy::ecs::system::SystemState::<global_materials::Painter>::new(app.world_mut());
        let road_material = {
            let mut painter = painter_state.get_mut(app.world_mut()).unwrap();
            painter.habitat(&patch.layout, &terrain);
            painter.road(&mut road, patch.frame)
        };
        painter_state.apply(app.world_mut());
        let mask = app
            .world()
            .resource::<Assets<Image>>()
            .iter()
            .find(|(_, i)| i.texture_descriptor.label == Some("E257_habitat"))
            .unwrap()
            .1;
        assert!(mask.data.as_ref().unwrap().iter().any(|&v| v > 0));
        let joined = app.world_mut().resource_mut::<Assets<Mesh>>().add(road);
        let joined_entity = app
            .world_mut()
            .spawn((
                Mesh3d(joined.clone()),
                road_material,
                Transform::default(),
                Visibility::Visible,
            ))
            .id();
        assert!(
            app.world_mut()
                .resource_mut::<GlobalDecorBridge>()
                .acknowledge_presentation(key, first_frame)
        );
        assert!(
            app.world()
                .resource::<GlobalDecorBridge>()
                .pending_presentation(&layout, &terrain)
                .unwrap()
                .is_none()
        );
        let mut hidden = false;
        for _ in 0..400 {
            tick(&mut app, &layout, &terrain, q, first_frame);
            let w = app.world_mut();
            let mut query = w.query::<(
                Entity,
                &DecorScene,
                &bevy::world_serialization::WorldAssetRoot,
                &bevy::world_serialization::WorldInstance,
            )>();
            hidden = query.iter(w).any(|(e, _, h, i)| {
                w.resource::<AssetServer>()
                    .is_loaded_with_dependencies(h.0.id())
                    && w.resource::<bevy::world_serialization::WorldInstanceSpawner>()
                        .instance_is_ready(**i)
                    && w.get::<Visibility>(e) == Some(&Visibility::Hidden)
            });
            assert_eq!(w.resource::<GlobalDecorBridge>().decor().visible_roots(), 0);
            if hidden {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(hidden, "actual GLB loaded while gate closed");
        app.world_mut().resource_mut::<Preparation>().0 = true;
        let mut ready = false;
        for _ in 0..1800 {
            tick(&mut app, &layout, &terrain, q, first_frame);
            let w = app.world();
            let b = w.resource::<GlobalDecorBridge>();
            let s = w.resource::<GlobalStreamRender>();
            assert!(
                s.active_count() <= 80
                    && s.staged_count() <= 80
                    && b.decor().resident_roots() <= 17
            );
            if b.local_ready_current(w, q, first_frame, 8.)
                && b.decor().pending_scenes() == 0
                && b.decor().visible_roots() > 0
                && s.visible_earth_at(w, peer)
                && s.active_count() == s.state().resident_count()
                && s.staged_count() == 0
                && s.stats().pending_logical_loads == 0
                && s.stats().pending_logical_lod_changes == 0
            {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let w = app.world();
        let b = w.resource::<GlobalDecorBridge>();
        let s = w.resource::<GlobalStreamRender>();
        assert!(
            ready,
            "unsettled decor={} pending={} stream={:?} bridge={:?}",
            b.decor().visible_roots(),
            b.decor().pending_scenes(),
            s.stats(),
            b.status()
        );
        let cell = s.state().grid().cell_for(q).unwrap();
        let earth = s.active_entities(cell).unwrap().0;
        let mesh = w.get::<Mesh3d>(earth).unwrap().0.id();
        let builds = s.stats().total_built;
        let roots = b
            .decor()
            .residents()
            .filter_map(|a| b.decor().root(a.id()).map(|e| (a.id(), e)))
            .collect::<Vec<_>>();
        let mut steps = Vec::new();
        for (_, e) in &roots {
            for c in w.get::<Children>(*e).into_iter().flat_map(|x| x.iter()) {
                if w.get::<DecorApproachStep>(c).is_some() {
                    assert_eq!(w.get::<Transform>(c).unwrap().scale, Vec3::ONE);
                    let h = &w.get::<Mesh3d>(c).unwrap().0;
                    let m = w.resource::<Assets<Mesh>>().get(h).unwrap();
                    assert!(m.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
                    steps.push(h.id());
                }
            }
        }
        assert!(!steps.is_empty());
        // Already-set frame without real terrain tick cannot acknowledge a new
        // live view. A subsequent actual native stream tick rebases both.
        let shifted = first_frame
            .with_origin(first_frame.origin_body() + home.access_heading * 12.)
            .unwrap();
        app.world_mut()
            .resource_mut::<GlobalStreamRender>()
            .set_frame(shifted);
        assert!(
            GlobalDecorBridge::tick_existing(
                app.world_mut(),
                &layout,
                &terrain,
                q,
                shifted,
                ready_geometry
            )
            .is_err()
        );
        assert!(
            !app.world()
                .resource::<GlobalDecorBridge>()
                .local_ready(q, shifted, 8.)
        );
        let rebased = tick(&mut app, &layout, &terrain, q, shifted);
        assert!(
            rebased.delta.is_empty()
                && !rebased.habitat_patch_changed
                && !rebased.road_patch_changed
        );
        let w = app.world();
        let b = w.resource::<GlobalDecorBridge>();
        let s = w.resource::<GlobalStreamRender>();
        assert_eq!(s.stats().total_built, builds);
        assert_eq!(w.get::<Mesh3d>(earth).unwrap().0.id(), mesh);
        assert!(roots.iter().all(|(id, e)| b.decor().root(*id) == Some(*e)));
        assert_eq!(b.applied_presentation(), Some(key));
        assert!(b.pending_presentation(&layout, &terrain).unwrap().is_none());
        assert!(b.local_ready_current(w, q, shifted, 8.));
        assert!(!b.local_ready(q, first_frame, 8.));
        let far = (q * (18.0_f64 / 2000.).cos() + home.access_heading * (18.0_f64 / 2000.).sin())
            .normalize();
        let far_frame = frame(&terrain, far);
        {
            let mut s = app.world_mut().resource_mut::<GlobalStreamRender>();
            s.set_observers(&[far, peer]).unwrap();
            s.set_frame(far_frame);
        }
        let changed = tick(&mut app, &layout, &terrain, far, far_frame);
        assert!(changed.road_patch_changed && changed.habitat_patch_changed);
        let b = app.world().resource::<GlobalDecorBridge>();
        let next = b.pending_presentation(&layout, &terrain).unwrap().unwrap();
        let original = b.decor().project_presentation(&layout, &terrain).unwrap().unwrap();
        assert_eq!(next.layout, original.layout);
        assert_eq!(next.frame, original.frame);
        assert_eq!(next.key, original.key);
        assert_ne!(next.key, key);
        assert!(!b.local_ready(far, far_frame, 8.));
        assert!(
            !app.world_mut()
                .resource_mut::<GlobalDecorBridge>()
                .acknowledge_presentation(key, far_frame)
        );
        // Caller doesn't install this revision, so old joined asset remains
        // caller-owned and is not silently removed or acknowledged.
        let active = app.world().resource::<GlobalStreamRender>().active_count();
        let tick_count = app.world().resource::<GlobalStreamRender>().stats().ticks;
        GlobalDecorBridge::uninstall(app.world_mut(), &layout, &terrain).unwrap();
        let w = app.world_mut();
        assert!(!w.contains_resource::<GlobalDecorBridge>());
        assert_eq!(w.resource::<GlobalStreamRender>().active_count(), active);
        assert_eq!(w.resource::<GlobalStreamRender>().stats().ticks, tick_count);
        assert!(
            w.get::<Mesh3d>(joined_entity).is_some()
                && w.resource::<Assets<Mesh>>().get(&joined).is_some()
        );
        assert!(w.resource::<Assets<Mesh>>().get(&sentinel).is_some());
        assert_eq!(
            w.query_filtered::<Entity, With<DecorIdentity>>()
                .iter(w)
                .count(),
            0
        );
        assert!(
            steps
                .iter()
                .all(|id| w.resource::<Assets<Mesh>>().get(*id).is_none())
        );
        println!(
            "E244_EXISTING_STREAM_BRIDGE roots={} steps={} active_chunks={active} stream_tick={tick_count} real_glb=true habitat=true joined_road=true stable_rebase=true stale_ack_refused=true",
            roots.len(),
            steps.len()
        );
    }
}
