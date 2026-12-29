//! Explicit, offscreen GPU witness. The normal executable has no such entry.
//! Accepted test purchase and supply, real GlobalAutomation, globe snow
//! transactions, native terrain materials, native robot sync and camera rig.
//! Never load a save or create a station, wallet, player or network session.
use super::*;
use bevy::{
    camera::RenderTarget,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::ExitCondition,
    winit::WinitPlugin,
};
use std::io::Write;

const FPS: u64 = 24;
const FRAMES: u64 = 3 * FPS;

fn capture(app: &mut App, image: &Handle<Image>, out: PathBuf) {
    let (tx, rx) = std::sync::mpsc::channel();
    app.world_mut()
        .spawn(Screenshot::image(image.clone()))
        .observe(move |shot: On<ScreenshotCaptured>| {
            let frame = shot.image.clone().try_into_dynamic().unwrap().to_rgb8();
            assert!(
                frame
                    .as_raw()
                    .chunks_exact(3)
                    .step_by(101)
                    .any(|p| p[2] < 130)
            );
            frame.save(&out).unwrap();
            tx.send(()).unwrap();
        });
    let deadline = Instant::now() + Duration::from_secs(30);
    while rx.try_recv().is_err() {
        assert!(Instant::now() < deadline, "GPU capture timeout");
        app.update();
    }
}

fn camera(app: &mut App, frame: LocalFrame, width: u32) -> (Entity, Handle<Image>) {
    let light = CozyRig::development(CozyMood::ClearIceDay, frame);
    let opts = CozyOptions::default();
    app.insert_resource(light.ambient())
        .insert_resource(light.clear_color());
    let world = app.world_mut();
    let mut image =
        Image::new_target_texture(width, width * 9 / 16, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = world.resource_mut::<Assets<Image>>().add(image);
    let camera = world
        .spawn((
            Camera3d::default(),
            RenderTarget::Image(target.clone().into()),
            Transform::from_xyz(0., 2., -3.).looking_at(Vec3::ZERO, Vec3::Y),
            Projection::Perspective(PerspectiveProjection {
                fov: 39f32.to_radians(),
                near: 0.03,
                far: 110.,
                ..default()
            }),
        ))
        .id();
    global_lighting::configure_camera(&mut world.commands(), camera, opts, &light).unwrap();
    world.spawn(light.sun_bundle(frame, opts).unwrap());
    world.flush();
    (camera, target)
}

// Use the same public globe fixture as actual_globe_play_receipt_rebuilds_resident_opaque_snow_not_earth.
fn gpu(
    root: &Path,
    terrain: Arc<ForestTerrain>,
    layout: Arc<ForestLayout>,
    frame: LocalFrame,
    tracks: bool,
) -> App {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: root.to_string_lossy().into_owned(),
                ..default()
            })
            .set(bevy::render::RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .disable::<WinitPlugin>()
            .disable::<bevy::gilrs::GilrsPlugin>()
            .disable::<bevy::audio::AudioPlugin>()
            .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>(),
    )
    .add_plugins((
        GlobalStreamingRenderPlugin,
        global_materials::GlobeMaterials,
        preview_mips::CozyTextureMipsPlugin,
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / FPS as f64,
    )))
    .add_systems(PreUpdate, RobotModels::refresh)
    .insert_resource(PairedSnowEnabled)
    .add_systems(
        Update,
        prepare_paired_snow
            .in_set(GlobalStreamingRenderSet)
            .after(GlobalStreamingStageSet)
            .before(GlobalStreamingPublishSet),
    )
    .add_systems(Update, sync_snow.after(GlobalStreamingRenderSet));
    while app.plugins_state() == bevy::app::PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    let start = frame.origin_body().normalize();
    let heading = frame.local_to_body(DVec3::NEG_Z) - frame.origin_body();
    let runtime = GlobalGameplayRuntime::new(
        &terrain,
        &WorldSupport::default(),
        start,
        heading,
        -0.07,
        movement_settings(),
        SNOW_M,
    )
    .unwrap();
    let economy = ForestEconomy::load(root, false).unwrap();
    let mut mats = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
    let material = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.88,
        reflectance: 0.18,
        ..default()
    });
    let water = mats.add(StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.30,
        reflectance: 0.26,
        ..default()
    });
    let mut stream = GlobalStreamRender::new(
        1,
        Arc::clone(&terrain),
        streaming::StreamingSettings::default(),
        frame,
        GlobalStreamMaterials {
            earth: Handle::default(),
            water,
        },
        GlobalStreamBudget::default(),
    )
    .unwrap();
    stream.enable_snow_pairing();
    stream.set_observers(&[start]).unwrap();
    app.insert_resource(stream)
        .insert_resource(WorldView {
            terrain,
            layout,
            support: WorldSupport::default(),
            center: Some(start),
            entities: vec![],
            villages: vec![],
            woody: vec![],
        })
        .insert_resource(Pilot {
            dir: start,
            heading,
            pitch: -0.07,
            captured: false,
            frame,
            distance: 0.,
        })
        .insert_resource(GlobePlay {
            runtime,
            frost: FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap(),
            economy,
            object_marks: GlobalObjectMarks::default(),
            last_vehicle_witness: None,
            queued_foot: None,
            object_scene_frame: None,
            visual_change_sequence: 0,
            exposed_ground_frames: 0,
            coverage: None,
            pending: BTreeSet::new(),
            snow_ready: false,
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
            root: root.to_path_buf(),
        })
        .insert_resource(GlobeSnow {
            material,
            resident: default(),
            staged: default(),
            staged_dirty: default(),
            frost_owner: None,
        });
    install_models(&mut app, root, tracks);
    app
}

