//! Single active or parked rig, manual aim and the original UFO beam.
//! Geometry follows the receipt in body space, never a camera-space overlay.
use super::*;
#[path = "effects.rs"]
mod devices;
#[path = "art_lod.rs"]
pub(super) mod lod;

pub(super) fn install(app: &mut App) {
    devices::install(app);
    app.add_systems(Update, laser.after(effects));
}
use bevy::{
    asset::{RenderAssetUsages, UntypedAssetLoadFailedEvent},
    camera::{primitives::Aabb, visibility::{NoAutoAabb, NoFrustumCulling}},
    math::Vec3A,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
};
use std::f32::consts::TAU;
// Author-space contact plane of the flexible skirt in all three GLBs.
pub(super) const SKIRT_DEPTH: f64 = 0.39;
const NAMES: [&str; 5] = [
    "front/gelaendewagen",
    "front/buschflugzeug",
    "front/unimog",
    "front/hovercraft",
    "ufo/ufo",
];
fn has_devices(i: usize) -> bool {
    matches!(i, 2 | HOVER)
}

#[derive(Component)]
pub(crate) struct Rig(usize, u8);
impl Rig { pub(super) fn tier(&self)->usize { self.0 } }
#[derive(Component)]
pub(super) struct LightSheet;
#[derive(Component)]
pub(super) struct Glow;
#[derive(Component)]
struct Laser;

// Root handles keep the complete labelled GLB scenes and their dependencies
// resident. No hidden rigs or duplicate seat/heat anchors are spawned.
#[derive(Resource, Default)]
pub(super) struct PreviewModels(Vec<WorldAssetRoot>);

pub(super) fn model_path(i: usize, lod: u8) -> String {
    format!("models/waldflotte/{}_lod{lod}.glb", NAMES[i])
}

/// Cosmetic readers may use only the one actual selected, owned, visible
/// local original instance. Read-only; no seat, physics, or remote rig owner.
pub(super) fn actual_wear_rig(world:&World)->Option<(Entity,usize,u8)> {
    use bevy::world_serialization::{WorldInstance,WorldInstanceSpawner};
    let fleet=world.get_resource::<Fleet>()?;
    let tier=fleet.index?;
    if !fleet.unified||fleet.garage.owned.get(tier).copied()!=Some(true){return None;}
    let mut query=world.try_query::<(Entity,&Rig,&WorldAssetRoot,&WorldInstance,&InheritedVisibility)>()?;
    let (root,rig,asset,instance,visibility)=query.single(world).ok()?;
    if rig.0!=tier||rig.1>2||!visibility.get()||world.get::<Visibility>(root)==Some(&Visibility::Hidden)
        ||world.get::<ChildOf>(root).is_some()||world.get::<SolidSceneRoot>(root).is_none(){return None;}
    let server=world.get_resource::<AssetServer>()?;
    let path=server.get_path(asset.0.id())?;
    let expected=model_path(tier,rig.1);
    if !world.get_resource::<WorldInstanceSpawner>()?.instance_is_ready(**instance)
        ||!server.is_loaded_with_dependencies(asset.0.id())||path.source().as_str().is_some()
        ||path.path()!=std::path::Path::new(&expected)||path.label()!=Some("Scene0"){return None;}
    Some((root,tier,rig.1))
}

pub(super) fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let mut models = PreviewModels::default();
    if std::env::args().any(|arg| arg == "--probefahrt") {
        models
            .0
            .extend((0..NAMES.len()).map(|i| scene(&assets, model_path(i, 0))));
    }
    commands.insert_resource(models);
    commands.spawn((
        Name::new("Zielpunkt • Dachgerät"),
        Laser,
        Mesh3d(meshes.add(laser_disc().mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            fog_enabled: false,
            alpha_mode: AlphaMode::Opaque,
            cull_mode: None,
            double_sided: true,
            ..default()
        })),
        Transform::IDENTITY,
        Visibility::Hidden,
        NotShadowCaster,
        SceneContactTag::Ignore,
    ));
    commands.spawn((
        Name::new("Wärme • Licht und Wasserdampf"),
        LightSheet,
        Mesh3d(meshes.add(Strip::default().mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            double_sided: true,
            ..default()
        })),
        Transform::IDENTITY,
        Visibility::Hidden,
        NotShadowCaster,
        Aabb::default(),
        NoAutoAabb,
        // The first complete strip publishes an exact padded bound. Invalid
        // geometry keeps the historical conservative no-culling fallback.
        NoFrustumCulling,
        SceneContactTag::Ignore,
    ));
    commands.spawn((
        Name::new("Glut am Kontakt"),
        Glow,
        PointLight {
            intensity: 0.,
            color: Color::srgb(1., 0.46, 0.12),
            ..default()
        },
        Transform::IDENTITY,
        Visibility::Hidden,
    ));
}

