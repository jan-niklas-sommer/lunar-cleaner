//! Single close-up on a selected E244 site. Earth, the E200 Ground node,
//! foliage and the camera share one rebased double-precision tangent frame.
use super::*;
use crate::{
    global_decor_render::{DecorBodyPose, nature_path},
    global_decor_stream::DecorLod,
    museum::{
        Site,
        book::{picture, rect, text},
        display::{InvalidExhibit, Specimen, ease},
    },
    preview_global_layout::{PatchBasis, PatchBounds, project_patch},
};
use bevy::{
    camera::RenderTarget,
    core_pipeline::tonemapping::Tonemapping,
    gltf::GltfAssetLabel,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::CascadeShadowConfigBuilder,
    render::render_resource::{TextureFormat, TextureUsages},
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};

pub(super) const VERTICAL_FOV: f32 = 76f32.to_radians();
#[derive(Component)]
pub(super) struct Patch;
#[derive(Component)]
pub(super) struct FrostedFoliage {
    stem: String,
    lod: usize,
}
#[derive(Component)]
pub(super) struct FieldHud;
#[derive(Resource)]
pub(super) struct Palette {
    snow: Handle<StandardMaterial>,
    earth: Handle<StandardMaterial>,
    guide: Handle<Image>,
}

pub(super) fn setup(
    mut c: Commands,
    s: Res<AssetServer>,
    mut visit: ResMut<Visit>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut proof: ResMut<proof::Capture>,
) {
    let repeat = |path: &'static str| {
        s.load_builder()
            .with_settings(|cfg: &mut ImageLoaderSettings| {
                cfg.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(path)
    };
    let snow = repeat("art://claude-cozy/texturen/schnee_basecolor.png");
    let earth = repeat("art://claude-cozy/texturen/moos_basecolor.png");
    let guide = s.load("studio/cozy/icons/status/raster/nav-homebase-light-96.png");
    visit.textures = vec![snow.clone(), earth.clone(), guide.clone()];
    c.insert_resource(Palette {
        snow: materials.add(StandardMaterial {
            base_color: Color::srgb(0.83, 0.959, 1.),
            base_color_texture: Some(snow),
            perceptual_roughness: 0.72,
            reflectance: 0.44,
            alpha_mode: AlphaMode::Mask(crate::preview_snow_coverage::SNOW_DISCARD_ALPHA),
            ..default()
        }),
        earth: materials.add(StandardMaterial {
            base_color: Color::srgb(0.94, 1., 0.87),
            base_color_texture: Some(earth),
            perceptual_roughness: 0.79,
            ..default()
        }),
        guide,
    });
    c.insert_resource(ClearColor(Color::srgb(0.70, 0.84, 0.88)));
    c.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.70, 0.85, 1.),
        brightness: 805.,
        ..default()
    });
    let target = if proof.enabled() {
        let size = proof.options.size;
        let mut img =
            Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
        img.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let handle = images.add(img);
        proof.target = Some(handle.clone());
        Some(RenderTarget::Image(handle.into()))
    } else {
        None
    };
    let mut camera = c.spawn((
        Camera3d::default(),
        BookCamera,
        bevy::camera::ShadowLodOrigin,
        IsDefaultUiCamera,
        Tonemapping::TonyMcMapface,
        Projection::Perspective(PerspectiveProjection {
            fov: VERTICAL_FOV,
            near: 0.016,
            far: 90.,
            ..default()
        }),
    ));
    if let Some(target) = target {
        camera.insert(target);
    }
    c.spawn((
        DirectionalLight {
            color: Color::srgb(1., 0.953, 0.87),
            illuminance: 8400.,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            minimum_distance: 0.05,
            first_cascade_far_bound: 8.,
            maximum_distance: 40.,
            overlap_proportion: 0.18,
        }
        .build(),
        Transform::from_xyz(4.5, 5., -2.7).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn model(
    c: &mut Commands,
    s: &AssetServer,
    visit: &mut Visit,
    root: Entity,
    name: String,
    pose: Transform,
) -> Entity {
    let revision = visit.revision;
    visit.awaiting += 1;
    let scene = s.load(GltfAssetLabel::Scene(0).from_asset(name.clone()));
    c.spawn((Name::new(name), WorldAssetRoot(scene), pose, ChildOf(root)))
        .observe(move |_: On<WorldInstanceReady>, mut visit: ResMut<Visit>| {
            if visit.revision == revision {
                visit.awaiting = visit.awaiting.saturating_sub(1);
            }
        })
        .id()
}

fn scenery(
    c: &mut Commands,
    s: &AssetServer,
    visit: &mut Visit,
    root: Entity,
    world: &Session,
    site: &Site,
) -> Result<(), String> {
    let basis = PatchBasis::new(site.direction, world.terrain.radius_m()).ok_or("invalid site")?;
    let patch = project_patch(
        &world.layout,
        &world.terrain,
        basis,
        PatchBounds::symmetric(19.).ok_or("invalid local bounds")?,
    )?;
    for v in patch.vegetation {
        let pose = DecorBodyPose::plant(&v.anchor, &world.terrain)?.transform(site.frame);
        let detail = if pose.translation.length() > 8. {
            DecorLod::Lod1
        } else {
            DecorLod::Lod0
        };
        let path = nature_path(&v.anchor, detail);
        let relative = path
            .strip_prefix("forest/nature/")
            .ok_or("unknown nature root")?;
        let plant = model(
            c,
            s,
            visit,
            root,
            format!("art://claude-cozy/nature/{relative}"),
            pose,
        );
        c.entity(plant).insert(FrostedFoliage {
            stem: relative.into(),
            lod: usize::from(detail == DecorLod::Lod1),
        });
    }
    // Small authored still-life details on the outer edge of the close-up.
    // These have no colliders, identity, heat or persistence and do not enter
    // normal world placement. The existing E244 foliage above is untouched.
    let r = site.radius_m as f32;
    for (stem, x, z, scale, yaw) in super::clearing::details(site) {
        let q = site
            .frame
            .local_to_body(Vec3::new(r * x, 0., r * z).as_dvec3());
        let Some(g) = world.terrain.sample(q) else {
            continue;
        };
        if g.water != crate::terrain::WaterKind::Dry {
            continue;
        }
        let p = site.frame.body_to_local(g.ground_position()).as_vec3();
        let normal = site.frame.vector_to_local(g.normal).as_vec3();
        let pose = Transform::from_translation(p)
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, normal) * Quat::from_rotation_y(yaw))
            .with_scale(Vec3::splat(scale * if r < 1. { r } else { r.sqrt() }));
        let plant = model(
            c,
            s,
            visit,
            root,
            format!("art://claude-cozy/nature/{stem}_lod0.glb"),
            pose,
        );
        c.entity(plant).insert(FrostedFoliage {
            stem: stem.into(),
            lod: 0,
        });
    }
    Ok(())
}

