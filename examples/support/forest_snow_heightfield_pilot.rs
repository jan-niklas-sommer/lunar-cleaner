//! Opt-in, presentation-only full Near chunk heightfield experiment. The
//! existing paired Earth/Snow owner and canonical Frost receipts remain intact.
//! A second shell is never drawn over the exact CPU fallback: prime with an
//! unconditional-discard material, observe the actual render world, then swap
//! the material binding and suppress only the same owned fallback entity.
use super::*;
use crate::global_snow_heightfield::{SnowHeightfieldPage, SnowHeightfieldRect};
use crate::global_snow_heightfield_material::{
    SnowHeightfieldMaterial, SnowHeightfieldPlugin, exact_heightfield_image, padded_snow_aabb,
    snow_heightfield_material,
};
use bevy::{
    asset::{AssetId, RenderAssetUsages, UntypedAssetId},
    camera::{primitives::Aabb, visibility::RenderLayers},
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::VertexAttributeValues,
    pbr::{PreparedMaterial, RenderMaterialInstances, SpecializedMaterialPipelineCache},
    render::{
        Render, RenderApp, RenderSystems,
        erased_render_asset::ErasedRenderAssets,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        mesh::RenderMesh,
        render_asset::RenderAssets,
        render_resource::{Extent3d, PipelineCache, TextureDimension, TextureFormat},
        sync_world::MainEntity,
        texture::GpuImage,
        view::{ExtractedView, RenderVisibleEntities, RetainedViewEntity},
    },
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};
use std::sync::atomic::{AtomicU64, Ordering};

// Only one currently selected Near chunk. No entire planet allocation.
const MAX_BYTES: usize = 24 * 1024 * 1024;
const MAX_SIDE: u32 = 8192;
const MAPS: [&str; 3] = [
    "forest/claude/texturen/schnee_basecolor.png",
    "forest/claude/texturen/schnee_normal.png",
    "forest/claude/texturen/schnee_orm.png",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    epoch: u64,
    world: replica::WorldIdentity,
    source: u64,
    area_bits: u64,
    id: ChunkId,
    parent: Entity,
    request: ChunkMeshRequest,
    frontier: u64,
    fallback: Entity,
    fallback_mesh: AssetId<Mesh>,
}
#[derive(Clone)]
struct RenderWitness {
    token: u64,
    candidate: Entity,
    camera: Entity,
    mesh: AssetId<Mesh>,
    images: [AssetId<Image>; 4],
    staged: UntypedAssetId,
    active: UntypedAssetId,
    enabled: bool,
}
#[derive(Clone, Default, Resource, ExtractResource)]
#[extract_app(RenderApp)]
struct GpuProbe {
    request: Option<RenderWitness>,
    ack: Arc<AtomicU64>,
}
struct Candidate {
    key: Key,
    token: u64,
    camera: Entity,
    entity: Entity,
    mesh: Handle<Mesh>,
    mask: Handle<Image>,
    staged: Handle<SnowHeightfieldMaterial>,
    active: Handle<SnowHeightfieldMaterial>,
    suppresses_fallback: bool,
}
#[derive(Resource, Default)]
struct PilotState {
    maps: Option<[Handle<Image>; 3]>,
    worker: Option<(Key, Task<Result<(SnowHeightfieldPage, DVec3), String>>)>,
    candidate: Option<Candidate>,
    rejected: Option<Key>,
    next_token: u64,
}

