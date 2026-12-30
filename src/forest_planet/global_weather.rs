//! E264 ForestSurfaceV1 adapter to the exact shared E127 field kernel.
//! Pure read-only terrain/frost/layout query at confirmed host time, then
//! local weather/lighting/visor/audio presentation. No new world clock,
//! accumulating precipitation, changes to frost/area/earnings or new camera.
#[path = "../planet/weather_core.rs"]
mod weather_core;
#[path = "../studio/sky/mod.rs"]
pub mod sky;
#[path = "../studio/weather_fx/mod.rs"]
pub mod weather_fx;
#[path = "../studio/ambience/mod.rs"]
pub mod ambience;

use crate::{
    global_lighting::CozyRig,
    global_save_adapter::{global_save_profile,GlobalSaveProfile},
    layout::{ForestLayout, ForestLayoutSettings},
    preview_streaming_mesh::LocalFrame,
    save::ForestWorldIdentity,
    terrain::{ForestTerrain,SelectedPlanetRecipe},
    thaw::FrostSurface,
};
use bevy::{math::DVec3, prelude::*};
pub use weather_core::{WeatherSample, WeatherSettings};
use weather_core::{WeatherCore, WeatherSite, clamp, smooth, valid_unit};
pub use weather_fx::{ShelterBox, StudioWeatherPlugin, WeatherGeometry, WeatherInput,
                     WeatherPresentation, WeatherQuality};

/// Shared confirmed *fixed* simulation time. The owner must supply the
/// persisted/replicated host tick, not wall time, render frame count or an
/// unconfirmed guest prediction. This adapter does not generate time.
#[derive(Clone, Copy)]
pub struct ConfirmedWeatherTime<'a> {
    pub profile: &'a ForestWorldIdentity,
    pub tick: u64,
    pub tick_hz: f64,
}

pub struct ForestWeatherField {
    profile: ForestWorldIdentity,
    geometry:GlobalSaveProfile,
    terrain_recipe:Option<SelectedPlanetRecipe>,
    layout_settings: ForestLayoutSettings,
    core: WeatherCore,
    tick_hz: f64,
}
#[derive(Clone, Debug)]
pub struct ForestWeatherSample {
    profile: ForestWorldIdentity,
    tick_hz: f64,
    pub observer_body: DVec3,
    pub weather: WeatherSample,
    /// Deterministic short look-ahead of the same field/site, purely advisory.
    pub approaching_whiteout: f32,
}

impl ForestWeatherField {
    pub fn new(
        profile: &ForestWorldIdentity,
        terrain: &ForestTerrain,
        layout: &ForestLayout,
        confirmed_tick_hz: f64,
    ) -> Result<Self, String> {
        profile.validate()?;
        // Do the existing exact world-profile check once, not every frame.
        let generated = global_save_profile(terrain, layout, profile.nominal_frost_thickness_m)?;
        if generated.identity() != profile {
            return Err("E264 foreign Forest weather profile".into());
        }
        // ForestSurfaceV1 has no old strata biome descriptor. Its frozen
        // moisture wavelength is the actual regional climate scale, with the
        // same E127 front defaults and planet-relative bounds. No local TOML.
        let settings = WeatherSettings::for_region(terrain.radius_m(), terrain.settings().moisture_wavelength_m)?;
        let core = WeatherCore::new(terrain.seed(), terrain.radius_m(), settings, confirmed_tick_hz)?;
        Ok(Self { profile: profile.clone(),geometry:generated,terrain_recipe:terrain.selected_planet_recipe(),
                  layout_settings: layout.settings(),core, tick_hz: confirmed_tick_hz })
    }

