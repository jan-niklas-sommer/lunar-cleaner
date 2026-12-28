//! E245 real native-source GLB vegetation snow-cap headless contract.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
#[path = "../src/forest_planet/global_object_frost.rs"]
mod global_object_frost;
#[path = "../src/forest_planet/global_vegetation_icicles.rs"]
mod global_vegetation_icicles;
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
mod icicle_tests {
    use super::*;
    use bevy::{
        app::TaskPoolPlugin,
        asset::{AssetPlugin, RenderAssetUsages},
        ecs::system::SystemState,
        gltf::gltf,
        math::DVec3,
        mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
        prelude::*,
        world_serialization::WorldAsset,
    };
    use global_decor_render::{
        DecorBaseSlot, DecorBodyPose, DecorCurrentLod, DecorMaterials, DecorScene,
        GlobalDecorRender, nature_species,
    };
    use global_decor_stream::{DecorAnchor, DecorDelta, DecorLod, DecorResident};
    use global_object_frost::*;
    use global_vegetation_icicles::{GlobalTreeIcicle, GlobalVegetationIcicles};
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_aim::AimRay;
    use preview_scene_contact::{SceneContactQuery, SceneContactTag};
    use preview_streaming_mesh::LocalFrame;
    use preview_world_support::WorldSupport;
    use std::path::PathBuf;
    use terrain::ForestTerrain;
    use thaw::{FINE_FACE_RESOLUTION, FrostSurface};
    fn root_global(world: &mut World, root: Entity, frame: LocalFrame) -> GlobalTransform {
        let pose = *world.get::<DecorBodyPose>(root).unwrap();
        let g = GlobalTransform::from(pose.transform(frame));
        world
            .entity_mut(root)
            .insert((g, InheritedVisibility::VISIBLE));
        g
    }
    fn install_true_scene(
        world: &mut World,
        root: Entity,
        lod: DecorLod,
        frame: LocalFrame,
    ) -> (Entity, Vec<Entity>, usize) {
        let slot = world
            .get::<Children>(root)
            .unwrap()
            .iter()
            .find(|&e| world.get::<DecorBaseSlot>(e).is_some())
            .unwrap();
        let scene = world
            .get::<Children>(slot)
            .unwrap()
            .iter()
            .find(|&e| world.get::<DecorScene>(e).is_some_and(|s| s.lod == lod))
            .unwrap();
        let path = world.get::<Name>(scene).unwrap().as_str().to_owned();
        let original = path
            .strip_prefix("forest/nature/")
            .expect("approved original path");
        let data = gltf::Gltf::open(PathBuf::from("art/vegetation").join(original)).unwrap();
        let global = root_global(world, root, frame);
        world.entity_mut(root).insert(DecorCurrentLod(lod));
        world
            .entity_mut(slot)
            .insert((Visibility::Inherited, InheritedVisibility::VISIBLE));
        world
            .entity_mut(scene)
            .insert((Visibility::Inherited, InheritedVisibility::VISIBLE));
        let mut count = 0;
        let mut entities = Vec::new();
        for node in data.nodes() {
            let Some(mesh) = node.mesh() else {
                continue;
            };
            let parent_of = |child| {
                data.nodes()
                    .find(|n| n.children().any(|c| c.index() == child))
            };
            let mut mat = Mat4::from_cols_array_2d(&node.transform().matrix());
            let mut ni = node.index();
            while let Some(parent) = parent_of(ni) {
                mat = Mat4::from_cols_array_2d(&parent.transform().matrix()) * mat;
                ni = parent.index();
            }
            let tr = Transform::from_matrix(mat);
            for primitive in mesh.primitives() {
                if primitive.mode() != gltf::mesh::Mode::Triangles {
                    continue;
                };
                let r = primitive.reader(|_| data.blob.as_deref());
                let Some(pos) = r.read_positions().map(|p| p.collect::<Vec<_>>()) else {
                    continue;
                };
                count += pos.len();
                let indices = r
                    .read_indices()
                    .map(|i| i.into_u32().collect())
                    .unwrap_or_else(|| (0..pos.len() as u32).collect());
                let mut m = Mesh::new(
                    PrimitiveTopology::TriangleList,
                    RenderAssetUsages::MAIN_WORLD,
                );
                m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
                m.insert_indices(Indices::U32(indices));
                let handle = world.resource_mut::<Assets<Mesh>>().add(m);
                let e = world
                    .spawn((
                        Mesh3d(handle),
                        tr,
                        global.mul_transform(tr),
                        Visibility::Inherited,
                        InheritedVisibility::VISIBLE,
                        ChildOf(scene),
                        SceneContactTag::SolidBlocker,
                    ))
                    .id();
                entities.push(e);
            }
        }
        println!(
            "E281_ACTUAL_TREE {path} vertices={count} primitives={}",
            entities.len()
        );
        assert!(count > 100);
        (scene, entities, count)
    }
    fn ice_body(world: &World, e: Entity, root: Entity, frame: LocalFrame) -> DVec3 {
        let model = world.get::<GlobalTreeIcicle>(e).unwrap();
        let pose = world.get::<DecorBodyPose>(root).unwrap();
        let p = (model.anchor_model * pose.scale).as_dvec3();
        let expected = pose.origin + pose.x * p.x + pose.y * p.y + pose.z * p.z;
        let actual = frame.local_to_body(
            world
                .get::<GlobalTransform>(e)
                .unwrap()
                .transform_point(Vec3::new(0., -0.5, 0.))
                .as_dvec3(),
        );
        assert!(
            actual.distance(expected) < 0.00015,
            "base moved {:?} vs {:?}",
            actual,
            expected
        );
        expected
    }
    fn actual_source_contact(world: &World, leaves: &[Entity], ice: &GlobalTreeIcicle) {
        // Independent root-space vertical ray against actual imported GLB triangles.
        let x = ice.anchor_model.x;
        let z = ice.anchor_model.z;
        let mut lower = false;
        for &e in leaves {
            let tr = world.get::<Transform>(e).unwrap();
            let m = world
                .resource::<Assets<Mesh>>()
                .get(&world.get::<Mesh3d>(e).unwrap().0)
                .unwrap();
            let VertexAttributeValues::Float32x3(p) =
                m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                panic!()
            };
            let ind = m.indices().unwrap().iter().collect::<Vec<_>>();
            for i in ind.chunks_exact(3) {
                let [a, b, c] =
                    [i[0], i[1], i[2]].map(|k| tr.transform_point(Vec3::from_array(p[k])));
                let d = (b.z - c.z) * (a.x - c.x) + (c.x - b.x) * (a.z - c.z);
                if d.abs() < 1e-10 {
                    continue;
                }
                let u = ((b.z - c.z) * (x - c.x) + (c.x - b.x) * (z - c.z)) / d;
                let v = ((c.z - a.z) * (x - c.x) + (a.x - c.x) * (z - c.z)) / d;
                let w = 1. - u - v;
                if u.min(v).min(w) < -1e-5 {
                    continue;
                }
                let y = u * a.y + v * b.y + w * c.y;
                let pen = ice.anchor_model.y - y;
                if pen >= 0.0009 && pen <= 0.0551 {
                    lower = true;
                    break;
                }
            }
            if lower {
                break;
            }
        }
        assert!(lower, "measured anchor did not contact actual source mesh");
    }
    fn aim_actual_ice(world: &mut World, frame: LocalFrame, e: Entity) -> AimRay {
        let g = *world.get::<GlobalTransform>(e).unwrap();
        let mesh = world
            .resource::<Assets<Mesh>>()
            .get(&world.get::<Mesh3d>(e).unwrap().0)
            .unwrap();
        let VertexAttributeValues::Float32x3(p) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!()
        };
        let ind = mesh.indices().unwrap().iter().collect::<Vec<_>>();
        let candidates = ind
            .chunks_exact(3)
            .filter_map(|i| {
                let a = Vec3::from_array(p[i[0]]);
                let b = Vec3::from_array(p[i[1]]);
                let c = Vec3::from_array(p[i[2]]);
                // Cone sides have two base vertices at -0.5 and one tip
                // at +0.5, so their centroid is below local zero. Choose a
                // real barycentric interior point nearer the hanging tip,
                // not an impossible positive-centroid face selector.
                let tip = [a, b, c].into_iter().max_by(|a, b| a.y.total_cmp(&b.y))?;
                if tip.y < 0.49 {
                    return None;
                }
                let local = ((a + b + c) / 3.).lerp(tip, 0.5);
                let [a, b, c] = [a, b, c].map(|v| g.transform_point(v));
                let normal = (b - a).cross(c - a).try_normalize()?;
                Some((g.transform_point(local), normal))
            })
            .collect::<Vec<_>>();
        for (p, n) in candidates {
            let ray = AimRay::new(p + n * 0.04, -n, 0.08).unwrap();
            let mut state = SystemState::<SceneContactQuery>::new(world);
            let q = state.get(world).unwrap();
            if let Ok(ObjectContactOutcome::Object(hit)) =
                resolve_object_contact(world, &q, frame, ray, GroundWitness::Miss)
            {
                if hit.geometry.mesh == e {
                    return ray;
                }
            }
        }
        panic!("no real cone first hit");
    }
    #[test]
    fn actual_approved_icicles_local_mark_rebase_lod_eviction() {
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let cross = home.direction.cross(home.access_heading).normalize();
        let mut conifer = None;
        let mut broad = None;
        for dx in [-0.08, -0.04, 0., 0.04, 0.08] {
            for dy in [-0.08, -0.04, 0., 0.04, 0.08] {
                let q = (home.direction + home.access_heading * dx + cross * dy).normalize();
                for a in layout.vegetation_for_cell(&t, layout.cell_for(q).unwrap()) {
                    let stem = nature_species(&a).stem;
                    match stem {
                        "conifers/pine_a" | "conifers/pine_b" | "conifers/pine_sparse"
                            if conifer.is_none() =>
                        {
                            conifer = Some(a)
                        }
                        "trees/birch_a" | "trees/birch_b" | "trees/broadleaf_canopy"
                            if broad.is_none() =>
                        {
                            broad = Some(a)
                        }
                        _ => {}
                    }
                }
            }
        }
        let residents = [conifer.unwrap(), broad.unwrap()].map(|a| DecorResident {
            anchor: DecorAnchor::Vegetation(a),
            lod: DecorLod::Lod0,
        });
        let id = residents[0].id();
        let other = residents[1].id();
        let mut frame = LocalFrame::from_radial(home.ground_position, home.direction).unwrap();
        let observer = home.ground_position;
        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin {
                file_path: PathBuf::from("art/vegetation")
                    .to_string_lossy()
                    .into_owned(),
                ..default()
            },
        ));
        app.init_asset::<WorldAsset>()
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>();
        let support = WorldSupport::default();
        let materials = DecorMaterials {
            cube: Handle::default(),
            step: Handle::default(),
        };
        let mut render = GlobalDecorRender::default();
        let mut marks = GlobalObjectMarks::default();
        let mut ice = GlobalVegetationIcicles::default();
        render
            .apply(
                app.world_mut(),
                &DecorDelta {
                    added: residents.to_vec(),
                    ..default()
                },
                &support,
                &t,
                frame,
                &materials,
                |_, _, _| Err("roads".into()),
            )
            .unwrap();
        // Staged source is not yet a real visible mesh: no fake ice.
        assert_eq!(
            ice.sync(app.world_mut(), frame, &marks, observer, 0.)
                .resident,
            0
        );
        let root = render.root(id).unwrap();
        let root_other = render.root(other).unwrap();
        let (_, leaf, _) = install_true_scene(app.world_mut(), root, DecorLod::Lod0, frame);
        let (_, leaf_other, _) =
            install_true_scene(app.world_mut(), root_other, DecorLod::Lod0, frame);
        let stat = ice.sync(app.world_mut(), frame, &marks, observer, 0.);
        assert_eq!(
            (stat.trees, stat.resident, stat.built),
            (2, 6, 6),
            "{stat:?}"
        );
        for (tree, r, leaves) in [(id, root, &leaf), (other, root_other, &leaf_other)] {
            for index in 0..3 {
                let e = ice.entity(tree, index).unwrap();
                let m = app.world().get::<GlobalTreeIcicle>(e).unwrap();
                assert_eq!(m.fraction, 1.);
                actual_source_contact(app.world(), leaves, m);
                ice_body(app.world(), e, r, frame);
                assert_eq!(
                    active_geometry(app.world(), e).unwrap().surface,
                    ObjectSurface::VegetationSnow
                );
            }
        }
        let entity = ice.entity(id, 0).unwrap();
        let neighbor = ice.entity(other, 0).unwrap();
        let other_before = *app.world().get::<GlobalTreeIcicle>(neighbor).unwrap();
        let before = *app.world().get::<GlobalTreeIcicle>(entity).unwrap();
        let base = ice_body(app.world(), entity, root, frame);
        let tr_before = *app.world().get::<Transform>(entity).unwrap();
        let material = app
            .world()
            .get::<MeshMaterial3d<StandardMaterial>>(entity)
            .unwrap();
        let mat = app
            .world()
            .resource::<Assets<StandardMaterial>>()
            .get(&material.0)
            .unwrap();
        assert_eq!(mat.alpha_mode, AlphaMode::Opaque);
        let ray = aim_actual_ice(app.world_mut(), frame, entity);
        let ground = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let ground_before = ground.snapshot();
        let mut qs = SystemState::<SceneContactQuery>::new(app.world_mut());
        let q = qs.get(app.world()).unwrap();
        let result = marks
            .confirm_reachable(app.world(), &q, frame, ray, GroundWitness::Miss, 0.2, 0.01)
            .unwrap();
        assert!(result.changed);
        let ObjectContactOutcome::Object(hit) = result.outcome else {
            panic!("actual ice not eligible")
        };
        assert_eq!(hit.geometry.mesh, entity);
        assert_eq!(hit.site.id, id);
        drop(q);
        ice.sync(app.world_mut(), frame, &marks, observer, 0.08);
        let reduced = *app.world().get::<GlobalTreeIcicle>(entity).unwrap();
        assert!(reduced.fraction > 0. && reduced.fraction < 1.);
        let tr = *app.world().get::<Transform>(entity).unwrap();
        assert_eq!(
            (tr.scale.x, tr.scale.z),
            (tr_before.scale.x, tr_before.scale.z)
        );
        assert!(tr.scale.y < tr_before.scale.y);
        assert_eq!(ice_body(app.world(), entity, root, frame), base);
        assert_eq!(
            *app.world().get::<GlobalTreeIcicle>(neighbor).unwrap(),
            other_before
        );
        assert_eq!(ground.snapshot(), ground_before);
        let old_frame = frame;
        frame = frame
            .with_origin(frame.origin_body() + DVec3::new(17., 8., 12.))
            .unwrap();
        render.rebase(app.world_mut(), frame);
        for (r, leaves) in [(root, &leaf), (root_other, &leaf_other)] {
            let g = root_global(app.world_mut(), r, frame);
            for &e in leaves {
                let tr = *app.world().get::<Transform>(e).unwrap();
                app.world_mut().entity_mut(e).insert(g.mul_transform(tr));
            }
        }
        ice.sync(app.world_mut(), frame, &marks, observer, 0.);
        assert_eq!(ice.entity(id, 0), Some(entity));
        assert_eq!(ice_body(app.world(), entity, root, frame), base);
        assert_eq!(
            *app.world().get::<GlobalTreeIcicle>(entity).unwrap(),
            reduced
        );
        assert!(object_site_at_mesh_point(app.world(), entity, old_frame, Vec3::ZERO).is_err());
        let mut next = residents[0].clone();
        next.lod = DecorLod::Lod1;
        let mut broad_next = residents[1].clone();
        broad_next.lod = DecorLod::Lod1;
        render
            .apply(
                app.world_mut(),
                &DecorDelta {
                    lod_changed: vec![next.clone(), broad_next],
                    ..default()
                },
                &support,
                &t,
                frame,
                &materials,
                |_, _, _| Err("roads".into()),
            )
            .unwrap();
        let (_, lod_leaf, _) = install_true_scene(app.world_mut(), root, DecorLod::Lod1, frame);
        let _ = install_true_scene(app.world_mut(), root_other, DecorLod::Lod1, frame);
        ice.sync(app.world_mut(), frame, &marks, observer, 0.);
        assert_eq!(ice.entity(id, 0), Some(entity));
        assert_eq!(
            active_geometry(app.world(), entity).unwrap().lod,
            DecorLod::Lod1
        );
        actual_source_contact(app.world(), &lod_leaf, &reduced);
        assert!(ice.entity(other, 0).is_none() && app.world().get_entity(neighbor).is_err());
        for _ in 0..8 {
            ice.sync(app.world_mut(), frame, &marks, observer, 0.08);
        }
        assert_eq!(
            *app.world().get::<Visibility>(entity).unwrap(),
            Visibility::Hidden
        );
        assert_eq!(
            *app.world().get::<SceneContactTag>(entity).unwrap(),
            SceneContactTag::Ignore
        );
        assert!(active_geometry(app.world(), entity).is_err());
        assert_eq!(ice_body(app.world(), entity, root, frame), base);
        render
            .apply(
                app.world_mut(),
                &DecorDelta {
                    removed: vec![id, other],
                    ..default()
                },
                &support,
                &t,
                frame,
                &materials,
                |_, _, _| Err("roads".into()),
            )
            .unwrap();
        ice.sync(app.world_mut(), frame, &marks, observer, 0.);
        assert!(ice.entity(id, 0).is_none() && app.world().get_entity(entity).is_err());
        render
            .apply(
                app.world_mut(),
                &DecorDelta {
                    added: vec![next],
                    ..default()
                },
                &support,
                &t,
                frame,
                &materials,
                |_, _, _| Err("roads".into()),
            )
            .unwrap();
        let new_root = render.root(id).unwrap();
        let _ = install_true_scene(app.world_mut(), new_root, DecorLod::Lod1, frame);
        ice.sync(app.world_mut(), frame, &marks, observer, 0.);
        let revisit = ice.entity(id, 0).unwrap();
        assert_ne!(revisit, entity);
        assert_eq!(
            app.world()
                .get::<GlobalTreeIcicle>(revisit)
                .unwrap()
                .full_length_model,
            before.full_length_model
        );
        assert_eq!(
            app.world()
                .get::<GlobalTreeIcicle>(revisit)
                .unwrap()
                .fraction,
            0.
        );
        assert_eq!(ice_body(app.world(), revisit, new_root, frame), base);
        assert_eq!(ground.snapshot(), ground_before);
        ice.clear(app.world_mut());
        assert!(app.world().get_entity(revisit).is_err());
        assert_eq!(
            app.world_mut()
                .query::<&GlobalTreeIcicle>()
                .iter(app.world())
                .count(),
            0
        );
        println!(
            "E281_GLOBAL_ICICLES actual_glb=2 anchors=6 local_mark={} partial_fraction={:.6} opaque=true base_fixed=true neighbor_unchanged=true conifer_lod=true broadleaf_lod0_only=true rebase_revisit=true teardown=true no_ground_receipt=true",
            marks.snapshot().entries.len(),
            reduced.fraction
        );
    }
}
