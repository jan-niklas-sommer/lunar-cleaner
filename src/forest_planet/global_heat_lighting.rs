//! E253 local lights and thermal witnesses from E263's existing prepared view.
//! No second particles, tool clock, target query, damage, sound or global light.
use crate::{
    global_tool_presentation::{Aim, ToolSubmission},
    preview_streaming_mesh::LocalFrame,
};
use bevy::{math::DVec3, prelude::*};
use std::collections::BTreeMap;

const MAX_OWNERS: usize = 8;
const MAX_LIGHTS: usize = 4;
const MAX_VIEW_DISTANCE: f64 = 14.;
const CONTACT_TIME_S: f32 = 0.32;
const MAX_CONTACT_SHIFT_M: f64 = 0.002; // same contact tolerance as E263

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeatQuality {
    Off,
    Low,
    #[default]
    Medium,
    High,
}
impl HeatQuality {
    fn lights(self) -> usize {
        match self { Self::Off=>0,Self::Low=>1,Self::Medium=>2,Self::High=>MAX_LIGHTS }
    }
}

/// Stable actor slot plus unique equipped device generation. A different
/// generation is an immediate invalidation, not a lingering hot old tool.
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub struct HeatOwner { pub actor: u64, pub mount: u64 }

#[derive(Clone, Copy)]
struct Plane { point: DVec3, normal: DVec3 }
#[derive(Clone, Copy)]
struct Art { color: Color, source_lm: f32, contact_lm: f32, range: f32, heat: f32 }
fn art(id: &str) -> Option<Art> {
    let (source_lm,contact_lm,range,heat,color) = match id {
        "atem" => (0.,8.,0.19,0.0,Color::srgb(0.90,0.88,0.65)),
        "feuerstock"|"feuerzeug" => (40.,45.,0.55,0.65,Color::srgb(1.,0.54,0.20)),
        "sturmfeuerzeug"|"bunsenbrenner" => (80.,90.,0.75,0.8,Color::srgb(1.,0.56,0.24)),
        "unkrautbrenner"|"doppel_unkrautbrenner" => (135.,140.,1.0,0.90,Color::srgb(1.,0.46,0.15)),
        "flammenwerfer"|"grosser_flammenwerfer" => (300.,260.,1.45,1.0,Color::srgb(1.,0.48,0.18)),
        "lava_gun"|"lavawerfer" => (230.,310.,1.35,1.0,Color::srgb(1.,0.35,0.09)),
        "plasmapistole"|"plasmagewehr"|"plasmawerfer" => (170.,210.,1.15,0.60,Color::srgb(0.38,0.72,1.)),
        _ => return None,
    };
    Some(Art{color,source_lm,contact_lm,range,heat})
}

/// Exact art-owned volumes for a conservative caller's current scene proof.
/// No range/reach, heat budget or gameplay contact authorization is exposed.
#[derive(Clone,Copy,Debug)]
pub struct HeatOpenVolume {pub source_radius_m:Option<f32>,pub contact_radius_m:f32,pub contact_offset_m:f64}
const CONTACT_OFFSET_M:f64=0.04;
pub fn required_open_radius(id:&str)->Option<HeatOpenVolume>{
    let a=art(id)?;
    Some(HeatOpenVolume{source_radius_m:(a.source_lm>0.).then_some(a.range),contact_radius_m:a.range*0.72,contact_offset_m:CONTACT_OFFSET_M})
}

/// Actual currently rendered effect source, supplied only after a separate
/// exact art-radius open-volume proof. For a configured flight this is its
/// real presented head, NOT a camera or fictitious new nozzle.
#[derive(Clone,Copy,Debug)]
pub(crate) struct EffectLightSource{pub point_body:DVec3,pub emission:f32}
/// A currently re-proven positive accepted contact. Serial belongs to the
/// actual selected actor/effect lifetime, not a payment or invented clock.
/// `fresh` is consumed by the actual terminal/command observer once; an old
/// current tail revalidates the plane but never restarts it.
#[derive(Clone,Copy,Debug)]
pub(crate) struct EffectLightContact{pub point_body:DVec3,pub normal_body:DVec3,pub serial:u64,pub fresh:bool}