    pub fn sample_at(
        &self,
        terrain: &ForestTerrain,
        layout: &ForestLayout,
        frost: &FrostSurface,
        observer_body: DVec3,
        time: ConfirmedWeatherTime<'_>,
    ) -> Result<ForestWeatherSample, String> {
        if time.profile != &self.profile || time.tick_hz.to_bits() != self.tick_hz.to_bits()
            || terrain.seed() != self.profile.seed
            || terrain.radius_m().to_bits() != self.profile.radius_m.to_bits()
            || crate::save::FrozenTerrainSettings::from(terrain.settings()) != self.profile.terrain
            || terrain.selected_planet_recipe()!=self.terrain_recipe
            || !layout.matches_terrain(terrain)
            || layout.settings() != self.layout_settings
            || !self.geometry.matches_frost_geometry(frost)
        {
            return Err("E264 missing or foreign confirmed weather site/time".into());
        }
        let radial = valid_unit(observer_body).ok_or("E264 invalid observer")?;
        let bed = terrain.sample(radial).ok_or("E264 invalid actual earth sample")?;
        // Same confirmed scalar radial snow clearance contract as global
        // ground heat. Water's existing hydrostatic level is used only as
        // the optical ground anchor, never as new collision geometry.
        let remaining = self.profile.nominal_frost_thickness_m
            * f64::from(frost.frost_at(radial).ok_or("E264 missing confirmed frost sample")?) / 255.;
        let outer = (bed.ground_radius_m + remaining)
            .max(bed.water_surface_radius_m.unwrap_or(bed.ground_radius_m));
        let settings = self.core.settings();
        let (sn,cs) = (settings.valley_probe_m / terrain.radius_m()).sin_cos();
        // Keep the original E127 chart-independent six-probe basin formula.
        let mut height_sum = 0.;
        let mut weights = 0.;
        for axis in [DVec3::X,DVec3::Y,DVec3::Z] {
            let tangent = axis - radial*radial.dot(axis);
            let weight = tangent.length_squared();
            if weight <= 1e-14 { continue; }
            let tangent = tangent / weight.sqrt();
            let a = terrain.ground_radius_m(radial*cs+tangent*sn).ok_or("E264 valley sample failed")?;
            let b = terrain.ground_radius_m(radial*cs-tangent*sn).ok_or("E264 valley sample failed")?;
            height_sum += weight*(a+b)*0.5;
            weights += weight;
        }
        let depression = (height_sum/weights.max(1e-9)-bed.ground_radius_m).max(0.);
        let (lo,hi) = terrain.settings().elevation_bounds_m();
        let low = if lo==hi { 0.5 } else { 1.-smooth(lo,hi,bed.elevation_m) };
        let valley = clamp(smooth(0.08,1.8,depression)*0.73+low*0.27);
        // Forest has no legacy BiomeWeights/temperature simulation. This
        // documented cold optical climate mapping uses actual latitude,
        // relief and existing forest density. It is not a gameplay climate
        // or a mutable temperature, and creates no separate front zones.
        let temperature = clamp(0.42-0.23*radial.y.abs()-0.12*(1.-low));
        let site = WeatherSite {
            radial, ground: radial*outer,
            altitude: (observer_body.length()-outer).max(0.),
            remaining, temperature,
            moisture: bed.moisture,
            valley,
            forest_weight: layout.forest_density(&bed),
        };
        let weather = self.core.sample_confirmed(site,time.tick)?;
        // A short future observation of the SAME deterministic field is a
        // warning prediction, not a tick advance or alternate sample owner.
        let forecast_tick=time.tick.saturating_add((18.*self.tick_hz).round() as u64);
        let forecast=self.core.sample_confirmed(site,forecast_tick)?;
        Ok(ForestWeatherSample { profile:self.profile.clone(), tick_hz:self.tick_hz,
                                 observer_body,weather,approaching_whiteout:whiteout(forecast) })
    }
}

/// Saturating optical severity from the real E127 snow/storm/wind, no new
/// weather type. A storm without snow is not labelled a blizzard.
fn whiteout(w: WeatherSample) -> f32 {
    let storm = smooth(0.29,0.69,f64::from(w.storm));
    let snow = smooth(0.18,0.50,f64::from(w.snow));
    (storm*snow*(0.78+0.22*f64::from(w.wind))) as f32
}
fn mix(a:f32,b:f32,t:f32)->f32 { a+(b-a)*t }
fn follow(current:f32,target:f32,dt:f32,rise:f32,fall:f32)->f32 {
    let tau=if target>current { rise } else { fall };
    current+(target-current)*(1.-(-dt/tau).exp())
}

