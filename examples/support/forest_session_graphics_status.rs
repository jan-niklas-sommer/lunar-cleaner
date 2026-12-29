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
    let visible=world.get_resource::<FieldState>().is_some_and(|s|!s.is_hidden()&&s.page==Page::Settings);
    let current=if visible{
        world.resource_scope(|world,mut cache:Mut<GraphicsReadCache>|read(world,&mut cache))
    }else{None};
    match current{
        Some(value)=>if let Some(mut old)=world.get_resource_mut::<ForestBookGraphicsStatus>(){old.set_if_neq(value);}
            else{world.insert_resource(value);},
        None=>{world.remove_resource::<ForestBookGraphicsStatus>();}
    }
}
