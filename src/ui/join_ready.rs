//! Local presentation handoff after an authoritative volume guest snapshot.
//! The network's staging/Ready acknowledgement remains unchanged. This short
//! cover prevents looking/moving through a landscape whose GPU assets and
//! material pipeline are not yet prepared; it is not a second simulation gate
//! or proof of final pixels. A bounded local deadline always releases it.
use crate::{
    input::InputMode,
    net::sync::NetStatus,
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        volume_view::{VolumeFieldVisible, VolumeMaterial},
    },
    session::{GameState, Role, SnapshotEpoch},
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{
    asset::{AssetId, UntypedAssetId},
    pbr::{PreparedMaterial, RenderMaterialInstances, SpecializedMaterialPipelineCache},
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        erased_render_asset::ErasedRenderAssets,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        mesh::RenderMesh,
        render_asset::RenderAssets,
        render_resource::PipelineCache,
        sync_world::MainEntity,
        view::{ExtractedView, RenderVisibleEntities, RetainedViewEntity},
    },
    transform::TransformSystems,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

// A real GPU preparation check can never supersede transport progress. A sky
// view, minimized window or failed shader may have no relevant queue entry.
const LOCAL_COVER_LIMIT_S: f64 = 5.0;
const READY_RENDER_FRAMES: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    camera: Entity,
    ground: Entity,
    mesh: AssetId<Mesh>,
    material: UntypedAssetId,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Request {
    token: u64,
    target: Target,
}
#[derive(Resource, Clone, Default, ExtractResource)]
#[extract_app(RenderApp)]
struct RenderProbe {
    request: Option<Request>,
    // Shared only between main world and its RenderApp. Unique request tokens
    // prevent an old epoch's late render result releasing a replacement cover.
    acknowledgement: Arc<AtomicU64>,
}
#[derive(Default)]
struct ConsecutiveReady {
    token: u64,
    frames: u8,
}
impl ConsecutiveReady {
    fn observe(&mut self, token: u64, ready: bool) -> bool {
        if token == 0 || self.token != token {
            self.token = token;
            self.frames = 0;
        }
        if !ready || token == 0 {
            self.frames = 0;
            return false;
        }
        self.frames = self.frames.saturating_add(1);
        self.frames >= READY_RENDER_FRAMES
    }
}
#[derive(Resource, Default)]
struct GuestPresentation {
    epoch: Option<u64>,
    began: Option<Instant>,
    next_token: u64,
    overlay: Option<Entity>,
}
pub struct GuestPresentationPlugin;
impl Plugin for GuestPresentationPlugin {
    fn build(&self, app: &mut App) {
        // Headless authoritative tests, and applications with no render app,
        // must not acquire local presentation controls or a UI dependency.
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        app.init_resource::<RenderProbe>()
            .init_resource::<GuestPresentation>()
            .add_plugins(ExtractResourcePlugin::<RenderProbe>::default())
            .add_systems(
                OnEnter(GameState::Playing),
                presentation.after(super::session::SessionEnterSet),
            )
            .add_systems(PostUpdate, presentation.after(TransformSystems::Propagate));
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(
                Render,
                acknowledge_render
                    .after(RenderSystems::Render)
                    .before(RenderSystems::Cleanup),
            );
        }
    }
}

