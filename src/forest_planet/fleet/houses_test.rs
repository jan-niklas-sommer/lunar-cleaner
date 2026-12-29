//! CPU-only publication of one real village roof, without a second streamer.
use super::*;
use crate::{
    global_decor_render::{DecorCurrentLod, DecorFrostSlot, DecorIdentity},
    global_decor_stream::DecorLod,
    global_object_frost::frost_contact_tag,
    preview_snow_coverage::SnowCoverageMode,
    preview_world_placements::place_village,
};
use bevy::{
    asset::RenderAssetUsages,
    gltf::gltf,
    mesh::{Indices, PrimitiveTopology},
};

fn roof_mesh(path: &std::path::Path) -> (Mesh, Transform) {
    let glb = gltf::Gltf::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let node = glb
        .nodes()
        .find(|n| n.mesh().is_some() && n.name().is_some_and(|s| s.starts_with("Frost_Dach_")))
        .expect("authored roof snow");
    let primitive = node.mesh().unwrap().primitives().next().unwrap();
    assert_eq!(primitive.mode(), gltf::mesh::Mode::Triangles);
    let read = primitive.reader(|_| glb.blob.as_deref());
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD,
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        read.read_positions().unwrap().collect::<Vec<_>>(),
    );
    if let Some(indices) = read.read_indices() {
        mesh.insert_indices(Indices::U32(indices.into_u32().collect()));
    }
    let mut matrix = Mat4::from_cols_array_2d(&node.transform().matrix());
    let mut index = node.index();
    while let Some(parent) = glb
        .nodes()
        .find(|p| p.children().any(|c| c.index() == index))
    {
        matrix = Mat4::from_cols_array_2d(&parent.transform().matrix()) * matrix;
        index = parent.index();
    }
    (mesh, Transform::from_matrix(matrix))
}

#[test]
fn vehicle_auto_targets_authored_roof_and_respects_wall_without_payout() {
    village_roof(false);
}

#[test]
fn ufo_hits_a_real_roof_from_above_and_the_side_once_without_double_payment() {
    village_roof(true);
}

