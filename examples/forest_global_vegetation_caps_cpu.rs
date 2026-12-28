//! E245 real native-source GLB vegetation snow-cap headless contract.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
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
mod cap_tests {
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
        GlobalDecorRender,
    };
    use global_decor_stream::{DecorAnchor, DecorDelta, DecorId, DecorLod, DecorResident};
    use global_object_frost::*;
    use global_vegetation_caps::GlobalVegetationCaps;
    use layout::{ForestLayout, ForestLayoutSettings, VegetationKind};
    use preview_aim::AimRay;
    use preview_scene_contact::{SceneContactQuery, SceneContactTag};
    use preview_streaming_mesh::LocalFrame;
    use preview_world_support::WorldSupport;
    use std::path::PathBuf;
    use terrain::ForestTerrain;
    use thaw::{FINE_FACE_RESOLUTION, FrostSurface};
    fn assets() -> PathBuf {
        std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("assets"))
    }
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
        let data = gltf::Gltf::open(assets().join(&path)).unwrap();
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
            "E245_ACTUAL_TREE {path} vertices={count} primitives={}",
            entities.len()
        );
        assert!(count > 100);
        (scene, entities, count)
    }
    fn geometry(world: &World, e: Entity) -> (Vec<Vec3>, Vec<[f32; 4]>, Vec<usize>) {
        let handle = &world.get::<Mesh3d>(e).unwrap().0;
        let mesh = world.resource::<Assets<Mesh>>().get(handle).unwrap();
        let VertexAttributeValues::Float32x3(p) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!()
        };
        let VertexAttributeValues::Float32x4(colors) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
        else {
            panic!()
        };
        (
            p.iter().map(|v| Vec3::from_array(*v)).collect(),
            colors.clone(),
            mesh.indices().unwrap().iter().collect(),
        )
    }
    fn aim_for(
        world: &mut World,
        frame: LocalFrame,
        entity: Entity,
        id: DecorId,
    ) -> (AimRay, ObjectFrostContact) {
        let (p, _, indices) = geometry(world, entity);
        let g = *world.get::<GlobalTransform>(entity).unwrap();
        let mut triangles = indices
            .chunks_exact(3)
            .filter_map(|t| {
                let a = p[t[0]];
                let b = p[t[1]];
                let c = p[t[2]];
                let n = (b - a).cross(c - a).try_normalize()?;
                let centre = (a + b + c) / 3.;
                (n.y > 0.4).then_some((centre, n))
            })
            .collect::<Vec<_>>();
        triangles.sort_by(|a, b| b.0.y.total_cmp(&a.0.y));
        for (c, n) in triangles.into_iter().take(64) {
            let point = g.transform_point(c);
            let dir = g.affine().transform_vector3(n).normalize();
            let ray = AimRay::new(point + dir * 0.08, -dir, 0.12).unwrap();
            let mut state = SystemState::<SceneContactQuery>::new(world);
            let q = state.get(world).unwrap();
            if let Ok(ObjectContactOutcome::Object(hit)) =
                resolve_object_contact(world, &q, frame, ray, GroundWitness::Miss)
            {
                if hit.site.id == id {
                    return (ray, hit);
                }
            }
        }
        panic!("no real cap hit on {id:?}")
    }
    #[test]
    fn real_two_tree_caps_local_marks_rebase_lod_revisit() {
        let t = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let cross = home.direction.cross(home.access_heading).normalize();
        let mut birch = None;
        let mut conifer = None;
        for dx in [-0.08, -0.04, 0., 0.04, 0.08] {
            for dy in [-0.08, -0.04, 0., 0.04, 0.08] {
                let q = (home.direction + home.access_heading * dx + cross * dy).normalize();
                for a in layout.vegetation_for_cell(&t, layout.cell_for(q).unwrap()) {
                    match a.kind {
                        VegetationKind::Birch if birch.is_none() => birch = Some(a),
                        VegetationKind::Conifer if conifer.is_none() => conifer = Some(a),
                        _ => {}
                    }
                }
            }
        }
        let residents = [birch.unwrap(), conifer.unwrap()].map(|a| DecorResident {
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
                file_path: assets().to_string_lossy().into_owned(),
                ..default()
            },
        ));
        app.init_asset::<WorldAsset>().init_asset::<Mesh>();
        let support = WorldSupport::default();
        let materials = DecorMaterials {
            cube: Handle::default(),
            step: Handle::default(),
        };
        let mat = Handle::<StandardMaterial>::default();
        let mut render = GlobalDecorRender::default();
        let mut marks = GlobalObjectMarks::default();
        let mut caps = GlobalVegetationCaps::default();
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
        let mut root = render.root(id).unwrap();
        let root_other = render.root(other).unwrap();
        let (_, mut leaf, _) = install_true_scene(app.world_mut(), root, DecorLod::Lod0, frame);
        let (_, leaf_other, _) =
            install_true_scene(app.world_mut(), root_other, DecorLod::Lod0, frame);
        let stat = caps.sync(app.world_mut(), frame, &marks, observer, 0., &mat);
        assert_eq!(stat.built, 2, "{stat:?}");
        let cap = caps.entity(id).unwrap();
        let other_cap = caps.entity(other).unwrap();
        let before = geometry(app.world(), cap);
        let other_before = geometry(app.world(), other_cap);
        assert!(before.0.len() > 100 && other_before.0.len() > 100);
        assert!(before.1.iter().all(|c| c[3] == 1.));
        let (ray, hit) = aim_for(app.world_mut(), frame, cap, id);
        assert_eq!(hit.site.surface, ObjectSurface::VegetationSnow);
        let ground = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let before_ground = ground.snapshot();
        let mut q = SystemState::<SceneContactQuery>::new(app.world_mut());
        let q = q.get(app.world()).unwrap();
        let result = marks
            .confirm_reachable(app.world(), &q, frame, ray, GroundWitness::Miss, 0.2, 0.2)
            .unwrap();
        assert!(result.changed);
        assert_eq!(marks.coverage_at(&hit.site), Some(0.));
        assert_eq!(
            marks.coverage_at(&ObjectFrostSite {
                object_point_m: hit.site.object_point_m + Vec3::Y,
                ..hit.site
            }),
            Some(1.)
        );
        drop(q);
        for _ in 0..5 {
            caps.sync(app.world_mut(), frame, &marks, observer, 0.1, &mat);
        }
        let after = geometry(app.world(), cap);
        assert!(after.1.iter().any(|c| c[3] == 0.));
        assert!(after.1.iter().any(|c| c[3] == 1.));
        assert!(after.1.iter().all(|c| c[3] == 0. || c[3] == 1.));
        assert_eq!(geometry(app.world(), other_cap), other_before);
        assert_eq!(ground.snapshot(), before_ground);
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
        caps.sync(app.world_mut(), frame, &marks, observer, 0., &mat);
        assert_eq!(caps.entity(id), Some(cap));
        assert_eq!(geometry(app.world(), cap), after);
        assert_eq!(
            app.world()
                .get::<VegetationFrostAttachment>(cap)
                .unwrap()
                .produced_frame,
            frame
        );
        assert!(object_site_at_mesh_point(app.world(), cap, old_frame, Vec3::ZERO).is_err());
        let mut next = residents[0].clone();
        next.lod = DecorLod::Lod1;
        render
            .apply(
                app.world_mut(),
                &DecorDelta {
                    lod_changed: vec![next.clone()],
                    ..default()
                },
                &support,
                &t,
                frame,
                &materials,
                |_, _, _| Err("roads".into()),
            )
            .unwrap();
        let (_, new_leaf, _) = install_true_scene(app.world_mut(), root, DecorLod::Lod1, frame);
        leaf = new_leaf;
        for _ in 0..4 {
            caps.sync(app.world_mut(), frame, &marks, observer, 0., &mat);
        }
        let lod_cap = caps.entity(id).unwrap();
        assert_ne!(lod_cap, cap);
        assert!(app.world().get_entity(cap).is_err());
        assert_eq!(
            active_geometry(app.world(), lod_cap).unwrap().lod,
            DecorLod::Lod1
        );
        let lod_geometry = geometry(app.world(), lod_cap);
        render
            .apply(
                app.world_mut(),
                &DecorDelta {
                    removed: vec![id],
                    ..default()
                },
                &support,
                &t,
                frame,
                &materials,
                |_, _, _| Err("roads".into()),
            )
            .unwrap();
        caps.sync(app.world_mut(), frame, &marks, observer, 0., &mat);
        assert!(caps.entity(id).is_none());
        assert!(app.world().get_entity(lod_cap).is_err());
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
        root = render.root(id).unwrap();
        let _ = install_true_scene(app.world_mut(), root, DecorLod::Lod1, frame);
        for _ in 0..4 {
            caps.sync(app.world_mut(), frame, &marks, observer, 0., &mat);
        }
        let revisit = caps.entity(id).unwrap();
        assert_ne!(lod_cap, revisit);
        assert_eq!(geometry(app.world(), revisit), lod_geometry);
        assert_eq!(marks.coverage_at(&hit.site), Some(0.));
        assert_eq!(geometry(app.world(), other_cap), other_before);
        println!(
            "E245_REAL_CAPS before={} after={} lod1={} neighbor={} marks={} stable_rebase_revisit=true",
            before.0.len(),
            after.0.len(),
            lod_geometry.0.len(),
            other_before.0.len(),
            marks.snapshot().entries.len()
        );
    }
}