pub(super) fn install(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    app.add_plugins(SnowHeightfieldPlugin)
        .init_resource::<PilotState>()
        .init_resource::<GpuProbe>()
        .add_plugins(ExtractResourcePlugin::<GpuProbe>::default())
        .add_systems(Startup, load_maps)
        .add_systems(Update, synchronize.after(sync_snow));
    app.get_sub_app_mut(RenderApp)
        .expect("selected native RenderApp")
        .add_systems(
            Render,
            observe_gpu
                .after(RenderSystems::Render)
                .before(RenderSystems::Cleanup),
        );
    info!(
        "FOREST_SNOW_HEIGHTFIELD_PILOT enabled; one actual full Near chunk only; fallback retained"
    );
}
fn load_maps(server: Res<AssetServer>, mut state: ResMut<PilotState>) {
    let load = |path: &'static str, is_srgb: bool| {
        server
            .load_builder()
            .with_settings(move |settings: &mut ImageLoaderSettings| {
                settings.is_srgb = is_srgb;
                settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(path)
    };
    state.maps = Some([
        load(MAPS[0], true),
        load(MAPS[1], false),
        load(MAPS[2], false),
    ]);
}
fn current_key(world: &World) -> Option<Key> {
    let play = world.get_resource::<NativeSessionPlay>()?;
    let stream = world.get_resource::<GlobalStreamRender>()?;
    let view = world.get_resource::<WorldView>()?;
    let pilot = world.get_resource::<Pilot>()?;
    let snow = world.get_resource::<GlobeSnow>()?;
    let bridge = &play.bridge;
    if !stream.snow_pairing_enabled()
        || bridge.role() != SessionRole::Solo
        || bridge.local_split_selected()
        || bridge.station_solo_pending()
        || bridge.station_solo_seated()
        || world
            .get_resource::<fleet::Fleet>()
            .is_some_and(|f| f.seated())
        || !play.history_ready
        || play.fatal_visual
        || bridge.fault().is_some()
        || !std::ptr::eq(view.terrain.as_ref(), stream.terrain())
        || !bridge.surface()?.is_compact()
    {
        return None;
    }
    let identity = bridge.scene_world_identity()?;
    let source = bridge.source_sequence()?;
    let area = bridge.area_m2()?;
    if !area.is_finite() {
        return None;
    }
    let grid = stream.state().grid();
    let id = grid.cell_for(pilot.dir)?;
    let row = snow.resident.get(&id)?;
    let (parent, _) = stream.active_entities(id)?;
    let request = stream.active_request(id)?;
    if request.spec.lod != streaming::ChunkLod::Near
        || row.parent != parent
        || row.request != request
        || snow.async_snow.has_open_edge(id)
    {
        return None;
    }
    let part = world.get::<GlobalStreamChunkPart>(parent)?;
    if part.staged
        || part.layer != StreamSurfaceLayer::Earth
        || part.request != request
        || world.get::<Visibility>(parent) != Some(&Visibility::Visible)
    {
        return None;
    }
    // The existing CPU neighbor must carry the same original support edge.
    // Refuse an unpaired/rebuilding/open seam rather than guess its shape.
    for e in streaming::ChunkEdge::ALL {
        let peer = grid.neighbor(id, e)?;
        let other = stream.active_request(peer)?;
        if !request.compatible_edge(other, grid, e)
            || play.pending.contains(&peer)
            || snow.async_snow.has_open_edge(peer)
            || snow.resident.get(&peer).is_none_or(|r| {
                r.request != other || stream.active_entities(peer).is_none_or(|p| p.0 != r.parent)
            })
        {
            return None;
        }
    }
    let (fallback, mesh) = row.part.as_ref()?;
    if world.get::<ChildOf>(*fallback)?.parent() != parent
        || world.get::<Visibility>(*fallback) != Some(&Visibility::Inherited)
        || world.get::<Mesh3d>(*fallback)?.0 != *mesh
        || world.resource::<Assets<Mesh>>().get(mesh).is_none()
    {
        return None;
    }
    Some(Key {
        epoch: snow.async_snow.epoch(),
        world: identity,
        source,
        area_bits: area.to_bits(),
        id,
        parent,
        request,
        frontier: play.pending.frontier(id),
        fallback: *fallback,
        fallback_mesh: mesh.id(),
    })
}
// All core edge texels and adjacent gutters must still be fully frozen. This
// only certifies the old CPU neighbor seam at the original compatible lattice.
// A mixed/open boundary waits for a future atomic multi-page pilot.
fn full_edge_ring(bytes: &[u8], w: usize, h: usize) -> bool {
    w >= 3
        && h >= 3
        && w.checked_mul(h) == Some(bytes.len())
        && (0..h).all(|y| {
            if y < 2 || y >= h - 2 {
                bytes[y * w..(y + 1) * w].iter().all(|v| *v == 255)
            } else {
                bytes[y * w] == 255
                    && bytes[y * w + 1] == 255
                    && bytes[(y + 1) * w - 2] == 255
                    && bytes[(y + 1) * w - 1] == 255
            }
        })
}
fn valid_dims(width: u32, height: u32, bytes: usize) -> bool {
    width <= MAX_SIDE
        && height <= MAX_SIDE
        && width >= 3
        && height >= 3
        && bytes <= MAX_BYTES
        && (width as usize).checked_mul(height as usize) == Some(bytes)
}
fn clear_probe(world: &mut World) {
    let mut probe = world.resource_mut::<GpuProbe>();
    probe.request = None;
    probe.ack.store(0, Ordering::Release);
}
fn retire(world: &mut World, candidate: Candidate) {
    if candidate.suppresses_fallback
        && world
            .get::<Mesh3d>(candidate.key.fallback)
            .is_some_and(|m| m.0.id() == candidate.key.fallback_mesh)
        && world.get::<RenderLayers>(candidate.key.fallback) == Some(&RenderLayers::none())
    {
        world
            .entity_mut(candidate.key.fallback)
            .remove::<RenderLayers>();
    }
    let _ = world.despawn(candidate.entity);
    world
        .resource_mut::<Assets<Mesh>>()
        .remove(candidate.mesh.id());
    world
        .resource_mut::<Assets<Image>>()
        .remove(candidate.mask.id());
    let mut mats = world.resource_mut::<Assets<SnowHeightfieldMaterial>>();
    mats.remove(candidate.staged.id());
    mats.remove(candidate.active.id());
    clear_probe(world);
    info!(
        "SNOW_HEIGHTFIELD_PILOT fallback chunk={:?} source={} token={}",
        candidate.key.id, candidate.key.source, candidate.token
    );
}
fn candidate_valid(world: &World, c: &Candidate) -> bool {
    if camera(world) != Some(c.camera) {
        return false;
    }
    let layers = world.get::<RenderLayers>(c.key.fallback);
    (if c.suppresses_fallback {
        layers == Some(&RenderLayers::none())
    } else {
        layers.is_none()
    }) && world
        .get::<ChildOf>(c.entity)
        .is_some_and(|p| p.parent() == c.key.parent)
        && world.get::<Mesh3d>(c.entity).is_some_and(|m| m.0 == c.mesh)
        && world.get::<Visibility>(c.entity) == Some(&Visibility::Inherited)
        && world
            .get::<MeshMaterial3d<SnowHeightfieldMaterial>>(c.entity)
            .is_some_and(|m| {
                m.0 == if c.suppresses_fallback {
                    c.active.clone()
                } else {
                    c.staged.clone()
                }
            })
}
fn camera(world: &World) -> Option<Entity> {
    let mut q = world
        .try_query_filtered::<(Entity, &Camera, Option<&RenderLayers>), With<GlobalCamera>>()?;
    let (e, c, l) = q.single(world).ok()?;
    (c.is_active && l.is_none_or(|x| x.intersects(&RenderLayers::layer(0)))).then_some(e)
}
fn stage(
    world: &mut World,
    state: &mut PilotState,
    key: Key,
    mut page: SnowHeightfieldPage,
    origin: DVec3,
) -> Option<Candidate> {
    let [width, height] = page.texture_dimensions();
    if page.revision != key.source
        || page.spec != key.request.spec
        || !page.pristine_boundary.iter().all(|b| *b)
        || !valid_dims(width, height, page.texels.len())
        || !full_edge_ring(&page.texels, width as usize, height as usize)
        || world.get::<RenderLayers>(key.fallback).is_some()
    {
        return None;
    }
    let camera = camera(world)?;
    let maps = state.maps.clone()?;
    if maps
        .iter()
        .any(|h| world.resource::<Assets<Image>>().get(h).is_none())
    {
        return None;
    }
    // Detached job returns the exact immutable chunk origin, never a camera-relative approximation.
    let frame = LocalFrame::from_axes(origin, DVec3::X, DVec3::Y, DVec3::Z).ok()?;
    let mesh = page.to_bevy_mesh(frame).ok()?;
    let VertexAttributeValues::Float32x3(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?
    else {
        return None;
    };
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for p in positions {
        let p = Vec3::from_array(*p);
        if !p.is_finite() {
            return None;
        }
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let aabb = padded_snow_aabb(Aabb::from_min_max(lo, hi), SNOW_M as f32)?;
    // Same exact fixed support mesh as the actual resident Earth, including
    // boundary stitch vertices, not a resampled terrain surface.
    let earth = world.get::<Mesh3d>(key.parent)?;
    let actual = world.resource::<Assets<Mesh>>().get(&earth.0)?;
    let same_vec3 = |attribute| matches!((actual.attribute(attribute),mesh.attribute(attribute)),(Some(VertexAttributeValues::Float32x3(a)),Some(VertexAttributeValues::Float32x3(b))) if a==b);
    if !same_vec3(Mesh::ATTRIBUTE_POSITION)
        || !same_vec3(Mesh::ATTRIBUTE_NORMAL)
        || !actual.indices()?.iter().eq(mesh.indices()?.iter())
    {
        return None;
    }
    let base = world
        .resource::<Assets<StandardMaterial>>()
        .get(&world.resource::<GlobeSnow>().material)?
        .clone();
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        std::mem::take(&mut page.texels),
        TextureFormat::R8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    let core = UVec2::new(width - 2, height - 2);
    if !exact_heightfield_image(&image, core) {
        return None;
    }
    let token = state.next_token.checked_add(1)?;
    let mask = world.resource_mut::<Assets<Image>>().add(image);
    let corners = page.corner_texels.map(UVec2::from_array);
    let make = |visible| {
        snow_heightfield_material(
            mask.clone(),
            core,
            page.edge_owns_boundary,
            corners,
            -origin.as_vec3(),
            SNOW_M as f32,
            base.clone(),
            maps.clone(),
            Mat3::IDENTITY,
            origin.as_vec3(),
            visible,
        )
    };
    let (Some(a), Some(b)) = (make(false), make(true)) else {
        world.resource_mut::<Assets<Image>>().remove(mask.id());
        return None;
    };
    state.next_token = token;
    let (staged, active) = {
        let mut mats = world.resource_mut::<Assets<SnowHeightfieldMaterial>>();
        (mats.add(a), mats.add(b))
    };
    let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
    let entity = world
        .spawn((
            Name::new("Opt-in fixed terrain snow heightfield"),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(staged.clone()),
            Transform::IDENTITY,
            Visibility::Inherited,
            ChildOf(key.parent),
            SceneContactTag::Ignore,
            aabb,
        ))
        .id();
    let witness = RenderWitness {
        token,
        candidate: entity,
        camera,
        mesh: mesh.id(),
        images: [mask.id(), maps[0].id(), maps[1].id(), maps[2].id()],
        staged: staged.id().untyped(),
        active: active.id().untyped(),
        enabled: false,
    };
    let mut probe = world.resource_mut::<GpuProbe>();
    probe.ack.store(0, Ordering::Release);
    probe.request = Some(witness);
    info!(
        "SNOW_HEIGHTFIELD_PILOT staged chunk={:?} source={} token={} texture={}x{}",
        key.id, key.source, token, width, height
    );
    Some(Candidate {
        key,
        token,
        camera,
        entity,
        mesh,
        mask,
        staged,
        active,
        suppresses_fallback: false,
    })
}
fn synchronize(world: &mut World) {
    world.resource_scope(|world,mut state:Mut<PilotState>|{
        let key=current_key(world);
        if state.candidate.as_ref().is_some_and(|c|Some(c.key)!=key||!candidate_valid(world,c)||(c.suppresses_fallback&&world.resource::<GpuProbe>().ack.load(Ordering::Acquire)!=c.token)){
            retire(world,state.candidate.take().unwrap());
        }
        if let Some(c)=state.candidate.as_mut(){
            if !c.suppresses_fallback&&world.resource::<GpuProbe>().ack.load(Ordering::Acquire)==c.token
                &&current_key(world)==Some(c.key)&&candidate_valid(world,c){
                // Both prepared materials have the same specialization; the
                // staging material discarded all depth/color/shadow fragments.
                // Same extraction gets the final binding and fallback exclusion.
                world.entity_mut(c.entity).insert(MeshMaterial3d(c.active.clone()));
                world.entity_mut(c.key.fallback).insert(RenderLayers::none());
                c.suppresses_fallback=true;
                if let Some(r)=world.resource_mut::<GpuProbe>().request.as_mut(){r.enabled=true;}
                info!("SNOW_HEIGHTFIELD_PILOT active chunk={:?} source={} token={}",c.key.id,c.key.source,c.token);
            }
            return;
        }
        // Never drop a running physical job and start another on each edit.
        if let Some((inflight,task))=state.worker.as_mut(){
            if let Some(result)=check_ready(task){let finished=*inflight;state.worker=None;
                if key==Some(finished){match result{
                    Ok((page,origin))=>{let candidate=stage(world,&mut state,finished,page,origin);state.candidate=candidate;if state.candidate.is_none(){info!("SNOW_HEIGHTFIELD_PILOT rejected chunk={:?} source={} reason=stage-seam-or-asset",finished.id,finished.source);state.rejected=Some(finished);}},
                    Err(e)=>{info!("SNOW_HEIGHTFIELD_PILOT rejected chunk={:?} source={} reason={e}",finished.id,finished.source);state.rejected=Some(finished);},
                }}
            }
            return;
        }
        let Some(key)=key.filter(|k|state.rejected!=Some(*k))else{return;};
        if state.maps.as_ref().is_none_or(|maps|maps.iter().any(|h|world.resource::<Assets<Image>>().get(h).is_none())){return;}
        if camera(world).is_none(){return;}
        let terrain=Arc::clone(&world.resource::<WorldView>().terrain);
        let grid=world.resource::<GlobalStreamRender>().state().grid();
        let frost=world.resource::<NativeSessionPlay>().bridge.surface().expect("current pilot key requires live Frost");
        let bounded=SnowHeightfieldRect::for_chunk(key.request.spec,frost.face_resolution()).ok().is_some_and(|rect|{
            let [w,h]=rect.texture_dimensions();rect.byte_len().ok().is_some_and(|bytes|valid_dims(w,h,bytes))
        });
        if !bounded{state.rejected=Some(key);info!("SNOW_HEIGHTFIELD_PILOT rejected chunk={:?} source={} reason=page-budget",key.id,key.source);return;}
        let frost:FrostSurface=frost.clone();
        let task=AsyncComputeTaskPool::get().spawn(async move{
            let geometry=build_chunk_mesh(&terrain,grid,key.request.spec).map_err(str::to_owned)?;
            let origin=geometry.chunk_origin_body;
            SnowHeightfieldPage::build_full_chunk(&geometry,&frost,key.source).map(|page|(page,origin))
        });
        info!("SNOW_HEIGHTFIELD_PILOT submitted chunk={:?} source={}",key.id,key.source);
        state.worker=Some((key,task));
    });
}
fn observe_gpu(
    probe: Option<Res<GpuProbe>>,
    meshes: Option<Res<RenderAssets<RenderMesh>>>,
    images: Option<Res<RenderAssets<GpuImage>>>,
    materials: Option<Res<ErasedRenderAssets<PreparedMaterial>>>,
    instances: Option<Res<RenderMaterialInstances>>,
    specialized: Option<Res<SpecializedMaterialPipelineCache>>,
    cache: Option<Res<PipelineCache>>,
    views: Query<(&ExtractedView, &RenderVisibleEntities)>,
) {
    let Some(probe) = probe else {
        return;
    };
    let Some(r) = &probe.request else {
        return;
    };
    let (
        Some(meshes),
        Some(images),
        Some(materials),
        Some(instances),
        Some(specialized),
        Some(cache),
    ) = (meshes, images, materials, instances, specialized, cache)
    else {
        return;
    };
    let key = RetainedViewEntity::new(MainEntity::from(r.camera), None, 0);
    let actual = MainEntity::from(r.candidate);
    let visible = views.iter().any(|(view, visible)| {
        view.retained_view_entity == key
            && visible.classes.values().any(|class| {
                class
                    .entities_cpu_culling
                    .iter()
                    .any(|(_, main)| *main == actual)
                    || class.entities_gpu_culling.contains_key(&actual)
            })
    });
    let prepared = meshes.get(r.mesh).is_some()
        && r.images.iter().all(|id| images.get(*id).is_some())
        && materials.get(r.staged).is_some()
        && materials.get(r.active).is_some();
    let actual_binding = instances
        .instances
        .get(&actual)
        .is_some_and(|m| m.asset_id == r.staged || m.asset_id == r.active);
    let pipeline = specialized
        .get(&key)
        .and_then(|s| s.get(&actual))
        .and_then(|id| cache.get_render_pipeline(*id))
        .is_some();
    // Initial ack needs real camera culling/pipeline evidence. Once active,
    // looking away cannot revoke a render-visible state merely for culling.
    let ready = prepared
        && (if visible {
            actual_binding && pipeline
        } else {
            r.enabled && probe.ack.load(Ordering::Acquire) == r.token
        });
    if ready {
        probe.ack.store(r.token, Ordering::Release);
    } else {
        let _ = probe
            .ack
            .compare_exchange(r.token, 0, Ordering::AcqRel, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pilot_requires_full_canonical_gutter_and_core_boundary() {
        let mut bytes = vec![255; 8 * 8];
        bytes[3 * 8 + 3] = 0;
        assert!(full_edge_ring(&bytes, 8, 8));
        bytes[3 * 8 + 1] = 254;
        assert!(!full_edge_ring(&bytes, 8, 8));
        assert!(!full_edge_ring(&bytes, 9, 8));
    }
    #[test]
    fn pilot_caps_full_exact_allocation() {
        assert!(valid_dims(4684, 4684, 4684 * 4684));
        assert!(!valid_dims(8192, 8192, 8192 * 8192));
        assert!(!valid_dims(32, 32, 1023));
        assert!(!valid_dims(9000, 3, 27000));
    }
}
