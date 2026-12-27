//! E133 paint on the exact imported Claude vehicle materials, all LODs. No
//! original asset, texture or source material mutation; no gameplay authority.
use crate::{
    input::InputMode,
    models::{registry::ModelSlot, transport::VehicleModel},
    session::{FrozenCampaignProfile, GameState, SnapshotEpoch},
    vehicles::{
        attachments::{AttachmentState, Paint, PaintVariants, art_contract},
        fleet::{Fleet, VehicleKind},
        upgrade_runtime::LocalPaintPreview,
    },
};
use bevy::{gltf::GltfMaterialName, prelude::*};

#[derive(Component)]
struct OriginalPaint {
    source: Handle<StandardMaterial>,
    last: Handle<StandardMaterial>,
    kind: VehicleKind,
    path: &'static str,
    paint: Paint,
}
fn owner(
    entity: Entity,
    parents: &Query<&ChildOf>,
    models: &Query<(&VehicleModel, &ModelSlot)>,
) -> Option<(crate::session::types::VehicleId, ModelSlot)> {
    let mut entity = entity;
    for _ in 0..24 {
        if let Ok((m, s)) = models.get(entity) {
            return Some((m.0, *s));
        }
        entity = parents.get(entity).ok()?.parent();
    }
    None
}
fn original_path(
    kind: VehicleKind,
    slot: ModelSlot,
    server: &AssetServer,
    mat: &Handle<StandardMaterial>,
    mesh: &Handle<Mesh>,
) -> Option<&'static str> {
    let contract = art_contract(kind);
    if slot.path != contract.meshes[0] {
        return None;
    }
    // Bevy 0.20 may load the StandardMaterial through the GLTF material
    // extension as a generated subasset. Its mesh path remains the original
    // GLB. The actual importer attaches GltfMaterialName to each primitive.
    [server.get_path(mesh.id()), server.get_path(mat.id())]
        .into_iter()
        .flatten()
        .find_map(|p| {
            let path = p.path().to_str()?.replace('\\', "/");
            contract.meshes.into_iter().find(|p| *p == path)
        })
}
#[allow(clippy::too_many_arguments)]
fn reconcile(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut variants: ResMut<PaintVariants>,
    fleet: Option<Res<Fleet>>,
    state: Option<Res<AttachmentState>>,
    profile: Option<Res<FrozenCampaignProfile>>,
    epoch: Option<Res<SnapshotEpoch>>,
    mode: Option<Res<InputMode>>,
    preview: Option<Res<LocalPaintPreview>>,
    parents: Query<&ChildOf>,
    models: Query<(&VehicleModel, &ModelSlot)>,
    mut parts: Query<(
        Entity,
        &GltfMaterialName,
        &Mesh3d,
        &mut MeshMaterial3d<StandardMaterial>,
        Option<&mut OriginalPaint>,
    )>,
) {
    let state = state
        .as_deref()
        .zip(profile.as_deref())
        .filter(|(s, p)| s.matches_frozen(p.settings()))
        .map(|(s, _)| s);
    let live_preview = preview
        .as_deref()
        .and_then(|p| p.choice)
        .filter(|(e, _, _)| {
            epoch.as_ref().is_some_and(|x| x.0 == *e)
                && mode
                    .as_deref()
                    .is_some_and(|m| matches!(*m, InputMode::Menu | InputMode::Shop))
                && state.is_some()
        });
    variants.prune(&materials);
    for (entity, name, mesh, mut material, old) in &mut parts {
        if name.0 != "Paint" {
            continue;
        }
        let Some((id, slot)) = owner(entity, &parents, &models) else {
            continue;
        };
        let Some(vehicle) = fleet.as_ref().and_then(|f| f.all.get(&id)) else {
            continue;
        };
        let desired = live_preview.filter(|(_, v, _)| *v == id).map_or_else(
            || state.map_or(Paint::Factory, |s| s.selection(id).paint),
            |(_, _, p)| p,
        );
        if let Some(mut original) = old {
            if original.kind != vehicle.kind
                || !art_contract(vehicle.kind).meshes.contains(&original.path)
                || (material.0 != original.last && material.0 != original.source)
            {
                continue;
            }
            if original.paint == desired
                && material.0 == original.last
                && materials.get(&original.last).is_some()
            {
                continue;
            }
            if let Some(handle) = variants.variant(
                vehicle.kind,
                original.path,
                &name.0,
                &original.source,
                desired,
                &mut materials,
            ) {
                material.0 = handle.clone();
                original.last = handle;
                original.paint = desired;
            }
        } else {
            let Some(path) = original_path(vehicle.kind, slot, &server, &material.0, &mesh.0)
            else {
                continue;
            };
            let source = material.0.clone();
            let Some(handle) = variants.variant(
                vehicle.kind,
                path,
                &name.0,
                &source,
                desired,
                &mut materials,
            ) else {
                continue;
            };
            if material.0 != handle {
                material.0 = handle.clone();
            }
            commands.entity(entity).insert(OriginalPaint {
                source,
                last: handle,
                kind: vehicle.kind,
                path,
                paint: desired,
            });
        }
    }
}
/// PostUpdate before renderer extraction covers visible and hidden pending
/// imported LOD nodes in the same scene. No per-vehicle duplicate mesh or
/// model spawn; models become visible using existing registry lifecycle.
pub struct VehicleCustomizationPlugin;
impl Plugin for VehicleCustomizationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PaintVariants>()
            .add_systems(PostUpdate, reconcile.run_if(in_state(GameState::Playing)));
    }
}
