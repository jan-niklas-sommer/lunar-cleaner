//! Optional three-dimensional view on the right page of the fieldbook.
//! Exactly one already-recovered original GLB is resident. The owner chooses
//! an unused render layer and forwards relative rotation, never a world edit.
use super::{FindId, MuseumCase, book::Journal};
use bevy::{
    camera::{RenderTarget, ScalingMode, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    gltf::GltfAssetLabel,
    prelude::*,
    render::render_resource::TextureFormat,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};

pub struct VitrinePlugin {
    pub layer: usize,
}

#[derive(Resource)]
pub struct Vitrine {
    layer: RenderLayers,
    image: Handle<Image>,
    stage: Option<(FindId, Entity, Entity)>,
    ready: bool,
    frames_ready: usize,
    angle: f32,
}

impl Vitrine {
    pub fn rotate(&mut self, radians: f32) {
        if self.ready && radians.is_finite() {
            self.angle = (self.angle + radians).rem_euclid(std::f32::consts::TAU);
        }
    }

    pub fn image(&self, id: FindId) -> Option<&Handle<Image>> {
        (self.ready && self.frames_ready >= 2 && self.stage.is_some_and(|s| s.0 == id))
            .then_some(&self.image)
    }
}

#[derive(Component)]
struct Turntable {
    middle: f32,
}

#[derive(SystemSet, Debug, Eq, PartialEq, Clone, Hash)]
pub struct PrepareVitrine;

impl Plugin for VitrinePlugin {
    fn build(&self, app: &mut App) {
        let layer = RenderLayers::layer(self.layer);
        app.add_systems(
            Startup,
            move |mut c: Commands, mut images: ResMut<Assets<Image>>| {
                let buffer =
                    Image::new_target_texture(640, 640, TextureFormat::Rgba8UnormSrgb, None);
                c.insert_resource(Vitrine {
                    layer: layer.clone(),
                    image: images.add(buffer),
                    stage: None,
                    ready: false,
                    frames_ready: 0,
                    angle: 0.,
                });
            },
        )
        .add_systems(Update, present.in_set(PrepareVitrine));
    }
}

fn present(
    mut c: Commands,
    s: Res<AssetServer>,
    case: Option<Res<MuseumCase>>,
    journal: Res<Journal>,
    mut gallery: ResMut<Vitrine>,
    mut models: Query<&mut Transform, With<Turntable>>,
) {
    let requested = case.as_deref().and_then(|case| {
        let id = journal.study_id(case)?;
        case.catalog().sites().iter().find(|site| site.id == id)
    });
    if gallery.stage.map(|s| s.0) != requested.map(|site| site.id) {
        if let Some((_, stage, _)) = gallery.stage.take() {
            c.entity(stage).try_despawn();
        }
        gallery.ready = false;
        gallery.angle = 0.;
        gallery.frames_ready = 0;
    }
    let Some(site) = requested else { return };
    if let Some((_, _, model)) = gallery.stage {
        if gallery.ready && gallery.frames_ready < 2 {
            gallery.frames_ready += 1;
        }
        if let Ok(mut pose) = models.get_mut(model) {
            let rotation = Quat::from_rotation_y(gallery.angle);
            if pose.rotation != rotation {
                pose.rotation = rotation;
            }
        }
        return;
    }
    let layer = gallery.layer.clone();
    let ratio = (site.height_m / site.radius_m) as f32;
    let stage = c
        .spawn((
            Name::new("Vitrine"),
            Transform::default(),
            Visibility::Inherited,
            layer.clone(),
        ))
        .id();
    c.spawn((
        ChildOf(stage),
        layer.clone(),
        Camera3d::default(),
        Tonemapping::TonyMcMapface,
        Camera {
            order: -3,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderTarget::Image(gallery.image.clone().into()),
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: 2.23,
            },
            ..OrthographicProjection::default_3d()
        }),
        Transform::from_xyz(-2.4, if ratio < 0.6 { 5.4 } else { 2.7 }, -4.9)
            .looking_at(Vec3::ZERO, Vec3::Y),
    ));
    c.spawn((
        ChildOf(stage),
        layer.clone(),
        DirectionalLight {
            color: Color::srgb(1., 0.94, 0.83),
            illuminance: 9300.,
            ..default()
        },
        Transform::from_xyz(3., 4.5, -4.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    let spindle = Turntable {
        middle: site.height_m as f32 * 0.5,
    };
    let model = c
        .spawn((
            ChildOf(stage),
            spindle,
            layer,
            Transform::default(),
            Visibility::Hidden,
            WorldAssetRoot(s.load(GltfAssetLabel::Scene(0).from_asset(site.id.family.model()))),
        ))
        .observe(bind)
        .id();
    gallery.stage = Some((site.id, stage, model));
}

// Imported scene children do not inherit RenderLayers. Keep the root hidden
// until every child is assigned so it cannot flash into either player's view.
fn bind(
    ready: On<WorldInstanceReady>,
    mut gallery: ResMut<Vitrine>,
    nodes: Query<(&Name, &Transform)>,
    children: Query<&Children>,
    mut c: Commands,
    turns: Query<&Turntable>,
    parts: Query<(&Transform, Option<&Mesh3d>)>,
    meshes: Res<Assets<Mesh>>,
) {
    let Some((id, _, _)) = gallery.stage.filter(|stage| stage.2 == ready.entity) else {
        return;
    };
    let Some(exhibit) = super::display::split(ready.entity, &nodes, &children) else {
        error!("{} · missing Ground or Untergrund", id.family.model());
        c.entity(ready.entity)
            .insert(super::display::InvalidExhibit(id));
        gallery.ready = false;
        return;
    };
    let Ok(turn) = turns.get(ready.entity) else {
        return;
    };
    let Some(pose) = fit(turn.middle, &exhibit, &parts, &children, &meshes) else {
        error!("{} · cannot measure original specimen", id.family.model());
        c.entity(ready.entity)
            .insert(super::display::InvalidExhibit(id));
        gallery.ready = false;
        return;
    };
    c.entity(exhibit.substrate).insert(Visibility::Hidden);
    for e in children.iter_descendants(ready.entity) {
        c.entity(e).insert(gallery.layer.clone());
    }
    c.entity(ready.entity).insert((pose, Visibility::Inherited));
    gallery.frames_ready = 0;
    gallery.ready = true;
}

// Measure only the detached meshes once, in authored Ground space. A sphere
// centred on the spindle encloses every orientation, even the tall antenna.
// All transforms here are local; GlobalTransform can still be stale on bind.
fn fit(
    middle: f32,
    exhibit: &super::display::Exhibit,
    parts: &Query<(&Transform, Option<&Mesh3d>)>,
    children: &Query<&Children>,
    meshes: &Assets<Mesh>,
) -> Option<Transform> {
    use bevy::{math::Affine3A, mesh::VertexAttributeValues};
    let mut pending = exhibit
        .parts
        .iter()
        .map(|(e, _)| (*e, Affine3A::IDENTITY))
        .collect::<Vec<_>>();
    let origin = Vec3::Y * middle;
    let mut max2 = 0.0_f32;
    while let Some((e, parent)) = pending.pop() {
        let (local, mesh) = parts.get(e).ok()?;
        let transform = parent * local.compute_affine();
        if let Some(handle) = mesh {
            let buffer = meshes.get(&handle.0)?.attribute(Mesh::ATTRIBUTE_POSITION)?;
            let VertexAttributeValues::Float32x3(points) = buffer else {
                return None;
            };
            for &p in points {
                let v = transform.transform_point3(Vec3::from_array(p)) - origin;
                if !v.is_finite() {
                    return None;
                }
                max2 = max2.max(v.length_squared());
            }
        }
        if let Ok(nested) = children.get(e) {
            pending.extend(nested.iter().map(|child| (child, transform)));
        }
    }
    if max2 <= f32::EPSILON || !max2.is_finite() {
        return None;
    }
    let scale = max2.sqrt().recip();
    Some(Transform::from_translation(-origin * scale).with_scale(Vec3::splat(scale)))
}
