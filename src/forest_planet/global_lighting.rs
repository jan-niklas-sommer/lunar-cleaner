//! E252 presentation adapter: mutate the one existing camera/key/ambient rig.
//! No second camera, sky, world clock, weather authority or per-frame probes.
use crate::preview_streaming_mesh::LocalFrame;
use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    camera::Hdr,
    core_pipeline::{tonemapping::Tonemapping, prepass::{DepthPrepass,NormalPrepass,MotionVectorPrepass}},
    light::{CascadeShadowConfig, CascadeShadowConfigBuilder},
    math::DVec3,
    pbr::{DistanceFog, FogFalloff, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel},
    post_process::bloom::Bloom,
    prelude::*,
    render::{camera::{MipBias, TemporalJitter}, view::Msaa,
        renderer::{RenderAdapter,RenderDevice}, render_resource::{DownlevelFlags,TextureFormat,
            TextureFormatFeatureFlags,TextureUsages,WgpuFeatures}},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CozyQuality {
    Low,
    #[default]
    Balanced,
    High,
}
#[derive(Clone, Copy, Debug)]
pub struct CozyOptions {
    pub quality: CozyQuality,
    pub shadows: bool,
    pub distance_fog: bool,
    pub bloom: bool,
    pub ssao: bool,
    /// Explicit capability/readiness witness from the actual renderer owner.
    /// No high effect before device support and floating-origin TAA are checked.
    pub ssao_verified: bool,
}
impl Default for CozyOptions {
    fn default() -> Self {
        Self {
            quality: CozyQuality::Balanced,
            shadows: true,
            distance_fog: true,
            bloom: true,
            ssao: false,
            ssao_verified: false,
        }
    }
}
impl CozyOptions {
    pub fn use_ssao(self) -> bool {
        self.quality == CozyQuality::High && self.ssao && self.ssao_verified
    }
    fn cascade_config(self) -> CascadeShadowConfig {
        let (num_cascades, first_cascade_far_bound, maximum_distance) = match self.quality {
            CozyQuality::Low => (2, 12., 80.),
            CozyQuality::Balanced => (3, 10., 110.),
            CozyQuality::High => (3, 10., 140.),
        };
        CascadeShadowConfigBuilder {
            num_cascades,
            minimum_distance: 0.1,
            first_cascade_far_bound,
            maximum_distance,
            overlap_proportion: 0.25,
        }.build()
    }
}

/// Static development references from E235's approved four sky moods.
/// These are not a world calendar and do not automatically advance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CozyMood { ClearIceDay, ApricotEvening, SnowFront, PolarNight }