pub(super) fn present(
    mut commands: Commands,
    assets: Res<AssetServer>,
    f: Option<Res<Fleet>>,
    play: PlayRead,
    pilot: Res<Pilot>,
    world: Res<WorldView>,
    time: Res<Time>,
    mut rigs: Query<(Entity, &Rig, &mut Transform)>,
    models: Res<PreviewModels>,
    mut pending: Local<Option<(usize, u8, WorldAssetRoot)>>,
    mut failures: MessageReader<UntypedAssetLoadFailedEvent>,
) {
    let Some(f)=f else{
        *pending=None;
        for (entity,_,_) in &mut rigs{commands.entity(entity).try_despawn();}
        return;
    };
    // Selected HD owns its staged original instance exclusively.
    // The historical asset-request swap remains unchanged for every other route.
    if f.hd_wood_world().is_some() {
        *pending = None;
        return;
    }
    let Some(play) = play.view() else {
        *pending = None;
        for (entity, _, _) in &mut rigs {
            commands.entity(entity).try_despawn();
        }
        return;
    };
    for failure in failures.read() {
        if failure.path.path().starts_with("models/waldflotte") {
            error!("WALDFLOTTE Ladefehler {} • {}", failure.path, failure.error);
        }
    }
    let Some(i) = f.index else {
        *pending = None;
        for (entity, _, _) in &mut rigs {
            commands.entity(entity).try_despawn();
        }
        return;
    };
    let d = arc(f.dir, pilot.dir);
    let lod = if d < DECOR_RECENTER {
        0
    } else if d < DECOR_RADIUS {
        1
    } else {
        2
    };
    let pose = f.pose(&world, pilot.frame, play.frost, time.elapsed_secs());
    let mut previous_lod = None;
    for (e, rig, mut t) in &mut rigs {
        if rig.0 != i {
            // Different vehicle: none of its old anchors can remain active.
            commands.entity(e).try_despawn();
            continue;
        }
        t.set_if_neq(pose);
        if rig.1 == lod {
            *pending = None;
            return;
        }
        previous_lod = Some(e);
    }
    if !matches!(pending.as_ref(), Some((tier, level, _)) if *tier == i && *level == lod) {
        let root = models
            .0
            .get(i)
            .filter(|_| lod == 0)
            .cloned()
            .unwrap_or_else(|| scene(&assets, model_path(i, lod)));
        *pending = Some((i, lod, root));
    }
    let Some((_, _, model)) = pending.as_ref() else {
        return;
    };
    if let Some(old) = previous_lod {
        // Keep this vehicle moving with its old LOD during asynchronous I/O.
        if !assets.is_loaded_with_dependencies(model.0.id()) {
            return;
        }
        commands.entity(old).try_despawn();
    }
    info!(
        "WALDFLOTTE {} lod{} • {}",
        f.profiles.tiers[i].id,
        lod,
        model_path(i, lod)
    );
    commands.spawn((
        Name::new(f.profiles.tiers[i].name.clone()),
        Rig(i, lod),
        SolidSceneRoot,
        model.clone(),
        pose,
        Visibility::Inherited,
    ));
    *pending = None;
}

#[derive(Default)]
struct Strip {
    v: Vec<[f32; 3]>,
    c: Vec<[f32; 4]>,
    idx: Vec<u32>,
}
const AMBER: Vec3 = Vec3::new(1.0, 0.32, 0.045);
const ICE: Vec3 = Vec3::new(0.13, 0.86, 1.0);
const GOLD: Vec3 = Vec3::new(1.0, 0.72, 0.24);
// Single static disc with an opaque ink edge, a saturated coral body and a
// hot centre. The shared scene depth buffer still hides it behind geometry.
fn laser_disc() -> Strip {
    let mut disc = Strip::default();
    let ink = Vec3::new(0.008, 0.003, 0.013);
    let red = Vec3::new(1.48, 0.012, 0.037);
    let core = Vec3::new(2., 0.83, 0.21);
    for (inner, outer, a, b) in [
        (0., 0.32, core, core),
        (0.32, 0.73, red, Vec3::new(1., 0.003, 0.019)),
        (0.73, 1., ink, ink),
    ] {
        for j in 0..=32 {
            let (y, x) = (TAU * j as f32 / 32.).sin_cos();
            let ray = Vec3::new(x, y, 0.);
            disc.pair(ray * inner, ray * outer, a, b, 1., 1., j > 0);
        }
    }
    disc
}