/// Exact shared E263 view and optional rendered outlet. Outlet/opacity come
/// from the actual mounted paint after its Mount/Animate stages. Without
/// that exhibit there is no invented camera-centred nozzle light. Open
/// flags require the caller's known unobstructed exposed light volume
/// (E179's shadowless-light contract); default false for unknown geometry.
pub struct HeatObservation {
    owner: HeatOwner,
    tool: &'static str,
    outlet: Option<DVec3>,
    emission: f32,
    source_open: bool,
    contact_open: bool,
    contact: Option<Plane>,
    fresh: bool,
    // Ordinary mounted tool heat retains its existing material/shimmer
    // semantics. Other visible effects must not impersonate that mount.
    mount_source:bool,
    effect_scope:Option<(u64,LocalFrame)>,
    effect_contact_serial:Option<u64>,
}
impl HeatObservation {
    pub fn from_tool(
        owner: HeatOwner,
        submission: &ToolSubmission,
        frame: LocalFrame,
        actual_outlet_local: Option<Vec3>,
        actual_emission: f32,
        source_open: bool,
        contact_open: bool,
    ) -> Option<Self> {
        let s=&submission.sample;
        if !s.equipped || (matches!(s.aim,Aim::Blocked) && submission.surface.is_none()) || art(s.id).is_none() || !actual_emission.is_finite()
            || !(0. ..=1.).contains(&actual_emission) || !s.eye.translation.is_finite()
        { return None; }
        let outlet=actual_outlet_local.filter(|p| p.is_finite()
            && p.distance_squared(s.eye.translation)<=16.)
            .map(|p| frame.local_to_body(p.as_dvec3())).filter(|p|p.is_finite());
        // A visible accepted target is still not a fresh receipt. E263's
        // sampled pulse is the only permission to start a contact accent.
        let contact=match (s.aim,submission.surface) {
            (Aim::Contact(aim),Some((p,n))) if p.is_finite() && aim.is_finite()
                && p.distance_squared(aim)<=0.002*0.002 => {
                let n=n.try_normalize()?;
                let n=if n.dot(p-s.eye.translation)>0. {-n}else{n};
                let point=frame.local_to_body(p.as_dvec3());
                let normal=(frame.local_to_body(n.as_dvec3())-frame.origin_body()).try_normalize()?;
                point.is_finite().then_some(Plane{point,normal})
            }
            _=>None,
        };
        let fresh=s.pulse && contact.is_some();
        Some(Self { owner, tool:s.id, outlet, emission:if outlet.is_some(){actual_emission}else{0.},
            source_open, contact_open, contact, fresh,mount_source:true,effect_scope:None,effect_contact_serial:None })
    }
    /// A genuine current accepted/presented configured or observed effect,
    /// with independently proven exact source/contact light volumes. None
    /// is fail-closed; a visual stroke alone never asserts either volume.
    /// Bind the actual presentation lifetime/frame and use the same art and
    /// owner slot, without fabricating a ToolSubmission or heat receipt.
    pub(crate) fn from_visible_effect(owner:HeatOwner,epoch:u64,frame:LocalFrame,tool:&'static str,
        source:Option<EffectLightSource>,positive_contact:Option<EffectLightContact>)->Option<Self>{
        if owner.actor==0||owner.mount==0||epoch==0||art(tool).is_none()||source.is_none()&&positive_contact.is_none(){return None;}
        if source.is_some_and(|s|!s.point_body.is_finite()||!s.emission.is_finite()||!(0. ..=1.).contains(&s.emission)){return None;}
        let contact=match positive_contact{
            Some(c) if c.serial>0&&c.point_body.is_finite()=>Some(Plane{point:c.point_body,normal:c.normal_body.try_normalize()?}),
            Some(_)=>return None,
            None=>None,
        };
        Some(Self{owner,tool,outlet:source.map(|s|s.point_body),emission:source.map_or(0.,|s|s.emission),
            source_open:source.is_some(),contact_open:contact.is_some(),contact,fresh:positive_contact.is_some_and(|c|c.fresh),
            mount_source:false,effect_scope:Some((epoch,frame)),effect_contact_serial:positive_contact.map(|c|c.serial)})
    }
}