/// Resolved visual light values, not a time/weather simulation. A future
/// production caller supplies the existing E169/E235 body/sky result in these
/// fields, and can disable distance fog when E176 owns the volumetric view.
#[derive(Clone, Copy, Debug)]
pub struct CozyRig {
    pub key_direction_body: DVec3,
    pub key_color: Color,
    pub key_lux: f32,
    pub fill_color: Color,
    pub fill_brightness: f32,
    pub horizon_color: Color,
    pub fog_near_m: f32,
    pub fog_far_m: f32,
}
impl CozyRig {
    /// At setup, convert the approved mood's direction from the initial
    /// tangent frame to one fixed body vector. Subsequent camera rebases must
    /// reuse this rig, never recreate the fixture at the observer's new frame.
    pub fn development(mood: CozyMood, frame: LocalFrame) -> Self {
        // E235 painted rig palette and solar angles. The Waldplanet fill is
        // intentionally more restrained than the separate sky photo rig.
        let (elev, azimuth, lux, fill, key, ambient, horizon, near, far) = match mood {
            CozyMood::ClearIceDay => (47f64, -38f64, 10500., 1050.,
                [255,232,191], [196,222,239], [156,199,223], 95., 300.),
            CozyMood::ApricotEvening => (6., -17., 7500., 650.,
                [255,173,116], [207,183,211], [218,169,157], 72., 240.),
            CozyMood::SnowFront => (22., -28., 1700., 950.,
                [223,234,244], [190,215,233], [190,211,226], 18., 88.),
            // Low blue moon-like key is a static artistic night fixture,
            // not a claim that the below-horizon E235 sun illuminates terrain.
            CozyMood::PolarNight => (24., -22., 750., 240.,
                [139,179,217], [145,181,208], [37,65,112], 40., 165.),
        };
        let (s, c) = elev.to_radians().sin_cos();
        let (az_s, az_c) = azimuth.to_radians().sin_cos();
        let local = DVec3::new(c*az_s,s,-c*az_c);
        let direction = (frame.local_to_body(local)-frame.origin_body()).normalize();
        Self {
            key_direction_body: direction,
            key_color: Color::srgb_u8(key[0],key[1],key[2]),
            key_lux: lux,
            fill_color: Color::srgb_u8(ambient[0],ambient[1],ambient[2]),
            fill_brightness: fill,
            horizon_color: Color::srgb_u8(horizon[0],horizon[1],horizon[2]),
            fog_near_m: near,
            fog_far_m: far,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        let len = self.key_direction_body.length_squared();
        if !len.is_finite() || !(0.999..=1.001).contains(&len)
            || !self.key_lux.is_finite() || !(0. ..=150_000.).contains(&self.key_lux)
            || !self.fill_brightness.is_finite() || !(0. ..=20_000.).contains(&self.fill_brightness)
            || !self.fog_near_m.is_finite() || !self.fog_far_m.is_finite()
            || self.fog_near_m < 0. || self.fog_far_m <= self.fog_near_m
        {
            return Err("invalid Cozy resolved light values");
        }
        for color in [self.key_color,self.fill_color,self.horizon_color] {
            let rgba = color.to_linear();
            if ![rgba.red,rgba.green,rgba.blue,rgba.alpha].into_iter().all(f32::is_finite) {
                return Err("nonfinite Cozy light color");
            }
        }
        Ok(())
    }
    pub fn ambient(&self) -> GlobalAmbientLight {
        GlobalAmbientLight { color: self.fill_color, brightness: self.fill_brightness, ..default() }
    }
    pub fn clear_color(&self) -> ClearColor { ClearColor(self.horizon_color) }
    pub fn fog(&self) -> DistanceFog {
        DistanceFog {
            color: self.horizon_color,
            falloff: FogFalloff::Linear { start: self.fog_near_m,end: self.fog_far_m },
            ..default()
        }
    }
    fn key_pose(&self, frame: LocalFrame) -> Result<(Transform,f32), &'static str> {
        self.validate()?;
        let dir = frame.vector_to_local(self.key_direction_body).as_vec3()
            .try_normalize().ok_or("invalid rebased Cozy key")?;
        // Never install a singular look-at basis at high polar elevations.
        let up = if dir.dot(Vec3::Y).abs()>0.99 { Vec3::Z } else { Vec3::Y };
        let horizon = ((dir.y+0.02)/0.10).clamp(0.,1.);
        let lux = self.key_lux*horizon*horizon*(3.-2.*horizon);
        Ok((Transform::from_translation(dir*10.).looking_to(-dir,up),lux))
    }
    /// Use in place of the already existing directional-light spawn.
    pub fn sun_bundle(&self, frame: LocalFrame, options: CozyOptions)
        -> Result<(DirectionalLight,CascadeShadowConfig,Transform), &'static str>
    {
        let (transform,lux) = self.key_pose(frame)?;
        Ok((DirectionalLight {
            color: self.key_color, illuminance: lux,
            shadow_maps_enabled: options.shadows, ..default()
        },options.cascade_config(),transform))
    }
    /// On authoritative light or frame change, update that same existing key.
    /// Retains shadow ownership/config, layers and camera.
    pub fn apply(
        &self,
        frame: LocalFrame,
        key: &mut DirectionalLight,
        transform: &mut Transform,
        ambient: &mut GlobalAmbientLight,
        clear: &mut ClearColor,
    ) -> Result<(), &'static str> {
        let (pose,lux) = self.key_pose(frame)?;
        *transform = pose;
        key.color = self.key_color;
        key.illuminance = lux;
        ambient.color = self.fill_color;
        ambient.brightness = self.fill_brightness;
        clear.0 = self.horizon_color;
        Ok(())
    }

    /// ECS-aware equivalent of `apply`. Preserve the exact old resolved
    /// values and shadow configuration, but do not dereference tracked
    /// components mutably unless their actual values differ. Native weather
    /// may publish the same fixed-tick light across multiple render frames.
    pub(crate) fn apply_tracked(
        &self,frame:LocalFrame,key:&mut Mut<'_,DirectionalLight>,transform:&mut Mut<'_,Transform>,
        ambient:&mut ResMut<'_,GlobalAmbientLight>,clear:&mut ResMut<'_,ClearColor>,
    )->Result<(),&'static str>{
        let(pose,lux)=self.key_pose(frame)?;
        transform.set_if_neq(pose);
        if key.color!=self.key_color{key.color=self.key_color;}
        if key.illuminance!=lux{key.illuminance=lux;}
        if ambient.color!=self.fill_color{ambient.color=self.fill_color;}
        if ambient.brightness!=self.fill_brightness{ambient.brightness=self.fill_brightness;}
        if clear.0!=self.horizon_color{clear.0=self.horizon_color;}
        Ok(())
    }

    /// E252 owns a linear fog including the default directional fields.
    /// Bevy's DistanceFog/FogFalloff do not implement PartialEq. Compare all
    /// fields of the actual desired linear fog (and variant) before writing;
    /// an externally changed value still gets the same old replacement.
    pub(crate) fn sync_fog(&self,fog:&mut Mut<'_,DistanceFog>){
        let desired=self.fog();
        let same_falloff=matches!((&fog.falloff,&desired.falloff),
            (FogFalloff::Linear{start:a,end:b},FogFalloff::Linear{start:c,end:d}) if a==c&&b==d);
        if fog.color!=desired.color||fog.directional_light_color!=desired.directional_light_color
            ||fog.directional_light_exponent!=desired.directional_light_exponent||!same_falloff{
            **fog=desired;
        }
    }
}