fn laser_pose(
    eye: &Transform,
    lens: &PerspectiveProjection,
    viewport_height: f32,
    target: Vec3,
    normal: Option<Vec3>,
) -> Option<Transform> {
    let delta = target - eye.translation;
    let depth = delta.dot(*eye.forward());
    if depth <= lens.near || viewport_height <= 0. {
        return None;
    }
    let towards = -delta.try_normalize()?;
    // Stay on the hit plane and compensate foreshortening. Bound the
    // stretch at grazing angles so the spot never becomes a long streak.
    let mut n = normal.and_then(Vec3::try_normalize).unwrap_or(towards);
    if n.dot(towards) < 0. {
        n = -n;
    }
    let side = n.cross(towards).normalize_or(n.any_orthonormal_vector());
    let up = n.cross(side);
    let radius = 12. * depth * (lens.fov * 0.5).tan() / viewport_height;
    let height = radius / n.dot(towards).max(0.13);
    // Minimal depth separation along the viewing ray keeps the centre
    // exactly on the projected target and leaves intervening walls opaque.
    Some(Transform {
        translation: target + towards * (depth * 0.00025).max(0.001),
        rotation: Quat::from_mat3(&Mat3::from_cols(side, up, n)),
        scale: Vec3::new(radius, height, radius),
    })
}

fn laser(
    f: Option<Res<Fleet>>,
    pilot: Res<Pilot>,
    camera: Single<(&Camera, &Transform, &Projection), With<GlobalCamera>>,
    mut marker: Single<(&mut Transform, &mut Visibility), (With<Laser>, Without<GlobalCamera>)>,
) {
    let (pose, visible) = &mut *marker;
    let (camera, eye, projection) = *camera;
    let next = f.as_deref().filter(|f| f.manual_roof()&&!f.menu).and_then(|f|{
        f.work.aim_body.and_then(|target| {
            let Projection::Perspective(lens) = projection else {
                return None;
            };
            laser_pose(
                eye,
                lens,
                camera.logical_viewport_size()?.y,
                pilot.frame.body_to_local(target).as_vec3(),
                f.work
                    .aim_normal
                    .map(|n| pilot.frame.vector_to_local(n).as_vec3()),
            )
        })
    });
    if let Some(next) = next {
        pose.set_if_neq(next);
        visible.set_if_neq(Visibility::Inherited);
    } else {
        visible.set_if_neq(Visibility::Hidden);
    }
}

fn confirmed(hit: &Contact) -> bool {
    !hit.front && hit.area.is_finite() && hit.area > 0. && hit.radius.is_finite() && hit.radius > 0.
}

