//! Real E245 published-scene frost bridge, CPU/ECS with actual asset loader.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_runtime.rs"]
mod global_decor_runtime;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
#[path = "../src/forest_planet/global_frost_scene.rs"]
mod global_frost_scene;
#[path = "../src/forest_planet/global_heat.rs"]
mod global_heat;
#[path = "../src/forest_planet/global_object_frost.rs"]
mod global_object_frost;
#[path = "../src/forest_planet/global_object_heat.rs"]
mod global_object_heat;
#[path = "../src/forest_planet/global_vegetation_caps.rs"]
mod global_vegetation_caps;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_aim.rs"]
mod preview_aim;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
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
    use global_decor_render::{DecorMaterials, DecorScene};
    use global_decor_runtime::GlobalDecorRuntime;
    use global_decor_stream::{DecorId, DecorSettings};
    use global_frost_scene::*;
    use global_object_frost::*;
    use global_object_heat::{
        BodyHeatAim, HeatTarget, PulseOutcome, dispatch_consumed_pulse, resolve_heat_target,
    };
    use global_vegetation_caps::GlobalVegetationCaps;
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_aim::AimRay;
    use preview_economy::ForestEconomy;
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
    // Real published GLB railing primitives, not an invented snow collider.
    fn railing_name(w: &World, mesh: Entity) -> bool {
        let mut e = mesh;
        for _ in 0..64 {
            if w.get::<Name>(e)
                .is_some_and(|n| n.as_str().starts_with("Frost_Gelaender_"))
            {
                return true;
            }
            let Some(parent) = w.get::<ChildOf>(e) else {
                break;
            };
            e = parent.parent();
        }
        false
    }
    fn real_railing_posture_contact(
        w: &mut World,
        cold: &FrostSceneTick,
        t: &ForestTerrain,
        frame: LocalFrame,
        assets: &std::path::Path,
    ) {
        let mut economy = ForestEconomy::load(assets, false).unwrap();
        assert_eq!(economy.selected().id, "atem");
        let base = f64::from(economy.selected().reach_m);
        assert_eq!(base, 0.5);
        let mut frost = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let mut marks = GlobalObjectMarks::default();
        let mut state = SystemState::<SceneContactQuery>::new(w);
        let q = state.get(w).unwrap();
        let target =
            |aim: BodyHeatAim| resolve_heat_target(w, &q, t, &frost, economy.selected(), aim, 0.15);
        let mut rays = None;
        'pieces: for r in cold
            .building_reads
            .iter()
            .filter(|r| railing_name(w, r.geometry.mesh))
        {
            let e = r.geometry.mesh;
            let handle = &w.get::<Mesh3d>(e).unwrap().0;
            let mesh = w.resource::<Assets<Mesh>>().get(handle).unwrap();
            let p = mesh_positions(w, e);
            let idx = mesh
                .indices()
                .map_or_else(|| (0..p.len()).collect::<Vec<_>>(), |i| i.iter().collect());
            let gt = w.get::<GlobalTransform>(e).unwrap();
            for tri in idx.chunks_exact(3) {
                let a = gt.transform_point(Vec3::from_array(p[tri[0]]));
                let b = gt.transform_point(Vec3::from_array(p[tri[1]]));
                let c = gt.transform_point(Vec3::from_array(p[tri[2]]));
                if (b - a).cross(c - a).length_squared() < 1e-10 {
                    continue;
                }
                let point = frame.local_to_body(((a + b + c) / 3.).as_dvec3());
                let up = point.normalize();
                let axis = up.any_orthonormal_vector();
                let cross = up.cross(axis);
                for tangent in [axis, -axis, cross, -cross] {
                    let make = |horizontal: f64, drop: f64, eye_height_m| {
                        let origin = point + tangent * horizontal + up * drop;
                        BodyHeatAim {
                            frame,
                            origin,
                            forward: (point - origin).normalize(),
                            eye_height_m,
                        }
                    };
                    let standing = make(0.20, 0.65, 1.68);
                    let distant = make(0.78, 0.65, 1.68);
                    let close = make(0.12, 0.25, 0.43);
                    // Select candidates with the independent real scene ray and
                    // first-hit ownership, without invoking the new policy.
                    let hits_expected = |aim: BodyHeatAim, reach| {
                        let ray = AimRay::new(
                            frame.body_to_local(aim.origin).as_vec3(),
                            frame.vector_to_local(aim.forward).as_vec3(),
                            reach,
                        )
                        .unwrap();
                        matches!(resolve_object_contact(w,&q,frame,ray,GroundWitness::Miss),
                            Ok(ObjectContactOutcome::Object(h)) if h.geometry.mesh==e)
                    };
                    if hits_expected(standing, 2.0)
                        && hits_expected(distant, 2.0)
                        && hits_expected(close, 0.5)
                    {
                        rays = Some((e, standing, distant, close));
                        break 'pieces;
                    }
                }
            }
        }
        let (e, standing, distant, close) = rays.expect("visible real railing, near and far rays");
        let HeatTarget::Object(hit) = target(standing).unwrap() else {
            panic!("standing close railing rejected");
        };
        assert_eq!(hit.geometry.mesh, e);
        assert!(f64::from(hit.distance_m) > base);
        assert!(matches!(
            target(distant).unwrap(),
            HeatTarget::Blocked { .. }
        ));
        assert!(
            matches!(target(close).unwrap(),HeatTarget::Object(h) if h.geometry.mesh==e && f64::from(h.distance_m)<=base)
        );
        // Same long ray without standing compensation cannot authorize heat.
        assert!(
            !target(BodyHeatAim {
                eye_height_m: 0.43,
                ..standing
            })
            .unwrap()
            .eligible()
        );
        let before = frost.snapshot();
        let wallet = economy.balance();
        drop(target);
        let pulse = economy.tick_heat(1., true, true).pop().unwrap();
        let result = dispatch_consumed_pulse(
            w,
            &q,
            t,
            &mut frost,
            &mut economy,
            &mut marks,
            standing,
            0.15,
            pulse,
        )
        .unwrap();
        assert!(matches!(result,PulseOutcome::Object(r) if r.changed));
        assert_eq!(marks.coverage_at(&hit.site), Some(0.));
        assert_eq!(marks.snapshot().entries.len(), 1);
        let unaffected = cold
            .building_reads
            .iter()
            .filter(|r| r.geometry.id == hit.site.id && r.geometry.mesh != e)
            .flat_map(|r| {
                mesh_positions(w, r.geometry.mesh)
                    .into_iter()
                    .map(move |p| (r.geometry.mesh, p))
            })
            .filter_map(|(mesh, p)| {
                object_site_at_mesh_point(w, mesh, frame, Vec3::from_array(p)).ok()
            })
            .find(|site| site.object_point_m.distance(hit.site.object_point_m) > 0.5)
            .expect("separate real same-house frost site");
        assert_eq!(marks.coverage_at(&unaffected), Some(1.));
        assert_eq!(frost.snapshot(), before);
        assert_eq!(economy.balance(), wallet);
        assert_eq!(economy.area(), 0.);
        let authority = marks.snapshot();
        drop(q);
        // Independent, opaque real mesh halfway to the railing: never tunnel
        // through a wall or pay the ground when the selected contact is blocked.
        let cube = w
            .resource_mut::<Assets<Mesh>>()
            .add(Mesh::from(Cuboid::new(0.12, 0.12, 0.12)));
        let blocker = w
            .spawn((
                Mesh3d(cube),
                GlobalTransform::from_translation(
                    frame
                        .body_to_local(standing.origin + standing.forward * 0.25)
                        .as_vec3(),
                ),
                InheritedVisibility::VISIBLE,
                SceneContactTag::SolidBlocker,
            ))
            .id();
        let mut state = SystemState::<SceneContactQuery>::new(w);
        let q = state.get(w).unwrap();
        let blocked =
            resolve_heat_target(w, &q, t, &frost, economy.selected(), standing, 0.15).unwrap();
        assert!(matches!(blocked, HeatTarget::Blocked { .. }));
        assert!(!blocked.eligible());
        // The receiver independently rechecks a consumed offer as well.
        let pulse = economy.tick_heat(1., true, true).pop().unwrap();
        let result = dispatch_consumed_pulse(
            w,
            &q,
            t,
            &mut frost,
            &mut economy,
            &mut marks,
            standing,
            0.15,
            pulse,
        )
        .unwrap();
        assert!(matches!(
            result,
            PulseOutcome::NoChange(HeatTarget::Blocked { .. })
        ));
        assert_eq!(marks.snapshot(), authority);
        assert_eq!(frost.snapshot(), before);
        assert_eq!(economy.balance(), wallet);
        drop(q);
        w.despawn(blocker);
        // Untouched free canonical ground still issues its own tiny paid receipt.
        let mut state = SystemState::<SceneContactQuery>::new(w);
        let q = state.get(w).unwrap();
        let floor = [70.,-70.,100.,-100.].into_iter().map(|x| {
            let dir=frame.local_to_body(DVec3::new(x,0.,0.)).normalize();
            BodyHeatAim {frame,origin:t.ground_position(dir).unwrap()+dir*1.68,forward:-dir,eye_height_m:1.68}
        }).find(|aim| matches!(resolve_heat_target(w,&q,t,&frost,economy.selected(),*aim,0.15),Ok(HeatTarget::Ground(g)) if g.distance_m>base)).expect("free standing floor");
        let pulse = economy.tick_heat(1., true, true).pop().unwrap();
        let result = dispatch_consumed_pulse(
            w,
            &q,
            t,
            &mut frost,
            &mut economy,
            &mut marks,
            floor,
            0.15,
            pulse,
        )
        .unwrap();
        assert!(matches!(result, PulseOutcome::Ground(_)));
        assert!(economy.area() > 0. && economy.area() <= 0.01);
        assert_eq!(marks.snapshot(), authority);
        println!(
            "E245_REAL_RAILING_POSTURE standing={:.3}m base={base} wallet_before={wallet} ground_paid={}",
            hit.distance_m,
            economy.area()
        );
    }
    #[test]
    fn actual_decor_runtime_frost_scenes_caps_marks_budget_rebase_and_clear() {
        let assets = std::env::var_os("FOREST_DECOR_ASSET_ROOT")
            .or_else(|| std::env::var_os("FOREST_ASSET_ROOT"))
            .map(PathBuf::from)
            .expect("existing staged GLBs");
        let mut app = app_with_assets(assets.clone());
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let home = *layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let mut settings = DecorSettings::globe_preview();
        settings.villages.max_resident = 1;
        settings.vegetation.max_resident = 8;
        settings.roads.max_resident = 12;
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
        decor
            .tick(app.world_mut(), &layout, &t, home.direction, frame, &mats)
            .unwrap();
        let pending = sync_frost_scene(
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
        assert!(
            pending.building_reads.is_empty()
                && pending.pending_buildings > 0
                && pending.caps.resident == 0
        );
        // Actual Bevy AssetServer loading and native WorldInstance activation;
        // hidden pending scenes never enter frost reads.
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
        assert_eq!(decor.pending_scenes(), 0, "actual loaded scene settlement");
        app.update();
        visible_roots(app.world_mut(), &decor);
        let cold = sync_frost_scene(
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
        assert!(cold.building_reads.len() > 1 && cold.pending_buildings == 0);
        assert!(
            cold.building_reads
                .iter()
                .all(|r| r.samples.iter().all(|&s| s == Some(255)))
        );
        assert!(cold.registered_tags > 0);
        assert!(cold.caps.resident > 0);
        real_railing_posture_contact(app.world_mut(), &cold, &t, frame, &assets);
        let cap_id = decor
            .residents()
            .find(|r| caps.entity(r.id()).is_some())
            .unwrap()
            .id();
        let cap = caps.entity(cap_id).unwrap();
        let cap_before = cap_colors(app.world(), cap);
        assert!(cap_before.iter().all(|c| c[3] == 1.));
        let target = cold
            .building_reads
            .iter()
            .find(|r| {
                matches!(
                    app.world().get::<SceneContactTag>(r.geometry.mesh),
                    Some(SceneContactTag::SnowSurface(_))
                ) && r.samples.len() > 5
            })
            .unwrap();
        let building_id = target.geometry.id;
        let mesh = target.geometry.mesh;
        let building_before = mesh_positions(app.world(), mesh);
        let site = object_site_at_mesh_point(
            app.world(),
            mesh,
            frame,
            Vec3::from_array(building_before[0]),
        )
        .unwrap();
        let cap_pos = mesh_positions(app.world(), cap);
        let cap_site =
            object_site_at_mesh_point(app.world(), cap, frame, Vec3::from_array(cap_pos[0]))
                .unwrap();
        // Object state arrives via existing validated checkpoint authority.
        // This is a read-only presentation test, not a new paid heat mutation.
        let mut entries = vec![
            ObjectMarkEntry {
                id: site.id,
                point_m: site.object_point_m,
                radius_m: 0.35,
            },
            ObjectMarkEntry {
                id: cap_site.id,
                point_m: cap_site.object_point_m,
                radius_m: 0.35,
            },
        ];
        entries.sort_by_key(|e| e.id);
        marks = GlobalObjectMarks::from_snapshot(
            ObjectMarkSnapshot {
                revision: 2,
                entries,
            },
            |id| decor.presence(id).is_some(),
        )
        .unwrap();
        let authority = marks.snapshot();
        let ground = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let frost_before = ground.snapshot();
        input.building_vertex_budget = 0;
        let deferred = sync_frost_scene(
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
        assert!(deferred.building_reads.is_empty() && deferred.deferred_reads > 0);
        input.building_vertex_budget = MAX_OBJECT_VERTEX_SAMPLES;
        input.dt_s = 0.1;
        let mut warmed = sync_frost_scene(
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
        for _ in 0..5 {
            warmed = sync_frost_scene(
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
        }
        let changed = warmed
            .building_reads
            .iter()
            .find(|r| r.geometry.mesh == mesh)
            .unwrap();
        assert_eq!(changed.samples[0], Some(0));
        assert!(changed.samples.iter().any(|&v| v == Some(255)));
        assert!(
            warmed
                .building_reads
                .iter()
                .filter(|r| r.geometry.id != building_id)
                .all(|r| r.samples.iter().all(|&v| v == Some(255)))
        );
        assert_eq!(mesh_positions(app.world(), mesh), building_before);
        assert_eq!(caps.entity(cap_id), Some(cap));
        let cap_after = cap_colors(app.world(), cap);
        assert!(cap_after.iter().any(|v| v[3] == 0.) && cap_after.iter().any(|v| v[3] == 1.));
        let count_before = warmed.caps.resident;
        let shifted = frame
            .with_origin(frame.origin_body() + DVec3::new(17., 8., 12.))
            .unwrap();
        decor
            .tick(app.world_mut(), &layout, &t, home.direction, shifted, &mats)
            .unwrap();
        app.update();
        visible_roots(app.world_mut(), &decor);
        input.frame = shifted;
        input.dt_s = 0.;
        let rebased = sync_frost_scene(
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
        assert_eq!(rebased.caps.resident, count_before);
        assert_eq!(caps.entity(cap_id), Some(cap));
        let read_again = rebased
            .building_reads
            .iter()
            .find(|r| r.geometry.mesh == mesh)
            .unwrap();
        assert_eq!(read_again.samples, changed.samples);
        assert_eq!(cap_colors(app.world(), cap), cap_after);
        let skip = sync_frost_scene(
            app.world_mut(),
            &decor,
            &mut caps,
            &marks,
            input,
            &snow,
            |_, _, _| false,
            |_, _| None,
        )
        .unwrap();
        assert_eq!(skip.building_vertices, 0);
        assert_eq!(
            app.world().get::<SceneContactTag>(mesh),
            Some(&SceneContactTag::SolidBlocker)
        );
        assert_eq!(marks.snapshot(), authority);
        assert_eq!(ground.snapshot(), frost_before);
        println!(
            "GLOBAL_FROST_SCENE buildings={} reads={} vertices={} cap_count={} deferred={} marks_revision={} rebase_same=true no_paid_ground=true",
            decor
                .residents()
                .filter(|r| matches!(r.id(), DecorId::Building(_)))
                .count(),
            rebased.building_reads.len(),
            rebased.building_vertices,
            rebased.caps.resident,
            deferred.deferred_reads,
            rebased.marks_revision
        );
        // Non-published extra scene fails closed; cap renderer's derived state
        // is torn down instead of caching a second plant/presentation world.
        let desc = *app
            .world()
            .get::<DecorScene>(rebased.building_reads[0].geometry.scene)
            .unwrap();
        let foreign = app.world_mut().spawn(desc).id();
        assert!(matches!(
            sync_frost_scene(
                app.world_mut(),
                &decor,
                &mut caps,
                &marks,
                input,
                &snow,
                |_, _, _| true,
                opaque_building_coverage
            ),
            Err(FrostSceneError::ForeignDecorScene)
        ));
        assert!(caps.entity(cap_id).is_none());
        assert_eq!(marks.snapshot(), authority);
        app.world_mut().despawn(foreign);
    }
}