/// Explicit native experiment only. A real device/format check is not a
/// native visual/performance test or a value for `CozyOptions::ssao_verified`.
#[derive(Clone,Copy,Debug)]
pub(crate) struct CozySsaoCandidate {
    depth:TextureFormat,
    max_view:u32,
}
impl CozySsaoCandidate {
    pub(crate) fn for_device(device:&RenderDevice,adapter:&RenderAdapter)->Result<Self,&'static str>{
        if cfg!(target_arch="wasm32") {return Err("native SSAO candidate only");}
        let limits=device.limits();
        // Exact pinned Bevy SSAO plugin finish gate (five storage mips).
        if limits.max_storage_textures_per_shader_stage<5
            ||!adapter.get_downlevel_capabilities().flags.contains(DownlevelFlags::COMPUTE_SHADERS){
            return Err("actual renderer lacks SSAO compute/storage limits");
        }
        let features=device.features();
        // Match Bevy's actual R16Float selection; check device-enabled format
        // usages too (adapter-specific storage is not automatically enabled).
        let depth=if adapter.get_texture_format_features(TextureFormat::R16Float).allowed_usages.contains(TextureUsages::STORAGE_BINDING){
            TextureFormat::R16Float
        }else{TextureFormat::R32Float};
        let usable=|format:TextureFormat|if features.contains(WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES){
            adapter.get_texture_format_features(format)
        }else{format.guaranteed_format_features(features)};
        let required=TextureUsages::STORAGE_BINDING|TextureUsages::TEXTURE_BINDING;
        let d=usable(depth);let mask=usable(TextureFormat::R32Uint);
        if !d.allowed_usages.contains(required)||!d.flags.contains(TextureFormatFeatureFlags::STORAGE_WRITE_ONLY|TextureFormatFeatureFlags::FILTERABLE)
            ||(depth==TextureFormat::R32Float&&!features.contains(WgpuFeatures::FLOAT32_FILTERABLE))
            ||!mask.allowed_usages.contains(required)||!mask.flags.contains(TextureFormatFeatureFlags::STORAGE_WRITE_ONLY)
            ||!usable(TextureFormat::R16Uint).allowed_usages.contains(TextureUsages::TEXTURE_BINDING){
            return Err("actual renderer lacks SSAO selected writable/filterable formats");
        }
        Ok(Self{depth,max_view:limits.max_texture_dimension_2d})
    }
    pub(crate) fn viewport(self,pixels:UVec2)->bool{
        // Bevy creates five depth mip levels. A minimized/tiny or overlimit
        // actual viewport is not a candidate render target.
        pixels.min_element()>=16&&pixels.max_element()<=self.max_view
    }
    pub(crate) fn depth_format(self)->TextureFormat{self.depth}
}