pub(super) fn install(
    mut c: Commands,
    mut session: ResMut<Session>,
    case: Res<MuseumCase>,
    mut visit: ResMut<Visit>,
    mut meshes: ResMut<Assets<Mesh>>,
    palette: Res<Palette>,
    old: Query<Entity, With<Patch>>,
    assets: Res<AssetServer>,
) {
    if visit.active == Some(visit.index) || visit.failure.is_some() {
        return;
    }
    let site = &case.catalog.sites()[visit.index];
    let prepared = (|| -> Result<_, String> {
        let d = Drape::load(
            &session.assets,
            site,
            &session.terrain,
            &session.frost,
            session.profile.identity().nominal_frost_thickness_m,
            true,
        )?;
        let earth = d.ground_mesh()?;
        let initial = if case.book.contains(site.id) { 0. } else { 1. };
        let snow = d.mesh(&session.frost, initial)?;
        select_tool(&mut session, site)?;
        Ok((d, earth, snow))
    })();
    let (drape, earth, snow) = match prepared {
        Ok(v) => v,
        Err(e) => {
            visit.fail(e);
            return;
        }
    };
    for e in &old {
        c.entity(e).despawn();
    }
    visit.revision += 1;
    visit.awaiting = 0;
    visit.yaw = 0.;
    visit.lift = None;
    visit.redraw = false;
    visit.focus = None;
    visit.mount = Some(drape);
    visit.snow = meshes.add(snow);
    let root = c
        .spawn((
            Patch,
            Name::new("Fundort"),
            site.transform(site.frame),
            Visibility::Inherited,
        ))
        .id();
    c.spawn((
        ChildOf(root),
        Mesh3d(meshes.add(earth)),
        MeshMaterial3d(palette.earth.clone()),
    ));
    c.spawn((
        ChildOf(root),
        Mesh3d(visit.snow.clone()),
        MeshMaterial3d(palette.snow.clone()),
    ));
    let model = model(
        &mut c,
        &assets,
        &mut visit,
        root,
        site.id.family.model(),
        Transform::default(),
    );
    site.bind(&mut c, model, case.book.contains(site.id));
    if let Err(e) = scenery(&mut c, &assets, &mut visit, root, &session, site) {
        visit.fail(e);
    }
    visit.active = Some(visit.index);
}