impl Strip {
    /// All vertices are already in the current local render frame. The
    /// additive StandardMaterial uses these positions directly (no custom
    /// vertex displacement) and the sheet is not a shadow caster. Publish
    /// bounds from the very same completed geometry, with conservative f32
    /// padding; never cull from a stale or non-finite box.
    fn bounds(&self) -> Option<Aabb> {
        let mut positions = self.v.iter().copied().map(Vec3::from_array);
        let first = positions.next().filter(|v| v.is_finite())?;
        let (mut lo, mut hi) = (first, first);
        for p in positions {
            if !p.is_finite() { return None; }
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let mut bounds = Aabb::from_min_max(lo, hi);
        // Account for f32 midpoint/half-extent roundoff, including a large
        // LocalFrame translation. The centimetre guard also covers grazing
        // planes; it does not change the mesh or actual working footprint.
        let scale = lo.abs().max(hi.abs()).max_element();
        let pad = 0.01 + scale * (8. * f32::EPSILON);
        bounds.half_extents += Vec3A::splat(pad);
        (bounds.center.is_finite() && bounds.half_extents.is_finite()).then_some(bounds)
    }

    fn mesh(self) -> Mesh {
        let n = self.v.len();
        if n == 0 {
            return Mesh::from(Triangle3d::default());
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.v)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.c)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; n])
        .with_inserted_indices(Indices::U32(self.idx))
    }
    fn push(&mut self, v: Vec3, color: Vec3, alpha: f32) {
        self.v.push(v.to_array());
        self.c.push(color.extend(alpha).to_array());
    }
    fn pair(&mut self, a: Vec3, b: Vec3, ca: Vec3, cb: Vec3, alpha: f32, beta: f32, join: bool) {
        let n = self.v.len() as u32;
        self.push(a, ca, alpha);
        self.push(b, cb, beta);
        if join {
            self.idx.extend([n - 2, n - 1, n, n, n - 1, n + 1])
        }
    }
    // A soft-sided strand with two orthogonal ribbon faces. No sprites cast
    // shadows on the snow or participate in collision/contact probes.
    fn strand(&mut self, a: Vec3, b: Vec3, w: f32, col: Vec3, alpha: f32) {
        let Some(axis) = (b - a).try_normalize() else {
            return;
        };
        let u = axis.any_orthonormal_vector();
        for v in [u, axis.cross(u)] {
            for j in -1..=1 {
                let off = v * w * j as f32;
                let k = if j == 0 { alpha } else { 0. };
                self.pair(a + off, b + off, col, col, k, k * 0.68, j != -1);
            }
        }
    }
    // A real surface supports an aiming ring, independent of the last
    // thaw receipt. In the air only show a small, soft point at the ray end.
    fn saucer_marker(&mut self, origin: Vec3, end: Vec3, normal: Option<Vec3>, radius: f32) {
        let towards = origin - end;
        let surface = normal.and_then(|n| n.try_normalize());
        let mut n = surface.unwrap_or_else(|| towards.normalize_or(Vec3::Z));
        if n.dot(towards) < 0. {
            n = -n;
        }
        let side = n.any_orthonormal_vector();
        let other = n.cross(side);
        let (outer, inner, steps) = if surface.is_some() {
            (radius, (radius - 0.16).max(0.), 72)
        } else {
            (towards.length() * 0.003, 0., 16)
        };
        let center = end + n * if surface.is_some() { 0.045 } else { 0.01 };
        for j in 0..=steps {
            let (s, c) = (TAU * j as f32 / steps as f32).sin_cos();
            let ray = side * c + other * s;
            self.pair(
                center + ray * inner,
                center + ray * outer,
                ICE,
                ICE,
                0.85,
                0.,
                j > 0,
            );
        }
    }

    // All receipts share one lens. Only the central ray can shorten the
    // column. A side contact can never tilt it or change its working width.
    fn saucer(
        &mut self,
        lens: Vec3,
        below: Vec3,
        radius: f32,
        t: f32,
        frame: LocalFrame,
        contacts: &[Contact],
    ) -> Option<(Vec3, f32)> {
        if !contacts.iter().any(confirmed) {
            return None;
        }
        let foot = Vec3::new(lens.x, below.y, lens.z);
        if foot.y < lens.y {
            self.beam(lens, foot, radius, t);
        }
        // Keep the existing single point light. Prefer the actual building
        // contact closest to the axis, never the projected floor beneath it.
        let mut closest = f32::INFINITY;
        let mut lamp = None;
        for hit in contacts.iter().filter(|h| confirmed(h)) {
            let Some(body) = hit.body else { continue };
            let point = frame.body_to_local(body).as_vec3();
            let mut n = hit
                .normal
                .map(|v| frame.vector_to_local(v).as_vec3())
                .and_then(Vec3::try_normalize)
                .unwrap_or(Vec3::Y);
            if n.y < 0. {
                n = -n;
            }
            let r = ((hit.area as f32 / std::f32::consts::PI).sqrt()).min(hit.radius as f32);
            self.roof_contact(point, n, r, t);
            let d = foot.distance_squared(point);
            if d < closest {
                closest = d;
                lamp = Some((point + n * (r * 0.28), r));
            }
        }
        lamp
    }

    fn roof_contact(&mut self, point: Vec3, n: Vec3, r: f32, t: f32) {
        let side = n.any_orthonormal_vector();
        let other = n.cross(side);
        let at = point + n * (0.024 * r.min(1.));
        let ray = |a: f32| side * a.cos() + other * a.sin();
        // An apricot edge on the local roof plane, with short, curling
        // blue-white wisps. Never project these through an eave to terrain.
        for j in 0..=32 {
            let a = TAU * j as f32 / 32.;
            let lobe = (5. * a - t * 5.).sin();
            let edge = ray(a) * r * (0.85 + 0.09 * lobe);
            self.pair(
                at + edge * 0.66,
                at + edge,
                GOLD,
                ICE,
                0.47 + 0.10 * lobe,
                0.,
                j > 0,
            );
        }
        for j in 0..10 {
            let a = j as f32 * 2.39996 + t * 0.27;
            let u = (j as f32 * 0.618 + t * 0.86).fract();
            let life = (std::f32::consts::PI * u).sin();
            let start = at + ray(a) * (r * (0.29 + 0.38 * u)) + n * (r * (0.10 + 0.36 * u * u));
            let end = start + (n * 0.21 + ray(a + 0.7) * (0.11 * u)) * r;
            self.strand(
                start,
                end,
                r * 0.10 * life,
                GOLD.lerp(ICE, u).lerp(Vec3::ONE, 0.52),
                0.72 * life,
            );
        }
    }

    fn beam(&mut self, source: Vec3, foot: Vec3, r: f32, t: f32) {
        // Concentric translucent frusta with a narrow apricot core, a pale
        // aurora skirt and streaming flutes down the lens. Rim softens to zero.
        for layer in 0..8 {
            let u = (layer as f32 + 1.) / 8.;
            for j in 0..=80 {
                let a = TAU * j as f32 / 80.;
                let axis = Vec3::new(a.cos(), 0., a.sin());
                let flutes = (6. * a + t * 1.6 + u * 2.).cos().powi(8);
                let tint = GOLD.lerp(ICE, u.powi(2));
                self.pair(
                    source + axis * 1.2 * u,
                    foot + axis * r * u,
                    tint,
                    AMBER.lerp(ICE, u.powi(3)),
                    0.048 + 0.15 * flutes,
                    0.022 + 0.041 * flutes,
                    j > 0,
                )
            }
        }
        for j in 0..34 {
            let k = j as f32;
            let a = k * 2.39996 + t * 0.19;
            let u = (k * 0.173 + t * 0.56).fract();
            let ray = Vec3::new(a.cos(), 0., a.sin());
            let start = source + ray * 1.16;
            let end = foot + ray * r * (0.78 + 0.16 * k.sin());
            self.strand(
                start.lerp(end, u),
                start.lerp(end, (u + 0.18).min(1.)),
                0.13,
                ICE.lerp(GOLD, u),
                0.50 * (u * std::f32::consts::PI).sin(),
            );
        }
    }
}
/// No false Changed ticks for a stationary/dormant contact. Range and
/// position are retained while off, exactly like the old renderer.
fn publish_glow(
    light: &mut Mut<PointLight>,
    location: &mut Mut<Transform>,
    visibility: &mut Mut<Visibility>,
    lamp: Option<(Vec3, f32)>,
) {
    let intensity = if let Some((point, r)) = lamp {
        let range = r * 1.25 + 1.;
        if light.range != range { light.range = range; }
        if location.translation != point { location.translation = point; }
        620. * r * r
    } else { 0. };
    if light.intensity != intensity { light.intensity = intensity; }
    visibility.set_if_neq(if intensity == 0. { Visibility::Hidden } else { Visibility::Inherited });
}

