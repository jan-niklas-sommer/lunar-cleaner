//! E240 actual latest authored cozy player body, presentation-only. The
//! accepted spherical movement owns foot and heading; no independent pose.
use crate::preview_streaming_mesh::LocalFrame;
use bevy::{
    gltf::GltfAssetLabel,
    math::DVec3,
    prelude::*,
    world_serialization::{WorldAssetRoot, WorldInstanceReady},
};

pub const HOST_BODY_ASSET: &str = "models/player/host.glb";
pub const GUEST_BODY_ASSET: &str = "models/player/guest.glb";

#[derive(Component)]
struct BodyReady;

#[derive(Resource, Default)]
pub struct GlobalPlayerAvatar {
    root: Option<Entity>,
    /// None is the host's own figure.
    asset: Option<&'static str>,
}

/// The asset is authored with Ground at (0,0,0), up +Y and forward -Z.
/// Full body-space positions never enter f32 until the active local frame.
fn body_transform(frame: LocalFrame, foot: DVec3, heading: DVec3) -> Option<Transform> {
    if !foot.is_finite() || !heading.is_finite() {
        return None;
    }
    let up = foot.try_normalize()?;
    let tangent = (heading - up * up.dot(heading)).try_normalize()?;
    let translation = frame.body_to_local(foot).as_vec3();
    let forward = frame.vector_to_local(tangent).as_vec3();
    let local_up = frame.vector_to_local(up).as_vec3();
    if !translation.is_finite() || !forward.is_finite() || !local_up.is_finite() {
        return None;
    }
    Some(Transform::from_translation(translation).looking_to(forward, local_up))
}

fn body_loaded(
    ready: On<WorldInstanceReady>,
    descendants: Query<&Children>,
    nodes: Query<(Option<&Name>, Has<Mesh3d>)>,
    mut commands: Commands,
) {
    let mut ground = false;
    let mut camera = false;
    let mut mesh = false;
    for child in descendants.iter_descendants(ready.entity) {
        if let Ok((name, drawable)) = nodes.get(child) {
            mesh |= drawable;
            if let Some(name) = name {
                ground |= name.as_str() == "Ground";
                camera |= name.as_str() == "Camera";
            }
        }
    }
    if ground && camera && mesh {
        commands.entity(ready.entity).insert(BodyReady);
        info!("E240_PLAYER_BODY_READY entity={}", ready.entity);
    } else {
        commands.entity(ready.entity).remove::<BodyReady>();
        error!(
            "E240 player asset lacks authored Ground, Camera or drawable mesh: {}",
            ready.entity
        );
    }
}

impl GlobalPlayerAvatar {
    /// The same authored figure in the colours of a co-op partner.
    #[allow(dead_code)]
    pub fn with_asset(asset: &'static str) -> Self {
        Self {
            root: None,
            asset: Some(asset),
        }
    }
    pub fn entity(&self) -> Option<Entity> {
        self.root
    }

    /// Call from the native entry with its actual accepted foot and heading.
    /// A pending or malformed world never appears as old art or an unbound
    /// silhouette. First person and seated vehicle modes hide the body.
    pub fn sync(
        &mut self,
        world: &mut World,
        frame: LocalFrame,
        foot_body: DVec3,
        heading_body: DVec3,
        third_person: bool,
        in_vehicle: bool,
    ) -> Result<(), &'static str> {
        let Some(transform) = body_transform(frame, foot_body, heading_body) else {
            if let Some(mut root) = self.root.and_then(|e| world.get_entity_mut(e).ok()) {
                root.insert(Visibility::Hidden);
            }
            return Err("invalid accepted player body pose");
        };
        let root = match self.root.filter(|&e| world.get_entity(e).is_ok()) {
            Some(root) => root,
            None => {
                let assets = world
                    .get_resource::<AssetServer>()
                    .ok_or("missing player asset server")?;
                let asset = self.asset.unwrap_or(HOST_BODY_ASSET);
                let scene = assets.load(GltfAssetLabel::Scene(0).from_asset(asset));
                let root = world
                    .spawn((
                        Name::new(format!("E240 latest cozy body {asset}")),
                        WorldAssetRoot(scene),
                        transform,
                        Visibility::Hidden,
                    ))
                    .observe(body_loaded)
                    .id();
                self.root = Some(root);
                root
            }
        };
        let ready = world.get::<BodyReady>(root).is_some();
        let visible = ready && third_person && !in_vehicle;
        let mut entity = world.entity_mut(root);
        entity.insert((
            transform,
            if visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        ));
        Ok(())
    }

    pub fn clear(&mut self, world: &mut World) {
        if let Some(root) = self.root.take() {
            let _ = world.despawn(root);
        }
    }
}