/// Shelter witness ONLY from the current real roof/door/cockpit/support
/// owner. Never guess from a model path, distance to cabin or camera height.
/// E176 boxes use the same sample radial east/up/-north frame.
#[derive(Clone, Copy)]
pub struct LocalShelter<'a> {
    pub coverage: f32,
    pub sealed: bool,
    pub boxes: &'a [ShelterBox],
}
impl LocalShelter<'_> {
    fn valid(self)->bool {
        self.coverage.is_finite() && (0. ..=1.).contains(&self.coverage)
            && (!self.sealed || self.coverage>=0.95)
            && self.boxes.len()<=weather_fx::MAX_SHELTERS
            && self.boxes.iter().all(|b| b.center_local.is_finite()
                && b.half_extents.is_finite() && b.half_extents.min_element()>0.
                && b.half_extents.max_element()<100_000.)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ForestWeatherOptions {
    /// Only decorative fog/flake complexity varies. Optical whiteout on
    /// the one E252 distance-fog owner remains consistent on all profiles.
    pub quality: WeatherQuality,
    pub flakes: bool,
    pub decorative_fog: bool,
    pub visor_frost: bool,
    pub reduced_motion: bool,
    pub reduce_flashes: bool,
}
impl Default for ForestWeatherOptions {
    fn default()->Self {
        Self { quality:WeatherQuality::GroundLow, flakes:true, decorative_fog:true,
               visor_frost:true, reduced_motion:false, reduce_flashes:true }
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum WeatherNotice { Clear, Cloudy, Snow, Sleet, Fog, FrontApproaching, Blizzard }
#[derive(Clone,Copy,Debug)]
pub struct WeatherHudFrame {
    pub notice:WeatherNotice,
    pub outside_intensity:f32,
    pub shelter:f32,
    /// Actual current shelter witness, before artistic/audio smoothing.
    /// Native authorities set None when a real roof/door read is unresolved.
    pub confirmed_cover:Option<f32>,
    /// Feed the existing visor/HUD template, never synthesize an E177 heat receipt.
    pub frost_alpha:f32,
    pub in_shelter:bool,
}

#[derive(Clone,Debug)]
pub struct ForestWeatherFrame {
    pub shared:WeatherSample,
    pub hud:WeatherHudFrame,
    pub local_whiteout:f32,
    pub decorative:Option<WeatherPresentation>,
    pub sky_clarity:f32,
    pub sky_gain:f32,
    pub key_multiplier:f32,
    pub ambient_multiplier:f32,
    /// Actual seed-stable E127 wind; E255 may derive local gusts from it.
    pub nature_wind_body_mps:DVec3,
    pub visual_time_s:f64,
}

impl ForestWeatherFrame {
    /// Apply to a newly supplied unweathered E252 rig, never cumulatively
    /// reuse last frame's adjusted light values. Inverse distance blending
    /// reaches ~14m in genuine high blizzard, preserving close silhouettes.
    pub fn adjust_rig(&self, base:CozyRig)->Result<CozyRig,&'static str> {
        base.validate()?;
        let mut rig=base;
        rig.key_lux*=self.key_multiplier;
        rig.fill_brightness=(rig.fill_brightness*self.ambient_multiplier).min(20_000.);
        let end=base.fog_far_m;
        let target=end.min(14.);
        let strength=self.local_whiteout;
        rig.fog_far_m=1./mix(1./end,1./target,strength);
        rig.fog_near_m=mix(base.fog_near_m,base.fog_near_m.min(rig.fog_far_m*0.24),strength)
            .min(rig.fog_far_m*0.96);
        // Cool pearl-grey depth instead of a white full-screen overlay.
        // Retain the owner's atmospheric hue and warmer near key.
        let old=base.horizon_color.to_linear();
        let storm=Color::srgb(0.75,0.83,0.87).to_linear();
        rig.horizon_color=Color::linear_rgba(mix(old.red,storm.red,strength*0.68),
            mix(old.green,storm.green,strength*0.68),
            mix(old.blue,storm.blue,strength*0.68),old.alpha);
        rig.validate()?;
        Ok(rig)
    }

    /// The one E235 sky owner retains day/solar/motion phase. Do not feed
    /// these adjusted sky-derived lights again through an already-weathered
    /// E252 base; select a single application order.
    pub fn adjust_sky(&self,base:&mut sky::SkyInput) {
        base.clarity=(base.clarity*self.sky_clarity).clamp(0.,1.);
        base.intensity=(base.intensity*self.sky_gain).clamp(0.,2.);
    }

    /// Feed the existing E180/E118 planner with the exact field and shelter.
    /// No new audio voice, playback cursor, fake thunder, or forest progress.
    pub fn apply_ambience(&self,input:&mut ambience::AmbienceInput) {
        input.wind=self.shared.wind;
        input.storm=self.shared.storm;
        input.shelter=self.hud.shelter;
    }
    pub fn anchor_storm_cue(&self,cue:&mut ambience::AmbienceCue) {
        if cue.layer==ambience::Layer::Storm {
            cue.absolute_position_m=self.shared.storm_anchor_absolute.map(|p|p.to_array());
        }
    }
}

/// Presentation-only local interpolation (no weather phase advancement).
/// Discard on real world reset, not on camera rebase or room transition.
/// With absent authority, caller uses clear() and disables E176/visor/audio.
pub struct ForestWeatherPresenter {
    profile:ForestWorldIdentity,
    tick_hz:f64,
    last_tick:Option<u64>,
    shelter:f32,
    whiteout:f32,
    visor:f32,
}
impl ForestWeatherPresenter {
    pub fn new(field:&ForestWeatherField)->Self {
        Self { profile:field.profile.clone(),tick_hz:field.tick_hz,last_tick:None,
               shelter:0.,whiteout:0.,visor:0. }
    }
    pub fn clear(&mut self) {
        self.shelter=0.;self.whiteout=0.;self.visor=0.;
        // Preserve the same world's accepted time frontier; rejoin cannot
        // replay an earlier tick. Explicit save rewind/world reset creates a
        // new confirmed field/presenter from the loaded canonical profile.
    }

    pub fn present(
        &mut self,sample:&ForestWeatherSample,frame:LocalFrame,camera:Transform,
        shelter:LocalShelter<'_>,options:ForestWeatherOptions,presentation_dt_s:f32,
    )->Result<ForestWeatherFrame,&'static str> {
        let w=sample.weather;
        let local_eye=frame.body_to_local(sample.observer_body).as_vec3();
        if sample.profile!=self.profile || sample.tick_hz.to_bits()!=self.tick_hz.to_bits()
            || self.last_tick.is_some_and(|old|w.tick<old)
            || !shelter.valid() || !presentation_dt_s.is_finite() || presentation_dt_s<0.
            || !local_eye.is_finite() || !camera.translation.is_finite()
            || !camera.rotation.is_finite() || camera.translation.distance(local_eye)>0.05
        {
            self.clear();
            return Err("E264 foreign time, camera or shelter witness");
        }
        self.last_tick=Some(w.tick);
        let dt=presentation_dt_s.min(0.25);
        // Physical shelter excludes particles immediately when sealed; the
        // optical/visor/acoustic targets approach it smoothly. Never reset
        // or rephase the shared front when stepping through a doorway.
        self.shelter=follow(self.shelter,shelter.coverage,dt,0.50,0.85);
        let outside=whiteout(w);
        let optical_outside=outside.max(w.fog*0.34);
        let target=optical_outside*(1.-self.shelter);
        self.whiteout=follow(self.whiteout,target,dt,1.15,1.8).clamp(0.,1.);
        let visor_target=outside*(1.-self.shelter)*if options.reduced_motion {0.38}else{0.62};
        self.visor=if options.visor_frost {
            follow(self.visor,visor_target,dt,7.0,if shelter.sealed {1.8}else{4.0})
        } else {0.};
        let notice=if outside>=0.60 {WeatherNotice::Blizzard}
            else if sample.approaching_whiteout>=0.60 && outside<0.44 {WeatherNotice::FrontApproaching}
            else if w.ice_rain>0.22 {WeatherNotice::Sleet}
            else if w.snow>0.15 {WeatherNotice::Snow}
            else if w.fog>0.20 {WeatherNotice::Fog}
            else if w.cloud_cover>0.24 {WeatherNotice::Cloudy}
            else {WeatherNotice::Clear};
        let visual_time_s=(w.tick as f64/self.tick_hz).min(1.0e12);
        // E176 receives the actual stable advection vector, not instantaneous
        // gust multiplied by long-running time (which would jump particles).
        // Local E255 gusts may derive from the same wind + shared phase.
        let origin=frame.body_to_local(w.ground_absolute).as_vec3();
        // Geometry is immutable for this frozen world. E176 rebuilds both
        // density textures on geometry inequality, so use the reference
        // sphere for local curvature, not continuously changing bed/snow
        // height. The actual tangent origin above still follows the surface.
        let radius=self.profile.radius_m as f32;
        let half=(radius*0.29).clamp(8.,58.);
        let exterior=!shelter.sealed;
        let p=WeatherPresentation {
            enabled:exterior && (options.flakes || options.decorative_fog),
            quality:options.quality, precipitation:options.flakes,
            reduced_motion:options.reduced_motion, reduce_flashes:options.reduce_flashes,
            geometry:WeatherGeometry { half_east_m:half,half_south_m:half,planet_radius_m:radius },
            input:WeatherInput {
                origin_world:origin, radial_up_world:frame.vector_to_local(w.ground_absolute.normalize()).as_vec3(),
                east_hint_world:frame.vector_to_local(w.east_world).as_vec3(),
                camera_world:camera.translation, camera_right_world:camera.right().as_vec3(),
                camera_up_world:camera.up().as_vec3(),
                wind_world_mps:frame.vector_to_local(w.wind_world_mps).as_vec3(),
                visual_time_s,
                // E252 owns baseline whiteout distance; E176 adds bounded
                // decorative volumetric depth, not a second sight rule.
                fog:if options.decorative_fog {w.fog.max(outside*0.65)*(1.-self.shelter)*0.32}else{0.},
                snow:if options.flakes {w.snow*(1.-self.shelter)}else{0.},
                ice_rain:if options.flakes {w.ice_rain*(1.-self.shelter)}else{0.},
                storm:w.storm,
                thunder_flash:if exterior && !options.reduce_flashes {w.thunder_flash}else{0.},
                exterior,shelters:shelter.boxes.to_vec(),
            },
            ..default()
        };
        // Same E176 light envelope, applied once by caller to E235/E252
        // regardless of the decorative profile. Weather outside remains the
        // same even in a sealed room; soften local light as shelter warrants.
        let flash=if options.reduce_flashes || shelter.sealed {0.}
            else {smooth(0.,1.,f64::from(w.thunder_flash)) as f32*w.storm*(1.-self.shelter)};
        let optical_storm=w.storm*(1.-0.65*self.shelter);
        let decorative=p.validate().is_ok().then_some(p);
        Ok(ForestWeatherFrame {
            shared:w,
            hud:WeatherHudFrame {notice,outside_intensity:outside,shelter:self.shelter,
                confirmed_cover:Some(shelter.coverage),frost_alpha:self.visor.clamp(0.,0.62),in_shelter:shelter.sealed},
            local_whiteout:self.whiteout,
            decorative,
            sky_clarity:1.-(0.52*w.storm+0.20*w.fog).min(0.76),
            sky_gain:(1.-0.42*w.storm)*(1.+0.18*flash),
            key_multiplier:1.-0.65*optical_storm,
            ambient_multiplier:1.+0.13*optical_storm,
            nature_wind_body_mps:w.wind_world_mps*(0.65+0.75*f64::from(w.wind)),
            visual_time_s,
        })
    }
}

/// Optional existing E177-art edge-only visor, for a native HUD which has
/// NO E177 visor edge owner yet. No camera, no fictitious heat event, no
/// overlay in the crosshair or menu. Caller passes the actual existing UI
/// camera and disables this when menus/a different visor owner are active.
#[derive(Component)]
struct WeatherVisorEdge;
pub struct ForestWeatherVisor { nodes:[Entity;2] }
impl ForestWeatherVisor {
    pub fn install(world:&mut World,camera:Entity)->Result<Self,&'static str> {
        if world.get::<Camera3d>(camera).is_none() {
            return Err("E264 visor needs the actual existing 3D/UI camera");
        }
        if world.query::<(Option<&WeatherVisorEdge>,Option<&Name>)>().iter(world)
            .any(|(own,name)|own.is_some() || name.is_some_and(|n|n.as_str()=="E177 visor frost"))
        {
            return Err("E264 existing visor owner: forward frost_alpha to that owner");
        }
        let image:Handle<Image>=world.get_resource::<AssetServer>().ok_or("missing visor assets")?
            .load("studio/e177/frost_edge.png");
        let mut spawn=|left:bool| {
            let mut art=ImageNode::new(image.clone());
            art.flip_x=left;
            art.color=Color::NONE;
            world.spawn((Name::new("E264 weather visor edge"),WeatherVisorEdge,
                UiTargetCamera(camera),art,
                Node{position_type:PositionType::Absolute,display:Display::None,
                    top:percent(17.),width:percent(6.),height:percent(64.),
                    left:if left{px(0.)}else{Val::Auto},
                    right:if left{Val::Auto}else{px(0.)},..default()},
                GlobalZIndex(-50),Pickable::IGNORE)).id()
        };
        Ok(Self{nodes:[spawn(true),spawn(false)]})
    }
    pub fn sync(&self,world:&mut World,hud:Option<WeatherHudFrame>,allow:bool) {
        let alpha=if allow{hud.map_or(0.,|h|h.frost_alpha)}else{0.};
        for entity in self.nodes {
            if world.get::<WeatherVisorEdge>(entity).is_none(){continue;}
            if let Some(mut art)=world.get_mut::<ImageNode>(entity){
                art.color=Color::WHITE.with_alpha(alpha.clamp(0.,0.62));
            }
            if let Some(mut node)=world.get_mut::<Node>(entity){
                node.display=if alpha>0.003{Display::Flex}else{Display::None};
            }
        }
    }
    pub fn clear(self,world:&mut World) {
        for entity in self.nodes {
            if world.get::<WeatherVisorEdge>(entity).is_some(){let _=world.despawn(entity);}
        }
    }
}