pub(super) fn effects(
    mut commands: Commands,
    f: Option<Res<Fleet>>,
    remote: Option<Res<RemoteFleetArtRead>>,
    time: Res<Time>,
    pilot: Res<Pilot>,
    play: PlayRead,
    world: Res<WorldView>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut layer: Single<(Entity, &Mesh3d, &mut Visibility, &mut Aabb, Has<NoFrustumCulling>), (With<LightSheet>, Without<Glow>)>,
    mut glow: Single<(&mut PointLight, &mut Transform, &mut Visibility), With<Glow>>,
    rig: Query<(&Rig, &Transform), Without<Glow>>,
) {
    let (light, location, light_vis) = &mut *glow;
    let (entity, handle, vis, bounds, no_culling) = &mut *layer;
    // Derive the final presentation before writing any ECS component. The
    // previous hide-then-show/reset-then-light sequence dirtied unchanged
    // state, and zero-power lights still entered Bevy's visible-light lists.
    let (fx, lamp) = (|| {
        if f.as_deref().is_none_or(|f|f.index.is_none()){
            if let Some((profiles,row))=remote.as_deref().and_then(RemoteFleetArtRead::read){
                // Same original single saucer column/additive mesh. The visual
                // width is the real selected device aperture/work swath, not a
                // guessed paid footprint. No wire area/radius -> no impact/ring,
                // roof steam, or additional lamp. Never invent a free-air beam.
                if row.rig.tier==crate::transport::FleetTier::Ufo&&row.driven&&row.rig.work.active{
                    if let Some(confirmed)=row.auxiliary{
                        let p=&profiles.tiers[UFO];
                        // Verified original Heat_Down is at this frozen local
                        // socket (original local renderer uses the same offset).
                        let lens=row.pose.transform_point(Vec3::new(0.,p.aux_y_m as f32,p.aux_z_m as f32));
                        let foot=Vec3::new(lens.x,confirmed.y,lens.z);
                        if foot.y<lens.y{
                            let mut fx=Strip::default();fx.beam(lens,foot,p.width_m as f32*0.5,time.elapsed_secs());
                            return (fx, None);
                        }
                    }
                }
                return (Strip::default(), None);
            }
        }
        let (Some(f),Some(play)) = (f,play.view()) else { return (Strip::default(), None); };
        let Some(i) = f.index.filter(|&i| i == UFO && f.driven && !f.menu) else {
            return (Strip::default(), None);
        };
        let Some((_, body)) = rig.iter().find(|(rig, _)| rig.0 == i) else {
            return (Strip::default(), None);
        };
        let p = &f.profiles.tiers[i];
        let mut fx = Strip::default();
        let t = time.elapsed_secs();
        let right = body.rotation * Vec3::X;
        let ground = |dir| {
            pilot
                .frame
                .body_to_local(drive::surface(&world, play.frost, dir))
                .as_vec3()
        };
        let ring = |fx: &mut Strip, dir: DVec3, r: f32, width: f32, col: Vec3, alpha: f32| {
            let side = tangent(f.heading, dir);
            let perp = side.cross(dir);
            for j in 0..=72 {
                let a = j as f64 * std::f64::consts::TAU / 72.;
                let ray = side * a.cos() + perp * a.sin();
                let point = |dist: f32| ground(step_dir(dir, ray, dist as f64)) + Vec3::Y * 0.08;
                fx.pair(
                    point((r - width).max(0.)),
                    point(r),
                    col,
                    col,
                    alpha,
                    0.,
                    j > 0,
                )
            }
        };
        if f.work.mode == Mode::Manual && f.altitude <= p.work_altitude_m {
            if let Some(aim) = f.work.aim_body {
                let origin = body.transform_point(Vec3::new(0., p.aux_y_m as f32, p.aux_z_m as f32));
                fx.saucer_marker(
                    origin,
                    pilot.frame.body_to_local(aim).as_vec3(),
                    f.work
                        .aim_normal
                        .map(|n| pilot.frame.vector_to_local(n).as_vec3()),
                    p.width_m as f32 * 0.5,
                );
            } else {
                ring(
                    &mut fx,
                    f.work.target(p, f.dir, f.heading),
                    p.width_m as f32 / 2.,
                    0.16,
                    ICE,
                    0.85,
                );
            }
        }
        // The device volumes have their own bounded, premultiplied mesh.
        // Keep the accepted saucer column, rim and drift on the additive sheet.
        let saucer = i == UFO && f.work.active;
        let mut lamp = None;
        if saucer {
            let lens = body.transform_point(Vec3::new(0., p.aux_y_m as f32, p.aux_z_m as f32));
            let below = f
                .work
                .aim_body
                .map(|v| pilot.frame.body_to_local(v).as_vec3())
                .unwrap_or_else(|| ground(f.dir));
            lamp = fx.saucer(
                lens,
                below,
                p.width_m as f32 * 0.5,
                t,
                pilot.frame,
                &f.work.contacts,
            );
        }
        for hit in f
            .work
            .contacts
            .iter()
            .filter(|hit| saucer && hit.body.is_none() && confirmed(hit))
        {
            let r = hit.radius as f32;
            let end = ground(hit.dir) + Vec3::Y * 0.09;
            let tint = GOLD;
            ring(&mut fx, hit.dir, r, r.min(0.14 + r * 0.075), tint, 0.58);
            let spread = (hit.area as f32 / std::f32::consts::PI).sqrt().min(r);
            for j in 0..42 {
                let a = j as f32 * 2.39996 + t * 0.23;
                let u = (j as f32 * 0.618 + t * 0.86).fract();
                let radius = spread + (r - spread) * ((j as f32 * 0.274).fract());
                let ray = tangent(f.heading, hit.dir) * a.cos() as f64
                    + f.heading.cross(hit.dir) * a.sin() as f64;
                let q = ground(step_dir(hit.dir, ray, radius as f64));
                let h = r.sqrt();
                let point = q + Vec3::Y * h * (0.06 + 0.38 * u) + right * u * u * 0.23 * h;
                fx.strand(
                    point,
                    point + Vec3::Y * h * 0.24,
                    0.09 + 0.13 * h * u,
                    tint.lerp(Vec3::ONE, u),
                    0.47 * (1. - u),
                );
            }
            if lamp.is_none() || f.work.aim_body.is_none() {
                lamp = Some((end + Vec3::Y * r * 0.28, r));
            }
        }
        (fx, lamp)
    })();
    publish_glow(light, location, light_vis, lamp);
    if fx.v.is_empty() {
        vis.set_if_neq(Visibility::Hidden);
        return;
    }
    if let Some(mut mesh) = meshes.get_mut(&handle.0) {
        if let Some(next) = fx.bounds() {
            bounds.set_if_neq(next);
            if *no_culling { commands.entity(*entity).remove::<NoFrustumCulling>(); }
        } else if !*no_culling {
            // Fail open for an unrepresentable bound: preserve the old
            // behavior rather than incorrectly hiding a visible effect.
            commands.entity(*entity).insert(NoFrustumCulling);
        }
        *mesh = fx.mesh();
        vis.set_if_neq(Visibility::Inherited);
    } else {
        vis.set_if_neq(Visibility::Hidden);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_glow_only_changes_components_on_real_output_changes() {
        let mut world = World::new();
        let e = world.spawn((PointLight { intensity: 0., ..default() },
            Transform::IDENTITY, Visibility::Hidden)).id();
        let apply = |world: &mut World, lamp| {
            let mut query = world.query::<(&mut PointLight, &mut Transform, &mut Visibility)>();
            let (mut light, mut location, mut visible) = query.get_mut(world, e).unwrap();
            publish_glow(&mut light, &mut location, &mut visible, lamp);
        };
        let dirty = |world: &World| {
            let e = world.entity(e);
            [e.get_ref::<PointLight>().unwrap().is_changed(),
             e.get_ref::<Transform>().unwrap().is_changed(),
             e.get_ref::<Visibility>().unwrap().is_changed()]
        };
        world.clear_trackers();
        for _ in 0..120 { apply(&mut world, None); }
        assert_eq!(dirty(&world), [false; 3]);
        let pos = Vec3::new(1., 2., 3.);
        apply(&mut world, Some((pos, 2.)));
        assert_eq!(dirty(&world), [true; 3]);
        assert_eq!(world.get::<PointLight>(e).unwrap().intensity, 2480.);
        assert_eq!(world.get::<PointLight>(e).unwrap().range, 3.5);
        assert_eq!(world.get::<Transform>(e).unwrap().translation, pos);
        assert_eq!(world.get::<Visibility>(e), Some(&Visibility::Inherited));
        world.clear_trackers();
        for _ in 0..120 { apply(&mut world, Some((pos, 2.))); }
        assert_eq!(dirty(&world), [false; 3]);
        apply(&mut world, Some((pos + Vec3::X, 2.)));
        assert_eq!(dirty(&world), [false, true, false]);
        world.clear_trackers();
        apply(&mut world, None);
        assert_eq!(dirty(&world), [true, false, true]);
        assert_eq!(world.get::<Visibility>(e), Some(&Visibility::Hidden));
        assert_eq!(world.get::<PointLight>(e).unwrap().intensity, 0.);
        assert_eq!(world.get::<PointLight>(e).unwrap().range, 3.5);
        assert_eq!(world.get::<Transform>(e).unwrap().translation, pos + Vec3::X);
    }

    #[test]
    fn compact_sheet_bounds_enclose_all_current_vertices_or_fail_open() {
        let mut sheet = Strip::default();
        assert!(sheet.bounds().is_none());
        sheet.beam(Vec3::new(0., 70., 0.), Vec3::new(0., 2., 0.), 25., 0.5);
        sheet.roof_contact(Vec3::new(8., 21., 3.), Vec3::Y, 8., 0.5);
        let contains_all = |sheet: &Strip| {
            let bound = sheet.bounds().unwrap();
            let lo = bound.min(); let hi = bound.max();
            assert!(sheet.v.iter().all(|&p| {
                let p = Vec3A::from_array(p);
                p.cmpge(lo).all() && p.cmple(hi).all()
            }));
            bound
        };
        let before = contains_all(&sheet);
        for p in &mut sheet.v { *p = (Vec3::from_array(*p) + Vec3::splat(75_000.)).to_array(); }
        let after = contains_all(&sheet);
        assert_ne!(before, after);
        assert!((after.center - before.center).min_element() > 74_999.);
        sheet.v[0][0] = f32::NAN;
        assert!(sheet.bounds().is_none());
    }

    #[test]
    fn ufo_shares_one_vertical_column_and_keeps_side_impacts_on_roofs() {
        let frame = LocalFrame::from_radial(DVec3::Y * 2000., DVec3::Y).unwrap();
        let lens = Vec3::new(1., 24., -3.);
        let aim = Vec3::new(1.02, 7., -3.03);
        let side = Vec3::new(9., 5., -4.);
        let hit = |point: Vec3| Contact {
            area: 4.,
            radius: 1.,
            body: Some(frame.local_to_body(point.as_dvec3())),
            normal: Some(DVec3::Y),
            ..default()
        };
        let ground = Contact {
            area: 20.,
            radius: 20.,
            ..default()
        };
        let mut reference = Strip::default();
        reference.beam(lens, Vec3::new(lens.x, aim.y, lens.z), 20., 0.6);
        for mixed in [false, true] {
            let mut hits = vec![hit(side), hit(aim)];
            if mixed {
                hits.push(ground);
            }
            let mut fx = Strip::default();
            let (light, _) = fx.saucer(lens, aim, 20., 0.6, frame, &hits).unwrap();
            assert!(light.distance(aim) < 0.5);
            let (beam, feedback) = fx.v.split_at(reference.v.len());
            assert_eq!(beam, reference.v.as_slice());
            let near = |p: Vec3| {
                feedback
                    .iter()
                    .any(|&v| Vec3::from_array(v).distance(p) < 1.)
            };
            assert!(near(aim) && near(side));
            assert!(feedback.iter().all(|&v| {
                let p = Vec3::from_array(v);
                p.distance(aim).min(p.distance(side)) < 1.2
            }));
        }
        let mut dry = Strip::default();
        let contacts = [
            Contact {
                area: 0.,
                ..hit(aim)
            },
            Contact {
                front: true,
                ..ground
            },
        ];
        assert!(dry.saucer(lens, aim, 20., 0.6, frame, &contacts).is_none());
        assert!(dry.v.is_empty());
    }

    #[test]
    fn manual_laser_is_filled_opaque_and_keeps_its_projected_size() {
        let disc = laser_disc();
        assert!(disc.v.iter().any(|v| *v == [0.; 3]));
        assert!(disc.c.iter().all(|c| c[3] == 1.));
        assert!(disc.c.iter().any(|c| c[0] < 0.01));
        assert!(disc.c.iter().any(|c| c[0] > 1. && c[1] < 0.02));
        let lens = PerspectiveProjection::default();
        for distance in [2., 16., 45.] {
            for height in [720., 1440.] {
                let target = Vec3::NEG_Z * distance;
                let n = Vec3::new(0., 0.8, 0.6);
                let pose =
                    laser_pose(&Transform::IDENTITY, &lens, height, target, Some(n)).unwrap();
                let pixels = height / (2. * distance * (lens.fov * 0.5).tan());
                assert!((pose.scale.x * pixels - 6.).abs() < 0.001);
                assert!((pose.scale.y * n.z * pixels - 6.).abs() < 0.001);
                assert!(pose.translation.distance(target) < 0.02);
                assert!((pose.rotation * Vec3::Z).dot(n) > 0.999);
            }
        }
        assert!(laser_pose(&Transform::IDENTITY, &lens, 720., Vec3::Z, None).is_none());
    }

    #[test]
    fn saucer_marker_stays_at_the_raised_aim() {
        let eye = Vec3::new(0., 3., 12.);
        let aim = Vec3::new(0., 8., 1.);
        let mut wall = Strip::default();
        wall.saucer_marker(eye, aim, Some(Vec3::Z), 3.);
        assert!(wall.v.iter().all(|v| (v[2] - 1.045).abs() < 0.001));
        assert!(wall.v.iter().any(|v| v[1] > 10.9));
        let mut air = Strip::default();
        air.saucer_marker(eye, aim, None, 3.);
        assert!(!air.v.is_empty());
        assert!(
            air.v
                .iter()
                .all(|&v| Vec3::from_array(v).distance(aim) < 0.05)
        );
    }
}