fn village_roof(saucer: bool) {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = std::env::var_os("FOREST_ASSET_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo.join("assets"));
    let profiles = FleetProfiles::load(&root).unwrap();
    let terrain = Arc::new(ForestTerrain::new(42, RADIUS).unwrap());
    let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
    let home = *layout.villages().iter().find(|v| v.is_homebase).unwrap();
    let frame = LocalFrame::from_radial(home.ground_position, home.direction).unwrap();
    let village = place_village(&layout, &terrain, home.id).unwrap();
    let mut support = WorldSupport::default();
    support.load(&terrain, &village).unwrap();
    let house = support
        .buildings()
        .find(|b| b.model.contains("haeuser/huette_"))
        .unwrap();
    let id = DecorId::Building(house.id);
    let file = format!("{}_frost_lod0.glb", house.model);
    let source = repo.join("art/claude-cozy").join(&file);
    let (mesh, local) = roof_mesh(&if source.is_file() {
        source
    } else {
        root.join("forest/claude").join(file)
    });
    let f = house.frame;
    let pose = DecorBodyPose {
        origin: f.origin,
        x: f.right,
        y: f.up,
        z: f.back,
        scale: Vec3::ONE,
    };
    let global = GlobalTransform::from(pose.transform(frame));
    let mut world = World::new();
    world.insert_resource(Assets::<Mesh>::default());
    let lod = DecorLod::Lod0;
    let building = world
        .spawn((
            DecorIdentity(id),
            DecorCurrentLod(lod),
            pose,
            global,
            InheritedVisibility::VISIBLE,
        ))
        .id();
    let slot = world
        .spawn((
            DecorFrostSlot(id),
            Transform::IDENTITY,
            ChildOf(building),
            InheritedVisibility::VISIBLE,
        ))
        .id();
    let shell = world
        .spawn((
            DecorScene {
                id,
                lod,
                frost: true,
            },
            Transform::IDENTITY,
            ChildOf(slot),
            InheritedVisibility::VISIBLE,
        ))
        .id();
    let handle = world.resource_mut::<Assets<Mesh>>().add(mesh);
    let roof = world
        .spawn((
            Mesh3d(handle),
            local,
            global.mul_transform(local),
            ChildOf(shell),
            InheritedVisibility::VISIBLE,
        ))
        .id();
    let tag = frost_contact_tag(&world, roof, SnowCoverageMode::Opaque)
        .unwrap()
        .unwrap();
    world.entity_mut(roof).insert(tag);

    let stream = GlobalStreamRender::new(
        1,
        Arc::clone(&terrain),
        streaming::StreamingSettings::default(),
        frame,
        GlobalStreamMaterials {
            earth: Handle::default(),
            water: Handle::default(),
        },
        GlobalStreamBudget::default(),
    )
    .unwrap();
    let runtime = GlobalGameplayRuntime::new(
        &terrain,
        &WorldSupport::default(),
        home.direction,
        home.access_heading,
        -0.3,
        movement_settings(),
        SNOW_M,
    )
    .unwrap();
    let view = WorldView {
        terrain,
        layout: std::sync::Arc::new(layout),
        support,
        center: Some(home.direction),
        entities: vec![],
        villages: vec![],
        woody: vec![],
    };
    let mut play = GlobePlay {
        runtime,
        // Use the same raster as the native --fahrzeuge entry. The separate
        // foot-only world deliberately uses a different, finer grid.
        frost: FrostSurface::new(RADIUS, profiles.face_resolution).unwrap(),
        economy: ForestEconomy::load(&root, false).unwrap(),
        object_marks: GlobalObjectMarks::default(),
        last_vehicle_witness: None,
        queued_foot: None,
        object_scene_frame: Some(frame),
        visual_change_sequence: 0,
        exposed_ground_frames: 0,
        dirty: None,
        coverage: None,
        pending: BTreeSet::new(),
        snow_ready: true,
        revision: 0,
        total_receipts: 0,
        zero_receipts: 0,
        grounded_distance: 0.,
        valid_contact: false,
        foot_tool: None,
        foot_use: ToolUse::default(),
        foot_controls: false,
        foot_held: false,
        foot_receipt: None,
        shop: false,
        shop_cursor: 0,
        status: String::new(),
        fatal_visual: false,
        root,
    };

    // The operator stays at the same steering angle. Mouse aim must move
    // both the camera's physical position and the muzzle, even at the seam.
    let mut op = Fleet::new(profiles.clone(), home.direction, home.access_heading, true);
    for i in [2, HOVER] {
        op.index = Some(i);
        op.work.switch(Mode::Manual);
        let p = &profiles.tiers[i];
        let head = Mount::new(&op, &view, frame, &play.frost);
        for yaw in [0_f64, 90., 179., -179., -90.] {
            op.work.lateral = yaw.to_radians();
            op.work.pitch = 50_f64.to_radians();
            let axis = head.axis(p, op.work.shot(op.dir, op.heading));
            let look = head.pivot + axis * p.aim_m;
            op.work.aim_body = Some(look);
            for sight in [false, true] {
                op.cockpit = sight;
                let camera = op.gun_view(&view, frame, &play.frost);
                let screen = frame.body_to_local(look).as_vec3() - camera.translation;
                assert!(camera.forward().as_vec3().dot(screen.normalize()) > 0.99999);
                if !sight {
                    let eye = frame.local_to_body(camera.translation.as_dvec3());
                    let flat = (head.pivot - eye)
                        .reject_from_normalized(op.dir)
                        .normalize();
                    let bearing = target::bearing(op.dir, op.heading, op.work.lateral);
                    assert!(flat.dot(bearing) > 0.9999);
                }
            }
        }
    }

    let wallet = play.economy.balance();
    let ground = play.frost.snapshot();
    let mut state = SystemState::<SceneContactQuery>::new(&mut world);
    let forward = (f.origin - f.to_body(local.translation.as_dvec3()))
        .reject_from_normalized(f.up)
        .normalize_or(-f.back);
    let shot = Shot {
        dir: f.up,
        heading: forward,
        yaw: 0.,
        pitch: 0.,
    };
    let (origin, goal) = {
        let q = state.get(&world).unwrap();
        let scene = Scene {
            world: &world,
            scene: &q,
            frame,
            view: &view,
        };
        [2, HOVER].map(|i| {
            let p = &profiles.tiers[i];
            let pivot = f.origin - forward * 12. + f.up * p.aux_y_m;
            let head = Mount {
                pivot,
                front: pivot,
                up: f.up,
                forward,
            };
            let goal = scene
                .pick_building(
                    &play,
                    p,
                    &mut Tracker::default(),
                    head,
                    shot,
                    std::iter::once((id, building, shell)),
                )
                .unwrap_or_else(|| panic!("no roof goal for {}", p.id))
                .live_body_point;
            let hit = scene
                .trace(&play, pivot, (goal - pivot).normalize(), p.aim_m)
                .unwrap()
                .hit;
            let Hit::Object(h) = hit else {
                panic!("no actual roof contact")
            };
            assert_eq!(h.site.id, id);
            assert_eq!(h.geometry.mesh, roof);
            if !saucer {
                let mut held = Tracker::default();
                let mut turning = Shot { yaw: -1.7, ..shot };
                held.select(Some(goal), Some(h.site), head, turning);
                for _ in 0..180 {
                    held.advance(&mut turning.yaw, &mut turning.pitch, &profiles, 1. / 60.);
                    scene.seek(
                        &play,
                        &profiles,
                        p,
                        &mut held,
                        head,
                        turning,
                        std::iter::empty(),
                    );
                    assert_eq!(held.goal, Some(goal));
                    assert_eq!(held.preferred_object, Some(id));
                    assert!(held.building && !held.ground_ready);
                }
                assert!(held.can_emit(turning, &profiles));
            }
            (pivot, goal)
        })[0]
    };
    assert!(play.object_marks.snapshot().entries.is_empty());
    if saucer {
        let p = &profiles.tiers[UFO];
        let radius = p.width_m * 0.5;
        let up = goal.normalize();
        let top = goal + up * (p.work_altitude_m * 0.5);
        let mut work = Work::default();
        work.switch(Mode::Auto);
        let ray_pose = |lens: DVec3| Shot {
            dir: lens.normalize(),
            heading: tangent(forward, lens.normalize()),
            ..shot
        };
        let plate_mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Mesh::from(Cuboid::new(40., 0.15, 40.)));
        let transform =
            Transform::from_translation(frame.body_to_local(goal.lerp(top, 0.6)).as_vec3());
        let cover = world
            .spawn((
                Mesh3d(plate_mesh),
                transform,
                GlobalTransform::from(transform),
                InheritedVisibility::VISIBLE,
                SceneContactTag::SolidBlocker,
            ))
            .id();
        for blocked in [true, false] {
            if !blocked {
                world.despawn(cover);
            }
            let q = state.get(&world).unwrap();
            let scene = Scene {
                world: &world,
                scene: &q,
                frame,
                view: &view,
            };
            let roofs =
                scene.pick_ufo_roofs(&play, top, radius, std::iter::once((id, building, shell)));
            if !blocked {
                assert!(
                    roofs
                        .iter()
                        .any(|q| matches!(q.hit,Hit::Object(h) if h.site.id==id))
                );
            }
            scene
                .saucer_pulse(
                    &mut play,
                    &stream,
                    &mut work,
                    &profiles,
                    ray_pose(top),
                    top,
                    roofs,
                )
                .unwrap();
            assert_eq!(play.frost.snapshot(), ground);
            assert_eq!(play.economy.area(), 0.);
            assert_eq!(play.economy.balance(), wallet);
            assert_eq!(play.total_receipts, 0);
            if blocked {
                assert!(play.object_marks.snapshot().entries.is_empty());
                assert!(work.contacts.is_empty());
            } else {
                assert_eq!(work.contacts.len(), 1);
                let body = work.contacts[0]
                    .body
                    .expect("Dachkontakt ohne Bodenquittung");
                assert!(body.distance(goal) < 0.02);
                assert!(work.aim_body.unwrap().distance(body) < 0.02);
                assert_eq!(play.object_marks.snapshot().entries.len(), 1);
                assert_eq!(play.visual_change_sequence, 1);
                // The same exposed ray cannot tunnel into the terrain on retry.
                scene
                    .saucer_pulse(
                        &mut play,
                        &stream,
                        &mut work,
                        &profiles,
                        ray_pose(top),
                        top,
                        Vec::new(),
                    )
                    .unwrap();
                assert!(work.contacts.is_empty());
                assert_eq!(play.frost.snapshot(), ground);
                assert_eq!(play.economy.balance(), wallet);
            }
        }
        // The beam edge covers a hut while its axis is over open ground.
        // Object and ground can share this pulse, but only the latter pays.
        play.object_marks = GlobalObjectMarks::default();
        work.switch(Mode::Manual);
        let q = state.get(&world).unwrap();
        let scene = Scene {
            world: &world,
            scene: &q,
            frame,
            view: &view,
        };
        let beside = top - tangent(forward, up) * (radius * 0.60);
        let roofs = scene.pick_ufo_roofs(
            &play,
            beside,
            radius,
            std::iter::once((id, building, shell)),
        );
        assert!(
            roofs
                .iter()
                .any(|q| matches!(q.hit, Hit::Object(h) if h.site.id == id))
        );
        for pick in &roofs {
            let beam = frame.vector_to_local(-beside.normalize()).as_vec3();
            assert!(pick.ray.direction().dot(beam) > 0.99999);
        }
        let far = top - tangent(forward, up) * (radius * 2.);
        assert!(
            scene
                .pick_ufo_roofs(&play, far, radius, std::iter::once((id, building, shell)))
                .is_empty()
        );
        scene
            .saucer_pulse(
                &mut play,
                &stream,
                &mut work,
                &profiles,
                ray_pose(beside),
                beside,
                roofs,
            )
            .unwrap();
        assert_eq!(play.object_marks.snapshot().entries.len(), 1);
        assert!(work.contacts.iter().any(|h| h.body.is_some()));
        assert!(work.contacts.iter().any(|h| h.body.is_none()));
        let total: f64 = work.contacts.iter().map(|h| h.area).sum();
        assert!(total <= p.area_m2_s() * profiles.pulse_s + 1e-6);
        assert!(work.last_m2 > 0. && work.last_m2 < total);
        assert_eq!(play.economy.area(), work.last_m2);
        assert_eq!(play.total_receipts, 1);
        return;
    }
    let p = &profiles.tiers[2];
    let dir = (goal - origin).normalize();
    let wall_mesh = world
        .resource_mut::<Assets<Mesh>>()
        .add(Mesh::from(Cuboid::new(0.15, 3., 3.)));
    let wall_transform =
        Transform::from_translation(frame.body_to_local(origin.lerp(goal, 0.5)).as_vec3());
    let wall = world
        .spawn((
            Mesh3d(wall_mesh),
            wall_transform,
            GlobalTransform::from(wall_transform),
            InheritedVisibility::VISIBLE,
            SceneContactTag::SolidBlocker,
        ))
        .id();
    for blocked in [true, false] {
        if !blocked {
            world.despawn(wall);
        }
        let q = state.get(&world).unwrap();
        let scene = Scene {
            world: &world,
            scene: &q,
            frame,
            view: &view,
        };
        let pick = scene.trace(&play, origin, dir, p.aim_m).unwrap();
        let emit = |play: &mut GlobePlay| {
            scene
                .emit(
                    play,
                    &stream,
                    pick,
                    false,
                    p.width_m * 0.5,
                    p.area_m2_s() * profiles.pulse_s * (1. - p.front_share),
                )
                .unwrap()
        };
        if blocked {
            assert!(
                matches!(pick.hit,Hit::End(point) if point.distance(origin)<goal.distance(origin))
            );
            assert!(emit(&mut play).is_none());
            assert!(play.object_marks.snapshot().entries.is_empty());
            assert_eq!(play.visual_change_sequence, 0);
        } else {
            let Hit::Object(h) = pick.hit else {
                panic!("roof no longer visible")
            };
            let contact = emit(&mut play).expect("fresh roof mark");
            assert_eq!(contact.body, Some(h.live_body_point));
            assert_eq!(contact.normal, Some(h.body_normal));
            let saved = play.object_marks.snapshot();
            assert_eq!(saved.entries.len(), 1);
            assert_eq!(saved.entries[0].id, id);
            assert_eq!(saved.entries[0].point_m, h.site.object_point_m);
            assert_eq!(play.object_marks.coverage_at(&h.site), Some(0.));
            assert!(emit(&mut play).is_none());
            assert_eq!(play.object_marks.snapshot(), saved);
            assert_eq!(play.visual_change_sequence, 1);
        }
        assert_eq!(play.frost.snapshot(), ground);
        assert_eq!(play.economy.area(), 0.);
        assert_eq!(play.economy.balance(), wallet);
        assert_eq!(play.total_receipts, 0);
    }
}