pub(super) fn select_tool(session: &mut Session, site: &Site) -> Result<(), String> {
    let distance = review_distance(site);
    let tool = REVIEW_TOOLS
        .into_iter()
        .find(|id| {
            session
                .wallet
                .tools()
                .iter()
                .any(|t| t.id == *id && t.reach_m >= distance)
        })
        .ok_or("no owned close-up tool reaches this display")?;
    session.choose(tool)
}

fn review_distance(site: &Site) -> f32 {
    let eye = camera_pose(site, 0.).translation;
    (eye.xz().length() + site.radius_m as f32).hypot(eye.y)
}

pub(super) fn camera_pose(site: &Site, yaw: f32) -> Transform {
    let r = site.radius_m as f32;
    let height = site.height_m as f32;
    let eye =
        Quat::from_rotation_y(yaw) * Vec3::new(-0.51 * r, 1.11 * r + 0.68 * height, -1.085 * r);
    Transform::from_translation(eye).looking_at(Vec3::Y * height * 0.46, Vec3::Y)
}

pub(super) fn update(
    mut visit: ResMut<Visit>,
    case: Res<MuseumCase>,
    session: Res<Session>,
    mut mesh: ResMut<Assets<Mesh>>,
    mut camera: Single<&mut Transform, With<BookCamera>>,
    mut models: Query<(&Specimen, &mut Transform, &mut Visibility), Without<BookCamera>>,
    invalid: Query<&InvalidExhibit>,
) {
    let site = &case.catalog.sites()[visit.index];
    if let Some(broken) = invalid.iter().next() {
        visit.fail(format!(
            "{} · expected a Ground and Untergrund node",
            broken.0.family.model()
        ));
        return;
    }
    **camera = camera_pose(site, visit.yaw);
    let t = visit
        .lift
        .unwrap_or(if case.book.contains(site.id) { 1. } else { 0. });
    let progress = ease(t);
    for (part, mut transform, mut visibility) in &mut models {
        if part.id != site.id {
            continue;
        }
        let (pose, shown) = part.pose(site, t, *camera.left());
        transform.set_if_neq(pose);
        visibility.set_if_neq(shown);
    }
    if visit.redraw {
        if let Some(mount) = &visit.mount {
            match mount.mesh(&session.frost, 1. - progress) {
                Ok(data) => {
                    if let Some(mut prev) = mesh.get_mut(&visit.snow) {
                        *prev = data;
                    } else {
                        visit.fail("snow mesh unavailable".into());
                    }
                }
                Err(e) => visit.fail(e),
            }
        }
        visit.redraw = false;
    }
}