/// Caller begins each frame in the current authoritative render frame. A
/// missing begin/submission means unavailable, never reuse a stale hit/rig.
#[derive(Resource,Default)]
pub struct HeatLightFrame {
    frame: Option<LocalFrame>,
    epoch: u64,
    observer: DVec3,
    quality: HeatQuality,
    reduce_flashes: bool,
    observations: Vec<HeatObservation>,
}
impl HeatLightFrame {
    pub fn begin(&mut self, epoch:u64, frame:LocalFrame, observer_body:DVec3,
                 quality:HeatQuality, reduce_flashes:bool) {
        self.observations.clear();
        self.frame=observer_body.is_finite().then_some(frame);
        self.epoch=epoch; self.observer=observer_body; self.quality=quality;
        self.reduce_flashes=reduce_flashes;
    }
    pub fn submit(&mut self, sample:HeatObservation) -> bool {
        if self.frame.is_none() || self.observations.len()>=MAX_OWNERS
            || sample.effect_scope.is_some_and(|(epoch,frame)|self.epoch!=epoch||self.frame!=Some(frame))
            || self.observations.iter().any(|o|o.owner.actor==sample.owner.actor)
        {return false;}
        self.observations.push(sample); true
    }
    /// Add only the independently proven CURRENT actual object contact-light
    /// volume to the already-submitted local mounted actor1 observation.
    /// It must be the same existing contact (no new activation), exact frame,
    /// lifetime, selected tool and owner. Use the actual newly revalidated
    /// geometric plane for the lamp and preserve the original fresh bit.
    pub(crate) fn confirm_existing_object_contact(&mut self,owner:HeatOwner,epoch:u64,frame:LocalFrame,tool:&str,
        point_body:DVec3,normal_body:DVec3)->bool{
        if owner.actor!=1||owner.mount==0||epoch==0||self.epoch!=epoch||self.frame!=Some(frame)||!point_body.is_finite(){return false;}
        let Some(normal)=normal_body.try_normalize()else{return false;};
        let Some(o)=self.observations.iter_mut().find(|o|o.owner==owner&&o.tool==tool&&o.mount_source&&o.effect_scope.is_none())else{return false;};
        if o.contact_open{return false;} // never overwrite an existing ground/other volume
        let Some(prior)=o.contact else{return false;};
        if prior.point.distance(point_body)>MAX_CONTACT_SHIFT_M||prior.normal.dot(normal)<0.9995{return false;}
        o.contact=Some(Plane{point:point_body,normal});o.contact_open=true;true
    }
}
#[derive(Clone,Copy)]
struct ContactWarmth { plane:Plane, remaining:f32 }
struct WarmState {
    tool:&'static str, glow:f32, contact:Option<ContactWarmth>,
    outlet:Option<DVec3>, source_open:bool, contact_open:bool,
    flicker_phase:f32,
    mount_source:bool,effect_contact_frontier:Option<u64>,
}
impl WarmState {
    fn new(tool:&'static str)->Self {
        Self { tool,glow:0.,contact:None,outlet:None,source_open:false,
            contact_open:false,flicker_phase:0.,mount_source:false,effect_contact_frontier:None }
    }
}
/// Continuous scalar for the existing authored thermal-emission owner.
/// No competing material copy or extra ember mesh.
#[derive(Clone,Copy,Debug)]
pub struct GlowSample { pub fraction:f32, pub tint:LinearRgba }
/// Only the current actually observed exposed source, not a held input or
/// previous contact. The native optical adapter still checks real geometry.
#[derive(Clone,Copy)]
pub(crate) struct HeatSourceRead {pub id:&'static str,pub outlet_body:DVec3,pub strength:f32,pub phase:f32}
#[derive(Resource,Default)]
pub struct GlobalHeatLighting {
    epoch:Option<u64>,
    high_frame:Option<LocalFrame>,
    states:BTreeMap<HeatOwner,WarmState>,
    pub visible_lights:usize,
    // At most two lamps per observed owner. Keep its capacity across frames;
    // the completely idle scene never needs to allocate this list at all.
    candidates:Vec<Candidate>,
}
impl GlobalHeatLighting {
    pub(crate) fn exposed_source(&self,owner:HeatOwner,epoch:u64,frame:LocalFrame)->Option<HeatSourceRead>{
        if self.high_frame!=Some(frame)||self.epoch!=Some(epoch){return None;}
        let source=self.states.get(&owner)?;
        let outlet_body=source.outlet?;
        (source.mount_source&&source.source_open&&outlet_body.is_finite()&&source.glow.is_finite()&&source.glow>0.015
            &&source.flicker_phase.is_finite()).then_some(HeatSourceRead{id:source.tool,outlet_body,
                strength:source.glow.clamp(0.,1.),phase:source.flicker_phase})
    }
    pub fn glow(&self,owner:HeatOwner)->Option<GlowSample>{
        let s=self.states.get(&owner)?;
        if !s.mount_source{return None;}
        let h=s.glow.clamp(0.,1.);
        Some(GlowSample{fraction:h,tint:LinearRgba::new(
            h, h*h*0.68, h*h*h*0.23,1.)})
    }
}
#[derive(Component)]
struct HeatLamp(usize);
#[derive(SystemSet,Debug,Clone,Copy,Eq,PartialEq,Hash)]
pub struct HeatLightingPresent;
pub struct GlobalHeatLightingPlugin;
impl Plugin for GlobalHeatLightingPlugin {
    fn build(&self,app:&mut App) {
        app.init_resource::<HeatLightFrame>()
            .init_resource::<GlobalHeatLighting>()
            .add_systems(Startup,setup)
            .add_systems(Update,present.in_set(HeatLightingPresent));
    }
}
/// Native fieldbook only: the caller supplies the observation after its real
/// propagated/rebased object scene. Historical standalone Update stays intact.
pub struct GlobalHeatLightingPostUpdatePlugin;
impl Plugin for GlobalHeatLightingPostUpdatePlugin {
    fn build(&self,app:&mut App){
        app.init_resource::<HeatLightFrame>().init_resource::<GlobalHeatLighting>()
            .add_systems(Startup,setup)
            .add_systems(PostUpdate,present.in_set(HeatLightingPresent)
                .before(bevy::light::SimulationLightSystems::UpdateBounds)
                .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    }
}
fn setup(mut commands:Commands){
    for i in 0..MAX_LIGHTS {
        commands.spawn((Name::new("E253 bounded heat light"),HeatLamp(i),
            PointLight{intensity:0.,range:0.1,radius:0.04,shadow_maps_enabled:false,..default()},
            Transform::default(),GlobalTransform::default(),Visibility::Hidden,InheritedVisibility::HIDDEN));
    }
}
#[derive(Clone,Copy)]
struct Candidate {
    owner:HeatOwner,kind:u8,local:Vec3,color:Color,lm:f32,range:f32,distance2:f64,
}
fn present(
    mut submission:ResMut<HeatLightFrame>,
    mut state:ResMut<GlobalHeatLighting>,
    time:Res<Time>,
    mut lamps:Query<(&HeatLamp,&mut PointLight,&mut Transform,&mut GlobalTransform,&mut Visibility,&mut InheritedVisibility)>,
){
    let frame=submission.frame.take();
    let dt=time.delta_secs().clamp(0.,0.1); // visual envelope only
    if state.epoch!=Some(submission.epoch) || frame.is_none() || !dt.is_finite()
        || submission.quality==HeatQuality::Off
    {
        state.states.clear();
    }
    state.epoch=Some(submission.epoch);
    state.high_frame=frame.filter(|_|dt.is_finite()&&submission.quality==HeatQuality::High);
    let mut candidates=std::mem::take(&mut state.candidates);
    candidates.clear();
    if let Some(frame)=frame.filter(|_|dt.is_finite() && submission.quality!=HeatQuality::Off) {
        state.states.retain(|owner,_|submission.observations.iter().any(|o|o.owner==*owner));
        for o in &submission.observations {
            let Some(a)=art(o.tool) else { continue; };
            let s=state.states.entry(o.owner).or_insert_with(||WarmState::new(o.tool));
            if s.tool!=o.tool { *s=WarmState::new(o.tool); }
            // The same numeric owner must not carry a previously mounted
            // material/glow or configured contact across observation kinds.
            if s.mount_source!=o.mount_source{*s=WarmState::new(o.tool);}
            s.mount_source=o.mount_source;s.outlet=o.outlet;s.source_open=o.source_open;s.contact_open=o.contact_open;
            let fresh=if let Some(serial)=o.effect_contact_serial{
                let fresh=o.fresh&&s.effect_contact_frontier.is_none_or(|old|serial>old);
                s.effect_contact_frontier=Some(s.effect_contact_frontier.map_or(serial,|old|old.max(serial)));fresh
            }else{o.fresh};
            // Glow is continuous and independent of short contact accent.
            // Device disappearance/selection change never carries old warmth.
            if s.outlet.is_none() { s.glow=0.; }
            else {
                let target=o.emission*a.heat;
                let rate=if target>s.glow{8.}else{1.8};
                s.glow=target+(s.glow-target)*(-dt*rate).exp();
                if s.glow<0.005 && target==0. { s.glow=0.; }
            }
            // A shadowless contact lamp requires the current open-volume
            // witness at that same observed point. Occlusion/unknown volume
            // cancels the accent; reopening cannot resurrect an old pulse.
            s.contact=if !o.contact_open { None } else {
                match (o.contact,s.contact) {
                    (Some(plane),_) if fresh=>Some(ContactWarmth{plane,remaining:CONTACT_TIME_S}),
                    (Some(current),Some(mut old))
                        if current.point.distance(old.plane.point)<=MAX_CONTACT_SHIFT_M
                            && current.normal.dot(old.plane.normal)>0.95 => {
                        old.remaining-=dt;
                        (old.remaining>0.).then_some(old)
                    }
                    _=>None, // air, blocker, unknown or release: no stale contact lamp
                }
            };
            s.flicker_phase=(s.flicker_phase+dt*9.).rem_euclid(std::f32::consts::TAU);
            let flicker=if submission.quality==HeatQuality::High && !submission.reduce_flashes {
                0.96+0.04*s.flicker_phase.sin()
            } else {1.};
            let mut add=|kind,point:DVec3,lm:f32,range:f32,color:Color|{
                let d=point.distance_squared(submission.observer);
                if lm>0.5 && d<MAX_VIEW_DISTANCE*MAX_VIEW_DISTANCE && d.is_finite() {
                    let local=frame.body_to_local(point).as_vec3();
                    if local.is_finite(){candidates.push(Candidate{owner:o.owner,kind,local,color,lm,range,distance2:d});}
                }
            };
            if s.source_open {
                if let Some(outlet)=s.outlet {
                    add(0,outlet,a.source_lm*s.glow*flicker,a.range,a.color);
                }
            }
            if s.contact_open {
                if let Some(hit)=s.contact {
                    // Small offset toward the already observed exposed side.
                    let point=hit.plane.point+hit.plane.normal*CONTACT_OFFSET_M;
                    let fraction=(hit.remaining/CONTACT_TIME_S).clamp(0.,1.);
                    add(1,point,a.contact_lm*fraction*flicker,a.range*0.72,a.color);
                }
            }
        }
        candidates.sort_by(|a,b| {
            let priority=|v:&Candidate|v.lm/(1.+v.distance2 as f32);
            priority(b).total_cmp(&priority(a)).then(a.owner.cmp(&b.owner)).then(a.kind.cmp(&b.kind))
        });
        candidates.truncate(submission.quality.lights());
        if submission.reduce_flashes { candidates.truncate(1); }
    }
    for (slot,light,transform,global,visibility,inherited) in &mut lamps {
        publish_lamp(candidates.get(slot.0),light,transform,global,visibility,inherited);
    }
    state.visible_lights=candidates.len();
    // Do not keep old observations as proof; only storage is reusable.
    candidates.clear();
    state.candidates=candidates;
    submission.observations.clear();
}

/// Avoid falsely marking idle lamps as Changed on every native frame. In
/// particular, the four permanently allocated pool entities are still queried
/// when the player is idle. Change detection must only propagate actual new
/// intensity/color/range, transform or visibility, not identical hidden state.
fn publish_lamp(candidate:Option<&Candidate>,mut light:Mut<'_,PointLight>,mut transform:Mut<'_,Transform>,
    mut global:Mut<'_,GlobalTransform>,mut visibility:Mut<'_,Visibility>,mut inherited:Mut<'_,InheritedVisibility>){
    if let Some(c)=candidate {
        if transform.translation!=c.local {transform.translation=c.local;}
        // Root lamp: publish the same actual current transform even in native
        // PostUpdate after propagation. Fix either change independently.
        global.set_if_neq(GlobalTransform::from(*transform));
        if light.color!=c.color {light.color=c.color;}
        if light.intensity!=c.lm {light.intensity=c.lm;}
        if light.range!=c.range {light.range=c.range;}
        visibility.set_if_neq(Visibility::Visible);
        inherited.set_if_neq(InheritedVisibility::VISIBLE);
    }else{
        if light.intensity!=0. {light.intensity=0.;}
        visibility.set_if_neq(Visibility::Hidden);
        inherited.set_if_neq(InheritedVisibility::HIDDEN);
    }
}

#[cfg(test)]
mod performance_tests {
    use super::*;
    fn publish(world:&mut World,entity:Entity,candidate:Option<&Candidate>){
        let mut query=world.query::<(&mut PointLight,&mut Transform,&mut GlobalTransform,&mut Visibility,&mut InheritedVisibility)>();
        let (light,transform,global,visible,inherited)=query.get_mut(world,entity).unwrap();
        publish_lamp(candidate,light,transform,global,visible,inherited);
    }
    fn dirty(world:&World,e:Entity)->[bool;5]{
        let e=world.entity(e);
        [e.get_ref::<PointLight>().unwrap().is_changed(),e.get_ref::<Transform>().unwrap().is_changed(),
         e.get_ref::<GlobalTransform>().unwrap().is_changed(),e.get_ref::<Visibility>().unwrap().is_changed(),
         e.get_ref::<InheritedVisibility>().unwrap().is_changed()]
    }
    #[test]
    fn stable_and_hidden_heat_lamps_do_not_dirty_the_render_world(){
        let mut world=World::new();
        let entity=world.spawn((PointLight{intensity:0.,range:0.1,radius:0.04,shadow_maps_enabled:false,..default()},
            Transform::default(),GlobalTransform::default(),Visibility::Hidden,InheritedVisibility::HIDDEN)).id();
        world.clear_trackers();
        for _ in 0..60 {publish(&mut world,entity,None);}
        assert_eq!(dirty(&world,entity),[false;5]);
        let c=Candidate{owner:HeatOwner{actor:1,mount:1},kind:0,local:Vec3::new(1.,2.,3.),
            color:Color::srgb(1.,0.4,0.2),lm:75.,range:0.7,distance2:9.};
        publish(&mut world,entity,Some(&c));
        assert_eq!(dirty(&world,entity),[true;5]);
        assert_eq!(world.get::<PointLight>(entity).unwrap().intensity,75.);
        assert_eq!(world.get::<PointLight>(entity).unwrap().range,0.7);
        assert_eq!(world.get::<Visibility>(entity),Some(&Visibility::Visible));
        assert_eq!(world.get::<GlobalTransform>(entity).unwrap().translation(),c.local);
        world.clear_trackers();
        for _ in 0..60 {publish(&mut world,entity,Some(&c));}
        assert_eq!(dirty(&world,entity),[false;5]);
        publish(&mut world,entity,None);
        assert_eq!(dirty(&world,entity),[true,false,false,true,true]);
        assert_eq!(world.get::<PointLight>(entity).unwrap().intensity,0.);
        assert_eq!(world.get::<Visibility>(entity),Some(&Visibility::Hidden));
        world.clear_trackers();
        publish(&mut world,entity,None);
        assert_eq!(dirty(&world,entity),[false;5]);
    }
}
