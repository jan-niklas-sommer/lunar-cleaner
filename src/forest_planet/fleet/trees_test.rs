//! One exposed branch, using the same snow-cap generator and alpha picking as the game.
use super::*;
use crate::{
    global_decor_render::{DecorBaseSlot, DecorCurrentLod, DecorIdentity},
    global_decor_stream::DecorLod,
    global_object_frost::VegetationFrostAttachment,
    global_vegetation_caps::GlobalVegetationCaps,
    layout::VegetationId,
};
use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};

fn branch(world: &mut World, frame: LocalFrame, id: DecorId) -> Entity {
    let pose = DecorBodyPose::from_frame(frame);
    let global = GlobalTransform::from(pose.transform(frame));
    let lod = DecorLod::Lod0;
    let root = world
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
            DecorBaseSlot(id),
            Transform::IDENTITY,
            ChildOf(root),
            InheritedVisibility::VISIBLE,
        ))
        .id();
    let scene = world
        .spawn((
            DecorScene {
                id,
                lod,
                frost: false,
            },
            Name::new("forest/trees/branch"),
            Transform::IDENTITY,
            ChildOf(slot),
            InheritedVisibility::VISIBLE,
        ))
        .id();
    // A single upward leaf cluster keeps the entire deposit inside one pulse.
    let branch = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-0.54_f32, 2.35, 0.34],
            [0.54, 2.35, 0.34],
            [0., 2.35, -0.68],
        ],
    );
    let mesh = world.resource_mut::<Assets<Mesh>>().add(branch);
    world.spawn((
        Mesh3d(mesh),
        Transform::IDENTITY,
        global,
        ChildOf(scene),
        InheritedVisibility::VISIBLE,
        SceneContactTag::SolidBlocker,
    ));
    scene
}

fn assert_cap_alpha(world: &World, cap: Entity, expected: f32) {
    let handle = world.get::<Mesh3d>(cap).unwrap();
    let mesh = world.resource::<Assets<Mesh>>().get(&handle.0).unwrap();
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("missing tree coverage");
    };
    assert!(!colors.is_empty() && colors.iter().all(|c| c[3] == expected));
}

