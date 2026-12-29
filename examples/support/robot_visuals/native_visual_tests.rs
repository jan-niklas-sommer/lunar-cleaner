//! Native loader and display boundary. As in forest_global_automation_cpu, this
//! test supplies an accepted purchase and permit. It runs no fleet, menu,
//! wallet or network session and does not stand in for their admission checks.
use super::*;
use bevy::{
    animation::AnimationPlugin,
    asset::LoadContext,
    camera::visibility::VisibilityPlugin,
    gltf::{
        GltfMaterial, GltfPlugin,
        extensions::{ErasedGltfExtensionHandler, GltfExtensionHandler, GltfExtensionHandlers},
        gltf,
    },
    image::{CompressedImageFormats, ImageLoader, ImagePlugin},
    mesh::MeshPlugin,
    time::TimeUpdateStrategy,
    transform::TransformPlugin,
    world_serialization::WorldSerializationPlugin,
};
use global_automation::{GlobalAutomation, RobotSettings};
use std::time::{Duration, Instant};

// CPU equivalent of PbrPlugin's GLTF material registration, following
// forest_global_frost_scene_cpu. All robot primitives use named materials.
#[derive(Clone)]
struct CpuMaterials;
impl GltfExtensionHandler for CpuMaterials {
    fn dyn_clone(&self) -> Box<dyn ErasedGltfExtensionHandler> {
        Box::new(self.clone())
    }

    fn on_material(
        &mut self,
        ctx: &mut LoadContext<'_>,
        _: &gltf::Material,
        _: Handle<GltfMaterial>,
        material: &GltfMaterial,
        label: &str,
    ) {
        let standard = bevy::pbr::gltf::standard_material_from_gltf_material(material);
        ctx.add_labeled_asset(format!("{label}/std"), standard);
    }

    fn on_spawn_mesh_and_material(
        &mut self,
        ctx: &mut LoadContext<'_>,
        _: &gltf::Primitive,
        _: &gltf::Mesh,
        _: &gltf::Material,
        entity: &mut bevy::ecs::world::EntityWorldMut,
        label: &str,
    ) {
        entity.insert(MeshMaterial3d(
            ctx.get_label_handle::<StandardMaterial>(format!("{label}/std")),
        ));
    }
}

fn install_models(app: &mut App, root: &Path, selected: bool) {
    let server = app.world().resource::<AssetServer>();
    let models = if selected {
        let source = VerifiedRobotTrackSource::verify(root).unwrap();
        let bank = RobotModels::load_selected(server, root, source).unwrap();
        app.add_systems(
            PreUpdate,
            RobotModels::watch_sources.before(RobotModels::refresh),
        );
        bank
    } else {
        RobotModels::load(server)
    };
    app.insert_resource(models);
}

fn native_app(root: &Path, selected: bool) -> App {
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
        VisibilityPlugin,
        ImagePlugin::default(),
        AnimationPlugin,
        GltfPlugin::default(),
    ))
    .init_asset::<StandardMaterial>()
    .register_asset_loader(ImageLoader::new(CompressedImageFormats::NONE))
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
    .register_type::<Aabb>()
    .register_type::<bevy::gltf::GltfMeshName>()
    .register_type::<bevy::gltf::GltfSceneName>()
    .register_type::<bevy::gltf::GltfMaterialName>()
    .register_type::<bevy::gltf::GltfExtras>()
    .register_type::<bevy::gltf::GltfSceneExtras>()
    .register_type::<bevy::gltf::GltfMeshExtras>()
    .register_type::<bevy::gltf::GltfMaterialExtras>()
    .register_type::<bevy::animation::AnimationTargetId>()
    .register_type::<bevy::animation::AnimatedBy>()
    .register_type::<AnimationPlayer>()
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        150,
    )))
    .add_systems(PreUpdate, RobotModels::refresh);
    app.world_mut()
        .resource_mut::<GltfExtensionHandlers>()
        .0
        .write_blocking()
        .push(Box::new(CpuMaterials));
    app.finish();
    app.cleanup();
    install_models(&mut app, root, selected);
    let timeout = Instant::now() + Duration::from_secs(30);
    while !RobotModels::ready(app.world()) {
        assert!(
            Instant::now() < timeout,
            "original shape or one of six GLBs unavailable"
        );
        app.update();
        std::thread::sleep(Duration::from_millis(1));
    }
    app
}

