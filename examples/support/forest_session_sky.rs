//! E252/E235 one real native painted sky and the one existing Cozy light rig.
//! Uses the shared E126 pure solar cycle from the actual confirmed E249 tick;
//! no other clock, weather sample, camera, or atmosphere renderer is created.
use super::*;
#[path="../../src/planet/daylight_core.rs"]
mod daylight_core;
use bevy::ecs::system::SystemParam;
use global_weather::{ForestWeatherFrame,sky::{self,PaintedSky,RadialFrame,SkyInput,SkyPresentation,StudioSkyPlugin}};
use daylight_core::DaylightCycle;

// Native ForestSurfaceV1 has no editable campaign day/night descriptor. The
// existing E126 standard frozen presentation terms are compiled from the
// exact tracked standard profile; never load a guest-local TOML or wallclock.
// E269 FrozenIndustryEnvironment::from_toml rejects any different selected
// terms bit-for-bit on both owners and guests before identity creation. The
// native sky and actual solar supply therefore share this exact profile;
// do not silently substitute a different cycle for an unaccepted profile.
const STANDARD_TERMS:&str=include_str!("../../assets/campaign-profiles/standard.toml");
// Actual E235 art distances, only when this camera really owns the original
// orbit Skybox. No skybox is invented for the woodland camera.
const FULL_ATMOSPHERE_M:f64=18.;
const FULL_ORBIT_M:f64=60.;
#[derive(Clone,Copy,serde::Deserialize)]
struct Terms {tageslaenge_s:f64,achsenneigung_grad:f64,startphase:f64}
#[derive(serde::Deserialize)]
struct Standard {kampagne:Campaign}
#[derive(serde::Deserialize)]
struct Campaign {tag_nacht:Terms}