/// E263 is the only hand, tool and paint owner. Submit an actual accepted
/// first-ground contact and impulse; the scene never synthesizes a flame.
pub(super) fn present(
    mut tracking: ResMut<tools::GlobalToolFrame>,
    mut view: ResMut<tools::ToolView>,
    camera: Single<&Transform, With<BookCamera>>,
    session: Res<Session>,
    case: Res<MuseumCase>,
    visit: Res<Visit>,
    page: Res<Journal>,
) {
    let site = &case.catalog.sites()[visit.index];
    if page.open
        || visit.failure.is_some()
        || visit.active != Some(visit.index)
        || visit.awaiting != 0
        || case.book.contains(site.id)
    {
        return;
    }
    let frame = site.frame;
    let eye = frame.local_to_body(camera.translation.as_dvec3());
    let orientation = |v: Vec3| frame.local_to_body(v.as_dvec3()) - frame.origin_body();
    let Some(foot) = session.terrain.ground_position(eye) else {
        return;
    };
    let forward = visit
        .focus
        .map_or_else(|| orientation(*camera.forward()), |hit| hit.point - eye);
    let contact = visit
        .focus
        .and_then(|hit| {
            let normal = session.terrain.sample(hit.direction)?.normal;
            let snow_present = visit.fresh_pulse || session.frost.frost_at(hit.direction)? > 0;
            Some(tools::ToolContact::Ground {
                contact: hit,
                normal,
                snow_present,
            })
        })
        .unwrap_or(tools::ToolContact::Unavailable);
    let snow = session.profile.identity().nominal_frost_thickness_m as f32;
    let room =
        ((eye.length() - foot.length()) as f32).min(camera.translation.y - site.height_m as f32);
    let input = tools::ToolFrameInput {
        frame,
        eye,
        forward,
        up: orientation(Vec3::Y),
        eye_height_m: 0.,
        clearance_m: (room - snow).max(0.),
        controls_enabled: true,
        shop_open: false,
        driving: false,
        held: visit.focus.is_some(),
        trigger: visit.fresh_pulse,
        fresh_pulse: visit.fresh_pulse,
        contact,
    };
    tools::submit_tool_view(&mut tracking, &mut view, &session.wallet, input);
}

pub(super) fn badge_hit(size: Vec2, cursor: Vec2) -> bool {
    Rect::new(21., 20., 334., 93.).contains(cursor) && cursor.x < size.x
}