// Bevy's TAA required components outlive ordinary TAA removal. Keep the
// pre-existing values on this exact camera, and remove only the auxiliary
// components that this adapter introduced. The actual component check runs
// when the queued commands apply, not when a deferred camera is spawned.
#[derive(Component, Clone, Copy)]
struct CozyTemporalAuxiliaries {
    previous_jitter: Option<Vec2>,
    previous_mip_bias: Option<f32>,
    candidate_only:bool,
    previous_depth:bool,
    previous_normal:bool,
    previous_motion:bool,
}

/// Configure the *existing* primary perspective 3D camera. Call only when
/// options change, never every frame. DefaultPlugins already contains PBR,
/// post-process, and AA plugins in the pinned Bevy 0.20.1 build.
pub fn configure_camera(
    commands: &mut Commands,
    camera: Entity,
    options: CozyOptions,
    rig: &CozyRig,
) -> Result<(), &'static str> {
    configure_camera_impl(commands,camera,options,rig,options.use_ssao(),false)
}

/// Separate explicit device-gated High experiment, using the same camera
/// configuration as accepted settings. Never changes the verified flag.
/// The caller checks the actual current viewport, owner and temporal cuts.
pub(crate) fn configure_camera_candidate(commands:&mut Commands,camera:Entity,options:CozyOptions,
    rig:&CozyRig,_candidate:CozySsaoCandidate)->Result<(),&'static str>{
    if options.quality!=CozyQuality::High {return Err("SSAO candidate requires High");}
    configure_camera_impl(commands,camera,options,rig,true,true)
}
fn configure_camera_impl(commands:&mut Commands,camera:Entity,options:CozyOptions,
    rig:&CozyRig,ssao:bool,candidate_only:bool)->Result<(),&'static str>{
    rig.validate()?;
    let mut entity = commands.entity(camera);
    entity.insert((Hdr,Tonemapping::AgX));
    if options.distance_fog { entity.insert(rig.fog()); }
    else { entity.remove::<DistanceFog>(); }
    if options.bloom && options.quality != CozyQuality::Low {
        entity.insert(Bloom { intensity: 0.075, ..Bloom::NATURAL });
    } else { entity.remove::<Bloom>(); }
    if ssao {
        // Pinned bevy_pbr SSAO requires Depth/NormalPrepass, which it declares.
        // TAA declares motion vectors/history; it must not run with MSAA.
        entity.queue(move |mut entity: EntityWorldMut| {
            if !entity.contains::<CozyTemporalAuxiliaries>() {
                // The explicit candidate may not borrow an unrelated AA owner.
                if candidate_only&&(entity.contains::<TemporalAntiAliasing>()||entity.contains::<ScreenSpaceAmbientOcclusion>()){return; }
                let previous = CozyTemporalAuxiliaries {
                    previous_jitter: entity.get::<TemporalJitter>().map(|j| j.offset),
                    previous_mip_bias: entity.get::<MipBias>().map(|b| b.0),
                    candidate_only,
                    previous_depth:entity.contains::<DepthPrepass>(),
                    previous_normal:entity.contains::<NormalPrepass>(),
                    previous_motion:entity.contains::<MotionVectorPrepass>(),
                };
                entity.insert(previous);
            }
            entity.insert((
                Msaa::Off,
                TemporalAntiAliasing::default(),
                ScreenSpaceAmbientOcclusion {
                    quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Medium,
                    radius: 0.42,
                    constant_object_thickness: 0.16,
                },
            ));
        });
    } else {
        let msaa = if options.quality == CozyQuality::Low { Msaa::Sample2 } else { Msaa::Sample4 };
        entity.queue(move |mut entity: EntityWorldMut| {
            entity.remove::<(TemporalAntiAliasing,ScreenSpaceAmbientOcclusion)>();
            if let Some(previous) = entity.take::<CozyTemporalAuxiliaries>() {
                if let Some(offset) = previous.previous_jitter {
                    // Do not resurrect a pre-existing component if an external
                    // owner already removed it during the High profile.
                    if let Some(mut jitter) = entity.get_mut::<TemporalJitter>() { jitter.offset = offset; }
                } else {
                    entity.remove::<TemporalJitter>();
                }
                if let Some(bias) = previous.previous_mip_bias {
                    if let Some(mut mip) = entity.get_mut::<MipBias>() { mip.0 = bias; }
                } else {
                    entity.remove::<MipBias>();
                }
                // This explicit native candidate owns the one camera and
                // introduces only missing prepass components. Preserve every
                // component already used by the normal camera owner.
                if previous.candidate_only {
                    if !previous.previous_motion {entity.remove::<MotionVectorPrepass>();}
                    if !previous.previous_normal {entity.remove::<NormalPrepass>();}
                    if !previous.previous_depth {entity.remove::<DepthPrepass>();}
                }
            }
            entity.insert(msaa);
        });
        // Historical verified path still keeps shared prepass components;
        // the explicit native trial removes only its own previously absent ones.
    }
    Ok(())
}
/// For a true discontinuous camera cut/rejoin, not for each ordinary movement.
/// The owner must test floating-origin history before opting into High SSAO.
pub fn reset_temporal_history(taa: &mut TemporalAntiAliasing) { taa.reset = true; }