// Sample the lowest *installed* LOD0 lug or rim at each moving pivot even
// when the jet is off. This checks a different point from the optical test.
fn burner_clearance(world: &World, frame: LocalFrame, jet: Entity, height: f64) -> f64 {
    let source = world.get::<ChildOf>(jet).unwrap().parent();
    let pivot = world.get::<ChildOf>(source).unwrap().parent();
    let meshes = world.resource::<Assets<Mesh>>();
    let mut lowest = None::<DVec3>;
    for child in world.get::<Children>(pivot).unwrap().iter() {
        let Some(mesh) = world.get::<Mesh3d>(child) else {
            continue;
        };
        let pose = world.get::<GlobalTransform>(child).unwrap();
        let data = meshes.get(&mesh.0).unwrap();
        let Ok(VertexAttributeValues::Float32x3(vertices)) =
            data.try_attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing burner vertices");
        };
        for vertex in vertices {
            let at =
                frame.local_to_body(pose.transform_point(Vec3::from_array(*vertex)).as_dvec3());
            if lowest.is_none_or(|p| at.length_squared() < p.length_squared()) {
                lowest = Some(at);
            }
        }
    }
    let low = lowest.expect("no installed burner near pitch pivot");
    let up = low.normalize();
    let clearance = visible_distance(world, low + up * height, -up) - height;
    assert!(clearance > 0., "burner under terrain: {clearance} m");
    clearance
}

fn visible_distance(world: &World, from: DVec3, ray: DVec3) -> f64 {
    let stream = world.resource::<GlobalStreamRender>();
    let grid = stream.state().grid();
    let meshes = world.resource::<Assets<Mesh>>();
    let mut hit = None;
    for (&id, row) in &world.resource::<GlobeSnow>().resident {
        let bounds = grid.bounds(id).unwrap();
        if bounds.lower_distance_m(from.normalize(), RADIUS) > 2. {
            continue;
        }
        let origin = stream.terrain().ground_position(bounds.center).unwrap();
        for entity in [Some(row.parent), row.part.as_ref().map(|(e, _)| *e)]
            .into_iter()
            .flatten()
        {
            let mesh = meshes.get(&world.get::<Mesh3d>(entity).unwrap().0).unwrap();
            if let Some(distance) = rendered_ray_distance(mesh, origin, from, ray) {
                hit = Some(hit.map_or(distance, |prior: f64| prior.min(distance)));
            }
        }
    }
    hit.expect("no visible ground below burner")
}

