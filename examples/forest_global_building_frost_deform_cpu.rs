//! E245 real GLB opaque normal-deformation and icicle anchor contract.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_building_frost_deform.rs"]
mod global_building_frost_deform;
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_runtime.rs"]
mod global_decor_runtime;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
#[path = "../src/forest_planet/global_frost_scene.rs"]
mod global_frost_scene;
#[path = "../src/forest_planet/global_object_frost.rs"]
mod global_object_frost;
#[path = "../src/forest_planet/global_vegetation_caps.rs"]
mod global_vegetation_caps;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_aim.rs"]
mod preview_aim;
#[path = "../src/forest_planet/preview_global_layout.rs"]
mod preview_global_layout;
#[path = "../src/forest_planet/preview_scene_contact.rs"]
mod preview_scene_contact;
#[path = "../src/forest_planet/preview_snow_coverage.rs"]
mod preview_snow_coverage;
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
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;

fn main() {}
#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        animation::AnimationPlugin,
        asset::AssetPlugin,
        ecs::system::SystemState,
        gltf::GltfPlugin,
        image::ImagePlugin,
        math::DVec3,
        mesh::{MeshPlugin, VertexAttributeValues},
        prelude::*,
        transform::TransformPlugin,
        world_serialization::WorldSerializationPlugin,
    };
    use global_building_frost_deform::*;
    use global_decor_render::DecorMaterials;
    use global_decor_runtime::GlobalDecorRuntime;
    use global_decor_stream::DecorSettings;
    use global_frost_scene::*;
    use global_object_frost::*;
    use global_vegetation_caps::GlobalVegetationCaps;
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_aim::AimRay;
    use preview_scene_contact::{SceneContactQuery, SceneContactTag};
    use preview_streaming_mesh::LocalFrame;
    use std::{path::PathBuf, time::Duration};
    use terrain::ForestTerrain;
    use thaw::{FINE_FACE_RESOLUTION, FrostSurface};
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

    fn app_with_assets(root: PathBuf) -> App {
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
            .register_type::<AnimationPlayer>();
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

        app
    }
    // CPU fixture has no GPU visibility extraction. Explicitly propagate the
    // real active instance's inherited flags before running the production
    // bridge; never mark a pending/hidden subtree visible.
    fn show_tree(w: &mut World, root: Entity, inherited: bool) {
        let own = inherited && w.get::<Visibility>(root) != Some(&Visibility::Hidden);
        let children = w
            .get::<Children>(root)
            .map(|c| c.iter().collect::<Vec<_>>())
            .unwrap_or_default();
        w.entity_mut(root).insert(if own {
            InheritedVisibility::VISIBLE
        } else {
            InheritedVisibility::HIDDEN
        });
        for e in children {
            show_tree(w, e, own);
        }
    }
    fn visible_roots(w: &mut World, d: &GlobalDecorRuntime) {
        for r in d.residents() {
            if let Some(root) = d.root(r.id()) {
                show_tree(w, root, true);
            }
        }
    }
    fn mesh_positions(w: &World, e: Entity) -> Vec<[f32; 3]> {
        let h = &w.get::<Mesh3d>(e).unwrap().0;
        let m = w.resource::<Assets<Mesh>>().get(h).unwrap();
        let VertexAttributeValues::Float32x3(p) = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!("actual source mesh positions")
        };
        p.clone()
    }
    fn cap_colors(w: &World, e: Entity) -> Vec<[f32; 4]> {
        let h = &w.get::<Mesh3d>(e).unwrap().0;
        let m = w.resource::<Assets<Mesh>>().get(h).unwrap();
        let VertexAttributeValues::Float32x4(c) = m.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
        else {
            panic!("actual cap colors")
        };
        c.clone()
    }

    fn ancestor_name(w: &World, e: Entity, prefix: &str) -> bool {
        let mut a = e;
        for _ in 0..64 {
            if w.get::<Name>(a)
                .is_some_and(|n| n.as_str().starts_with(prefix))
            {
                return true;
            }
            let Some(parent) = w.get::<ChildOf>(a) else {
                break;
            };
            a = parent.parent();
        }
        false
    }
    fn positions_for(w: &World, h: &Handle<Mesh>) -> Vec<[f32; 3]> {
        let m = w.resource::<Assets<Mesh>>().get(h).unwrap();
        let VertexAttributeValues::Float32x3(p) = m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!("actual source mesh")
        };
        p.clone()
    }
    fn check_actual_mesh(
        w: &World,
        deform: &GlobalBuildingFrostDeform,
        e: Entity,
    ) -> (usize, usize, f32, f32) {
        let data = mesh_positions(w, e);
        let mut clear = 0;
        let mut frozen = 0;
        let mut normal_error = 0f32;
        let mut tangent_error = 0f32;
        for (i, p) in data.iter().enumerate() {
            let v = deform.vertex_witness(e, i).unwrap();
            assert!(Vec3::from_array(*p).distance(v.current_mesh) < 1e-6);
            let d = v.current_plane.y - v.support_y;
            let expected = (v.rest_plane.y - v.support_y) * v.shown;
            normal_error = normal_error.max((d - expected).abs());
            tangent_error = tangent_error.max(v.current_plane.xz().distance(v.rest_plane.xz()));
            if v.shown == 0. {
                clear += 1;
            }
            if v.shown == 1. {
                frozen += 1;
                assert_eq!(v.current_mesh, v.rest_mesh);
            }
        }
        assert!(normal_error < 2e-5 && tangent_error < 2e-5);
        (clear, frozen, normal_error, tangent_error)
    }
    fn actual_contact(
        w: &mut World,
        frame: LocalFrame,
        ray: AimRay,
    ) -> Result<ObjectContactOutcome, ObjectFrostError> {
        let mut state = SystemState::<SceneContactQuery>::new(w);
        let q = state.get(w).unwrap();
        resolve_object_contact(w, &q, frame, ray, GroundWitness::Miss)
    }
    fn object(out: Result<ObjectContactOutcome, ObjectFrostError>) -> ObjectFrostContact {
        let ObjectContactOutcome::Object(hit) = out.expect("actual object query") else {
            panic!("actual frost surface not hit");
        };
        hit
    }
    fn actual_mark(
        w: &mut World,
        marks: &mut GlobalObjectMarks,
        frame: LocalFrame,
        ray: AimRay,
    ) -> ObjectFrostContact {
        let mut state = SystemState::<SceneContactQuery>::new(w);
        let q = state.get(w).unwrap();
        let r = marks
            .confirm_reachable(w, &q, frame, ray, GroundWitness::Miss, 0.35, 0.04)
            .unwrap();
        assert!(r.changed);
        object(Ok(r.outcome))
    }
    fn actual_ray_for_mesh(w: &mut World, frame: LocalFrame, e: Entity, ice: bool) -> AimRay {
        let h = w.get::<Mesh3d>(e).unwrap().0.clone();
        let m = w.resource::<Assets<Mesh>>().get(&h).unwrap();
        let p = mesh_positions(w, e);
        let indices = m
            .indices()
            .map_or_else(|| (0..p.len()).collect::<Vec<_>>(), |i| i.iter().collect());
        let tr = *w.get::<GlobalTransform>(e).unwrap();
        let axis = (tr.transform_point(Vec3::Y) - tr.translation()).normalize();
        let mut candidates = indices
            .chunks_exact(3)
            .filter_map(|t| {
                let a = Vec3::from_array(p[t[0]]);
                let b = Vec3::from_array(p[t[1]]);
                let c = Vec3::from_array(p[t[2]]);
                if (b - a).cross(c - a).length_squared() < 1e-10 {
                    return None;
                }
                let center = (a + b + c) / 3.;
                if !ice && (center.x.abs() > 1.5 || center.z.abs() > 1.) {
                    return None;
                }
                if ice && center.y > -0.5 {
                    return None;
                }
                Some(center)
            })
            .collect::<Vec<_>>();
        candidates.sort_by(|a, b| {
            if ice {
                a.y.total_cmp(&b.y)
            } else {
                b.y.total_cmp(&a.y)
            }
        });
        for center in candidates {
            let target = tr.transform_point(center);
            let dir = if ice { axis } else { -axis };
            let ray = AimRay::new(target - dir * 0.4, dir, 1.0).unwrap();
            if matches!(actual_contact(w,frame,ray),Ok(ObjectContactOutcome::Object(hit)) if hit.geometry.mesh==e)
            {
                return ray;
            }
        }
        panic!("no actual reachable authored ray");
    }
    fn shifted_ray(ray: AimRay, old: LocalFrame, new: LocalFrame) -> AimRay {
        let origin = new
            .body_to_local(old.local_to_body(ray.origin().as_dvec3()))
            .as_vec3();
        let body = old.local_to_body(ray.direction().as_dvec3()) - old.origin_body();
        AimRay::new(origin, new.vector_to_local(body).as_vec3(), ray.reach_m()).unwrap()
    }
    fn verify_stable_hit(
        first: ObjectFrostContact,
        after: ObjectFrostContact,
        ray: AimRay,
        frame: LocalFrame,
        min_shift: f64,
    ) -> (f64, f64) {
        let canonical_error = first.site.body_point.distance(after.site.body_point);
        let shift = first.live_body_point.distance(after.live_body_point);
        assert!(
            canonical_error < 0.0005,
            "canonical rest drift {canonical_error}"
        );
        assert!(
            first
                .site
                .object_point_m
                .distance(after.site.object_point_m)
                < 0.0005
        );
        assert!(shift > min_shift, "live geometry did not move: {shift}");
        assert!(
            after
                .live_body_point
                .distance(frame.local_to_body(ray.point_at(after.distance_m).as_dvec3()))
                < 0.001
        );
        assert!(after.live_body_point.distance(after.site.body_point) > min_shift);
        (canonical_error, shift)
    }
    #[test]
    fn actual_roof_snow_shrinks_locally_and_icicle_retracts_without_shared_asset_changes() {
        let assets = std::env::var_os("FOREST_DECOR_ASSET_ROOT")
            .or_else(|| std::env::var_os("FOREST_ASSET_ROOT"))
            .map(PathBuf::from)
            .expect("existing staged GLBs");
        let mut app = app_with_assets(assets);
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let home = *layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let mut settings = DecorSettings::globe_preview();
        settings.villages.max_resident = 1;
        settings.vegetation.max_resident = 4;
        settings.roads.max_resident = 8;
        let mut decor = GlobalDecorRuntime::new(&layout, &t, settings).unwrap();
        let step = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial::default());
        let snow = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial::default());
        let cube = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(Mesh::from(Cuboid::new(1., 1., 1.)));
        let mats = DecorMaterials { cube, step };
        let frame = LocalFrame::from_radial(home.ground_position, home.direction).unwrap();
        let mut input = FrostSceneInput {
            frame,
            observer_body: home.ground_position,
            dt_s: 0.,
            building_vertex_budget: MAX_OBJECT_VERTEX_SAMPLES,
        };
        let mut caps = GlobalVegetationCaps::default();
        let mut marks = GlobalObjectMarks::default();
        let mut deform = GlobalBuildingFrostDeform::default();
        decor
            .tick(app.world_mut(), &layout, &t, home.direction, frame, &mats)
            .unwrap();
        for _ in 0..1800 {
            app.update();
            decor
                .tick(app.world_mut(), &layout, &t, home.direction, frame, &mats)
                .unwrap();
            if decor.pending_scenes() == 0 && decor.visible_roots() > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(decor.pending_scenes(), 0);
        app.update();
        visible_roots(app.world_mut(), &decor);
        let ready = sync_frost_scene(
            app.world_mut(),
            &decor,
            &mut caps,
            &marks,
            input,
            &snow,
            |_, _, _| true,
            opaque_building_coverage,
        )
        .unwrap();
        let initial = deform.sync(
            app.world_mut(),
            &decor,
            &marks,
            frame,
            &ready.building_reads,
            0.,
        );
        assert!(
            initial.roofs >= 2 && initial.icicles > 2 && initial.owned_meshes == 0,
            "{initial:?}"
        );
        let roof = ready
            .building_reads
            .iter()
            .find(|r| ancestor_name(app.world(), r.geometry.mesh, "Frost_Dach_00"))
            .unwrap()
            .geometry;
        let other = ready
            .building_reads
            .iter()
            .find(|r| {
                r.geometry.id == roof.id
                    && ancestor_name(app.world(), r.geometry.mesh, "Frost_Dach_01")
            })
            .unwrap()
            .geometry;
        let ice = ready
            .building_reads
            .iter()
            .find(|r| {
                r.geometry.id == roof.id
                    && ancestor_name(app.world(), r.geometry.mesh, "Eiszapfen_000")
            })
            .unwrap()
            .geometry;
        // Repeated ACTUAL same ray on partially shrunken roof and ice.
        // Old behavior would write the live point as the next mark center.
        let roof_ray = actual_ray_for_mesh(app.world_mut(), frame, roof.mesh, false);
        let ice_ray = actual_ray_for_mesh(app.world_mut(), frame, ice.mesh, true);
        let roof_before = actual_mark(app.world_mut(), &mut marks, frame, roof_ray);
        let ice_before = actual_mark(app.world_mut(), &mut marks, frame, ice_ray);
        let initial_marks = marks.snapshot();
        assert_eq!(initial_marks.entries.len(), 2);
        let read = sync_frost_scene(
            app.world_mut(),
            &decor,
            &mut caps,
            &marks,
            input,
            &snow,
            |id, e, rev| deform.wants_source_read(id, e, rev),
            opaque_building_coverage,
        )
        .unwrap();
        deform.sync(
            app.world_mut(),
            &decor,
            &marks,
            frame,
            &read.building_reads,
            0.1,
        );
        let roof_after = object(actual_contact(app.world_mut(), frame, roof_ray));
        let ice_after = object(actual_contact(app.world_mut(), frame, ice_ray));
        let (roof_error, roof_shift) =
            verify_stable_hit(roof_before, roof_after, roof_ray, frame, 0.01);
        let (ice_error, ice_shift) =
            verify_stable_hit(ice_before, ice_after, ice_ray, frame, 0.005);
        let roof_rehit = actual_mark(app.world_mut(), &mut marks, frame, roof_ray);
        let ice_rehit = actual_mark(app.world_mut(), &mut marks, frame, ice_ray);
        assert_eq!(roof_rehit.site, roof_after.site);
        assert_eq!(ice_rehit.site, ice_after.site);
        let repeated = marks.snapshot();
        assert_eq!(
            repeated.entries.len(),
            2,
            "must grow existing marks, not append at shrunk coordinates"
        );
        assert!(
            repeated
                .entries
                .iter()
                .zip(&initial_marks.entries)
                .all(|(a, b)| a.id == b.id
                    && a.point_m.distance(b.point_m) < 0.0005
                    && a.radius_m > b.radius_m)
        );
        let map = app
            .world()
            .get::<DeformedObjectRestMap>(roof.mesh)
            .unwrap()
            .clone();
        app.world_mut()
            .entity_mut(roof.mesh)
            .remove::<DeformedObjectRestMap>();
        assert!(matches!(
            actual_contact(app.world_mut(), frame, roof_ray),
            Err(ObjectFrostError::AuthorityChanged)
        ));
        let wrong = app
            .world()
            .get::<DeformedObjectRestMap>(ice.mesh)
            .unwrap()
            .clone();
        app.world_mut().entity_mut(roof.mesh).insert(wrong);
        assert!(matches!(
            actual_contact(app.world_mut(), frame, roof_ray),
            Err(ObjectFrostError::AuthorityChanged)
        ));
        app.world_mut().entity_mut(roof.mesh).insert(map);
        // Actual render-origin offset and stale-root rejection.
        let shifted = frame
            .with_origin(frame.origin_body() + DVec3::new(17., 8., 12.))
            .unwrap();
        let shifted_roof = shifted_ray(roof_ray, frame, shifted);
        assert!(actual_contact(app.world_mut(), shifted, roof_ray).is_err());
        decor
            .tick(app.world_mut(), &layout, &t, home.direction, shifted, &mats)
            .unwrap();
        app.update();
        visible_roots(app.world_mut(), &decor);
        let rebase_hit = object(actual_contact(app.world_mut(), shifted, shifted_roof));
        assert!(
            rebase_hit
                .site
                .body_point
                .distance(roof_after.site.body_point)
                < 0.0005
        );
        assert!(
            rebase_hit
                .live_body_point
                .distance(roof_after.live_body_point)
                < 0.0005
        );
        println!(
            "GLOBAL_DEFORMED_REHIT roof_live_shift_m={roof_shift:.8} roof_rest_error_m={roof_error:.8} ice_live_shift_m={ice_shift:.8} ice_rest_error_m={ice_error:.8} marks=2 repeat_grows=true stale_rejected=true rebase_same=true"
        );

        // Return same actual original world/source for the full-settlement and
        // real LOD replacement contract below.
        deform.clear(app.world_mut());
        marks = GlobalObjectMarks::default();
        caps.invalidate_marks();
        decor
            .tick(app.world_mut(), &layout, &t, home.direction, frame, &mats)
            .unwrap();
        app.update();
        visible_roots(app.world_mut(), &decor);
        let cold = sync_frost_scene(
            app.world_mut(),
            &decor,
            &mut caps,
            &marks,
            input,
            &snow,
            |id, e, rev| deform.wants_source_read(id, e, rev),
            opaque_building_coverage,
        )
        .unwrap();
        deform.sync(
            app.world_mut(),
            &decor,
            &marks,
            frame,
            &cold.building_reads,
            0.,
        );
        let roof_handle = app.world().get::<Mesh3d>(roof.mesh).unwrap().0.clone();
        let ice_handle = app.world().get::<Mesh3d>(ice.mesh).unwrap().0.clone();
        let ice_initial_visibility = app.world().get::<Visibility>(ice.mesh).copied();
        let other_handle = app.world().get::<Mesh3d>(other.mesh).unwrap().0.clone();
        let original = positions_for(app.world(), &roof_handle);
        let ice_original = positions_for(app.world(), &ice_handle);
        let other_original = positions_for(app.world(), &other_handle);
        // Actual thick authored roof vertex and separate actual icicle tip.
        let roof_i = (0..original.len())
            .filter(|&i| {
                let p = deform.vertex_witness(roof.mesh, i).unwrap().rest_plane;
                p.x.abs() < 1.5 && p.z.abs() < 1.0
            })
            .max_by(|&a, &b| {
                deform
                    .vertex_witness(roof.mesh, a)
                    .unwrap()
                    .rest_plane
                    .y
                    .total_cmp(&deform.vertex_witness(roof.mesh, b).unwrap().rest_plane.y)
            })
            .unwrap();
        let ice_i = (0..ice_original.len())
            .min_by(|&a, &b| {
                deform
                    .vertex_witness(ice.mesh, a)
                    .unwrap()
                    .rest_plane
                    .y
                    .total_cmp(&deform.vertex_witness(ice.mesh, b).unwrap().rest_plane.y)
            })
            .unwrap();
        let r_site = object_site_at_mesh_point(
            app.world(),
            roof.mesh,
            frame,
            Vec3::from_array(original[roof_i]),
        )
        .unwrap();
        let i_site = object_site_at_mesh_point(
            app.world(),
            ice.mesh,
            frame,
            Vec3::from_array(ice_original[ice_i]),
        )
        .unwrap();
        assert!(r_site.object_point_m.distance(i_site.object_point_m) > 0.5);
        let frost = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let before_frost = frost.snapshot();
        // One persisted authoritative small local roof mark, one partial ice
        // mark centered above tip (not a synthetic player contact).
        marks = restore_object_marks_for_layout(
            &layout,
            &t,
            ObjectMarkSnapshot {
                revision: 2,
                entries: vec![
                    ObjectMarkEntry {
                        id: roof.id,
                        point_m: r_site.object_point_m,
                        radius_m: 0.35,
                    },
                    ObjectMarkEntry {
                        id: ice.id,
                        point_m: i_site.object_point_m,
                        radius_m: 0.20,
                    },
                ],
            },
        )
        .unwrap();
        assert!(
            restore_object_marks_for_layout(
                &layout,
                &t,
                ObjectMarkSnapshot {
                    revision: 0,
                    entries: vec![]
                }
            )
            .is_ok()
        );
        assert!(
            restore_object_marks_for_layout(
                &layout,
                &t,
                ObjectMarkSnapshot {
                    revision: 1,
                    entries: vec![]
                }
            )
            .is_err()
        );
        let foreign = ForestTerrain::new(95, 2000.).unwrap();
        assert!(restore_object_marks_for_layout(&layout, &foreign, marks.snapshot()).is_err());
        let mut rejected = marks.snapshot();
        if let global_decor_stream::DecorId::Building(mut id) = rejected.entries[0].id {
            id.seed += 1;
            rejected.entries[0].id = global_decor_stream::DecorId::Building(id);
        }
        assert!(restore_object_marks_for_layout(&layout, &t, rejected).is_err());
        let authority = marks.snapshot();
        let mut updated = BuildingDeformStats::default();
        let mut refinement = 0;
        for _ in 0..5 {
            let read = sync_frost_scene(
                app.world_mut(),
                &decor,
                &mut caps,
                &marks,
                input,
                &snow,
                |id, e, rev| deform.wants_source_read(id, e, rev),
                opaque_building_coverage,
            )
            .unwrap();
            updated = deform.sync(
                app.world_mut(),
                &decor,
                &marks,
                frame,
                &read.building_reads,
                0.1,
            );
            refinement += updated.refined_vertices;
        }
        assert!(
            updated.owned_meshes >= 2 && updated.paired_support_vertices > 0 && refinement > 0,
            "{updated:?}"
        );
        let roof_new = app.world().get::<Mesh3d>(roof.mesh).unwrap().0.clone();
        let ice_new = app.world().get::<Mesh3d>(ice.mesh).unwrap().0.clone();
        assert_ne!(roof_new, roof_handle);
        assert_ne!(ice_new, ice_handle);
        assert_eq!(
            app.world().get::<Mesh3d>(other.mesh).unwrap().0,
            other_handle
        );
        assert_eq!(positions_for(app.world(), &roof_handle), original);
        assert_eq!(positions_for(app.world(), &ice_handle), ice_original);
        assert_eq!(positions_for(app.world(), &other_handle), other_original);
        let (clear, frozen, normal, tangent) = check_actual_mesh(app.world(), &deform, roof.mesh);
        assert!(clear > 0 && frozen > 0);
        let r = deform.vertex_witness(roof.mesh, roof_i).unwrap();
        assert_eq!(r.shown, 0.);
        assert!((r.current_plane.y - r.support_y).abs() < 2e-5);
        let i = deform.vertex_witness(ice.mesh, ice_i).unwrap();
        assert_eq!(i.shown, 0.);
        assert!(i.current_plane.y.abs() < 2e-5);
        assert!(i.current_plane.xz().distance(i.rest_plane.xz()) < 2e-5);
        assert_eq!(
            app.world().get::<Visibility>(ice.mesh),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.world().get::<SceneContactTag>(ice.mesh),
            Some(&SceneContactTag::Ignore)
        );
        let m = app
            .world()
            .get::<MeshMaterial3d<StandardMaterial>>(roof.mesh)
            .unwrap();
        assert!(matches!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(&m.0)
                .unwrap()
                .alpha_mode,
            AlphaMode::Opaque
        ));
        let settled = positions_for(app.world(), &roof_new);
        let shifted = frame
            .with_origin(frame.origin_body() + DVec3::new(17., 8., 12.))
            .unwrap();
        decor
            .tick(app.world_mut(), &layout, &t, home.direction, shifted, &mats)
            .unwrap();
        app.update();
        visible_roots(app.world_mut(), &decor);
        // Headless explicit visibility propagation must retain the actual
        // hidden zero-length icicle rather than reset the source entity.
        input.frame = shifted;
        let read = sync_frost_scene(
            app.world_mut(),
            &decor,
            &mut caps,
            &marks,
            input,
            &snow,
            |id, e, rev| deform.wants_source_read(id, e, rev),
            opaque_building_coverage,
        )
        .unwrap();
        deform.sync(
            app.world_mut(),
            &decor,
            &marks,
            shifted,
            &read.building_reads,
            0.1,
        );
        assert_eq!(app.world().get::<Mesh3d>(roof.mesh).unwrap().0, roof_new);
        assert_eq!(positions_for(app.world(), &roof_new), settled);
        assert_eq!(
            app.world().get::<Visibility>(ice.mesh),
            Some(&Visibility::Hidden)
        );
        assert_eq!(marks.snapshot(), authority);
        assert_eq!(frost.snapshot(), before_frost);
        println!(
            "GLOBAL_BUILDING_DEFORM roof_clear={clear} roof_frozen={frozen} paired_support={} authored_fallback={} refinement={refinement} normal_error_m={normal:.9} tangent_error_m={tangent:.9} ice_anchor=true rebase_same=true shared_assets_unchanged=true",
            updated.paired_support_vertices, updated.authored_datum_vertices
        );
        deform.clear(app.world_mut());
        assert_eq!(app.world().get::<Mesh3d>(roof.mesh).unwrap().0, roof_handle);
        assert_eq!(app.world().get::<Mesh3d>(ice.mesh).unwrap().0, ice_handle);
        assert_eq!(
            app.world().get::<Visibility>(ice.mesh).copied(),
            ice_initial_visibility
        );
        assert!(
            app.world()
                .resource::<Assets<Mesh>>()
                .get(&roof_new)
                .is_none()
        );
        assert!(
            app.world()
                .resource::<Assets<Mesh>>()
                .get(&ice_new)
                .is_none()
        );

        // A historical ledger reload must install the settled source shape
        // immediately at dt=0, not replay freezing/thawing of an old mark.
        visible_roots(app.world_mut(), &decor);
        let fresh = sync_frost_scene(
            app.world_mut(),
            &decor,
            &mut caps,
            &marks,
            input,
            &snow,
            |id, e, rev| deform.wants_source_read(id, e, rev),
            opaque_building_coverage,
        )
        .unwrap();
        let historical = deform.sync(
            app.world_mut(),
            &decor,
            &marks,
            shifted,
            &fresh.building_reads,
            0.,
        );
        assert!(historical.owned_meshes >= 2);
        let historical_handle = app.world().get::<Mesh3d>(roof.mesh).unwrap().0.clone();
        assert_eq!(deform.vertex_witness(roof.mesh, roof_i).unwrap().shown, 0.);
        assert_eq!(positions_for(app.world(), &historical_handle), settled);
        assert_eq!(
            app.world().get::<Visibility>(ice.mesh),
            Some(&Visibility::Hidden)
        );

        // Actual native LOD replacement in the same persistent village:
        // the old derived mesh must be released, new source receives the
        // same historical confirmed region without a thaw replay.
        let old_map = app
            .world()
            .get::<DeformedObjectRestMap>(roof.mesh)
            .unwrap()
            .clone();
        let old_lod = decor.presence(roof.id).unwrap().visible.unwrap();
        let ang = 70. / t.radius_m();
        let far = (home.direction * ang.cos() + home.access_heading * ang.sin()).normalize();
        let far_frame = LocalFrame::from_radial(t.ground_position(far).unwrap(), far).unwrap();
        decor
            .tick(app.world_mut(), &layout, &t, far, far_frame, &mats)
            .unwrap();
        for _ in 0..1800 {
            app.update();
            decor
                .tick(app.world_mut(), &layout, &t, far, far_frame, &mats)
                .unwrap();
            if decor.pending_scenes() == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(decor.pending_scenes(), 0);
        let new_lod = decor.presence(roof.id).unwrap().visible.unwrap();
        assert_ne!(old_lod, new_lod);
        app.update();
        visible_roots(app.world_mut(), &decor);
        input.frame = far_frame;
        input.observer_body = t.ground_position(far).unwrap();
        let reloaded = sync_frost_scene(
            app.world_mut(),
            &decor,
            &mut caps,
            &marks,
            input,
            &snow,
            |id, e, rev| deform.wants_source_read(id, e, rev),
            opaque_building_coverage,
        )
        .unwrap();
        let fresh_roof = reloaded
            .building_reads
            .iter()
            .find(|r| {
                r.geometry.id == roof.id
                    && ancestor_name(app.world(), r.geometry.mesh, "Frost_Dach_00")
            })
            .unwrap()
            .geometry
            .mesh;
        assert_ne!(fresh_roof, roof.mesh);
        let lod_source = app.world().get::<Mesh3d>(fresh_roof).unwrap().0.clone();
        let lod_stats = deform.sync(
            app.world_mut(),
            &decor,
            &marks,
            far_frame,
            &reloaded.building_reads,
            0.,
        );
        assert!(
            app.world()
                .resource::<Assets<Mesh>>()
                .get(&historical_handle)
                .is_none()
        );
        let lod_handle = app.world().get::<Mesh3d>(fresh_roof).unwrap().0.clone();
        assert_ne!(
            lod_handle, lod_source,
            "historical mark must deform new real LOD at dt=0: {lod_stats:?}"
        );
        let (lod_clear, lod_frozen, _, _) = check_actual_mesh(app.world(), &deform, fresh_roof);
        assert!(lod_clear > 0 && lod_frozen > 0);
        let lod_ray = actual_ray_for_mesh(app.world_mut(), far_frame, fresh_roof, false);
        let lod_hit = object(actual_contact(app.world_mut(), far_frame, lod_ray));
        assert_eq!(lod_hit.geometry.mesh, fresh_roof);
        let lod_map = app
            .world()
            .get::<DeformedObjectRestMap>(fresh_roof)
            .unwrap()
            .clone();
        app.world_mut().entity_mut(fresh_roof).insert(old_map);
        assert!(matches!(
            actual_contact(app.world_mut(), far_frame, lod_ray),
            Err(ObjectFrostError::AuthorityChanged)
        ));
        app.world_mut().entity_mut(fresh_roof).insert(lod_map);
        assert_eq!(
            object(actual_contact(app.world_mut(), far_frame, lod_ray)).site,
            lod_hit.site
        );
        println!(
            "GLOBAL_BUILDING_LOD old={old_lod:?} new={new_lod:?} clear={lod_clear} frozen={lod_frozen} settled_dt0=true old_instance_released=true"
        );
        deform.clear(app.world_mut());
        assert_eq!(marks.snapshot(), authority);
    }
}