// Both the regular test and the optional GPU run use exactly this purchase
// fixture. The two callbacks stand in for admission and permitted movement.
// A real hit, the budgeted disc and the single-use work intent come from the game.
fn supplied_step(
    world: &World,
    owner: &mut GlobalAutomation,
    frost: &mut FrostSurface,
    id: RobotId,
    shape: Shape,
    tick: u64,
    stop: Option<f64>,
) -> Option<ThawDelta> {
    let seconds = world.resource::<Time>().delta_secs_f64();
    let view = world.resource::<WorldView>();
    let permits = [WorkPermit { robot: id, seconds }];
    let mut offers = owner
        .advance_with_contact(
            tick,
            seconds,
            frost,
            &permits,
            1.,
            |_, _, _, dir, _| earth(view, dir),
            |_, kind, from, reached, f| {
                let up = reached.normalize();
                let heading = tangent(-from.normalize(), up);
                // Keep the accepted fixture on the same contact plane as the
                // native view, including the selected original track profile.
                let position =
                    Position::at(world, kind, reached, shape, heading, Some(f), false, true)?;
                let pose = position.render_frame(f)?;
                let origin = pose.local_to_body(shape.effect.as_dvec3());
                let hit = global_heat::first_ground_contact(
                    &view.terrain,
                    f,
                    SNOW_M,
                    origin,
                    -origin.normalize(),
                    position.heat_reach()?,
                    stop,
                )?;
                Some(hit.direction)
            },
        )
        .unwrap();
    assert!(offers.len() <= 1);
    let offer = offers.pop()?;
    Some(
        owner
            .dispatch_once(offer, |work| {
                frost
                    .apply_budgeted_disc(work.center(), work.radius_m(), work.budget_m2())
                    .map_err(|e| e.to_string())
            })
            .unwrap(),
    )
}

#[path = "native_capture.rs"]
mod native_capture;