// Independent double precision check of the propagated optical axis using
// the game's triangle-by-triangle witness, without the rig's acceleration.
fn measure(world: &World, frame: LocalFrame, eye: Entity, jet: Entity) -> (f64, f64) {
    let source = world.get::<ChildOf>(jet).unwrap().parent();
    let outlet = world.get::<GlobalTransform>(source).unwrap();
    let pose = world.get::<GlobalTransform>(jet).unwrap();
    assert!(pose.translation().distance(outlet.translation()) < 1e-5);
    let front = outlet.affine().transform_vector3(Vec3::NEG_Z).normalize();
    let beam = pose.affine().transform_vector3(Vec3::NEG_Z);
    assert!(front.distance(beam.normalize()) < 1e-5);
    let camera = world.get::<Camera>(eye).unwrap();
    let eye = world.get::<GlobalTransform>(eye).unwrap();
    let size = camera
        .logical_viewport_size()
        .expect("offscreen dimensions");
    for point in [outlet.translation(), pose.translation() + beam] {
        let uv = camera.world_to_viewport(eye, point).unwrap() / size;
        assert!(
            uv.min_element() > 0.03 && uv.max_element() < 0.97,
            "cropped outlet or tip in native shot: {uv:?}"
        );
    }
    let from = frame.local_to_body(outlet.translation().as_dvec3());
    let ray = (frame.local_to_body(front.as_dvec3()) - frame.origin_body()).normalize();
    let distance = visible_distance(world, from, ray);
    let miss = (distance - f64::from(beam.length())).abs();
    assert!(
        miss < 0.001,
        "jet tip {miss:.6} m away from the first visible surface"
    );
    (distance, miss)
}

