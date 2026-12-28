//! E245 actual authored geometry and stable object-owner/contact contracts.
//! No native GPU test; real GLB primitives are loaded headlessly. The fixture
//! explicitly publishes a ready pair's visibility/current-LOD after loading
//! its mesh, so the renderer's real readiness gate remains a separate proof.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
#[path = "../src/forest_planet/global_object_frost.rs"]
mod global_object_frost;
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
mod object_tests {
    use super::*;
    use bevy::{
        app::TaskPoolPlugin,
        asset::{AssetPlugin, RenderAssetUsages},
        ecs::system::SystemState,
        gltf::gltf,
        math::DVec3,
        mesh::{Indices, PrimitiveTopology},
        prelude::*,
        world_serialization::WorldAsset,
    };
    use global_decor_render::{
        DecorBodyPose, DecorCurrentLod, DecorMaterials, DecorScene, GlobalDecorRender,
    };
    use global_decor_stream::{DecorAnchor, DecorDelta, DecorLod, DecorResident};
    use global_object_frost::*;
    use layout::{ForestLayout, ForestLayoutSettings, VegetationKind};
    use preview_aim::AimRay;
    use preview_scene_contact::{SceneContactQuery, SceneContactTag};
    use preview_snow_coverage::SnowCoverageMode;
    use preview_streaming_mesh::LocalFrame;
    use preview_world_placements::place_village;
    use preview_world_support::WorldSupport;
    use std::path::{Path, PathBuf};
    use terrain::ForestTerrain;
    use thaw::{FINE_FACE_RESOLUTION, FrostSurface};