pub(super) fn hud(
    mut c: Commands,
    palette: Res<Palette>,
    a: Res<Art>,
    visit: Res<Visit>,
    case: Res<MuseumCase>,
    session: Res<Session>,
    page: Res<Journal>,
    s: Res<AssetServer>,
    cam: Single<Entity, With<BookCamera>>,
    old: Query<Entity, With<FieldHud>>,
    mut before: Local<Option<(usize, usize, u32, bool, bool, bool)>>,
) {
    if page.open {
        for e in &old {
            c.entity(e).despawn();
        }
        *before = None;
        return;
    }
    let site = &case.catalog.sites()[visit.index];
    let exposure = case.book.exposure(site.id);
    let pct = exposure.map_or(0, |v| (v.fraction() * 100.).floor() as u32);
    let recovered = exposure.is_some_and(|v| v.recovered());
    let ready = visit.ready(&a, &s);
    let stamp = (
        visit.index,
        case.book.recovered(),
        pct,
        ready,
        visit.lift.is_some(),
        visit.failure.is_some(),
    );
    if *before == Some(stamp) {
        return;
    }
    *before = Some(stamp);
    for e in &old {
        c.entity(e).despawn();
    }
    let root = c
        .spawn((
            FieldHud,
            UiTargetCamera(*cam),
            Pickable::IGNORE,
            Node {
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
        ))
        .id();
    let ivory = Color::srgb_u8(255, 244, 213);
    let gold = Color::srgb_u8(255, 206, 131);
    let badge = picture(&mut c, root, &a.paper["label"], rect(20., 18., 318., 74.));
    picture(&mut c, badge, &palette.guide, rect(22., 14., 45., 45.));
    text(
        &mut c,
        badge,
        &a,
        "Heimatmuseum    [B]",
        rect(75., 12., 239., 30.),
        21.,
        true,
        ivory,
    );
    text(
        &mut c,
        badge,
        &a,
        format!(
            "{} von {} geborgen",
            case.book.recovered(),
            case.book.total()
        ),
        rect(76., 38., 224., 26.),
        17.,
        false,
        gold,
    );
    let box_node = Node {
        position_type: PositionType::Absolute,
        left: px(20.),
        bottom: px(21.),
        width: px(478.),
        height: px(96.),
        ..default()
    };
    let label = picture(&mut c, root, &a.paper["label"], box_node);
    let title = if visit.failure.is_some() {
        "Fundort nicht verfügbar".into()
    } else if !ready {
        "Die Lichtung erwacht …".into()
    } else if recovered {
        "Geborgen   ·   Im Fundbuch ansehen".into()
    } else if exposure.is_none_or(|v| v.under_ice()) {
        "Eine Spur im Schnee".into()
    } else {
        format!("{} % frei   ·   Eis am Rand lösen", pct)
    };
    text(
        &mut c,
        label,
        &a,
        title,
        rect(27., 17., 419., 36.),
        23.,
        true,
        ivory,
    );
    let help = if visit.failure.is_some() {
        "Details im Protokoll"
    } else if recovered {
        "[B]  Fundbuch öffnen       [←] [→]  Weitergehen"
    } else {
        "Maus halten und streichen   ·   [Leertaste] Zielhilfe"
    };
    text(
        &mut c,
        label,
        &a,
        help,
        rect(28., 49., 435., 28.),
        17.,
        false,
        gold,
    );
    let counter = Node {
        position_type: PositionType::Absolute,
        right: px(20.),
        bottom: px(21.),
        width: px(355.),
        height: px(76.),
        ..default()
    };
    let tab = picture(&mut c, root, &a.paper["label"], counter);
    text(
        &mut c,
        tab,
        &a,
        format!(
            "Waldweg   {:02} / {:02}",
            visit.index + 1,
            case.book.total()
        ),
        rect(25., 13., 249., 27.),
        20.,
        true,
        ivory,
    );
    text(
        &mut c,
        tab,
        &a,
        format!("[A / D] Drehen   ·   {}", session.wallet.selected().name),
        rect(25., 39., 311., 25.),
        15.,
        false,
        gold,
    );
}

/// Reuse the production E281 face selection for the surrounding close-up
/// foliage. Read only the confirmed ground under the decorative canopy.
/// These small visual caps never participate in picking, heat or accounting.
pub(super) fn foliage(
    mut c: Commands,
    visit: Res<Visit>,
    session: Res<Session>,
    case: Res<MuseumCase>,
    palette: Res<Palette>,
    patch: Query<Entity, With<Patch>>,
    plants: Query<(Entity, &GlobalTransform, &FrostedFoliage)>,
    children: Query<&Children>,
    branches: Query<(&Mesh3d, &GlobalTransform)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    use crate::vegetation_cap_geometry as caps;
    if visit.awaiting != 0 || visit.failure.is_some() || plants.is_empty() {
        return;
    }
    let Ok(parent) = patch.single() else { return };
    let frame = case.catalog.sites()[visit.index].frame;
    for (entity, global, plant) in &plants {
        let tree = plant.stem.starts_with("trees/") || plant.stem.starts_with("conifers/");
        let style = caps::style(&plant.stem, tree, plant.lod);
        let inverse = global.affine().inverse();
        let mut faces = Vec::new();
        let mut ready = true;
        for branch in children.iter_descendants(entity) {
            if let Ok((handle, g)) = branches.get(branch) {
                let Some(mesh) = meshes.get(&handle.0) else {
                    ready = false;
                    break;
                };
                caps::extract(mesh, &(inverse * g.affine()), style, &mut faces);
            }
        }
        if !ready {
            continue;
        }
        c.entity(entity).remove::<FrostedFoliage>();
        let exposed = caps::exposed_faces(faces, style);
        let chosen = caps::choose_faces(&exposed, global, style);
        let surface = caps::surface(&chosen, style.depth, |x, z| {
            let body = frame.local_to_body(DVec3::new(f64::from(x), 0., f64::from(z)));
            f32::from(session.frost.frost_at(body).expect("same world foliage"))
                / f32::from(crate::thaw::FULL_FROST)
        });
        if !surface.anchors.is_empty() {
            let mesh = caps::mesh_from_anchors(&surface.anchors, &surface.indices);
            c.spawn((
                ChildOf(parent),
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(palette.snow.clone()),
            ));
        }
    }
}