// The fixture runs a straight stretch, one kind per process. Let the actual
// automation choose its progress and frost budget on every frame.
#[test]
#[ignore = "offscreen GPU witness, requires FOREST_ASSET_ROOT and ROBOT_CAPTURE"]
fn native_snow_run() {
    let root = PathBuf::from(std::env::var_os("FOREST_ASSET_ROOT").unwrap());
    let root = bind_native_asset_root(&root).expect("native capture asset root");
    assert!(root.join("forest_preview/global_ground.wesl").is_file());
    let tracks = match std::env::var("ROBOT_CAPTURE_SUPPORT").as_deref() {
        Err(std::env::VarError::NotPresent) | Ok("radial") => false,
        Ok("tracks") => true,
        _ => panic!("ROBOT_CAPTURE_SUPPORT must be radial or tracks"),
    };
    let out = PathBuf::from(std::env::var_os("ROBOT_CAPTURE").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    assert!(
        out.read_dir().unwrap().next().is_none(),
        "empty capture directory required"
    );
    let kind = match std::env::var("ROBOT_KIND").unwrap().as_str() {
        "klein" => RobotKind::Small,
        "gross" => RobotKind::Large,
        _ => panic!("klein | gross"),
    };
    let width = std::env::var("ROBOT_CAPTURE_WIDTH")
        .ok()
        .map_or(1280, |s| s.parse::<u32>().unwrap());
    assert!((640..=2560).contains(&width) && width % 16 == 0);
    // Default includes an actual pause and one second of settling. The
    // longer uninterrupted run also exercises the upstream contour limit.
    // Counter-direction controls for the same start, real supply ticks,
    // settings and speed. Keep the seam case separately reproducible.
    let route = std::env::var("ROBOT_ROUTE").unwrap_or_else(|_| "halt".to_owned());
    let uninterrupted = match route.as_str() {
        "halt" => false,
        "strecke" | "gegenfahrt" | "innen" => true,
        _ => panic!("halt | strecke | gegenfahrt | innen"),
    };
    let mut log = std::fs::File::create_new(out.join("receipts.csv")).unwrap();
    writeln!(
        log,
        "frame,metres,confirmed_m2,total_m2,active_jets,refined_faces,max_beam_m,max_error_mm,min_head_clearance_mm"
    )
    .unwrap();
    let settings =
        RobotSettings::from_toml(&std::fs::read_to_string(root.join("balancing.toml")).unwrap())
            .unwrap();
    let unit = settings.profile(kind).breite_m as f32;
    let terrain = Arc::new(ForestTerrain::new(42, RADIUS).unwrap());
    let layout = Arc::new(ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap());
    let home = layout
        .villages()
        .iter()
        .find(|h| h.is_homebase)
        .unwrap()
        .direction;
    let (start, heading) = if route == "innen" {
        // A separate control away from the seam. Use the same terrain,
        // settings and permits. Never hide a failed publication by retrying.
        let grid =
            streaming::ChunkGrid::new(streaming::StreamingSettings::default().graph_face_side)
                .unwrap();
        let mid = step_dir(grid.center(ChunkId(354)).unwrap(), home, 9.);
        let start = step_dir(mid, mid.cross(home), 7.5);
        (start, tangent(mid, start))
    } else {
        // Same yard as the static ground regression, pointing along the arc.
        let start =
            DVec3::new(1546.2385257875305, -542.9395901678646, -1155.7013186560769).normalize();
        let along = tangent(home.cross(start), start);
        (start, if route == "gegenfahrt" { -along } else { along })
    };
    let frame = headed_frame(terrain.ground_position(start).unwrap(), heading).unwrap();
    let mut app = gpu(root, terrain.clone(), layout, frame, tracks);
    let (eye, target) = camera(&mut app, frame, width);
    let frost = &app.world().resource::<GlobePlay>().frost;
    let mut owner = GlobalAutomation::new(settings, frost).unwrap();
    let a = frost.cell_at(start).unwrap();
    let b = frost.cell_at(step_dir(start, heading, 15.)).unwrap();
    let ground = terrain
        .ground_position(frost.cell_direction(a).unwrap())
        .unwrap();
    let id = owner
        .buy_robot(
            kind,
            ground,
            global_supply::OrderId { player: 0, seq: 1 },
            |p, _| earth(app.world().resource::<WorldView>(), p).is_some(),
            |_, _| Ok(()),
        )
        .unwrap();
    owner.assign(id, frost, vec![a, b]).unwrap();
    // Same initialization and order as the native industry owner. Sync the
    // paid row, publish current snow, then resolve the pose in PostUpdate.
    app.init_resource::<RobotPresentation>();
    let sync = |app: &mut App, owner: &GlobalAutomation| {
        app.world_mut()
            .resource_scope(|w, mut view: Mut<RobotPresentation>| {
                let result = w.resource_scope(|w, play: Mut<GlobePlay>| {
                    view.sync(w, frame, &play.frost, owner.robots())
                });
                result.unwrap();
            });
    };
    for _ in 0..180 {
        app.update();
        if !RobotModels::ready(app.world()) {
            continue;
        }
        sync(&mut app, &owner);
        let stream = app.world().resource::<GlobalStreamRender>();
        if stream.active_count() >= 195
            && stream.staged_count() == 0
            && app.world().resource::<GlobeSnow>().resident.len() == stream.active_count()
            && app.world().resource::<RobotPresentation>().rows[&id]
                .position
                .ready
        {
            break;
        }
    }
    app.update();
    let shape = app.world().resource::<RobotPresentation>().rows[&id]
        .position
        .shape;
    assert_eq!(shape.tracks.is_some(), tracks);
    assert!(app.world().resource::<GlobePlay>().snow_ready);
    let mut active = 0;
    for n in 0..FRAMES {
        if n == 2 * FPS && !uninterrupted {
            owner.pause(id, true).unwrap();
        }
        let confirmed = app
            .world_mut()
            .resource_scope(|w, mut play: Mut<GlobePlay>| {
                let Some(delta) =
                    supplied_step(w, &mut owner, &mut play.frost, id, shape, n + 1, None)
                else {
                    return 0.;
                };
                play.notice_delta(&delta, w.resource::<GlobalStreamRender>())
                    .unwrap();
                delta.newly_thawed_m2
            });
        sync(&mut app, &owner);
        app.update();
        let play = app.world().resource::<GlobePlay>();
        assert!(!play.fatal_visual, "{}", play.status);
        assert!(
            play.pending.is_empty(),
            "snow publication behind the work frame"
        );
        let row = &app.world().resource::<RobotPresentation>().rows[&id];
        assert!(row.pending.is_none());
        let metres = distance_m(ground.normalize(), row.position.ground.normalize());
        assert!(
            distance_m(home, row.position.ground.normalize()) + row.position.radius().unwrap()
                < YARD_M
        );
        let at = app.world().get::<Transform>(row.root).unwrap().translation;
        let t = n as f32 / (FRAMES - 1) as f32;
        let angle = (34. + 130. * t * t * (3. - 2. * t)).to_radians();
        // Leave the bottom of the first freshly opened trough in frame.
        let pos = at + unit * Vec3::new(2.16 * angle.sin(), 0.76 + 1.04 * t, -2.16 * angle.cos());
        *app.world_mut().get_mut::<Transform>(eye).unwrap() = Transform::from_translation(pos)
            .looking_at(at + Vec3::new(0., 0.19, -0.13) * unit, Vec3::Y);
        app.update();
        let w = app.world();
        let play = w.resource::<GlobePlay>();
        let presentation = w.resource::<RobotPresentation>();
        let row = &presentation.rows[&id];
        assert!(presentation.combined_rows_current(w, frame, &play.frost, owner.robots(), true));
        let refined = w
            .resource::<GlobeSnow>()
            .resident
            .values()
            .map(|r| r.refined)
            .sum::<usize>();
        let outlets: Vec<_> = row
            .rig
            .effect_meshes()
            .filter(|&e| w.get::<Name>(e).is_some_and(|s| s.as_str() == "HeatJet"))
            .collect();
        assert_eq!(outlets.len(), if kind == RobotKind::Small { 1 } else { 3 });
        let clearance_mm = outlets
            .iter()
            .map(|&e| burner_clearance(w, frame, e, shape.height) * 1000.)
            .fold(f64::INFINITY, f64::min);
        let jets: Vec<_> = outlets
            .into_iter()
            .filter(|&e| w.get::<InheritedVisibility>(e).unwrap().get())
            .collect();
        let (length, miss) = jets
            .iter()
            .map(|&e| measure(w, frame, eye, e))
            .fold((0f64, 0f64), |(d, m), (a, b)| (d.max(a), m.max(b * 1000.)));
        let jets = jets.len();
        if jets > 0 {
            assert!(confirmed > 0.);
            active += 1;
        }
        if n >= 2 * FPS && !uninterrupted {
            assert_eq!(owner.robots()[&id].activity, RobotActivity::Paused);
            assert_eq!((jets, confirmed), (0, 0.));
        }
        writeln!(
            log,
            "{n},{metres},{confirmed},{},{jets},{refined},{length},{miss},{clearance_mm}",
            play.frost.thawed_area_m2()
        )
        .unwrap();
        capture(&mut app, &target, out.join(format!("{n:04}.png")));
    }
    let play = app.world().resource::<GlobePlay>();
    println!(
        "ROBOT_NATIVE_CAPTURE {kind:?} tracks={tracks} frames={FRAMES} active={active} confirmed={:.6} m²",
        play.frost.thawed_area_m2()
    );
    assert!(active > 0 && play.frost.thawed_area_m2() > 0.);
}