#[test]
fn vehicle_auto_targets_live_tree_cap_before_ground_once_without_payment() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = std::env::var_os("FOREST_ASSET_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo.join("assets"));
    let profiles = FleetProfiles::load(&root).unwrap();
    let terrain = Arc::new(ForestTerrain::new(42, RADIUS).unwrap());
    let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
    let home = *layout.villages().iter().find(|v| v.is_homebase).unwrap();
    let frame = LocalFrame::from_radial(home.ground_position, home.direction).unwrap();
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
        support: WorldSupport::default(),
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

    let wallet = play.economy.balance();
    let ground = play.frost.snapshot();
    let up = home.direction;
    let forward = home.access_heading;
    let shot = Shot {
        dir: up,
        heading: forward,
        yaw: 0.,
        pitch: 0.,
    };
    for i in [2, HOVER] {
        play.object_marks = GlobalObjectMarks::default();
        play.visual_change_sequence = 0;
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        let id = DecorId::Vegetation(VegetationId(1));
        let source = branch(&mut world, frame, id);
        let mut caps = GlobalVegetationCaps::default();
        let stats = caps.sync(
            &mut world,
            frame,
            &play.object_marks,
            home.ground_position,
            0.,
            &Handle::default(),
        );
        assert_eq!(stats.built, 1);
        let cap = caps.entity(id).unwrap();
        let attached = world.get::<VegetationFrostAttachment>(cap).unwrap();
        assert_eq!(attached.source_scene, source);
        assert_eq!(attached.produced_frame, frame);
        assert!(matches!(
            world.get::<SceneContactTag>(cap),
            Some(SceneContactTag::ShaderVertexAlpha(_))
        ));
        assert_eq!(
            active_geometry(&world, cap).unwrap().surface,
            ObjectSurface::VegetationSnow
        );

        assert_cap_alpha(&world, cap, 1.);
        {
            let mut state = SystemState::<SceneContactQuery>::new(&mut world);
            let q = state.get(&world).unwrap();
            let scene = Scene {
                world: &world,
                scene: &q,
                frame,
                view: &view,
            };
            let p = &profiles.tiers[i];
            let pivot = home.ground_position + up * p.aux_y_m - forward * 5.;
            let head = Mount {
                pivot,
                front: pivot,
                up,
                forward,
            };
            let scan = |play: &GlobePlay| {
                scene.pick_tree(
                    play,
                    p,
                    &mut Tracker::default(),
                    head,
                    shot,
                    std::iter::once(cap),
                )
            };
            // Start with untouched open ground. A cap entering the next
            // scan must preempt even a valid, partly completed ground pass.
            let mut tracker = Tracker::default();
            scene.seek(
                &play,
                &profiles,
                p,
                &mut tracker,
                head,
                shot,
                std::iter::empty(),
            );
            let prior = tracker.goal.expect("fresh terrain");
            assert!(tracker.ground_ready && tracker.site.is_none());
            tracker.scan_in = 0.;
            scene.seek(
                &play,
                &profiles,
                p,
                &mut tracker,
                head,
                shot,
                std::iter::once(cap),
            );
            assert_ne!(tracker.goal, Some(prior));
            assert_eq!(tracker.site.unwrap().id, id);
            assert!(!tracker.ground_ready && !tracker.building);
            let goal = scan(&play).unwrap_or_else(|| panic!("no tree goal for {}", p.id));
            assert_eq!(goal.geometry.mesh, cap);
            assert!(play.object_marks.snapshot().entries.is_empty());
            let dir = (goal.live_body_point - pivot).normalize();
            let trace = |play: &GlobePlay| scene.trace(play, pivot, dir, p.aim_m).unwrap();
            let pick = trace(&play);
            let Hit::Object(h) = pick.hit else {
                panic!("no branch contact for {}", p.id)
            };
            assert_eq!(h.geometry.mesh, cap);
            assert_eq!(h.site.surface, ObjectSurface::VegetationSnow);
            assert_eq!(h.site.id, id);
            assert!(
                matches!(pick.witness, GroundWitness::Hit { distance_m, .. } if distance_m > f64::from(h.distance_m))
            );
            let emit = |play: &mut GlobePlay, pick| {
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
            let contact = emit(&mut play, pick).expect("fresh cap");
            assert_eq!(contact.body, Some(h.live_body_point));
            assert_eq!(contact.normal, Some(h.body_normal));
            let saved = play.object_marks.snapshot();
            assert_eq!(saved.entries.len(), 1);
            assert_eq!(saved.entries[0].id, id);
            assert_eq!(saved.entries[0].point_m, h.site.object_point_m);
            assert_eq!(play.object_marks.coverage_at(&h.site), Some(0.));
            // Even before animation has hidden the dry cap, neither a rescan
            // nor another pulse on the same ray may spend heat on it again.
            assert!(scan(&play).is_none());
            scene.seek(
                &play,
                &profiles,
                p,
                &mut tracker,
                head,
                shot,
                std::iter::once(cap),
            );
            assert!(!tracker.ground_ready && tracker.goal.is_none());
            tracker.scan_in = 0.;
            scene.seek(
                &play,
                &profiles,
                p,
                &mut tracker,
                head,
                shot,
                std::iter::once(cap),
            );
            assert!(tracker.ground_ready && tracker.site.is_none() && tracker.goal.is_some());
            let retry = trace(&play);
            assert!(emit(&mut play, retry).is_none());
            assert_eq!(play.object_marks.snapshot(), saved);
            assert_eq!(play.visual_change_sequence, 1);
            assert_eq!(play.frost.snapshot(), ground);
            assert_eq!(play.economy.area(), 0.);
            assert_eq!(play.economy.balance(), wallet);
            assert_eq!(play.total_receipts, 0);
        }

        // Advance the actual snow presenter after the dry-repeat check.
        for _ in 0..10 {
            caps.sync(
                &mut world,
                frame,
                &play.object_marks,
                home.ground_position,
                0.1,
                &Handle::default(),
            );
        }
        assert_cap_alpha(&world, cap, 0.);
    }
}
