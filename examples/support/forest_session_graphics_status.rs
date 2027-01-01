//! E256 read-only actual graphics status for the existing native fieldbook.
//! No renderer, preference or effect is installed by this module.
use super::*;
use bevy::{anti_alias::taa::TemporalAntiAliasing,camera::Hdr,
    core_pipeline::prepass::{DepthPrepass,NormalPrepass,MotionVectorPrepass},
    pbr::ScreenSpaceAmbientOcclusion,post_process::bloom::Bloom,
    render::{renderer::{RenderDevice,RenderAdapter},view::Msaa}};
use cozy_menu::{ForestBookGraphicsStatus,ForestBookSettings,ForestGraphicsEffect as Effect,ForestGraphicsLevel};
use global_lighting::CozySsaoCandidate;

#[derive(Resource,Default)]
pub(super) struct GraphicsReadCache {
    device_ticks:Option<(u32,u32)>,
    ssao_device:Option<CozySsaoCandidate>,
}
impl GraphicsReadCache {
    fn recheck(&mut self,world:&World) {
        let(Some(device),Some(adapter))=(world.get_resource_ref::<RenderDevice>(),world.get_resource_ref::<RenderAdapter>())else{
            self.device_ticks=None;self.ssao_device=None;return;
        };
        let ticks=(device.last_changed().get(),adapter.last_changed().get());
        if self.device_ticks==Some(ticks){return;}
        self.device_ticks=Some(ticks);
        self.ssao_device=CozySsaoCandidate::for_device(&device,&adapter).ok();
    }
}
fn requested(name:&str)->bool {
    // This is a startup request, never evidence of installation or support.
    std::env::var_os(name).is_some_and(|v|v=="1")
}
fn read(world:&mut World,cache:&mut GraphicsReadCache)->Option<ForestBookGraphicsStatus>{
    let settings=*world.get_resource::<ForestBookSettings>()?;
    let verified=world.get_resource::<NativeVisualRig>()?.options.use_ssao();
    let mut query=world.query_filtered::<(Entity,&Camera,Has<Camera3d>,Option<&Msaa>,Has<TemporalAntiAliasing>,
        Has<Hdr>,Has<Bloom>,Has<ScreenSpaceAmbientOcclusion>,Has<DepthPrepass>,Has<NormalPrepass>,
        Has<MotionVectorPrepass>,Option<&RenderLayers>),With<GlobalCamera>>();
    let (entity,camera,three_d,msaa,taa,hdr,bloom,ao,depth,normal,motion,layers)=query.single(world).ok()?;
    if !three_d||!camera.is_active{return None;}
    let msaa_samples=msaa?.samples();
    let viewport=camera.physical_viewport_size();
    // Settings masks the world after this Update. A previous frame's layer
    // or effect component must not be reported as current world rendering.
    let scene_visible=world.get_resource::<FieldState>()?.is_hidden()
        &&layers.is_none_or(|l|l.intersects(&RenderLayers::default()));
    let high=settings.graphics==ForestGraphicsLevel::High;
    let actual_ao=scene_visible&&ao&&taa&&depth&&normal&&motion&&hdr&&msaa_samples==1;
    let ssao=if !high{Effect::OffByProfile}
        else if actual_ao{Effect::Installed}
        else if !verified&&!requested("FOREST_SSAO_CANDIDATE"){Effect::NotRequested}
        else{
            cache.recheck(world);
            match (cache.device_ticks,cache.ssao_device,viewport){
                (None,_,_)=>Effect::DevicePending,
                (Some(_),None,_)=>Effect::DeviceUnavailable,
                (_,Some(device),Some(size)) if !device.viewport(size)=>Effect::ViewportUnavailable,
                _ if !scene_visible=>Effect::InGameOnly,
                _=>Effect::AwaitingProof,
            }
        };
    // The true water owner additionally proves the exact camera, material,
    // device, viewport and transmission lease. No parallel reflection probe.
    let reflection=if !high{Effect::OffByProfile}
        else if scene_visible&&global_streaming_render::current_reflection_camera(world)==Some(entity){Effect::Installed}
        else if !requested("FOREST_WATER_REFLECTION_CANDIDATE"){Effect::NotRequested}
        else if !scene_visible{Effect::InGameOnly}
        else{Effect::AwaitingProof};
    Some(ForestBookGraphicsStatus{graphics:settings.graphics,msaa_samples,taa,hdr,bloom,ssao,reflection})
}
pub(super) fn sync_book_status(world:&mut World){
    // The native Settings hub opens a separate Graphics page, and that
    // existing page owns GraphicsStatusText. Settings also remains the
    // historical inline readback route. Read the actual camera on each
    // visible visit, not a stale gameplay snapshot labelled as live.
    let visible=world.get_resource::<FieldState>().is_some_and(|s|
        !s.is_hidden()&&matches!(s.page,Page::Settings|Page::Graphics));
    let current=if visible{
        world.resource_scope(|world,mut cache:Mut<GraphicsReadCache>|read(world,&mut cache))
    }else{None};
    match current{
        Some(value)=>if let Some(mut old)=world.get_resource_mut::<ForestBookGraphicsStatus>(){old.set_if_neq(value);}
            else{world.insert_resource(value);},
        None=>{world.remove_resource::<ForestBookGraphicsStatus>();}
    }
}