#[cfg(test)]
mod e289_weather_profile_source_tests{
    use super::*;
    use crate::{global_save_adapter::planet_size::{PlanetSize,PlanetSizeProfiles},thaw::FINE_FACE_RESOLUTION};
    #[test]
    fn selected_weather_uses_same_actual_marker_and_rejects_foreign_frost_raster(){
        let sizes=PlanetSizeProfiles::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        let size=sizes.get(PlanetSize::Small);
        let terrain=size.terrain(42).unwrap();
        let layout=ForestLayout::new(&terrain,size.layout_settings()).unwrap();
        let profile=global_save_profile(&terrain,&layout,0.15).unwrap();
        assert_eq!(profile.selected_size(),Some(size));
        let field=ForestWeatherField::new(profile.identity(),&terrain,&layout,30.).unwrap();
        let actual=profile.new_frost(true).unwrap();
        let bad=FrostSurface::new_compact(size.radius_m(),FINE_FACE_RESOLUTION).unwrap();
        let home=layout.villages().iter().find(|row|row.is_homebase).unwrap();
        let observer=terrain.sample(home.direction).unwrap().ground_position()+home.direction;
        let time=ConfirmedWeatherTime{profile:profile.identity(),tick:1,tick_hz:30.};
        assert!(field.sample_at(&terrain,&layout,&actual,observer,time).is_ok());
        assert!(field.sample_at(&terrain,&layout,&bad,observer,time).is_err());
    }
}