    fn asset_root() -> PathBuf {
        std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("assets"))
    }

    struct Primitive {
        mesh: Mesh,
        tr: Transform,
        center: Vec3,
        normal: Vec3,
        count: usize,
        node: String,
    }
    fn authored(path: &Path, roof: bool) -> Primitive {
        let data = gltf::Gltf::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let node = data
            .nodes()
            .find(|n| {
                n.mesh().is_some()
                    && if roof {
                        n.name().is_some_and(|s| s.starts_with("Frost_Dach_"))
                    } else {
                        n.name().is_some_and(|s| s.contains("Laub"))
                    }
            })
            .unwrap_or_else(|| panic!("no real authored geometry in {}", path.display()));
        let primitive = node.mesh().unwrap().primitives().next().unwrap();
        assert_eq!(primitive.mode(), gltf::mesh::Mode::Triangles);
        let reader = primitive.reader(|_| data.blob.as_deref());
        let positions = reader.read_positions().unwrap().collect::<Vec<_>>();
        let count = positions.len();
        let indices = reader
            .read_indices()
            .map(|i| i.into_u32().collect::<Vec<_>>())
            .unwrap_or_else(|| (0..count as u32).collect());
        // Accumulate actual authored parent transforms, rather than inventing
        // a proxy box at the model anchor.
        let parent_of = |child: usize| {
            data.nodes()
                .find(|n| n.children().any(|c| c.index() == child))
        };
        let mut matrix = Mat4::from_cols_array_2d(&node.transform().matrix());
        let mut index = node.index();
        for _ in 0..32 {
            let Some(parent) = parent_of(index) else {
                break;
            };
            matrix = Mat4::from_cols_array_2d(&parent.transform().matrix()) * matrix;
            index = parent.index();
        }
        let tr = Transform::from_matrix(matrix);
        let mut top = None::<(f32, Vec3, Vec3)>;
        for tri in indices.chunks_exact(3) {
            let [a, b, c] =
                [tri[0], tri[1], tri[2]].map(|i| Vec3::from_array(positions[i as usize]));
            let Some(normal) = (b - a).cross(c - a).try_normalize() else {
                continue;
            };
            let center = (a + b + c) / 3.;
            let model_normal = tr.rotation * normal;
            if model_normal.y.abs() < 0.25 {
                continue;
            }
            let model_y = matrix.transform_point3(center).y;
            // Pick an actual upper-facing triangle center; orient ray from the
            // exterior even if an exporter wound a primitive backwards.
            if top.as_ref().is_none_or(|(y, _, _)| model_y > *y) {
                top = Some((
                    model_y,
                    center,
                    if model_normal.y > 0. { normal } else { -normal },
                ));
            }
        }
        let (_, center, normal) = top.expect("real upper-facing GLB triangle");
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_indices(Indices::U32(indices));
        Primitive {
            mesh,
            tr,
            center,
            normal,
            count,
            node: node.name().unwrap_or("authored").to_owned(),
        }
    }

    struct Fixture {
        app: App,
        render: GlobalDecorRender,
        terrain: ForestTerrain,
        support: WorldSupport,
        frame: LocalFrame,
        building: DecorResident,
        tree: DecorResident,
        materials: DecorMaterials,
    }
    fn fixture() -> Fixture {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let village = place_village(&layout, &terrain, home.id).unwrap();
        let mut support = WorldSupport::default();
        support.load(&terrain, &village).unwrap();
        let b = village
            .buildings
            .iter()
            .find(|b| b.model.contains("haeuser/huette_"))
            .unwrap()
            .clone();
        let right = home.direction.cross(home.access_heading).normalize();
        let mut chosen = None;
        for dx in [-0.08, -0.04, 0., 0.04, 0.08] {
            for dy in [-0.08, -0.04, 0., 0.04, 0.08] {
                let q = (home.direction + home.access_heading * dx + right * dy).normalize();
                if let Some(a) = layout
                    .vegetation_for_cell(&terrain, layout.cell_for(q).unwrap())
                    .into_iter()
                    .find(|a| {
                        matches!(
                            a.kind,
                            VegetationKind::Conifer
                                | VegetationKind::Broadleaf
                                | VegetationKind::Birch
                        )
                    })
                {
                    chosen = Some(a);
                    break;
                }
            }
            if chosen.is_some() {
                break;
            }
        }
        let tree = DecorResident {
            anchor: DecorAnchor::Vegetation(chosen.expect("seed42 tree anchor")),
            lod: DecorLod::Lod0,
        };
        let frame = LocalFrame::from_radial(home.ground_position, home.direction).unwrap();
        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin {
                file_path: asset_root().to_string_lossy().into_owned(),
                ..default()
            },
        ));
        app.init_asset::<WorldAsset>().init_asset::<Mesh>();
        let mut render = GlobalDecorRender::default();
        let materials = DecorMaterials {
            cube: Handle::default(),
            step: Handle::default(),
        };
        let building = DecorResident {
            anchor: DecorAnchor::Building(b),
            lod: DecorLod::Lod0,
        };
        render
            .apply(
                app.world_mut(),
                &DecorDelta {
                    added: vec![building.clone(), tree.clone()],
                    ..default()
                },
                &support,
                &terrain,
                frame,
                &materials,
                |_, _, _| Err("roads not requested".into()),
            )
            .unwrap();
        Fixture {
            app,
            render,
            terrain,
            support,
            frame,
            building,
            tree,
            materials,
        }
    }
    fn slot_scene(world: &World, slot: Entity, lod: DecorLod) -> Entity {
        world
            .get::<Children>(slot)
            .unwrap()
            .iter()
            .find(|&e| world.get::<DecorScene>(e).is_some_and(|s| s.lod == lod))
            .unwrap()
    }
    fn base_slot(world: &World, root: Entity) -> Entity {
        world
            .get::<Children>(root)
            .unwrap()
            .iter()
            .find(|&e| world.get::<global_decor_render::DecorBaseSlot>(e).is_some())
            .unwrap()
    }
    fn root_global(world: &mut World, root: Entity, frame: LocalFrame) -> GlobalTransform {
        let pose = *world.get::<DecorBodyPose>(root).unwrap();
        let global = GlobalTransform::from(pose.transform(frame));
        world
            .entity_mut(root)
            .insert((global, InheritedVisibility::VISIBLE));
        global
    }
    fn mark_ready(
        world: &mut World,
        root: Entity,
        slot: Entity,
        scene: Entity,
        lod: DecorLod,
        frame: LocalFrame,
    ) {
        // Test harness's explicit ready geometry publication; does not claim
        // asynchronous Bevy loader or real renderer's activation was tested.
        root_global(world, root, frame);
        world.entity_mut(root).insert(DecorCurrentLod(lod));
        world
            .entity_mut(slot)
            .insert((Visibility::Inherited, InheritedVisibility::VISIBLE));
        world
            .entity_mut(scene)
            .insert((Visibility::Inherited, InheritedVisibility::VISIBLE));
    }
    fn install(
        world: &mut World,
        root: Entity,
        scene: Entity,
        frame: LocalFrame,
        roof: bool,
    ) -> (Entity, Vec3, Vec3, usize) {
        let name = world.get::<Name>(scene).unwrap().as_str();
        let p = authored(&asset_root().join(name), roof);
        let count = p.count;
        let center = p.center;
        let normal = p.normal;
        let tr = p.tr;
        let handle = world.resource_mut::<Assets<Mesh>>().add(p.mesh);
        let global = root_global(world, root, frame).mul_transform(tr);
        let entity = world
            .spawn((
                Name::new(p.node),
                Mesh3d(handle),
                tr,
                global,
                Visibility::Inherited,
                InheritedVisibility::VISIBLE,
                ChildOf(scene),
            ))
            .id();
        (entity, center, normal, count)
    }
    fn ray(world: &World, e: Entity, center: Vec3, normal: Vec3) -> AimRay {
        let g = world.get::<GlobalTransform>(e).unwrap();
        let point = g.transform_point(center);
        let dir = g.affine().transform_vector3(normal).normalize();
        AimRay::new(point + dir * 0.25, -dir, 0.5).unwrap()
    }
    fn actual_contact(
        world: &mut World,
        frame: LocalFrame,
        aim: AimRay,
        ground: GroundWitness,
    ) -> Result<ObjectContactOutcome, ObjectFrostError> {
        let mut state = SystemState::<SceneContactQuery>::new(world);
        let q = state.get(world).unwrap();
        resolve_object_contact(world, &q, frame, aim, ground)
    }
    fn confirm_actual(
        world: &mut World,
        marks: &mut GlobalObjectMarks,
        frame: LocalFrame,
        aim: AimRay,
        ground: GroundWitness,
        radius: f32,
        budget: f64,
    ) -> Result<ObjectMarkResult, ObjectFrostError> {
        let mut state = SystemState::<SceneContactQuery>::new(world);
        let q = state.get(world).unwrap();
        marks.confirm_reachable(world, &q, frame, aim, ground, radius, budget)
    }
    fn match_object(out: ObjectContactOutcome) -> ObjectFrostContact {
        if let ObjectContactOutcome::Object(c) = out {
            c
        } else {
            panic!("wanted actual object contact, got {out:?}")
        }
    }
    #[test]
    fn real_roof_contact_read_only_and_rebase_lod_revisit_keep_stable_owner() {
        let mut f = fixture();
        let id = f.building.id();
        let root = f.render.root(id).unwrap();
        let slot = f.render.frost_slot(id).unwrap();
        let scene = slot_scene(f.app.world(), slot, DecorLod::Lod0);
        let (mesh, center, normal, count) = install(f.app.world_mut(), root, scene, f.frame, true);
        assert!(
            active_geometry(f.app.world(), mesh).is_err(),
            "hidden not-yet-active frost must not pick"
        );
        mark_ready(
            f.app.world_mut(),
            root,
            slot,
            scene,
            DecorLod::Lod0,
            f.frame,
        );
        let tag = frost_contact_tag(f.app.world(), mesh, SnowCoverageMode::Opaque)
            .unwrap()
            .unwrap();
        f.app.world_mut().entity_mut(mesh).insert(tag);
        let aim = ray(f.app.world(), mesh, center, normal);
        // The real roof is well above the actual fixed terrain throughout the
        // configured 0.5m breath ray; no invented ground contact is supplied.
        for n in 0..=50 {
            let body = f
                .frame
                .local_to_body(aim.point_at(n as f32 * 0.01).as_dvec3());
            let g = f.terrain.ground_position(body.normalize()).unwrap();
            assert!(body.length() - g.length() > 0.5);
        }
        let hit = match_object(
            actual_contact(f.app.world_mut(), f.frame, aim, GroundWitness::Miss).unwrap(),
        );
        assert_eq!(hit.site.id, id);
        assert_eq!(hit.site.surface, ObjectSurface::BuildingShell);
        let mut marks = GlobalObjectMarks::default();
        assert!(
            confirm_actual(
                f.app.world_mut(),
                &mut marks,
                f.frame,
                aim,
                GroundWitness::Unknown,
                0.2,
                0.2
            )
            .is_err()
        );
        assert!(
            confirm_actual(
                f.app.world_mut(),
                &mut marks,
                f.frame,
                aim,
                GroundWitness::Miss,
                0.2,
                0.
            )
            .is_err()
        );
        assert!(marks.snapshot().entries.is_empty());
        let marked = confirm_actual(
            f.app.world_mut(),
            &mut marks,
            f.frame,
            aim,
            GroundWitness::Miss,
            0.2,
            0.2,
        )
        .unwrap();
        assert!(marked.changed);
        assert_eq!(marks.coverage_at(&hit.site), Some(0.));
        assert_eq!(
            confirmed_sample(Some(&marks), &hit.site)
                .unwrap()
                .unwrap()
                .scalar,
            0
        );
        let far_point = ObjectFrostSite {
            object_point_m: hit.site.object_point_m + Vec3::Y,
            ..hit.site
        };
        let other = ObjectFrostSite {
            id: f.tree.id(),
            ..hit.site
        };
        assert_eq!(marks.coverage_at(&far_point), Some(1.));
        assert_eq!(marks.coverage_at(&other), Some(1.));
        let snapshot = marks.snapshot();
        assert!(
            !confirm_actual(
                f.app.world_mut(),
                &mut marks,
                f.frame,
                aim,
                GroundWitness::Miss,
                0.2,
                0.2
            )
            .unwrap()
            .changed
        );
        assert_eq!(marks.snapshot(), snapshot);
        let restored =
            GlobalObjectMarks::from_snapshot(snapshot.clone(), |candidate| candidate == id)
                .unwrap();
        assert_eq!(restored.snapshot(), snapshot);
        assert_eq!(restored.coverage_at(&hit.site), Some(0.));
        assert!(GlobalObjectMarks::from_snapshot(snapshot.clone(), |_| false).is_err());
        let mut invalid = snapshot.clone();
        invalid.entries[0].point_m.x = f32::NAN;
        assert!(GlobalObjectMarks::from_snapshot(invalid, |_| true).is_err());
        let mut invalid = snapshot.clone();
        invalid.entries.push(invalid.entries[0].clone());
        invalid.revision += 1;
        assert!(GlobalObjectMarks::from_snapshot(invalid, |_| true).is_err());

        assert!((hit.distance_m - 0.25).abs() < 0.005);
        assert!(
            ObjectContactOutcome::Object(hit)
                .ground_blocker_m()
                .is_some()
        );
        // Boundary input test using the real selected triangle: a coincident
        // supplied distance never changes the object target into ground. This
        // constructed input is not claimed to be an actual terrain witness.
        let tie = GroundWitness::Hit {
            distance_m: f64::from(hit.distance_m),
            body_point: f
                .frame
                .local_to_body(aim.point_at(hit.distance_m).as_dvec3()),
        };
        let tied = match_object(actual_contact(f.app.world_mut(), f.frame, aim, tie).unwrap());
        assert_eq!(tied.site.id, id);
        assert!(actual_contact(f.app.world_mut(), f.frame, aim, GroundWitness::Unknown).is_err());
        let anchor_site =
            object_site_at_mesh_point(f.app.world(), mesh, f.frame, Vec3::ZERO).unwrap();
        assert_eq!(anchor_site.id, id);
        assert_eq!(confirmed_sample(None, &hit.site).unwrap(), None);
        let mut frost = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        // Projected ground witness may be cleared, but the object result
        // remains unavailable without its own confirmed authority. No update
        // is initiated by the adapter; this explicit test mutates ground only.
        frost
            .apply_budgeted_disc(hit.site.body_point.normalize(), 0.05, 0.01)
            .unwrap();
        let before = frost.snapshot();
        assert!(projected_ground_only(&frost, hit.site).unwrap().0 < 255);
        assert_eq!(confirmed_sample(None, &hit.site).unwrap(), None);
        let mut budget = count;
        let read = read_visual_mesh(f.app.world(), mesh, f.frame, None, &mut budget).unwrap();
        assert_eq!(read.samples.len(), count);
        assert!(read.samples.iter().all(Option::is_none));
        assert_eq!(budget, 0);
        assert_eq!(frost.snapshot(), before);
        // Newly rebased root has stale child transform until the fixture has
        // propagated its same authored node. Never re-key by render origin.
        let frame2 = f
            .frame
            .with_origin(f.frame.origin_body() + DVec3::new(19., 7., -4.))
            .unwrap();
        f.render.rebase(f.app.world_mut(), frame2);
        assert!(read_visual_mesh(f.app.world(), mesh, frame2, None, &mut count.clone()).is_err());
        let tr = *f.app.world().get::<Transform>(mesh).unwrap();
        let rebased_root = root_global(f.app.world_mut(), root, frame2);
        // Even after the root's GlobalTransform is refreshed, the previous
        // child's world transform cannot be mistaken for present geometry.
        assert_eq!(
            read_visual_mesh(f.app.world(), mesh, frame2, None, &mut count.clone()).unwrap_err(),
            ObjectFrostError::InvalidPose
        );
        let global = rebased_root.mul_transform(tr);
        f.app.world_mut().entity_mut(mesh).insert(global);
        let aim2 = ray(f.app.world(), mesh, center, normal);
        let hit2 = match_object(
            actual_contact(f.app.world_mut(), frame2, aim2, GroundWitness::Miss).unwrap(),
        );
        assert_eq!(hit2.site.id, id);
        assert!(hit2.site.model_point.distance(hit.site.model_point) < 2e-4);
        assert!(hit2.site.body_point.distance(hit.site.body_point) < 2e-4);
        assert_eq!(marks.coverage_at(&hit2.site), Some(0.));
        assert_eq!(restored.coverage_at(&hit2.site), Some(0.));

        // Real authored LOD1 roof primitive replaces the old token while the
        // stable DecorFrostSlot and DecorId stay unchanged.
        let mut next = f.building.clone();
        next.lod = DecorLod::Lod1;
        f.render
            .apply(
                f.app.world_mut(),
                &DecorDelta {
                    lod_changed: vec![next.clone()],
                    ..default()
                },
                &f.support,
                &f.terrain,
                frame2,
                &f.materials,
                |_, _, _| Err("roads not requested".into()),
            )
            .unwrap();
        assert_eq!(f.render.root(id), Some(root));
        assert_eq!(f.render.frost_slot(id), Some(slot));
        let next_scene = slot_scene(f.app.world(), slot, DecorLod::Lod1);
        let (m1, c1, n1, count1) = install(f.app.world_mut(), root, next_scene, frame2, true);
        assert!(active_geometry(f.app.world(), m1).is_err());
        mark_ready(
            f.app.world_mut(),
            root,
            slot,
            next_scene,
            DecorLod::Lod1,
            frame2,
        );
        let t1 = frost_contact_tag(f.app.world(), m1, SnowCoverageMode::Opaque)
            .unwrap()
            .unwrap();
        f.app.world_mut().entity_mut(m1).insert(t1);
        assert!(active_geometry(f.app.world(), mesh).is_err());
        let r1 = ray(f.app.world(), m1, c1, n1);
        let h1 = match_object(
            actual_contact(f.app.world_mut(), frame2, r1, GroundWitness::Miss).unwrap(),
        );
        assert_eq!(h1.site.id, id);
        assert_eq!(h1.geometry.lod, DecorLod::Lod1);
        let mut budget = count1;
        let live_read =
            read_visual_mesh(f.app.world(), m1, frame2, Some(&marks), &mut budget).unwrap();
        assert_eq!(live_read.revision, Some(snapshot.revision));
        assert!(live_read.samples.iter().all(Option::is_some));

        assert_eq!(confirmed_sample(None, &h1.site).unwrap(), None);
        f.render
            .apply(
                f.app.world_mut(),
                &DecorDelta {
                    removed: vec![id],
                    ..default()
                },
                &f.support,
                &f.terrain,
                frame2,
                &f.materials,
                |_, _, _| Err("roads not requested".into()),
            )
            .unwrap();
        assert!(active_geometry(f.app.world(), m1).is_err());
        f.render
            .apply(
                f.app.world_mut(),
                &DecorDelta {
                    added: vec![next.clone()],
                    ..default()
                },
                &f.support,
                &f.terrain,
                frame2,
                &f.materials,
                |_, _, _| Err("roads not requested".into()),
            )
            .unwrap();
        let r2 = f.render.root(id).unwrap();
        let s2 = f.render.frost_slot(id).unwrap();
        assert_ne!(r2, root);
        assert_ne!(s2, slot);
        let sc2 = slot_scene(f.app.world(), s2, DecorLod::Lod1);
        let (m2, c2, n2, _) = install(f.app.world_mut(), r2, sc2, frame2, true);
        mark_ready(f.app.world_mut(), r2, s2, sc2, DecorLod::Lod1, frame2);
        let t2 = frost_contact_tag(f.app.world(), m2, SnowCoverageMode::Opaque)
            .unwrap()
            .unwrap();
        f.app.world_mut().entity_mut(m2).insert(t2);
        let r2ray = ray(f.app.world(), m2, c2, n2);
        let h2 = match_object(
            actual_contact(f.app.world_mut(), frame2, r2ray, GroundWitness::Miss).unwrap(),
        );
        assert_eq!(h2.site.id, id);
        assert!(h2.site.model_point.distance(h1.site.model_point) < 1e-5);
        assert_eq!(marks.coverage_at(&h2.site), marks.coverage_at(&h1.site));
        assert_eq!(marks.snapshot(), snapshot);

        assert_eq!(frost.snapshot(), before);
        println!(
            "E245_REAL_ROOF model={} vertices_lod0={count} vertices_lod1={count1} hit_m={:.6} rebase_error_m={:.8} stable_id_revisit=true marks_roundtrip=true",
            f.app.world().get::<Name>(sc2).unwrap(),
            hit.distance_m,
            hit2.site.body_point.distance(hit.site.body_point)
        );
    }
    #[test]
    fn actual_tree_source_has_stable_visual_samples_but_is_not_snow_contact() {
        let mut f = fixture();
        let id = f.tree.id();
        let root = f.render.root(id).unwrap();
        assert!(f.render.frost_slot(id).is_none());
        let slot = base_slot(f.app.world(), root);
        let sc = slot_scene(f.app.world(), slot, DecorLod::Lod0);
        let (mesh, c, n, count) = install(f.app.world_mut(), root, sc, f.frame, false);
        mark_ready(f.app.world_mut(), root, slot, sc, DecorLod::Lod0, f.frame);
        let g = active_geometry(f.app.world(), mesh).unwrap();
        assert_eq!(g.id, id);
        assert_eq!(g.surface, ObjectSurface::VegetationSource);
        assert_eq!(
            frost_contact_tag(f.app.world(), mesh, SnowCoverageMode::Opaque).unwrap(),
            None
        );
        let mut budget = count - 1;
        assert_eq!(
            read_visual_mesh(f.app.world(), mesh, f.frame, None, &mut budget).unwrap_err(),
            ObjectFrostError::WorkLimit
        );
        budget = count;
        let read = read_visual_mesh(f.app.world(), mesh, f.frame, None, &mut budget).unwrap();
        assert_eq!(read.geometry.id, id);
        assert!(read.samples.iter().all(Option::is_none));
        assert_eq!(budget, 0);
        // Even a mistaken caller tag on an actual bare plant source cannot
        // fabricate a valid object frost contact or ground receipt.
        f.app
            .world_mut()
            .entity_mut(mesh)
            .insert(SceneContactTag::SnowSurface(mesh.to_bits()));
        let aim = ray(f.app.world(), mesh, c, n);
        assert_eq!(
            actual_contact(f.app.world_mut(), f.frame, aim, GroundWitness::Miss).unwrap_err(),
            ObjectFrostError::UnregisteredGeometry
        );
        let mut marks = GlobalObjectMarks::default();
        assert!(
            confirm_actual(
                f.app.world_mut(),
                &mut marks,
                f.frame,
                aim,
                GroundWitness::Miss,
                0.2,
                0.2
            )
            .is_err()
        );
        assert!(marks.snapshot().entries.is_empty());
        println!(
            "E245_REAL_TREE model={} vertices={count} stable_id={id:?} object_frost_slot=false authority=unavailable",
            f.app.world().get::<Name>(sc).unwrap()
        );
    }
}