pub(super) struct NativeSkyProjection {
    terms:Terms,
    cycle:Option<(replica::WorldIdentity,DVec3,DaylightCycle)>,
}
#[derive(Clone,Copy)]
pub(super) struct NativeSkyFrame {
    pub phase_tick:u64,pub local_phase:f64,pub input:SkyInput,pub painted:PaintedSky,
    /// Already weather-adjusted once from this frame's fresh unweathered rig.
    pub rig:CozyRig,
}
/// Install the exact same already compiled E169/E235 plugin as E264's sky
/// adapter, in the existing native camera's layer zero. Manual archived mood
/// fixtures remain fixed and unchanged. Missing staged originals means no
/// painted sky, not a generic replacement or an unverified asset path.
pub(super) fn install(app:&mut App,root:&Path)->Result<Option<NativeSkyProjection>,String>{
    if std::env::var_os("FOREST_VISUAL_MOOD").is_some(){return Ok(None);}
    if ![sky::SKY_SHADER,sky::PAINTED_SHADER,sky::CLOUD_RELIEF].iter().all(|p|root.join(p).is_file()) {
        warn!("E235 native painted sky unavailable: staged originals missing");return Ok(None);
    }
    let terms=toml::from_str::<Standard>(STANDARD_TERMS).map_err(|e|format!("E126 frozen reference terms: {e}"))?.kampagne.tag_nacht;
    if app.world().contains_resource::<SkyPresentation>()||app.world().contains_resource::<PaintedSky>(){
        return Err("existing native sky presenter already installed".into());
    }
    app.insert_resource(SkyPresentation{enabled:false,layer:0,..default()})
        .insert_resource(PaintedSky::default()).add_plugins(StudioSkyPlugin);
    Ok(Some(NativeSkyProjection{terms,cycle:None}))
}
/// Access to the existing shared sky inputs, one SystemParam to keep the
/// native weather owner within Bevy's normal system parameter arity.
#[derive(SystemParam)]
pub(super) struct SkyTargets<'w> {
    state:Option<ResMut<'w,SkyPresentation>>,art:Option<ResMut<'w,PaintedSky>>,
}
impl SkyTargets<'_> {
    pub(super) fn clear(&mut self){if let Some(s)=self.state.as_mut(){if s.enabled{s.enabled=false;}}}
    pub(super) fn publish(&mut self,frame:NativeSkyFrame,reduced:bool)->bool{
        let (Some(s),Some(a))=(self.state.as_mut(),self.art.as_mut())else{return false;};
        // Read first: do not mark the shared material changed on every paused
        // frame or duplicate authenticated time status.
        if !s.enabled||s.input!=frame.input||s.reduced_motion!=reduced{
            s.enabled=true;s.input=frame.input;s.reduced_motion=reduced;
        }
        if **a!=frame.painted{**a=frame.painted;}
        true
    }
}
/// Immediate lifecycle hide; the shared plugin owns its one mesh/material.
pub(super) fn clear(world:&mut World){if let Some(mut sky)=world.get_resource_mut::<SkyPresentation>(){if sky.enabled{sky.enabled=false;}}}
impl NativeSkyProjection {
    pub(super) fn reset(&mut self){self.cycle=None;}
    /// Call from the existing current E264 weather owner. The supplied
    /// observer is the SAME actual body-space camera used for that weather
    /// sample, and frame is its current rebased render coordinate frame.
    pub(super) fn project(&mut self,bridge:&GlobalSessionBridge,layout:&ForestLayout,frame:LocalFrame,
        observer_body:DVec3,weather:&ForestWeatherFrame,existing_orbit_skybox:bool)->Result<NativeSkyFrame,String>{
        let identity=bridge.extended_world_identity().or_else(||bridge.network_world()).ok_or("E235 no confirmed world")?;
        let stamp=bridge.confirmed_world_time().ok_or("E235 no confirmed owner time")?;
        stamp.validate(identity.profile).map_err(str::to_owned)?;
        if bridge.fault().is_some()||bridge.surface().is_none()||weather.shared.tick!=stamp.phase_tick
            ||layout.seed()!=bridge.profile().identity().seed
            ||layout.radius_m().to_bits()!=bridge.profile().identity().radius_m.to_bits(){return Err("E235 foreign current weather/world".into());}
        let up=observer_body.try_normalize().filter(|v|v.is_finite()).ok_or("E235 invalid actual observer")?;
        let ground=weather.shared.ground_absolute.try_normalize().filter(|v|v.is_finite()).ok_or("E235 invalid weather ground")?;
        if up.distance_squared(ground)>1e-14{return Err("E235 sky and weather observer differ".into());}
        let mut anchors=layout.villages().iter().filter(|v|v.is_homebase);
        let home=anchors.next().ok_or("E126 actual home meridian missing")?.direction;
        if anchors.next().is_some(){return Err("E126 multiple home meridians".into());}
        // Same immutable root meridian as the E269 industry solar profile.
        if home.to_array().map(f64::to_bits)!=bridge.profile().identity().layout.origin_direction.map(f64::to_bits){
            return Err("E126 actual home meridian differs from frozen owner profile".into());
        }
        if !self.cycle.is_some_and(|(old,anchor,_)|old==identity&&anchor==home){
            let cycle=DaylightCycle::from_terms(self.terms.tageslaenge_s,self.terms.achsenneigung_grad,self.terms.startphase,
                home,f64::from(global_world_time::WORLD_TICK_HZ)).map_err(str::to_owned)?;
            self.cycle=Some((identity,home,cycle));
        }
        let instant=self.cycle.expect("frozen current solar cycle").2.instant(stamp.phase_tick);
        // Body-space solar direction is observer independent. Rebase only the
        // existing sky shader's radial basis and the same vector into the
        // sole actual camera's render space; local latitude stays body-space.
        let east=instant.radial_east(up).map_err(str::to_owned)?;
        let radial=RadialFrame::from_up_east(frame.vector_to_local(up).as_vec3(),frame.vector_to_local(east).as_vec3()).map_err(str::to_owned)?;
        let sun=frame.vector_to_local(instant.direction_to_sun).as_vec3().try_normalize().ok_or("E235 invalid rebased solar vector")?;
        let elevation=instant.elevation_deg(up).map_err(str::to_owned)?;
        let mut input=SkyInput{radial_up:radial.up,east_hint:radial.east,latitude_deg:up.y.clamp(-1.,1.).asin().to_degrees() as f32,
            sun_elevation_deg:elevation,sun_azimuth_deg:sun.dot(radial.east).atan2(sun.dot(radial.north)).to_degrees(),
            day_phase:instant.phase as f32,motion_phase:instant.phase as f32,intensity:1.,clarity:1.,aurora_intensity:1.};
        weather.adjust_sky(&mut input); // exactly one current E264 optical adjustment
        input.frame().map_err(str::to_owned)?;
        let outer=weather.shared.ground_absolute.length();let height=observer_body.length()-outer;
        if !height.is_finite()||outer<=0.{return Err("E235 invalid actual surface altitude".into());}
        let orbit=if existing_orbit_skybox {((height-FULL_ATMOSPHERE_M)/(FULL_ORBIT_M-FULL_ATMOSPHERE_M)).clamp(0.,1.) as f32}else{0.};
        let painted=PaintedSky::from_weather(input,weather.shared.cloud_cover,orbit).map_err(str::to_owned)?;
        // Approved E252 clear/evening/night palette in continuous solar time.
        // One existing key, first actual solar direction and then the approved
        // gentle moon-like night art key in its exact anti-solar direction.
        // No new celestial orbit, moon disk, weather clock or second light.
        // Snow/front shading comes only from E264 once.
        let base=unweathered_rig(frame,elevation,instant.direction_to_sun);
        let rig=weather.adjust_rig(base).map_err(str::to_owned)?;
        Ok(NativeSkyFrame{phase_tick:stamp.phase_tick,local_phase:instant.local_phase(up).map_err(str::to_owned)?,input,painted,rig})
    }
}
fn smooth(lo:f32,hi:f32,value:f32)->f32{let t=((value-lo)/(hi-lo)).clamp(0.,1.);t*t*(3.-2.*t)}
fn mix(a:f32,b:f32,t:f32)->f32{a+(b-a)*t}
fn color(a:Color,b:Color,t:f32)->Color{
    let a=a.to_linear();let b=b.to_linear();Color::linear_rgba(mix(a.red,b.red,t),mix(a.green,b.green,t),mix(a.blue,b.blue,t),mix(a.alpha,b.alpha,t))
}
fn blend(a:CozyRig,b:CozyRig,t:f32,key_direction_body:DVec3)->CozyRig{
    CozyRig{key_direction_body,key_color:color(a.key_color,b.key_color,t),key_lux:mix(a.key_lux,b.key_lux,t),
        fill_color:color(a.fill_color,b.fill_color,t),fill_brightness:mix(a.fill_brightness,b.fill_brightness,t),
        horizon_color:color(a.horizon_color,b.horizon_color,t),fog_near_m:mix(a.fog_near_m,b.fog_near_m,t),fog_far_m:mix(a.fog_far_m,b.fog_far_m,t)}
}
/// Shared genuine one-key directional contract for current optical readers.
/// The anti-solar direction is an artistic full-moon-like night fill from the
/// same immutable actual solar cycle, not an astronomical lunar orbit.
/// Switching occurs only in a band where the guaranteed key lux is zero.
pub(super) fn key_direction_sign(solar_elevation_deg:f32)->f32{
    if solar_elevation_deg < -3.0 {-1.0}else{1.0}
}
fn unweathered_rig(frame:LocalFrame,elevation:f32,sun:DVec3)->CozyRig{
    let evening=CozyRig::development(CozyMood::ApricotEvening,frame);
    let day=CozyRig::development(CozyMood::ClearIceDay,frame);
    let night=CozyRig::development(CozyMood::PolarNight,frame);
    let daytime=blend(evening,day,smooth(6.,47.,elevation),sun);
    // The original approved global fill/horizon/weather transitions remain.
    let mut rig=blend(daytime,night,1.-smooth(-19.,-3.,elevation),sun);
    if key_direction_sign(elevation)<0.0{
        rig.key_direction_body=-sun;
        rig.key_color=night.key_color;
        // Approved PolarNight cap 750 lx before the existing horizon/weather
        // attenuation. No luminous dusk handover: dark through -3..-4 deg,
        // soft anti-solar intensity ramp only in genuine darker conditions.
        rig.key_lux=night.key_lux*(1.-smooth(-16.,-4.,elevation));
    }else{
        // Explicit zero at the direction-switch point independent of the
        // tiny difference between observer radial and current render tangent.
        rig.key_lux*=smooth(-3.,0.,elevation);
    }
    rig
}