// Exercise the selected V7 import and actual scheduled surface pass. The
// purchase fixture grants only the two terrain anchors. It does not grant
// a station, build a second support model or change the thaw simulation.
#[test]
fn selected_tracks_seat_both_rigs_once_and_revoke_pending_visuals() {
    let root = std::env::var_os("FOREST_ASSET_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"));
    let mut app = native_app(&root, true);
    let bank = app.world().resource::<RobotModels>();
    let profile = bank.selected_source().unwrap().profile().clone();
    let original_mesh = *bank.small.sources.meshes.first().unwrap();
    let settings =
        RobotSettings::from_toml(&std::fs::read_to_string(root.join("balancing.toml")).unwrap())
            .unwrap();
    let terrain = Arc::new(ForestTerrain::new(42, RADIUS).unwrap());
    let layout = Arc::new(ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap());
    let frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
    let mut owner = GlobalAutomation::new(settings, &frost).unwrap();
    let kinds = [RobotKind::Small, RobotKind::Large];

    // Require two distinct tilted supports in sight of the same observer.
    let support = |kind, dir| {
        let ground = terrain.ground_position(dir)?;
        let tracks = bank.model(kind).shape?.tracks?;
        let plane = contact_plane::fit_original_robot_contact(
            &terrain,
            &frost,
            ground,
            initial_heading(ground)?,
            tracks.terms,
            &tracks.source,
            SNOW_M,
        )?;
        (plane.slope_deg > 0.01).then_some(plane)
    };
    let planes = (0..256)
        .find_map(|i| {
            let a = step_dir(DVec3::Y, DVec3::X, i as f64 * 8.);
            Some([
                support(kinds[0], a)?,
                support(kinds[1], step_dir(a, DVec3::Z, 8.))?,
            ])
        })
        .expect("two original robot supports");
    let frame = radial_frame(planes[0].ground).unwrap();
    app.insert_resource(WorldView {
        terrain,
        layout,
        support: WorldSupport::default(),
        center: Some(planes[0].ground.normalize()),
        entities: vec![],
        villages: vec![],
        woody: vec![],
    });
    let mut ids = Vec::new();
    for (i, (kind, plane)) in kinds.into_iter().zip(planes).enumerate() {
        ids.push(
            owner
                .buy_robot(
                    kind,
                    plane.ground,
                    global_supply::OrderId {
                        player: 0,
                        seq: i as u32 + 1,
                    },
                    |p, k| p == plane.ground && k == kind,
                    |_, _| Ok(()),
                )
                .unwrap(),
        );
    }
    app.init_resource::<RobotPresentation>();
    let sync = |app: &mut App| {
        app.world_mut()
            .resource_scope(|w, mut p: Mut<RobotPresentation>| {
                p.sync(w, frame, &frost, owner.robots()).unwrap();
            });
    };
    for _ in 0..16 {
        sync(&mut app);
        app.update();
        if app
            .world()
            .resource::<RobotPresentation>()
            .rows
            .values()
            .all(|r| r.position.ready)
        {
            break;
        }
    }
    let current = |w: &World| {
        w.resource::<RobotPresentation>().combined_rows_current(
            w,
            frame,
            &frost,
            owner.robots(),
            true,
        )
    };
    assert!(current(app.world()));
    let mut treads = Vec::new();
    for (&id, plane) in ids.iter().zip(planes) {
        let world = app.world();
        let row = &world.resource::<RobotPresentation>().rows[&id];
        assert_eq!(row.position.render_frame(&frost), Some(plane.frame));
        assert_eq!(row.position.occupied(), Some(plane.envelope));
        assert_eq!(row.correction, Transform::IDENTITY);
        let expected = global_decor_render::DecorBodyPose::from_frame(plane.frame)
            .transform(frame)
            .compute_affine();
        for lod in row.rig.roots {
            assert_eq!(world.get::<Transform>(lod), Some(&Transform::IDENTITY));
            assert!(native_homebase::propagated_affine_matches(
                world.get::<GlobalTransform>(lod).unwrap().affine(),
                expected
            ));
        }
        let (_, belt) = row
            .rig
            .primitives()
            .find(|&(_, e)| {
                world
                    .get::<bevy::gltf::GltfMaterialName>(e)
                    .is_some_and(|n| n.0.as_str() == "Tread")
            })
            .unwrap();
        let tread = world
            .get::<MeshMaterial3d<StandardMaterial>>(belt)
            .unwrap()
            .0
            .id();
        assert!(world.resource::<AssetServer>().get_path(tread).is_none());
        treads.push(tread);
    }
    assert_ne!(treads[0], treads[1]);
    // A real private material write goes through Assets' event queue. Allow
    // Last to publish the event and PreUpdate on the next frame to see it.
    app.world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .get_mut(treads[0])
        .unwrap()
        .perceptual_roughness = 0.73;
    app.update();
    app.update();
    assert!(RobotModels::matches_support_profile(
        app.world(),
        Some(&profile)
    ));
    assert!(current(app.world()));

    // Trigger the very same Modified event that a source edit delivers,
    // with every handle still present. Missing-handle checks alone cannot
    // pass this test. Revocation must precede the pending PostUpdate.
    sync(&mut app);
    assert!(
        app.world()
            .resource::<RobotPresentation>()
            .rows
            .values()
            .all(|r| r.pending.is_some())
    );
    app.world_mut()
        .write_message(AssetEvent::<Mesh>::Modified { id: original_mesh });
    app.update();
    let world = app.world();
    assert!(!RobotModels::ready(world));
    assert!(!RobotModels::matches_support_profile(world, Some(&profile)));
    assert!(!RobotModels::matches_support_profile(world, None));
    assert!(!current(world));
    let presentation = world.resource::<RobotPresentation>();
    assert_eq!(presentation.rows.len(), 2);
    assert!(presentation.blocks_ground(-planes[0].ground, 0.));
    for id in ids {
        let row = &presentation.rows[&id];
        assert_eq!(row.position.ground, owner.robots()[&id].ground);
        assert!(
            row.position.plane.is_none()
                && !row.position.ready
                && !row.moved
                && row.pending.is_none()
        );
        assert!(!presentation.ready_for_audio(id, row.position.ground));
        assert_eq!(world.get::<Visibility>(row.root), Some(&Visibility::Hidden));
        for e in row.rig.roots.into_iter().chain(row.rig.effect_meshes()) {
            assert!(!world.get::<InheritedVisibility>(e).unwrap().get());
        }
    }
}