/// The renderer's actual prepared mesh, material and specialization for the
/// *same published field in the same main view*. A render-culling entry and
/// prepared pipeline alone do not guarantee visible pixels; that distinction
/// remains in the independent native acceptance fixture.
fn acknowledge_render(
    probe: Option<Res<RenderProbe>>,
    meshes: Option<Res<RenderAssets<RenderMesh>>>,
    materials: Option<Res<ErasedRenderAssets<PreparedMaterial>>>,
    instances: Option<Res<RenderMaterialInstances>>,
    specialized: Option<Res<SpecializedMaterialPipelineCache>>,
    cache: Option<Res<PipelineCache>>,
    views: Query<(&ExtractedView, &RenderVisibleEntities)>,
    mut consecutive: Local<ConsecutiveReady>,
) {
    let Some(probe) = probe else {
        return;
    };
    let Some(req) = probe.request else {
        consecutive.observe(0, false);
        return;
    };
    let t = req.target;
    let key = RetainedViewEntity::new(MainEntity::from(t.camera), None, 0);
    let field = MainEntity::from(t.ground);
    let mesh_ready = meshes.as_ref().is_some_and(|m| m.get(t.mesh).is_some());
    let material_ready = instances
        .as_ref()
        .and_then(|r| r.instances.get(&field))
        .is_some_and(|i| i.asset_id == t.material)
        && materials
            .as_ref()
            .is_some_and(|m| m.get(t.material).is_some());
    let pipeline_ready = specialized
        .as_ref()
        .and_then(|s| s.get(&key))
        .and_then(|s| s.get(&field))
        .is_some_and(|id| {
            cache
                .as_ref()
                .is_some_and(|c| c.get_render_pipeline(*id).is_some())
        });
    let actual_view = views.iter().any(|(v, visible)| {
        v.retained_view_entity == key
            && visible.classes.values().any(|class| {
                class
                    .entities_cpu_culling
                    .iter()
                    .any(|(_, main)| *main == field)
                    || class.entities_gpu_culling.contains_key(&field)
            })
    });
    if consecutive.observe(
        req.token,
        mesh_ready && material_ready && pipeline_ready && actual_view,
    ) {
        probe.acknowledgement.store(req.token, Ordering::Release);
    }
}
/// Only these actual loading-cover labels follow the local preferences.
/// No preparation token, game tick, network role or cover lifetime changes.
#[derive(Component,Clone,Copy,Debug)]
enum JoinCaption { Banner, Preparing, Back }
impl JoinCaption {
    fn text(self,lang:crate::preferences::LocalLanguage)->&'static str{
        match self {
            Self::Banner=>lang.text("KOOP  /  EISPLANET","CO-OP  /  EISPLANET"),
            Self::Preparing=>lang.text("Umgebung wird dargestellt","Preparing the world"),
            Self::Back=>lang.text("Esc: Menü","Esc: Menu"),
        }
    }
}
fn refresh_captions(world:&mut World){
    let lang=super::locale::active(world.get_resource::<crate::preferences::Preferences>());
    let mut q=world.query::<(&JoinCaption,&mut Text)>();
    for (key,mut text) in q.iter_mut(world){let translated=key.text(lang);if text.0!=translated{text.0=translated.into();}}
}
fn spawn_overlay(world: &mut World) -> Entity {
    let lang = super::locale::active(world.get_resource::<crate::preferences::Preferences>());
    world
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(0),
                bottom: px(0),
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_direction: FlexDirection::Column,
                row_gap: px(13),
                ..default()
            },
            BackgroundColor(Color::srgb(0.021, 0.041, 0.066)),
            GlobalZIndex(2200),
            Pickable::IGNORE,
            DespawnOnExit(GameState::Playing),
        ))
        .with_children(|panel| {
            panel.spawn((
                JoinCaption::Banner,
                Text::new(JoinCaption::Banner.text(lang)),
                TextFont::from_font_size(15.0),
                TextColor(Color::srgb(0.37, 0.80, 0.87)),
            ));
            panel.spawn((
                JoinCaption::Preparing,
                Text::new(JoinCaption::Preparing.text(lang)),
                TextFont::from_font_size(30.0),
                TextColor(Color::srgb(0.92, 0.96, 1.0)),
                TextLayout::justify(Justify::Center),
            ));
            panel.spawn((
                JoinCaption::Back,
                Text::new(JoinCaption::Back.text(lang)),
                TextFont::from_font_size(16.0),
                TextColor(Color::srgb(0.65, 0.76, 0.84)),
            ));
        })
        .id()
}
fn end_cover(world: &mut World, p: &mut GuestPresentation, restore: Option<InputMode>) {
    if let Some(e) = p.overlay.take() {
        let _ = world.despawn(e);
    }
    p.began = None;
    world.resource_mut::<RenderProbe>().request = None;
    // Do not override a conscious menu/shop/map transition or loss handler.
    if *world.resource::<InputMode>() == InputMode::Loading {
        if let Some(mode) = restore {
            *world.resource_mut::<InputMode>() = mode;
        }
    }
}
fn ground_target(world: &mut World) -> Option<Target> {
    let origin = world.resource::<WorldOrigin>().0;
    let (camera, eye) = {
        let mut q = world
            .query_filtered::<(Entity, &Camera, &Transform, &GlobalTransform), With<MainCamera>>();
        let (e, cam, local, gt) = q.single(world).ok()?;
        let eye = origin + gt.translation().as_dvec3();
        if !cam.is_active
            || !eye.is_finite()
            || gt.translation().distance(local.translation) > 0.5
            || eye.length_squared() < 1.
        {
            return None;
        }
        (e, eye.normalize())
    };
    let hex = world.resource::<PlanetGrid>().hex_at(eye);
    let mut q = world.query::<(
        Entity,
        &VolumeFieldVisible,
        &Mesh3d,
        &MeshMaterial3d<VolumeMaterial>,
        &Visibility,
        Option<&InheritedVisibility>,
    )>();
    let mut matches = q.iter(world).filter(|(_, f, _, _, visibility, inherited)| {
        f.hex == hex && **visibility != Visibility::Hidden && inherited.is_some_and(|v| v.get())
    });
    let (ground, _, mesh, material, _, _) = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    Some(Target {
        camera,
        ground,
        mesh: mesh.0.id(),
        material: material.0.id().untyped(),
    })
}
fn presentation(world: &mut World) {
    world.resource_scope(|world,mut p:Mut<GuestPresentation>|{
        let playing=*world.resource::<State<GameState>>().get()==GameState::Playing;
        let guest=*world.resource::<Role>()==Role::Guest;
        let volume=world.get_resource::<IceWorld>().and_then(IceWorld::volume).is_some();
        let status=world.resource::<NetStatus>();
        let connected=*status==NetStatus::Connected;
        let lost=matches!(*status,NetStatus::Lost(_)|NetStatus::Offline);
        let mode=*world.resource::<InputMode>();
        if !playing || !guest || !volume || lost {
            if p.began.is_some(){end_cover(world,&mut p,Some(if lost&&playing&&guest{InputMode::Menu}else{InputMode::Play}));}
            if !playing || !guest || !volume {p.epoch=None;}
            return;
        }
        let epoch=world.resource::<SnapshotEpoch>().0;
        if p.epoch!=Some(epoch){
            // A successful network snapshot install changed this local epoch.
            // The user may already be in an intentional modal/menu/map/shop.
            p.epoch=Some(epoch);
            if !matches!(mode,InputMode::Play|InputMode::Loading){
                if p.began.is_some(){end_cover(world,&mut p,None);}
                return;
            }
            if p.began.is_some(){end_cover(world,&mut p,Some(InputMode::Play));}
            *world.resource_mut::<InputMode>()=InputMode::Loading;
            world.resource_mut::<RenderProbe>().request=None;
            p.overlay=Some(spawn_overlay(world));p.began=Some(Instant::now());
            info!("Koop-Darstellung: lokale Umgebung vorbereitet, epoch={epoch}, Netzstatus unveraendert");
        }
        let Some(began)=p.began else{return;};
        if *world.resource::<InputMode>()!=InputMode::Loading {end_cover(world,&mut p,None);return;}
        refresh_captions(world);
        if world.resource::<ButtonInput<KeyCode>>().just_pressed(KeyCode::Escape){end_cover(world,&mut p,Some(InputMode::Menu));return;}
        if began.elapsed().as_secs_f64()>=LOCAL_COVER_LIMIT_S {
            warn!("Koop-Darstellung: lokales Zeitlimit {:.1}s; Freigabe ohne Renderer-Nachweis, Netzstatus unveraendert",LOCAL_COVER_LIMIT_S);
            end_cover(world,&mut p,Some(InputMode::Play));return;
        }
        let target=ground_target(world);
        let old=world.resource::<RenderProbe>().request;
        if old.map(|r|r.target)!=target {
            p.next_token=p.next_token.wrapping_add(1).max(1);
            let request=target.map(|target|Request{token:p.next_token,target});
            world.resource_mut::<RenderProbe>().request=request;
        }
        let probe=world.resource::<RenderProbe>();
        if connected && probe.request.is_some_and(|r|probe.acknowledgement.load(Ordering::Acquire)==r.token){
            info!("Koop-Darstellung: aktuelles Feld im Hauptblick GPU-Mesh/Material/Pipeline bereit nach {:.3}s",began.elapsed().as_secs_f64());
            end_cover(world,&mut p,Some(InputMode::Play));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uploaded_scene_ack_needs_same_token_two_consecutive_frames() {
        let mut state = ConsecutiveReady::default();
        assert!(!state.observe(0, true));
        assert!(!state.observe(1, true));
        assert!(!state.observe(1, false));
        assert!(!state.observe(1, true));
        assert!(state.observe(1, true));
        assert!(!state.observe(2, true));
        assert!(state.observe(2, true));
        assert!(!state.observe(3, false));
        assert!(!state.observe(3, true));
        assert!(state.observe(3, true));
    }
    #[test]
    fn e120_real_loading_cover_relocalizes_without_restarting() {
        use crate::preferences::{Preferences,LocalLanguage};
        let mut world=World::new();world.insert_resource(Preferences::default());
        let overlay=spawn_overlay(&mut world);
        let mut q=world.query::<(Entity,&JoinCaption,&Text)>();
        let mut before=q.iter(&world).map(|(e,_,text)|(e,text.0.clone())).collect::<Vec<_>>();
        before.sort_by_key(|(e,_)|*e);
        assert_eq!(before.len(),3);
        assert!(before.iter().any(|(_,t)|t=="Umgebung wird dargestellt"));
        world.resource_mut::<Preferences>().language=LocalLanguage::En;
        refresh_captions(&mut world);
        assert!(world.get_entity(overlay).is_ok());
        let mut after=q.iter(&world).map(|(e,_,text)|(e,text.0.clone())).collect::<Vec<_>>();after.sort_by_key(|(e,_)|*e);
        assert_eq!(before.iter().map(|(e,_)|e).collect::<Vec<_>>(),after.iter().map(|(e,_)|e).collect::<Vec<_>>());
        assert!(after.iter().any(|(_,t)|t=="Preparing the world"));
    }

    #[test]
    fn local_loading_end_does_not_override_conscious_modes() {
        let mut world = World::new();
        world.init_resource::<RenderProbe>();
        let mut p = GuestPresentation::default();
        for mode in [InputMode::Menu, InputMode::Shop, InputMode::Map] {
            world.insert_resource(mode);
            end_cover(&mut world, &mut p, Some(InputMode::Play));
            assert_eq!(*world.resource::<InputMode>(), mode);
        }
        world.insert_resource(InputMode::Loading);
        end_cover(&mut world, &mut p, Some(InputMode::Play));
        assert_eq!(*world.resource::<InputMode>(), InputMode::Play);
        world.insert_resource(InputMode::Loading);
        end_cover(&mut world, &mut p, Some(InputMode::Menu));
        assert_eq!(*world.resource::<InputMode>(), InputMode::Menu);
    }
}
