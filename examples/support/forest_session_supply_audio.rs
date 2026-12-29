//! E270: real current paid supply connectors, not an idle machinery bed.
//! One native audio lifetime and current closed owner frame; no receipt,
//! service, economy, simulation, prediction or separate clock.
use super::*;
use bevy::audio::{SpatialAudioSink,SpatialListener,SpatialScale};
use global_supply::{BuildKind,BuildingId,ConsumerId,PowerDeliveryRead};
use std::collections::{BTreeMap,BTreeSet};

const MAX_VOICES:usize=3;
const MAX_NEAR_CHECKS:usize=12;
const MAX_SOLAR_WITNESSES:usize=8;
const RANGE_M:f64=24.;
const SUPPLY_BUS:f32=0.16;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum Cue{Charge,Gas}
#[derive(Resource)]
pub(super) struct SupplyAudioCues{charge:Handle<pcm::PcmClip>,gas:Handle<pcm::PcmClip>}
impl SupplyAudioCues{
    pub(super) fn original(root:&Path,clips:&mut Assets<pcm::PcmClip>)->Result<Self,String>{
        let mut load=|path:&str|{
            let bytes=std::fs::read(root.join(path)).map_err(|e|format!("{path}: {e}"))?;
            let clip=pcm::PcmClip::from_wav(&bytes).map_err(|e|format!("{path}: {e}"))?;
            Ok::<_,String>(clips.add(clip))
        };
        Ok(Self{charge:load("audio/world/charge.wav")?,gas:load("audio/world/gas.wav")?})
    }
    fn clip(&self,cue:Cue)->Handle<pcm::PcmClip>{match cue{Cue::Charge=>self.charge.clone(),Cue::Gas=>self.gas.clone()}}
}
#[derive(Component)]
struct OwnedSupplyListener;
struct Voice{
    entity:Entity,cue:Cue,local:f32,
    // Exact body-space original connector, never the prior render chart.
    body:DVec3,building_ground:DVec3,building_kind:BuildKind,
}
#[derive(Resource,Default)]
pub(super) struct SupplyAudioMix{
    lifetime:Option<(u64,replica::WorldIdentity)>,listener:Option<Entity>,voices:BTreeMap<BuildingId,Voice>,
}
impl SupplyAudioMix{
    fn clear(&mut self,world:&mut World){
        for (_,voice) in std::mem::take(&mut self.voices){if let Ok(e)=world.get_entity_mut(voice.entity){e.despawn();}}
        if let Some(e)=self.listener.take(){if let Ok(mut e)=world.get_entity_mut(e){if e.contains::<OwnedSupplyListener>(){
            e.remove::<(OwnedSupplyListener,SpatialListener)>();
        }}}
        self.lifetime=None;
    }
    fn listener(&mut self,world:&mut World,camera:Entity)->bool{
        let mut q=world.query_filtered::<Entity,With<SpatialListener>>();
        let listeners:Vec<_>=q.iter(world).take(2).collect();
        match listeners.as_slice(){
            [id] if *id==camera=>true,
            []=>{
                let Ok(mut e)=world.get_entity_mut(camera)else{return false;};
                e.insert((SpatialListener::new(0.3),OwnedSupplyListener));self.listener=Some(camera);true
            }
            _=>false,
        }
    }
}
struct Desired{
    id:BuildingId,cue:Cue,position:Vec3,body:DVec3,building_ground:DVec3,building_kind:BuildKind,
    distance:f64,gain:f32,clip:Handle<pcm::PcmClip>,
}
struct Current{lifetime:(u64,replica::WorldIdentity),camera:Entity,dt:f32,master:f32,group:f32,desired:Vec<Desired>}
fn installed_charge(r:&PowerDeliveryRead,flow:&native_industry::FlowRead)->bool{
    r.frame==flow.confirmed_frame&&matches!(r.consumer,ConsumerId::Vehicle(_))&&r.installed_kwh.is_finite()&&r.installed_kwh>0.
        &&r.withdrawn_kwh.is_finite()&&r.withdrawn_kwh>=r.installed_kwh&&flow.storage.contains(&r.source)
}
/// Previous *verified* connector coordinates can follow the new rebased
/// camera only when the SAME canonical paid row is still operating. This
/// early read is not a new presentation grant: exact current propagated
/// source/visibility and volume selection remain in `current` below.
fn retained_positions(world:&World,mix:&SupplyAudioMix)->Option<BTreeMap<BuildingId,Vec3>>{
    let (generation,identity)=mix.lifetime?;
    let clock=world.get_resource::<NativeAudioClock>()?;let read=clock.read.as_ref()?;
    if !clock.active||clock.generation!=generation||read.generation!=generation||read.serial!=clock.serial||!read.dt_s.is_finite()||read.dt_s<=0.
        ||world.get_resource::<cozy_menu::FieldState>().is_none_or(|s|!s.is_hidden())
        ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return None;}
    let play=world.get_resource::<NativeSessionPlay>()?;let bridge=&play.bridge;
    let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    if play.shop||play.fatal_visual||!play.history_ready||!play.snow_ready||!stream.observers_ready()
        ||view.center!=Some(pilot.dir)||bridge.extended_world_identity()!=Some(identity){return None;}
    let owner=world.get_resource::<global_extended_owner::ExtendedSessionOwner>()?;
    if owner.world_identity()!=identity{return None;}
    let flow=world.get_resource::<native_industry::NativeSessionIndustry>()?.current_completed_flow(bridge,owner)?;
    let rows=owner.industry()?.supply().buildings();
    let listener=play.controls.presentation_camera(bridge)?.origin_body;
    if !listener.is_finite(){return None;}
    let mut positions=BTreeMap::new();
    for (&id,v) in &mix.voices{
        let Some(row)=rows.get(&id)else{continue;};
        if row.ground!=v.building_ground||row.kind!=v.building_kind||!v.body.is_finite(){continue;}
        let active=match v.cue{
            Cue::Gas=>matches!(row.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..})&&flow.gas.contains(&id),
            Cue::Charge=>row.kind==BuildKind::Speicher&&(flow.installed_power.iter().any(|r|r.source==id&&installed_charge(r,flow))
                ||flow.generated_power_at(id)||flow.solar.iter().any(|solar|rows.get(solar).is_some_and(|b|matches!(b.kind,BuildKind::Solarzelle{speicher} if speicher==id)))),
        };
        let position=pilot.frame.body_to_local(v.body).as_vec3();
        let distance=listener.distance(v.body);
        if active&&position.is_finite()&&distance.is_finite()&&distance<RANGE_M{positions.insert(id,position);}
    }
    Some(positions)
}
/// Existing emitters must already be in the actual chart when Bevy 0.20.1
/// propagates transforms and the audio plugin updates its spatial sinks.
/// No listener/voice is created here; the later actual source proof alone
/// can admit a new voice, and removes any newly unavailable retained one.
pub(super) fn rebase_existing(world:&mut World){
    world.resource_scope(|world,mut mix:Mut<SupplyAudioMix>|{
        if mix.voices.is_empty(){return;}
        let Some(positions)=retained_positions(world,&mix)else{mix.clear(world);return;};
        mix.voices.retain(|id,v|{
            let updated=positions.get(id).is_some_and(|p|{
                let Some(mut transform)=world.get_mut::<Transform>(v.entity)else{return false;};
                transform.set_if_neq(Transform::from_translation(*p));true
            });
            if !updated{if let Ok(e)=world.get_entity_mut(v.entity){e.despawn();}}
            updated
        });
        if mix.voices.is_empty(){mix.clear(world);}
    });
}
fn current(world:&mut World)->Option<Current>{
    // Only the existing fieldbook local life and same real ready camera.
    let clock=world.get_resource::<NativeAudioClock>()?;
    let read=clock.read.as_ref()?;
    if !clock.active||read.generation!=clock.generation||read.serial!=clock.serial||!read.dt_s.is_finite()||read.dt_s<=0.{return None;}
    let (generation,dt)=(clock.generation,read.dt_s);
    if world.get_resource::<cozy_menu::FieldState>().is_none_or(|s|!s.is_hidden())
        ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return None;}
    let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();
    if !windows.single(world).ok().is_some_and(|w|w.focused){return None;}
    let mut cameras=world.query_filtered::<(Entity,&Camera,&GlobalTransform),With<GlobalCamera>>();
    let (camera,actual_camera)=cameras.single(world).ok().filter(|(_,c,_)|c.is_active)
        .map(|(id,_,g)|(id,g.translation()))?;
    let play=world.get_resource::<NativeSessionPlay>()?;
    let bridge=&play.bridge;
    let pilot=world.get_resource::<Pilot>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let view=world.get_resource::<WorldView>()?;
    if play.shop||view.center!=Some(pilot.dir)||!current_scene(play,pilot,stream,view){return None;}
    let owner=world.get_resource::<global_extended_owner::ExtendedSessionOwner>()?;
    let adapter=world.get_resource::<native_industry::NativeSessionIndustry>()?;
    let flow=adapter.current_completed_flow(bridge,owner)?;
    if flow.solar.is_empty()&&flow.installed_power.is_empty()&&flow.gas.is_empty()&&flow.generator_flow.is_empty(){return None;}
    let rows=owner.industry()?.supply().buildings();
    let presentation=world.get_resource::<native_industry_scene::IndustryPresentation>()?;
    let bank=world.get_resource::<SupplyAudioCues>()?;
    let groups=*world.get_resource::<NativeAudioGroups>()?;
    let master=world.get_resource::<GlobalVolume>()?.volume.to_linear();
    let group=groups.gain(AudioGroup::Machines);
    if !master.is_finite()||!(0. ..=1.).contains(&master)||!group.is_finite()||!(0. ..=1.).contains(&group){return None;}
    let listener=play.controls.presentation_camera(bridge)?.origin_body;
    let render_listener=pilot.frame.body_to_local(listener).as_vec3();
    if !listener.is_finite()||!render_listener.is_finite()||!actual_camera.is_finite()
        ||actual_camera.distance(render_listener)>0.03{return None;}
    // Current positive solar stock additions charge the real linked storage,
    // never a passive panel hum. Actual installed Fleet power uses the same
    // source storage and is deduplicated against concurrent solar charging.
    let mut sources=BTreeMap::<BuildingId,Cue>::new();
    let mut solar=BTreeMap::<BuildingId,Vec<BuildingId>>::new();
    let mut installed=BTreeSet::new();
    for &id in &flow.solar{
        let Some(row)=rows.get(&id)else{continue;};
        let BuildKind::Solarzelle{speicher}=row.kind else{continue;};
        if rows.get(&speicher).is_none_or(|b|b.kind!=BuildKind::Speicher){continue;}
        sources.insert(speicher,Cue::Charge);
        let list=solar.entry(speicher).or_default();if list.len()<MAX_SOLAR_WITNESSES{list.push(id);}
    }
    for r in &flow.installed_power{
        if installed_charge(r,flow)&&rows.get(&r.source).is_some_and(|b|b.kind==BuildKind::Speicher){sources.insert(r.source,Cue::Charge);installed.insert(r.source);}
    }
    // Actual accepted generator electricity arrives at an existing storage
    // connector. Use the same one original charge cue, deduplicated against
    // solar/Fleet, never a speculative generator-specific voice.
    let mut generated=BTreeSet::new();
    for r in &flow.generator_flow{
        if r.frame==flow.confirmed_frame&&r.installed_kwh>0.&&r.consumed_l>0.&&rows.get(&r.storage).is_some_and(|b|b.kind==BuildKind::Speicher){
            sources.insert(r.storage,Cue::Charge);generated.insert(r.storage);
        }
    }
    // Real consumed gas path only. Native generator receipts also publish
    // the actual paid upstream gas chain; idle or merely connected is silent.
    for &id in &flow.gas{
        if rows.get(&id).is_some_and(|b|matches!(b.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..})){
            sources.insert(id,Cue::Gas);
        }
    }
    let mut near:Vec<_>=sources.into_iter().filter_map(|(id,cue)|{
        let row=rows.get(&id)?;let d=listener.distance(row.ground);
        (d.is_finite()&&d<RANGE_M+4.).then_some((id,cue,d))
    }).collect();
    near.sort_by(|a,b|a.2.total_cmp(&b.2).then_with(||a.0.cmp(&b.0)));
    let mut desired=Vec::new();
    for (id,cue,_) in near.into_iter().take(MAX_NEAR_CHECKS){
        let Some(row)=rows.get(&id)else{continue;};
        if cue==Cue::Charge&&!installed.contains(&id)&&!generated.contains(&id)&&!solar.get(&id).is_some_and(|v|v.iter().any(|id|
            rows.get(id).is_some_and(|b|presentation.audio_source_ready(world,b,pilot.frame).is_some()))){continue;}
        let Some(point)=presentation.audio_source_ready(world,row,pilot.frame)else{continue;};
        let distance=listener.distance(point);let position=pilot.frame.body_to_local(point).as_vec3();
        if !distance.is_finite()||distance>=RANGE_M||!position.is_finite(){continue;}
        let proximity=(1.-distance/RANGE_M).clamp(0.,1.);
        let gain=(match cue{Cue::Charge=>0.12,Cue::Gas=>0.08}*proximity*proximity) as f32;
        if gain>0.0001{desired.push(Desired{id,cue,position,body:point,building_ground:row.ground,building_kind:row.kind,
            distance,gain,clip:bank.clip(cue)});}
    }
    desired.sort_by(|a,b|a.distance.total_cmp(&b.distance).then_with(||a.id.cmp(&b.id)));
    desired.truncate(MAX_VOICES);
    Some(Current{lifetime:(generation,owner.world_identity()),camera,dt,master,group,desired})
}
pub(super) fn present(world:&mut World){
    world.resource_scope(|world,mut mix:Mut<SupplyAudioMix>|{
        let Some(Current{lifetime,camera,dt,master,group,desired})=current(world)else{mix.clear(world);return;};
        if mix.lifetime!=Some(lifetime){mix.clear(world);mix.lifetime=Some(lifetime);}
        let keep:BTreeSet<_>=desired.iter().map(|d|d.id).collect();
        mix.voices.retain(|id,v|{let valid=keep.contains(id)&&world.get_entity(v.entity).is_ok();
            if !valid{if let Ok(e)=world.get_entity_mut(v.entity){e.despawn();}}valid});
        if desired.is_empty()||(mix.voices.is_empty()&&(master==0.||group==0.)){mix.clear(world);return;}
        if !mix.listener(world,camera){mix.clear(world);return;}
        let total:f32=desired.iter().map(|d|d.gain).sum();
        let scale=if total>SUPPLY_BUS{SUPPLY_BUS/total}else{1.};
        let alpha=1.-(-dt.min(0.25)/0.10).exp();
        for d in desired{
            let target=d.gain*scale*group;
            if mix.voices.get(&d.id).is_some_and(|v|v.cue!=d.cue||v.body!=d.body||v.building_ground!=d.building_ground||v.building_kind!=d.building_kind){if let Some(v)=mix.voices.remove(&d.id){if let Ok(e)=world.get_entity_mut(v.entity){e.despawn();}}}
            let transform=Transform::from_translation(d.position);
            let global=GlobalTransform::from(transform);
            if let Some(v)=mix.voices.get_mut(&d.id){
                // No replay or new voice at zero gain. A still operating
                // existing loop retains its real phase under mute/readjustment.
                v.local=if target<v.local{target}else{v.local+(target-v.local)*alpha};
                if let Ok(mut e)=world.get_entity_mut(v.entity){e.insert((transform,global));}
                if let Some(mut sink)=world.get_mut::<SpatialAudioSink>(v.entity){
                    let absolute=v.local*master;if sink.volume().to_linear()!=absolute{sink.set_volume(Volume::Linear(absolute));}
                }else if let Some(mut settings)=world.get_mut::<PlaybackSettings>(v.entity){
                    settings.volume=Volume::Linear(v.local);
                }
            }else if master>0.&&target>0.{
                let local=target*alpha;
                let entity=world.spawn((Name::new("Current paid supply connector"),AudioPlayer(d.clip),
                    PlaybackSettings::LOOP.with_volume(Volume::Linear(local)).with_spatial(true).with_spatial_scale(SpatialScale::new(0.08)),
                    transform,global)).id();
                mix.voices.insert(d.id,Voice{entity,cue:d.cue,local,body:d.body,building_ground:d.building_ground,building_kind:d.building_kind});
            }
        }
    });
}