#[test]
fn original_effect_receipt_drives_only_the_visible_paid_rig() {
    let root = std::env::var_os("FOREST_ASSET_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"));
    let mut app = native_app(&root, false);
    let settings =
        RobotSettings::from_toml(&std::fs::read_to_string(root.join("balancing.toml")).unwrap())
            .unwrap();
    let terrain = Arc::new(ForestTerrain::new(42, RADIUS).unwrap());
    let layout = Arc::new(ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap());
    // Choose a dry, level stretch of the real terrain, away from sharp slopes
    // that can legitimately bury the original low Effect point.
    let start = (0..256)
        .map(|i| step_dir(DVec3::Y, DVec3::X, i as f64 * 8.))
        .find(|&dir| {
            (0..8).all(|m| {
                terrain
                    .sample(step_dir(dir, DVec3::Z, m as f64))
                    .is_some_and(|s| s.water == terrain::WaterKind::Dry && s.slope_radians() < 0.05)
            })
        })
        .unwrap();
    app.insert_resource(WorldView {
        terrain: terrain.clone(),
        layout,
        support: WorldSupport::default(),
        center: Some(start),
        entities: vec![],
        villages: vec![],
        woody: vec![],
    });

    for (kind, heads) in [(RobotKind::Small, 1), (RobotKind::Large, 3)] {
        let mut frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let mut owner = GlobalAutomation::new(settings.clone(), &frost).unwrap();
        let a = frost.cell_at(start).unwrap();
        let b = frost.cell_at(step_dir(start, DVec3::Z, 6.)).unwrap();
        let ground = terrain
            .ground_position(frost.cell_direction(a).unwrap())
            .unwrap();
        let frame = radial_frame(ground).unwrap();
        let id = owner
            .buy_robot(
                kind,
                ground,
                global_supply::OrderId { player: 0, seq: 1 },
                |p, _| earth(app.world().resource::<WorldView>(), p).is_some(),
                |_, _| Ok(()),
            )
            .unwrap();
        owner.assign(id, &frost, vec![a, b]).unwrap();
        let mut presentation = RobotPresentation::empty();
        for _ in 0..16 {
            app.update();
            presentation
                .sync(app.world_mut(), frame, &frost, owner.robots())
                .unwrap();
            presentation.finish(app.world_mut()).unwrap();
            if presentation.rows[&id].position.ready {
                break;
            }
        }
        app.update();
        let row = &presentation.rows[&id];
        assert!(row.position.ready && !presentation.ready_for_audio(id, ground));
        let root = row.root;
        let imports = row.rig.roots;
        let shape = row.position.shape;
        let mut counts = [0; 3];
        for (lod, e) in row.rig.primitives() {
            counts[lod] += 1;
            let tag = if lod == 0 {
                SceneContactTag::SolidBlocker
            } else {
                SceneContactTag::Ignore
            };
            assert_eq!(app.world().get::<SceneContactTag>(e), Some(&tag));
            assert_eq!(robot_entity(app.world(), e), Some(id));
        }
        assert!(counts.iter().all(|&n| n > 0));
        let effects: Vec<_> = row.rig.effect_meshes().collect();
        assert!(
            effects
                .iter()
                .all(|&e| app.world().get::<SceneContactTag>(e) == Some(&SceneContactTag::Ignore))
        );
        let jets: Vec<_> = effects
            .iter()
            .copied()
            .filter(|&e| {
                app.world()
                    .get::<Name>(e)
                    .is_some_and(|name| name.as_str() == "HeatJet")
            })
            .collect();
        assert_eq!(jets.len(), heads);
        assert!(jets.iter().all(|&e| local_pose(app.world(), e).is_none()));

        // Poll, then do the full combined-station save/restore validation.
        // Foreign corrections, duplicate solids and a colliding jet must fail.
        let current = |world: &World, deep: bool| {
            presentation.combined_rows_current(world, frame, &frost, owner.robots(), deep)
        };
        assert!(current(app.world(), false));
        assert!(current(app.world(), true));
        let scene = row.rig.roots[1];
        let saved = *app.world().get::<Transform>(scene).unwrap();
        app.world_mut()
            .get_mut::<Transform>(scene)
            .unwrap()
            .translation
            .y += 0.1;
        assert!(!current(app.world(), false));
        app.world_mut().entity_mut(scene).insert(saved);
        let far = row.rig.primitives().find(|&(lod, _)| lod == 2).unwrap().1;
        for entity in [far, jets[0]] {
            app.world_mut()
                .entity_mut(entity)
                .insert(SceneContactTag::SolidBlocker);
            assert!(!current(app.world(), true));
            app.world_mut()
                .entity_mut(entity)
                .insert(SceneContactTag::Ignore);
        }
        let material = app
            .world_mut()
            .entity_mut(far)
            .take::<MeshMaterial3d<StandardMaterial>>()
            .unwrap();
        assert!(!current(app.world(), true));
        app.world_mut().entity_mut(far).insert(material);
        assert!(current(app.world(), true));

        // Same reached pose and imported Effect as the yard. First deny
        // contact with a foreground stop, then allow an actual snow hit.
        for (tick, stop) in [(1, Some(0.)), (2, None)] {
            app.update();
            let delta = supplied_step(app.world(), &mut owner, &mut frost, id, shape, tick, stop);
            let confirmed = stop.is_none();
            assert_eq!(delta.is_some(), confirmed);
            if let Some(delta) = delta {
                assert!(delta.newly_thawed_m2 > 0.);
            }
            let robot = &owner.robots()[&id];
            assert_eq!(robot.activity == RobotActivity::Working, confirmed);
            assert!((robot.last_confirmed_m2 - frost.thawed_area_m2()).abs() < 1e-8);
            presentation
                .sync(app.world_mut(), frame, &frost, owner.robots())
                .unwrap();
            presentation.finish(app.world_mut()).unwrap();
            app.update();
            assert!(presentation.combined_rows_current(
                app.world(),
                frame,
                &frost,
                owner.robots(),
                true
            ));
            assert!(presentation.ready_for_audio(id, robot.ground));
            assert!(
                jets.iter()
                    .all(|&e| local_pose(app.world(), e).is_some() == confirmed)
            );
        }
        println!(
            "native {kind:?}: LOD primitives {counts:?}, jets {heads}, confirmed {:.6} m²",
            frost.thawed_area_m2()
        );
        // Re-reading the last positive receipt cannot light a stationary
        // resident twice. Losing the observer then also hides its chassis.
        presentation
            .sync(app.world_mut(), frame, &frost, owner.robots())
            .unwrap();
        presentation.finish(app.world_mut()).unwrap();
        assert!(!presentation.ready_for_audio(id, owner.robots()[&id].ground));
        assert!(jets.iter().all(|&e| local_pose(app.world(), e).is_none()));
        app.world_mut().resource_mut::<WorldView>().center = None;
        presentation
            .sync(app.world_mut(), frame, &frost, owner.robots())
            .unwrap();
        presentation.finish(app.world_mut()).unwrap();
        assert_eq!(
            app.world().get::<Visibility>(root),
            Some(&Visibility::Hidden)
        );
        app.update();
        assert!(presentation.combined_rows_current(
            app.world(),
            frame,
            &frost,
            owner.robots(),
            true
        ));
        // Re-entering the visible range must reuse the same three imports.
        app.world_mut().resource_mut::<WorldView>().center = Some(start);
        presentation
            .sync(app.world_mut(), frame, &frost, owner.robots())
            .unwrap();
        presentation.finish(app.world_mut()).unwrap();
        app.update();
        assert_eq!(presentation.rows[&id].root, root);
        assert_eq!(presentation.rows[&id].rig.roots, imports);
        assert_eq!(app.world().get::<Children>(root).unwrap().len(), 3);
        assert!(presentation.combined_rows_current(
            app.world(),
            frame,
            &frost,
            owner.robots(),
            true
        ));
        app.world_mut().entity_mut(imports[2]).despawn();
        assert!(
            presentation
                .sync(app.world_mut(), frame, &frost, owner.robots())
                .is_err()
        );
        presentation.clear(app.world_mut());
        assert!(app.world().get_entity(root).is_err());
        assert!(effects.iter().all(|&e| app.world().get_entity(e).is_err()));
        app.world_mut().resource_mut::<WorldView>().center = Some(start);
    }
}