#[cfg(test)]
mod graphics_status_regressions {
    use super::*;
    use bevy::pbr::ScreenSpaceAmbientOcclusionQualityLevel;

    fn fixture()->(World,Entity){
        let mut world=World::new();
        world.init_resource::<GraphicsReadCache>();
        world.init_resource::<FieldState>();
        world.insert_resource(ForestBookSettings{
            graphics:ForestGraphicsLevel::Balanced,master_volume_percent:100,visor_frost:None,
        });
        let frame=LocalFrame::from_radial(DVec3::Y*2000.,DVec3::Y).unwrap();
        world.insert_resource(NativeVisualRig{
            rig:CozyRig::development(CozyMood::ClearIceDay,frame),
            options:CozyOptions::default(),applied_frame:frame,applied_weather:false,
        });
        // ECS fixture of actual camera-readback components only. No adapter
        // or GPU is created; this is not native/visual proof.
        let camera=world.spawn((GlobalCamera,Camera3d::default(),Camera{
            is_active:true,..default()
        },Msaa::Sample4,Hdr,Bloom::NATURAL)).id();
        (world,camera)
    }

    #[test]
    fn settings_to_graphics_keeps_current_status_and_invalidates_missing_reads(){
        let (mut world,camera)=fixture();
        world.resource_mut::<FieldState>().present(Page::Settings,"");
        sync_book_status(&mut world);
        let initial=*world.resource::<ForestBookGraphicsStatus>();
        assert_eq!(initial,ForestBookGraphicsStatus{
            graphics:ForestGraphicsLevel::Balanced,msaa_samples:4,taa:false,hdr:true,bloom:true,
            ssao:Effect::OffByProfile,reflection:Effect::OffByProfile,
        });
        world.resource_mut::<FieldState>().present(Page::Graphics,"");
        sync_book_status(&mut world);
        assert_eq!(world.get_resource::<ForestBookGraphicsStatus>(),Some(&initial));

        // Actual applied quality/camera changes must reach the open page;
        // never retain the previous HDR, AA or Bloom flags.
        world.resource_mut::<ForestBookSettings>().graphics=ForestGraphicsLevel::Low;
        world.resource_mut::<NativeVisualRig>().options.quality=CozyQuality::Low;
        world.entity_mut(camera).remove::<(Hdr,Bloom)>().insert(Msaa::Sample2);
        sync_book_status(&mut world);
        let low=*world.resource::<ForestBookGraphicsStatus>();
        assert_eq!(low,ForestBookGraphicsStatus{
            graphics:ForestGraphicsLevel::Low,msaa_samples:2,taa:false,hdr:false,bloom:false,
            ssao:Effect::OffByProfile,reflection:Effect::OffByProfile,
        });

        // Inactive or ambiguous cameras and absent owner/settings are not
        // valid readbacks. Replacing the camera can publish afresh.
        world.get_mut::<Camera>(camera).unwrap().is_active=false;
        sync_book_status(&mut world);
        assert!(!world.contains_resource::<ForestBookGraphicsStatus>());
        assert!(world.despawn(camera));
        let replacement=world.spawn((GlobalCamera,Camera3d::default(),Camera{
            is_active:true,..default()
        },Msaa::Off)).id();
        sync_book_status(&mut world);
        assert_eq!(world.resource::<ForestBookGraphicsStatus>().msaa_samples,1);
        let duplicate=world.spawn((GlobalCamera,Camera3d::default())).id();
        sync_book_status(&mut world);
        assert!(!world.contains_resource::<ForestBookGraphicsStatus>());
        assert!(world.despawn(duplicate));
        sync_book_status(&mut world);
        assert!(world.contains_resource::<ForestBookGraphicsStatus>());
        let settings=world.remove_resource::<ForestBookSettings>().unwrap();
        sync_book_status(&mut world);
        assert!(!world.contains_resource::<ForestBookGraphicsStatus>());
        world.insert_resource(settings);
        sync_book_status(&mut world);
        assert!(world.contains_resource::<ForestBookGraphicsStatus>());

        // The details and gameplay paths do not retain this menu resource.
        world.resource_mut::<FieldState>().present(Page::GraphicsDetails,"");
        sync_book_status(&mut world);
        assert!(!world.contains_resource::<ForestBookGraphicsStatus>());
        world.resource_mut::<FieldState>().present(Page::Graphics,"");
        sync_book_status(&mut world);
        assert!(world.contains_resource::<ForestBookGraphicsStatus>());
        world.resource_mut::<FieldState>().hide_for_gameplay();
        sync_book_status(&mut world);
        assert!(!world.contains_resource::<ForestBookGraphicsStatus>());
        assert!(world.get::<Camera>(replacement).unwrap().is_active);
    }

