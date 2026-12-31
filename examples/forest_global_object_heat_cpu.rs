//! E245 single consumed pulse, real GLB and canonical ground contact contract.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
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
    use global_object_heat::*;
    use global_vegetation_caps::GlobalVegetationCaps;
    use layout::{ForestLayout, ForestLayoutSettings, VegetationKind};
    use preview_aim::AimRay;
    use preview_economy::ForestEconomy;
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
    #[test]
    fn actual_consumed_flame_keeps_clearing_fixed_footprint_after_centre_is_free(){
        use terrain::ForestTerrainSettings;
        let terrain=ForestTerrain::with_settings(42,2000.,ForestTerrainSettings{
            mean_elevation_m:8.,broad_amplitude_m:0.,hill_amplitude_m:0.,detail_amplitude_m:0.,..Default::default()
        }).unwrap();
        let mut frost=FrostSurface::new_compact(2000.,FINE_FACE_RESOLUTION).unwrap();
        let mut economy=ForestEconomy::load(&assets(),true).unwrap();
        let index=economy.tools().iter().position(|tool|tool.id=="flammenwerfer").unwrap();
        economy.purchase(index).unwrap();
        assert!(economy.select(index));
        let d=DVec3::Y;let ground=terrain.ground_position(d).unwrap();
        let frame=LocalFrame::from_radial(ground,d).unwrap();
        let aim=BodyHeatAim{frame,origin:ground+d*1.68,forward:-d,eye_height_m:1.68};
        let mut world=World::new();world.insert_resource(Assets::<Mesh>::default());
        let mut system=SystemState::<SceneContactQuery>::new(&mut world);
        let q=system.get(&world).unwrap();
        let mut marks=GlobalObjectMarks::default();let mut paid=0.;let mut count=0;
        for _ in 0..64{
            let (pulse,_)=economy.server_pulse_profile(index).unwrap();
            let target=resolve_heat_target_with_radius(&world,&q,&terrain,&frost,economy.selected(),aim,0.15,pulse.radius_m).unwrap();
            if !target.eligible(){assert!(matches!(target,HeatTarget::ExposedGround(_)));break}
            let offers=economy.tick_heat(0.05,true,true);
            for offer in offers{
                let got=dispatch_consumed_pulse(&world,&q,&terrain,&mut frost,&mut economy,&mut marks,aim,0.15,offer).unwrap();
                assert!(got.newly_thawed_m2()>0.);
                paid+=got.newly_thawed_m2();count+=1;
            }
        }
        assert!(count>2);
        let (pulse,_)=economy.server_pulse_profile(index).unwrap();
        assert!(!frost.cap_has_thawable(d,f64::from(pulse.radius_m)).unwrap());
        assert!(paid>1.);
    }
    #[test]
    fn actual_plasmaball_profile_consumed_and_due_at_99m(){
        let terrain=ForestTerrain::with_settings(42,2000.,terrain::ForestTerrainSettings{
            mean_elevation_m:8.,broad_amplitude_m:0.,hill_amplitude_m:0.,detail_amplitude_m:0.,..Default::default()
        }).unwrap();
        // Smaller valid static raster for the real 800m² receipt regression;
        // selected fine-raster GPU/performance acceptance remains separate.
        let mut mask=FrostSurface::new(2000.,8192).unwrap();
        let mut economy=ForestEconomy::load_for_extended(&assets(),true).unwrap();
        let index=economy.tools().iter().position(|t|t.id=="plasmawerfer").unwrap();
        assert_eq!(index,13);
        // Detached approved synthetic wallet fixture ONLY for equipping the
        // expensive actual tool, not a credited heat result.
        let cost=economy.tools()[0].price+economy.tools()[index].price;
        economy.restore_persisted_state(100_000.,cost,&[0,index],index).unwrap();
        let (pulse,_)=economy.server_configured_profile(index).unwrap();
        assert_eq!(pulse.reach_m,100.);
        let ground=terrain.ground_position(DVec3::Y).unwrap();
        let frame=LocalFrame::from_radial(ground,DVec3::Y).unwrap();
        let aim=BodyHeatAim{frame,origin:ground+DVec3::Y*99.5,forward:-DVec3::Y,eye_height_m:0.};
        let mut world=World::new();world.insert_resource(Assets::<Mesh>::default());
        let mut state=SystemState::<SceneContactQuery>::new(&mut world);let q=state.get(&world).unwrap();
        let HeatTarget::Ground(hit)=resolve_heat_target_with_radius(&world,&q,&terrain,&mask,economy.selected(),aim,0.15,pulse.radius_m).unwrap()
            else{panic!("actual configured near-100m hit unavailable")};
        assert!(hit.distance_m>98.&&hit.distance_m<100.);
        let offers=economy.tick_routed_heat(0.01,true,true);assert_eq!(offers,vec![pulse]);
        let before=economy.area();let mut marks=GlobalObjectMarks::default();
        let paid=dispatch_due_configured_heat(&world,&q,&terrain,&mut mask,&mut economy,&mut marks,
            aim,0.15,offers[0],hit.distance_m).unwrap();
        assert!(paid.newly_thawed_m2()>0.&&paid.newly_thawed_m2()<=pulse.budget_m2);
        assert!((economy.area()-before-paid.newly_thawed_m2()).abs()<1e-8);
        let outside=BodyHeatAim{origin:ground+DVec3::Y*101.,..aim};
        assert!(!resolve_heat_target_with_radius(&world,&q,&terrain,&mask,economy.selected(),outside,0.15,pulse.radius_m).unwrap().eligible());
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
        let mut ground = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let before_ground = ground.snapshot();
        let mut economy = ForestEconomy::load(&assets(), false).unwrap();
        let before_wallet = economy.balance();
        let aim = BodyHeatAim {
            frame,
            origin: frame.local_to_body(ray.origin().as_dvec3()),
            forward: frame.local_to_body(ray.direction().as_dvec3()) - frame.origin_body(),
            eye_height_m: 0.43,
        };
        let mut state = SystemState::<SceneContactQuery>::new(app.world_mut());
        let q = state.get(app.world()).unwrap();
        let target =
            resolve_heat_target(app.world(), &q, &t, &ground, economy.selected(), aim, 0.15)
                .unwrap();
        assert!(matches!(target,HeatTarget::Object(h) if h.site.id==id));
        let pulse = economy
            .tick_heat(1., true, target.eligible())
            .pop()
            .unwrap();
        assert!((pulse.budget_m2 - 0.01).abs() < 1e-12);
        let result = dispatch_consumed_pulse(
            app.world(),
            &q,
            &t,
            &mut ground,
            &mut economy,
            &mut marks,
            aim,
            0.15,
            pulse,
        )
        .unwrap();
        assert!(matches!(result,PulseOutcome::Object(r) if r.changed));
        assert_eq!(economy.balance(), before_wallet);
        assert_eq!(economy.area(), 0.);
        assert_eq!(ground.snapshot(), before_ground);
        // A fresh consumed cooldown pulse aimed at the same still-rendered cap
        // cannot repeatedly credit area or grow a saturated mark.
        let repeat = economy.tick_heat(1., true, true).pop().unwrap();
        let same = dispatch_consumed_pulse(
            app.world(),
            &q,
            &t,
            &mut ground,
            &mut economy,
            &mut marks,
            aim,
            0.15,
            repeat,
        )
        .unwrap();
        assert!(!same.visual_changed());
        assert_eq!(same.newly_thawed_m2(), 0.);
        let invalid = preview_economy::HeatPulse {
            budget_m2: 100.,
            ..repeat
        };
        assert!(matches!(
            dispatch_consumed_pulse(
                app.world(),
                &q,
                &t,
                &mut ground,
                &mut economy,
                &mut marks,
                aim,
                0.15,
                invalid
            ),
            Err(ObjectHeatError::InvalidPulse)
        ));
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
        assert_eq!(economy.area(), 0.);
        assert_eq!(economy.balance(), before_wallet);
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
        let d = home.direction;
        let earth = t.ground_position(d).unwrap();
        let body = BodyHeatAim {
            frame,
            origin: earth + d * 1.68,
            forward: -d,
            eye_height_m: 1.68,
        };
        let mut st = SystemState::<SceneContactQuery>::new(app.world_mut());
        let q = st.get(app.world()).unwrap();
        let ground_target =
            resolve_heat_target(app.world(), &q, &t, &ground, economy.selected(), body, 0.15)
                .unwrap();
        assert!(matches!(ground_target,HeatTarget::Ground(g) if g.distance_m>0.5));
        let pulse = economy
            .tick_heat(1., true, ground_target.eligible())
            .pop()
            .unwrap();
        let marks_before = marks.snapshot();
        let paid = dispatch_consumed_pulse(
            app.world(),
            &q,
            &t,
            &mut ground,
            &mut economy,
            &mut marks,
            body,
            0.15,
            pulse,
        )
        .unwrap();
        assert!((0.0099..=0.01).contains(&paid.newly_thawed_m2()));
        assert_eq!(marks.snapshot(), marks_before);
        assert_eq!(paid.newly_thawed_m2(), economy.area());
        assert!(economy.balance() > before_wallet);
        println!(
            "E245_ROUTING tree area=0 wallet_unchanged=true canonical_ground_area={:.9}",
            paid.newly_thawed_m2()
        );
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

#[cfg(test)]
mod roof_tests {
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
    use global_object_heat::*;
    use layout::{ForestLayout, ForestLayoutSettings, VegetationKind};
    use preview_aim::AimRay;
    use preview_economy::ForestEconomy;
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
    fn ray_from_actual(world: &World, e: Entity, center: Vec3, normal: Vec3) -> AimRay {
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
    fn real_roof_single_cadence_no_payout_occlusion_and_rebase() {
        let mut f = fixture();
        let id = f.building.id();
        let root = f.render.root(id).unwrap();
        let slot = f.render.frost_slot(id).unwrap();
        let scene = slot_scene(f.app.world(), slot, DecorLod::Lod0);
        let (mesh, centre, normal, _) = install(f.app.world_mut(), root, scene, f.frame, true);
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
        let ray = ray_from_actual(f.app.world(), mesh, centre, normal);
        let to_aim = |frame: LocalFrame, ray: AimRay| BodyHeatAim {
            frame,
            origin: frame.local_to_body(ray.origin().as_dvec3()),
            forward: frame.local_to_body(ray.direction().as_dvec3()) - frame.origin_body(),
            eye_height_m: 0.43,
        };
        let mut e = ForestEconomy::load(&asset_root(), false).unwrap();
        let mut frost = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let before = frost.snapshot();
        let wallet = e.balance();
        let mut marks = GlobalObjectMarks::default();
        let aim = to_aim(f.frame, ray);
        let mut state = SystemState::<SceneContactQuery>::new(f.app.world_mut());
        let q = state.get(f.app.world()).unwrap();
        let target = resolve_heat_target(
            f.app.world(),
            &q,
            &f.terrain,
            &frost,
            e.selected(),
            aim,
            0.15,
        )
        .unwrap();
        let HeatTarget::Object(hit) = target else {
            panic!("real roof target {target:?}")
        };
        assert_eq!(hit.site.id, id);
        let pulse = e.tick_heat(1., true, target.eligible()).pop().unwrap();
        let outcome = dispatch_consumed_pulse(
            f.app.world(),
            &q,
            &f.terrain,
            &mut frost,
            &mut e,
            &mut marks,
            aim,
            0.15,
            pulse,
        )
        .unwrap();
        assert!(outcome.visual_changed());
        assert_eq!(outcome.newly_thawed_m2(), 0.);
        assert_eq!(frost.snapshot(), before);
        assert_eq!(e.balance(), wallet);
        assert_eq!(e.area(), 0.);
        let snapshot = marks.snapshot();
        let again = e.tick_heat(1., true, true).pop().unwrap();
        let repeat = dispatch_consumed_pulse(
            f.app.world(),
            &q,
            &f.terrain,
            &mut frost,
            &mut e,
            &mut marks,
            aim,
            0.15,
            again,
        )
        .unwrap();
        assert!(!repeat.visual_changed());
        assert_eq!(marks.snapshot(), snapshot);
        drop(q);
        // Real authored roof fixture used as an opaque scene blocker to prove
        // first-contact rejection; no fabricated collision box or ground miss.
        f.app
            .world_mut()
            .entity_mut(mesh)
            .insert(SceneContactTag::SolidBlocker);
        let mut state = SystemState::<SceneContactQuery>::new(f.app.world_mut());
        let q = state.get(f.app.world()).unwrap();
        let blocked = resolve_heat_target(
            f.app.world(),
            &q,
            &f.terrain,
            &frost,
            e.selected(),
            aim,
            0.15,
        )
        .unwrap();
        assert!(matches!(blocked, HeatTarget::Blocked { .. }));
        assert!(!blocked.eligible());
        assert!(e.tick_heat(1., true, blocked.eligible()).is_empty());
        drop(q);
        f.app.world_mut().entity_mut(mesh).insert(tag);
        let frame2 = f
            .frame
            .with_origin(f.frame.origin_body() + DVec3::new(18., -7., 11.))
            .unwrap();
        f.render.rebase(f.app.world_mut(), frame2);
        let tr = *f.app.world().get::<Transform>(mesh).unwrap();
        let g = root_global(f.app.world_mut(), root, frame2);
        f.app
            .world_mut()
            .entity_mut(mesh)
            .insert(g.mul_transform(tr));
        let r2 = ray_from_actual(f.app.world(), mesh, centre, normal);
        let a2 = to_aim(frame2, r2);
        let mut state = SystemState::<SceneContactQuery>::new(f.app.world_mut());
        let q = state.get(f.app.world()).unwrap();
        let target2 = resolve_heat_target(
            f.app.world(),
            &q,
            &f.terrain,
            &frost,
            e.selected(),
            a2,
            0.15,
        )
        .unwrap();
        let HeatTarget::Object(h2) = target2 else {
            panic!("rebased roof {target2:?}")
        };
        assert_eq!(h2.site.id, id);
        assert!(h2.site.body_point.distance(hit.site.body_point) < 0.0001);
        let pulse2 = e.tick_heat(1., true, target2.eligible()).pop().unwrap();
        let out = dispatch_consumed_pulse(
            f.app.world(),
            &q,
            &f.terrain,
            &mut frost,
            &mut e,
            &mut marks,
            a2,
            0.15,
            pulse2,
        )
        .unwrap();
        assert!(!out.visual_changed());
        assert_eq!(frost.snapshot(), before);
        assert_eq!(marks.snapshot(), snapshot);
        assert_eq!(e.balance(), wallet);
        assert_eq!(e.area(), 0.);
        println!(
            "E245_ROOF_DISPATCH hit={:.6} rebase_error={:.8} area=0 wallet_unchanged=true",
            hit.distance_m,
            h2.site.body_point.distance(hit.site.body_point)
        );
    }
}