#[cfg(test)]
mod performance_tests {
    use super::*;
    #[derive(Resource)]
    struct Intent(CozyRig,LocalFrame);
    fn update(intent:Res<Intent>,mut lights:Query<(&mut DirectionalLight,&mut Transform)>,
        mut ambient:ResMut<GlobalAmbientLight>,mut clear:ResMut<ClearColor>,mut fog:Query<&mut DistanceFog>){
        let(mut key,mut transform)=lights.single_mut().unwrap();
        intent.0.apply_tracked(intent.1,&mut key,&mut transform,&mut ambient,&mut clear).unwrap();
        intent.0.sync_fog(&mut fog.single_mut().unwrap());
    }
    fn dirty(world:&World,sun:Entity,camera:Entity)->[bool;5]{
        [world.entity(sun).get_ref::<DirectionalLight>().unwrap().is_changed(),
         world.entity(sun).get_ref::<Transform>().unwrap().is_changed(),
         world.is_resource_changed::<GlobalAmbientLight>(),world.is_resource_changed::<ClearColor>(),
         world.entity(camera).get_ref::<DistanceFog>().unwrap().is_changed()]
    }
    #[test]
    fn tracked_static_rig_leaves_ecs_clean_and_repairs_real_changes(){
        let frame=LocalFrame::from_axes(DVec3::Y*2000.,DVec3::X,DVec3::Y,DVec3::Z).unwrap();
        let rig=CozyRig::development(CozyMood::ClearIceDay,frame);
        let options=CozyOptions::default();
        let mut world=World::new();
        world.insert_resource(Intent(rig,frame));
        world.insert_resource(rig.ambient());world.insert_resource(rig.clear_color());
        let sun=world.spawn(rig.sun_bundle(frame,options).unwrap()).id();
        let cam=world.spawn(rig.fog()).id();
        let mut schedule=Schedule::default();schedule.add_systems(update);
        schedule.run(&mut world);world.clear_trackers();
        for _ in 0..60{schedule.run(&mut world);}
        assert_eq!(dirty(&world,sun,cam),[false;5]);
        let changed=CozyRig::development(CozyMood::ApricotEvening,frame);
        world.resource_mut::<Intent>().0=changed;
        schedule.run(&mut world);
        assert_eq!(dirty(&world,sun,cam),[true;5]);
        let(expected,_,pose)=changed.sun_bundle(frame,options).unwrap();
        let actual=world.get::<DirectionalLight>(sun).unwrap();
        assert_eq!((actual.color,actual.illuminance,actual.shadow_maps_enabled),
            (expected.color,expected.illuminance,expected.shadow_maps_enabled));
        assert_eq!(*world.get::<Transform>(sun).unwrap(),pose);
        assert_eq!(world.get::<DistanceFog>(cam).unwrap().color,changed.horizon_color);
        // A genuine external fog change is repaired, not hidden by a cached rig ID.
        world.get_mut::<DistanceFog>(cam).unwrap().directional_light_exponent=123.;
        world.clear_trackers();schedule.run(&mut world);
        assert_eq!(dirty(&world,sun,cam),[false,false,false,false,true]);
        assert_eq!(world.get::<DistanceFog>(cam).unwrap().directional_light_exponent,changed.fog().directional_light_exponent);
    }
}