    #[test]
    fn graphics_menu_never_claims_world_ssao_or_reflection_from_camera_components(){
        let (mut world,camera)=fixture();
        world.resource_mut::<ForestBookSettings>().graphics=ForestGraphicsLevel::High;
        world.resource_mut::<NativeVisualRig>().options=CozyOptions{
            quality:CozyQuality::High,ssao:true,ssao_verified:true,..CozyOptions::default()
        };
        world.entity_mut(camera).insert((Msaa::Off,TemporalAntiAliasing::default(),
            ScreenSpaceAmbientOcclusion{
                quality_level:ScreenSpaceAmbientOcclusionQualityLevel::Medium,
                radius:0.42,constant_object_thickness:0.16,
            },DepthPrepass,NormalPrepass,MotionVectorPrepass,RenderLayers::default()));
        world.resource_mut::<FieldState>().present(Page::Graphics,"");
        // Even before the menu's later camera-layer mask is applied, the
        // fully attached component tuple must not count as a visible scene.
        for layers in [RenderLayers::default(),RenderLayers::none()]{
            world.entity_mut(camera).insert(layers);
            sync_book_status(&mut world);
            let actual=*world.resource::<ForestBookGraphicsStatus>();
            assert!(actual.taa&&actual.hdr&&actual.bloom);
            assert_eq!(actual.msaa_samples,1);
            // No actual RenderDevice/Adapter exists in this ECS fixture.
            assert_eq!(actual.ssao,Effect::DevicePending);
            assert_ne!(actual.reflection,Effect::Installed);
        }
        // Removing the actual camera owner must also remove the readback;
        // there is no gameplay snapshot to silently substitute.
        world.entity_mut(camera).remove::<GlobalCamera>();
        sync_book_status(&mut world);
        assert!(!world.contains_resource::<ForestBookGraphicsStatus>());
    }
}
