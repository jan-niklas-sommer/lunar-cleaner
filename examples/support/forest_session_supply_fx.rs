//! E268 positive, completed supply flow material feedback. No extra scene,
//! light, service request, geometry, payment, resource or authoritative clock.
use super::*;
use global_supply::{BuildKind,BuildingId,ConsumerId};
use native_industry_scene::{IndustryPresentation,SupplyFlowSurface};
use std::collections::{BTreeMap,BTreeSet};

const MAX_SOURCES:usize=12;
const MAX_SURFACES:usize=32;
const MAX_VARIANTS:usize=32;
const RANGE_M:f64=24.;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum Cue{Power,Gas}
#[derive(Clone)]
struct Desired{surface:SupplyFlowSurface,cue:Cue}
struct Attachment{surface:SupplyFlowSurface,own:Handle<StandardMaterial>}
struct Variant{original:Handle<StandardMaterial>,cue:Cue,own:Handle<StandardMaterial>}
#[derive(Resource,Default)]
struct SupplyFx{lifetime:Option<(u64,replica::WorldIdentity)>,seen_frame:Option<u64>,blocked_through:Option<u64>,
    frame_surfaces:BTreeSet<Entity>,attached:BTreeMap<Entity,Attachment>,variants:Vec<Variant>}

/// The existing fieldbook visual owner calls these in its actual lifetime.
/// No standalone game, new clock, per-particle system or second renderer.
pub(super) fn install(app:&mut App){app.init_resource::<SupplyFx>();}
fn restore(world:&mut World,a:Attachment){
    let e=a.surface.entity;
    // This private derived material is our exact lease. A scene/mesh swap
    // may leave it installed on the same entity; remove our emissive override
    // even then, never overwrite a different current material handle.
    if world.get::<MeshMaterial3d<StandardMaterial>>(e).is_some_and(|m|m.0==a.own){
        world.entity_mut(e).insert(MeshMaterial3d(a.surface.original));
    }
}
impl SupplyFx{
    fn restore_all(&mut self,world:&mut World){for (_,a) in std::mem::take(&mut self.attached){restore(world,a);}}
    fn clear(&mut self,world:&mut World){
        self.restore_all(world);
        if let Some(mut assets)=world.get_resource_mut::<Assets<StandardMaterial>>(){
            for v in std::mem::take(&mut self.variants){assets.remove(v.own.id());}
        }else{self.variants.clear();}
        self.lifetime=None;self.seen_frame=None;self.blocked_through=None;self.frame_surfaces.clear();
    }
    fn block(&mut self,world:&mut World,context:Option<((u64,replica::WorldIdentity),u64)>){
        self.restore_all(world);self.frame_surfaces.clear();
        // Observe the actual confirmed frame even while focus/Book/model
        // proof is unavailable. Re-entry into that same closed flow is not
        // a new positive transfer. If no current context exists, suppress
        // our last actually observed frame until a newer one is confirmed.
        if let Some((lifetime,frame))=context{
            if self.lifetime!=Some(lifetime){self.clear(world);self.lifetime=Some(lifetime);}
            self.blocked_through=Some(frame.max(self.seen_frame.unwrap_or(0)).max(self.blocked_through.unwrap_or(0)));
        }else if let Some(frame)=self.seen_frame{
            self.blocked_through=Some(frame.max(self.blocked_through.unwrap_or(0)));
        }
    }
    fn variant(&mut self,world:&mut World,original:&Handle<StandardMaterial>,cue:Cue,phase:u64)->Option<Handle<StandardMaterial>>{
        let mut assets=world.get_resource_mut::<Assets<StandardMaterial>>()?;
        let mut material=assets.get(original)?.clone();
        // Never turn glass into an opaque lamp or change original base
        // color, roughness, textures, depth or physical collider material.
        if material.alpha_mode!=AlphaMode::Opaque||material.unlit{return None;}
        let g=glow(cue,phase);let e=material.emissive;
        material.emissive=LinearRgba::new(e.red+g.red,e.green+g.green,e.blue+g.blue,e.alpha);
        if let Some(v)=self.variants.iter_mut().find(|v|&v.original==original&&v.cue==cue){
            if assets.get(&v.own).is_some_and(|m|m.emissive==material.emissive){return Some(v.own.clone());}
            if let Some(mut m)=assets.get_mut(&v.own){*m=material;return Some(v.own.clone());}
            v.own=assets.add(material);return Some(v.own.clone());
        }
        if self.variants.len()>=MAX_VARIANTS{return None;}
        let own=assets.add(material);self.variants.push(Variant{original:original.clone(),cue,own:own.clone()});Some(own)
    }
}
/// Subtle in-place status pulse, not a fictional travelling quantity. The
/// only phase is the actual confirmed WorldTime tick, quantized to avoid
/// needless material uploads. It is not authoritative resource time.
fn glow(cue:Cue,phase:u64)->LinearRgba{
    let quantized=(phase/3)%16;let pulse=0.52+0.18*(quantized as f32*std::f32::consts::TAU/16.).sin();
    match cue{Cue::Power=>LinearRgba::new(0.12*pulse,0.80*pulse,0.53*pulse,1.),Cue::Gas=>LinearRgba::new(0.9*pulse,0.38*pulse,0.09*pulse,1.)}
}
struct Current{lifetime:(u64,replica::WorldIdentity),confirmed_frame:u64,phase:u64,desired:Vec<Desired>}
/// Minimal source context read even for an unavailable visual. No guessed
/// flow or world clock: only the same actual local/Host extended owner.
fn confirmed_context(world:&World)->Option<((u64,replica::WorldIdentity),u64)>{
    let generation=world.get_resource::<NativeVisualSession>()?.fleet_visual_generation()?;
    let bridge=&world.get_resource::<NativeSessionPlay>()?.bridge;
    let owner=world.get_resource::<global_extended_owner::ExtendedSessionOwner>()?;
    let identity=owner.world_identity();
    if !matches!(bridge.role(),SessionRole::Solo|SessionRole::Host)||bridge.extended_world_identity()!=Some(identity){return None;}
    Some(((generation,identity),bridge.confirmed_world_time()?.confirmed_frame))
}
fn current(world:&World)->Option<Current>{
    let generation=world.get_resource::<NativeVisualSession>()?.fleet_visual_generation()?;
    if world.get_resource::<cozy_menu::FieldState>().is_none_or(|s|!s.is_hidden())
        ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return None;}
    let mut windows=world.try_query::<(&Window,&PrimaryWindow)>()?;
    let mut window=windows.iter(world);if !window.next().is_some_and(|(w,_)|w.focused)||window.next().is_some(){return None;}
    let play=world.get_resource::<NativeSessionPlay>()?;let bridge=&play.bridge;
    let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    let stamp=bridge.confirmed_object_read()?.presentation_stamp()?;
    if play.shop||play.fatal_visual||!play.history_ready||!play.snow_ready||!stream.observers_ready()
        ||view.center!=Some(pilot.dir)||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp!=Some(stamp)
        ||play.object_guest_session!=bridge.guest_session(){return None;}
    let eye=play.controls.presentation_camera(bridge)?.origin_body;
    let render_eye=pilot.frame.body_to_local(eye).as_vec3();
    let mut cameras=world.try_query::<(&Camera,&GlobalTransform,&GlobalCamera)>()?;
    let mut camera=cameras.iter(world).filter(|(c,_,_)|c.is_active);let (_,actual,_)=camera.next()?;
    if camera.next().is_some()||!eye.is_finite()||!render_eye.is_finite()||!actual.translation().is_finite()
        ||actual.translation().distance(render_eye)>0.03{return None;}
    let owner=world.get_resource::<global_extended_owner::ExtendedSessionOwner>()?;
    let time=bridge.confirmed_world_time()?;
    let flow=world.get_resource::<native_industry::NativeSessionIndustry>()?.current_completed_flow(bridge,owner)?;
    if flow.confirmed_frame!=time.confirmed_frame{return None;}
    let rows=owner.industry()?.supply().buildings();let presentation=world.get_resource::<IndustryPresentation>()?;
    let mut active=BTreeMap::<BuildingId,Cue>::new();
    for &id in &flow.solar{if rows.get(&id).is_some_and(|b|matches!(b.kind,BuildKind::Solarzelle{..})){active.insert(id,Cue::Power);}}
    for grant in &flow.installed_power{
        if grant.frame==flow.confirmed_frame&&matches!(grant.consumer,ConsumerId::Vehicle(_))&&grant.installed_kwh.is_finite()
            &&grant.withdrawn_kwh.is_finite()&&grant.installed_kwh>0.&&grant.withdrawn_kwh>=grant.installed_kwh
            &&flow.storage.contains(&grant.source)&&rows.get(&grant.source).is_some_and(|b|b.kind==BuildKind::Speicher){active.insert(grant.source,Cue::Power);}
    }
    // Existing storage connector feedback on positive actual generator
    // electricity only. No generator-specific unverified surface or new FX.
    for receipt in &flow.generator_flow{
        if receipt.frame==flow.confirmed_frame&&receipt.installed_kwh>0.&&receipt.consumed_l>0.&&rows.get(&receipt.storage).is_some_and(|b|b.kind==BuildKind::Speicher){active.insert(receipt.storage,Cue::Power);}
    }
    // Present only completed actual consumed gas, never a speculative
    // connected source. Generator deliveries publish the real upstream chain.
    for &id in &flow.gas{if rows.get(&id).is_some_and(|b|matches!(b.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..})){active.insert(id,Cue::Gas);}}
    let mut near:Vec<_>=active.into_iter().filter_map(|(id,cue)|{
        let b=rows.get(&id)?;let d=eye.distance(b.ground);(d.is_finite()&&d<RANGE_M).then_some((id,cue,d))
    }).collect();near.sort_by(|a,b|a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
    let mut desired=Vec::new();let mut seen=BTreeSet::new();
    let mut append=|surfaces:Vec<SupplyFlowSurface>,cue:Cue|{
        for surface in surfaces{if desired.len()<MAX_SURFACES&&seen.insert(surface.entity){desired.push(Desired{surface,cue});}}
    };
    for (id,cue,_) in near.into_iter().take(MAX_SOURCES){
        let Some(row)=rows.get(&id)else{continue;};
        let linked=match row.kind{BuildKind::Solarzelle{speicher}=>rows.get(&speicher),_=>None};
        let Some(surfaces)=presentation.flow_surfaces(world,row,linked,pilot.frame)else{continue;};
        append(surfaces,cue);
        // The exact current original cable and both root witnesses above
        // justify the storage's true current solar intake connector.
        if let Some(target)=linked.filter(|b|eye.distance(b.ground)<RANGE_M){
            if let Some(s)=presentation.flow_surfaces(world,target,None,pilot.frame){append(s,Cue::Power);}
        }
    }
    Some(Current{lifetime:(generation,owner.world_identity()),confirmed_frame:flow.confirmed_frame,phase:time.phase_tick,desired})
}
/// After actual native object scene and Transform/Visibility propagation,
/// after owner frame close, before render extraction. Only material handles
/// change. Retained surfaces revert on any absent current proof or teardown.
pub(super) fn present(world:&mut World){
    if !world.contains_resource::<SupplyFx>(){return;}
    world.resource_scope(|world,mut fx:Mut<SupplyFx>|{
        let Some(Current{lifetime,confirmed_frame,phase,desired})=current(world)else{
            let context=confirmed_context(world);fx.block(world,context);return;
        };
        if fx.lifetime!=Some(lifetime){fx.clear(world);fx.lifetime=Some(lifetime);}
        if fx.blocked_through.is_some_and(|f|confirmed_frame<=f)||fx.seen_frame.is_some_and(|f|confirmed_frame<f){
            // No replay of a previously hidden confirmed positive frame.
            // Keep normal uninterrupted same-frame display until a new tick.
            fx.block(world,Some((lifetime,confirmed_frame)));return;
        }
        let new_frame=fx.seen_frame!=Some(confirmed_frame);
        let available:BTreeSet<_>=desired.iter().map(|d|d.surface.entity).collect();
        if new_frame{fx.frame_surfaces=available;}
        else{fx.frame_surfaces.retain(|e|available.contains(e));}
        // A single lost connector/cable proof is also irreversible for this
        // confirmed frame, even when other sources remain continuously valid.
        fx.seen_frame=Some(confirmed_frame);fx.blocked_through=None;
        let keep=fx.frame_surfaces.clone();
        let stale:Vec<_>=fx.attached.keys().copied().filter(|e|!keep.contains(e)).collect();
        for e in stale{if let Some(a)=fx.attached.remove(&e){restore(world,a);}}
        for d in desired{
            let e=d.surface.entity;
            if !keep.contains(&e){continue;}
            if world.get::<Mesh3d>(e).is_none_or(|m|m.0.id()!=d.surface.mesh){fx.frame_surfaces.remove(&e);if let Some(a)=fx.attached.remove(&e){restore(world,a);}continue;}
            if fx.attached.get(&e).is_some_and(|a|a.surface.mesh!=d.surface.mesh||a.surface.original!=d.surface.original||a.surface.cable!=d.surface.cable){
                if let Some(a)=fx.attached.remove(&e){restore(world,a);}
                if !new_frame{fx.frame_surfaces.remove(&e);continue;}
            }
            let expected=fx.attached.get(&e).map(|a|&a.own).unwrap_or(&d.surface.original);
            if world.get::<MeshMaterial3d<StandardMaterial>>(e).is_none_or(|m|&m.0!=expected){fx.frame_surfaces.remove(&e);fx.attached.remove(&e);continue;}
            let own=if d.surface.cable{
                world.resource_scope(|w,mut p:Mut<IndustryPresentation>|p.flow_cable_material(w,glow(Cue::Power,phase)))
            }else{fx.variant(world,&d.surface.original,d.cue,phase)};
            let Some(own)=own else{fx.frame_surfaces.remove(&e);if let Some(a)=fx.attached.remove(&e){restore(world,a);}continue;};
            if world.get::<MeshMaterial3d<StandardMaterial>>(e).is_some_and(|m|m.0!=own){world.entity_mut(e).insert(MeshMaterial3d(own.clone()));}
            fx.attached.insert(e,Attachment{surface:d.surface,own});
        }
    });
}
pub(super) fn clear(world:&mut World){if world.contains_resource::<SupplyFx>(){world.resource_scope(|w,mut fx:Mut<SupplyFx>|fx.clear(w));}}
