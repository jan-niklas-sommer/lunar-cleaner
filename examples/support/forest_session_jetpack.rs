//! E267 selected V7 Solo / V17 actual local Host original wearable and PCM.
//! Guest verifies the same original source only, not inferred entitlement.
//! No player model/camera, physics, inventory, clock or extra authority.
use super::*;
use bevy::{audio::{AudioSink,AudioSinkPlayback,GlobalVolume,Volume},gltf::GltfAssetLabel,
    world_serialization::{WorldAsset,WorldAssetRoot,WorldInstanceReady}};
use crate::{global_world_time::WorldTimeSnapshot,preview_scene_contact::SceneContactTag,replica::WorldIdentity,
    global_extended_owner::{ExtendedSessionOwner,HdCombinedGuestTerms},
    global_vegetation_icicles::owner_tree_bank::VerifiedPinnedAsset};
use std::io::Read;

const MODEL:&str="forest/claude/infrastructure/equipment/jetpack_lod0.glb";
const BACK_MOUNT:Vec3=Vec3::new(0.,1.18,0.29); // original authored E84 suit mounting position
const NAMES:[&str;5]=["Back_Mount","Joint_Nozzle_R","Nozzle_R","Joint_Nozzle_L","Nozzle_L"];
const LOCAL:[Vec3;5]=[Vec3::ZERO,Vec3::new(0.29,-0.06,0.20),Vec3::new(0.,-0.171,0.),
    Vec3::new(-0.29,-0.06,0.20),Vec3::new(0.,-0.171,0.)];
const BODY_POINTS:[Vec3;5]=[Vec3::ZERO,Vec3::new(0.29,-0.06,0.20),Vec3::new(0.29,-0.231,0.20),
    Vec3::new(-0.29,-0.06,0.20),Vec3::new(-0.29,-0.231,0.20)];
const PCM:[&str;3]=["audio/world/jetpack_ignite.wav","audio/world/jetpack_thrust.wav","audio/world/jetpack_cool.wav"];
const MAX_NODES:usize=128;
const MAX_WAV:u64=512*1024;
// Exact existing Cozy source aliases and original PCM. V17 verifies the
// selected asset root once; existing V7 package/registration stays unchanged.
const COMBINED_PINS:[(&str,u64,&str);7]=[
    (MODEL,299648,"4a8ff7f8e7066e921b25209c3c022befedbadeed"),
    ("forest/claude/infrastructure/equipment/jetpack_lod1.glb",176172,"7c66579632a1d73793fc72e4c83d9e89e0fbe0cc"),
    ("forest/claude/infrastructure/equipment/jetpack_lod2.glb",110240,"3eac614b7c305f68b224e50fdd6e89daeb03d52f"),
    ("ui/catalog/jetpack.png",18887,"c9a09a2ad31a0c9ae1b9119b660f30b095592c51"),
    (PCM[0],30764,"3d3cbd0387d836d4811d37f016660fb2542eae69"),
    (PCM[1],134444,"3e33dc17281ded2d8042858568f608e93025dbd8"),
    (PCM[2],16844,"fb4f1ebc4cd0b9c3fed571b241766cd88a738056"),
];
const ORIGINAL_PRIMITIVES:usize=23;
#[derive(Resource)]
struct CombinedOriginals{pins:Vec<VerifiedPinnedAsset>}

/// Cheap explicit root preflight only. The selected candidate's independent
/// immutable asset verifier supplies the actual byte/notice/URI proof.
pub(super) fn validate_selected_root(root:&Path)->Result<(),String>{
    for relative in [MODEL,"forest/claude/infrastructure/equipment/jetpack_lod1.glb",
        "forest/claude/infrastructure/equipment/jetpack_lod2.glb","ui/catalog/jetpack.png",PCM[0],PCM[1],PCM[2]]{
        let meta=std::fs::symlink_metadata(root.join(relative)).map_err(|_|format!("Selected V7 original payload missing: {relative}"))?;
        if !meta.file_type().is_file()||meta.len()==0{return Err(format!("Selected V7 original payload is not a real nonempty file: {relative}"));}
    }Ok(())
}

#[derive(Resource)]
struct OriginalRoot(PathBuf);
#[derive(Resource,Clone)]
struct Originals{root:PathBuf,scene:WorldAssetRoot,cues:Option<[Handle<pcm::PcmClip>;3]>}
/// A selected workbench admits real owned equipment only after its original
/// mounted scene and all three PCM sources have actually loaded. Current
/// original mesh hierarchy/visible pose still needs its separate live proof.
fn originals_loaded(world:&World,root:&Path)->bool{
    let Some(bank)=world.get_resource::<Originals>()else{return false;};
    bank.root.as_path()==root&&world.get_resource::<AssetServer>().is_some_and(|server|server.is_loaded_with_dependencies(bank.scene.0.id()))
        &&bank.cues.as_ref().is_some_and(|cues|world.get_resource::<Assets<pcm::PcmClip>>().is_some_and(|clips|
            cues.iter().all(|handle|clips.get(handle.id()).is_some())))
}
pub(super) fn ready_for_purchase(world:&World,root:&Path)->bool{
    if world.contains_resource::<CombinedOriginals>(){combined_original_current(world,root)}
    else{originals_loaded(world,root)}
}
/// Read the actually loaded immutable Scene0 itself, without spawning a
/// hidden second wearable or inventing a paid pack for an unowned actor.
fn combined_source_geometry(world:&World,bank:&Originals)->Option<()>{
    let server=world.get_resource::<AssetServer>()?;
    let scene_id=bank.scene.0.id();
    if !native_homebase::roof_asset_path(server,scene_id,MODEL,|l|l=="Scene0"){return None;}
    let scene=world.get_resource::<Assets<WorldAsset>>()?.get(scene_id)?;
    let source=&scene.world;
    let mut names=source.try_query::<(Entity,&Name)>()?;
    let mut matched=[None;5];
    let mut count=0usize;
    for (entity,name) in names.iter(source){
        count+=1;if count>MAX_NODES{return None;}
        if let Some(i)=NAMES.iter().position(|v|*v==name.as_str()){
            let t=source.get::<Transform>(entity)?;
            if matched[i].is_some()||!t.translation.is_finite()||t.translation.distance(LOCAL[i])>=1e-4
                ||!t.scale.is_finite()||t.scale.distance(Vec3::ONE)>=1e-4||!t.rotation.is_finite()
                ||t.rotation.dot(Quat::IDENTITY).abs()<=1.-1e-5{return None;}
            matched[i]=Some(entity);
        }
    }
    let [Some(back),Some(right),Some(r_nozzle),Some(left),Some(l_nozzle)]=matched else{return None;};
    if source.get::<ChildOf>(r_nozzle)?.parent()!=right||source.get::<ChildOf>(l_nozzle)?.parent()!=left{return None;}
    let meshes=world.get_resource::<Assets<Mesh>>()?;
    let materials=world.get_resource::<Assets<StandardMaterial>>()?;
    let mut drawables=source.try_query::<(Entity,&Mesh3d)>()?;
    let mut count=0usize;let mut groups=[0u32;3];
    for (entity,mesh) in drawables.iter(source){
        count+=1;if count>ORIGINAL_PRIMITIVES{return None;}
        let material=source.get::<MeshMaterial3d<StandardMaterial>>(entity)?;
        if !native_homebase::roof_asset_path(server,mesh.0.id(),MODEL,|l|l.starts_with("Mesh")&&l.contains("/Primitive"))
            ||!native_homebase::roof_asset_path(server,material.0.id(),MODEL,|l|l.starts_with("Material")&&l.ends_with("/std"))
            ||meshes.get(mesh.0.id()).is_none_or(|m|m.count_vertices()==0)||materials.get(material.0.id()).is_none(){return None;}
        let mut node=entity;let mut group=None;
        for _ in 0..32{
            if let Some(i)=[back,right,left].into_iter().position(|v|v==node){group=Some(i);break;}
            node=source.get::<ChildOf>(node)?.parent();
        }
        groups[group?]+=1;
    }
    (count==ORIGINAL_PRIMITIVES&&groups.into_iter().all(|n|n>0)).then_some(())
}
fn combined_original_current(world:&World,root:&Path)->bool{
    let Some(selected)=world.get_resource::<CombinedOriginals>()else{return false;};
    let Some(bank)=world.get_resource::<Originals>()else{return false;};
    selected.pins.len()==COMBINED_PINS.len()&&selected.pins.iter().all(|p|p.matches_root(root)&&p.unchanged())
        &&originals_loaded(world,root)&&combined_source_geometry(world,bank).is_some()
}
/// Original source readiness only, independent of actual owned pack/thrust
/// or player model. The real closed canonical owner supplies entitlement.
pub(super) fn combined_host_source_current(world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner)->bool{
    let bridge=&play.bridge;
    bridge.role()==SessionRole::Host&&!play.fatal_visual&&bridge.fault().is_none()&&owner.fault().is_none()
        &&bridge.extended_world_identity()==Some(owner.world_identity())&&bridge.network_world()==Some(owner.world_identity())
        &&bridge.extended_active_frame().is_none()&&owner.station_read(bridge).is_ok()
        &&owner.jetpack_profile().is_some_and(|p|bridge.hd_combined_network_terms().is_some_and(|(_,_,pack)|pack==p.frozen_bytes().as_slice()))
        &&combined_original_current(world,&play.root)
}
/// Guest has the exact selected terms/original assets only. An ordinary
/// Host footprint or Driver pose carries no authenticated pack observation.
pub(super) fn combined_guest_source_current(world:&World,play:&NativeSessionPlay,terms:&HdCombinedGuestTerms)->bool{
    let bridge=&play.bridge;
    bridge.role()==SessionRole::Guest&&!play.fatal_visual&&bridge.fault().is_none()&&bridge.economy().is_none()
        &&bridge.extended_world_identity()==Some(terms.world())&&bridge.network_world()==Some(terms.world())
        &&!world.contains_resource::<ExtendedSessionOwner>()&&!world.contains_resource::<fleet::Fleet>()
        &&bridge.hd_combined_network_terms().is_some_and(|(_,_,pack)|pack==terms.jetpack_profile().frozen_bytes().as_slice())
        &&combined_original_current(world,&play.root)
}
fn load_originals(mut commands:Commands,root:Res<OriginalRoot>,assets:Res<AssetServer>,mut clips:ResMut<Assets<pcm::PcmClip>>){
    let source=||->Result<[pcm::PcmClip;3],String>{
        let mut values=Vec::new();
        for path in PCM{
            let file=std::fs::File::open(root.0.join(path)).map_err(|e|format!("{path}: {e}"))?;
            let mut raw=Vec::new();file.take(MAX_WAV+1).read_to_end(&mut raw).map_err(|e|format!("{path}: {e}"))?;
            if raw.is_empty()||raw.len() as u64>MAX_WAV{return Err(format!("{path}: invalid original PCM size"));}
            let clip=pcm::PcmClip::from_wav(&raw).and_then(|clip| clip.with_variants(path)).map_err(|e|format!("{path}: {e}"))?;
            if !(0.05..=3.0).contains(&clip.seconds()){return Err(format!("{path}: invalid original PCM length"));}
            values.push(clip);
        }
        values.try_into().map_err(|_|"missing original Jetpack PCM".into())
    };
    let cues=match source(){Ok(values)=>Some(values.map(|clip|clips.add(clip))),Err(e)=>{warn!("E267 original Jetpack audio unavailable: {e}");None}};
    let scene=WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(MODEL)));
    commands.insert_resource(Originals{root:root.0.clone(),scene,cues});
}
#[derive(Component)]
struct PackRoot;
#[derive(Component)]
struct PackInvalid;
#[derive(Component)]
struct PackReady{nodes:[Entity;5],descendants:Vec<Entity>}
fn ready(event:On<WorldInstanceReady>,roots:Query<(),With<PackRoot>>,children:Query<&Children>,
    nodes:Query<(Option<&Name>,&Transform,Has<Mesh3d>)>,parents:Query<&ChildOf>,mut commands:Commands){
    if roots.get(event.entity).is_err(){return;}
    let mut matched=[None;5];let mut descendants=Vec::new();let mut mesh=false;let mut valid=true;
    for child in children.iter_descendants(event.entity).take(MAX_NODES+1){
        if descendants.len()>=MAX_NODES{valid=false;break;}
        descendants.push(child);
        let Ok((name,transform,drawable))=nodes.get(child)else{continue;};
        if drawable{mesh=true;commands.entity(child).insert(SceneContactTag::Ignore);}
        if let Some(i)=name.and_then(|n|NAMES.iter().position(|v|*v==n.as_str())){
            valid&=matched[i].is_none()&&transform.translation.distance(LOCAL[i])<1e-4
                &&transform.scale.distance(Vec3::ONE)<1e-4&&transform.rotation.is_finite()
                &&transform.rotation.dot(Quat::IDENTITY).abs()>1.-1e-5;
            matched[i]=Some(child);
        }
    }
    valid&=mesh&&matched.iter().all(Option::is_some);
    if valid{
        let nodes=matched.map(|n|n.expect("verified original Jetpack marker"));
        valid=parents.get(nodes[2]).is_ok_and(|p|p.parent()==nodes[1])&&parents.get(nodes[4]).is_ok_and(|p|p.parent()==nodes[3]);
        if valid{commands.entity(event.entity).insert(PackReady{nodes,descendants});return;}
    }
    commands.entity(event.entity).insert((PackInvalid,Visibility::Hidden));
    warn!("E267 approved Jetpack scene lacks exact original back/pod/mesh hierarchy; hidden");
}

#[derive(Clone,Copy)]
struct PaidRead{world:WorldIdentity,source:u64,clock:WorldTimeSnapshot,ignition:u64,power:f32,
    foot:DVec3,heading:DVec3,grounded:bool,crouched:bool,swimming:bool,frame:LocalFrame}
fn paid_read(world:&World,original:&Originals)->Option<PaidRead>{
    let p=world.get_resource::<NativeSessionPlay>()?;let o=world.get_resource::<global_extended_owner::ExtendedSessionOwner>()?;
    let pilot=world.get_resource::<Pilot>()?;let bridge=&p.bridge;let clock=bridge.confirmed_world_time()?;
    let selected_local=bridge.jetpack_solo_selected()||(!bridge.hd_network_quarantined()&&!o.station_activation_pending()
        &&combined_host_source_current(world,p,o));
    if p.root!=original.root||!selected_local||!o.jetpack_owned()
        ||bridge.extended_world_identity()!=Some(o.world_identity())||bridge.extended_active_frame().is_some(){return None;}
    let record=o.jetpack_record()?;let power=o.jetpack_thrust()?;
    if !power.is_finite()||!(0.0..=1.0).contains(&power){return None;}
    let body=*bridge.runtime().movement();
    Some(PaidRead{world:o.world_identity(),source:bridge.source_sequence()?,clock,ignition:record.ignition_sequence,power,
        foot:body.foot_body(),heading:body.heading(),grounded:body.grounded(),crouched:body.crouched(),swimming:body.swimming(),frame:pilot.frame})
}
impl PaidRead{
    fn pose(self)->Option<Transform>{
        if self.crouched||self.swimming{return None;}
        let up=self.foot.try_normalize()?;
        let tangent=(self.heading-up*up.dot(self.heading)).try_normalize()?;
        let p=self.frame.body_to_local(self.foot).as_vec3();let f=self.frame.vector_to_local(tangent).as_vec3();
        let u=self.frame.vector_to_local(up).as_vec3();
        if !p.is_finite()||!f.is_finite()||!u.is_finite(){return None;}
        let mut pose=Transform::from_translation(p).looking_to(f,u);
        pose.translation+=pose.rotation*BACK_MOUNT;
        Some(pose)
    }
}
fn foot_context(world:&World,p:&NativeSessionPlay)->bool{
    let selected_local=p.bridge.jetpack_solo_selected()||(p.bridge.role()==SessionRole::Host
        &&p.bridge.hd_combined_network_terms().is_some()&&!p.bridge.hd_network_quarantined());
    selected_local&&!p.fatal_visual&&p.bridge.fault().is_none()&&!p.bridge.station_solo_pending()
        &&!p.bridge.station_solo_seated()&&!p.shop
        &&world.get_resource::<global_extended_owner::ExtendedSessionOwner>().is_some_and(|o|o.fault().is_none())
        &&world.get_resource::<Pilot>().is_some_and(|p|p.captured)
        &&world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|s.is_hidden())
        &&world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|!m.blocks_input())
        &&world.get_resource::<fleet::Fleet>().is_none_or(|f|!f.seated()&&!f.garage_open())
}
fn scene_current(world:&World,read:PaidRead)->bool{
    let Some(p)=world.get_resource::<NativeSessionPlay>()else{return false;};
    let (Some(pilot),Some(view),Some(stream))=(world.get_resource::<Pilot>(),world.get_resource::<WorldView>(),world.get_resource::<GlobalStreamRender>())else{return false;};
    foot_context(world,p)&&!read.crouched&&!read.swimming&&read.frame==pilot.frame&&stream.frame()==pilot.frame
        &&view.center==Some(pilot.dir)&&p.history_ready&&p.snow_ready&&stream.observers_ready()
        &&p.object_scene_frame==Some(pilot.frame)&&p.object_stamp.is_some()
        &&p.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())==p.object_stamp
        &&normal_body_current(p,pilot,stream,world.get_resource::<GlobalDecorBridge>(),world.get_resource::<VerifiedOwnerTreeBank>(),
            world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),world.get_resource::<native_fleet::NativeFleetFrame>(),
            world.get_resource::<fleet::Fleet>(),world.get_resource::<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>(),
            world.get_resource::<native_fleet::NativeFleetOriginals>())
}
#[derive(Clone,Copy,PartialEq)]
struct Prepared{world:WorldIdentity,source:u64,clock:WorldTimeSnapshot,frame:LocalFrame,pose:Transform}
impl Prepared{fn new(read:PaidRead)->Option<Self>{Some(Self{world:read.world,source:read.source,clock:read.clock,frame:read.frame,pose:read.pose()?})}}
#[derive(Resource,Clone,Copy,Debug)]
pub(super) struct OriginalJetpackVisualRead{pub world:WorldIdentity,pub frame:LocalFrame,pub source:u64,
    pub confirmed_frame:u64,pub root:Entity,pub outlets:[Vec3;2],pub power:f32,pub ignition:u64}
#[derive(Clone,Copy)]
struct Seen{world:WorldIdentity,source:u64,clock:WorldTimeSnapshot,ignition:u64}
#[derive(Clone,Copy)]
struct TransientVoice{entity:Entity,base:f32}
#[derive(Resource,Default)]
struct Presentation{root:Option<(WorldIdentity,Entity)>,prepared:Option<Prepared>,seen:Option<Seen>,
    loop_voice:Option<Entity>,transient:Option<TransientVoice>,audible_power:bool,mix:Option<(f32,f32)>}
fn despawn(world:&mut World,entity:Option<Entity>){if let Some(e)=entity{let _=world.despawn(e);}}
impl Presentation{
    fn stop_audio(&mut self,world:&mut World){despawn(world,self.loop_voice.take());despawn(world,self.transient.take().map(|v|v.entity));self.audible_power=false;}
    fn remove_pack(&mut self,world:&mut World){despawn(world,self.root.take().map(|(_,e)|e));self.prepared=None;}
    fn hide(&self,world:&mut World){
        let Some((_,root))=self.root else{return;};
        // Propagation has already run at the late gate. Revoke the current
        // visible subtree immediately; do not retain one frame of old world.
        let descendants=world.get::<PackReady>(root).map(|p|p.descendants.clone()).unwrap_or_default();
        if let Ok(mut e)=world.get_entity_mut(root){e.insert((Visibility::Hidden,InheritedVisibility::HIDDEN));}
        for entity in descendants{if let Ok(mut e)=world.get_entity_mut(entity){e.insert(InheritedVisibility::HIDDEN);}}
    }
}
/// Native local first-person camera is untouched. Prepare the real wearable
/// behind the same confirmed body before normal transform/visibility traversal.
fn prepare(world:&mut World){
    let Some(original)=world.get_resource::<Originals>().cloned()else{return;};
    let read=paid_read(world,&original);
    let target=read.and_then(Prepared::new).filter(|_|world.get_resource::<NativeSessionPlay>().is_some_and(|p|foot_context(world,p)));
    world.resource_scope(|world,mut state:Mut<Presentation>|{
        state.prepared=None;
        let Some(read)=read else{state.remove_pack(world);return;};
        if state.root.is_some_and(|(key,root)|key!=read.world||world.get_entity(root).is_err()){
            state.remove_pack(world);
        }
        let Some(target)=target else{state.hide(world);return;};
        let root=match state.root{
            Some((_,root))=>root,
            None=>{let root=world.spawn((PackRoot,Name::new("E267 approved Cozy wearable"),original.scene.clone(),target.pose,Visibility::Hidden)).observe(ready).id();
                state.root=Some((read.world,root));root}
        };
        if world.get::<PackInvalid>(root).is_some(){state.hide(world);return;}
        let loaded=world.get::<PackReady>(root).is_some()&&world.get::<WorldAssetRoot>(root)==Some(&original.scene);
        let v=if loaded{Visibility::Inherited}else{Visibility::Hidden};
        if world.get::<Transform>(root)!=Some(&target.pose){world.entity_mut(root).insert(target.pose);}
        if world.get::<Visibility>(root)!=Some(&v){world.entity_mut(root).insert(v);}
        if loaded{state.prepared=Some(target);}
    });
}
fn actual_outlets(world:&World,root:Entity,p:Prepared,original:&Originals)->Option<[Vec3;2]>{
    if world.get::<WorldAssetRoot>(root)!=Some(&original.scene)||!world.get::<InheritedVisibility>(root)?.get()
        ||!world.get_resource::<AssetServer>()?.is_loaded_with_dependencies(original.scene.0.id()){return None;}
    let pose=world.get::<GlobalTransform>(root)?;
    if [Vec3::ZERO,Vec3::X,Vec3::Y,Vec3::Z].into_iter().any(|point|{
        let actual=pose.transform_point(point);let expected=p.pose.transform_point(point);
        !actual.is_finite()||!expected.is_finite()||actual.distance(expected)>0.001
    }){return None;}
    let ready=world.get::<PackReady>(root)?;
    if world.get::<ChildOf>(ready.nodes[2])?.parent()!=ready.nodes[1]||world.get::<ChildOf>(ready.nodes[4])?.parent()!=ready.nodes[3]{return None;}
    let mut points=[Vec3::ZERO;5];
    for (i,&e) in ready.nodes.iter().enumerate(){
        let local=world.get::<Transform>(e)?;let t=world.get::<GlobalTransform>(e)?;let point=t.translation();
        if world.get::<Name>(e)?.as_str()!=NAMES[i]||!local.translation.is_finite()||local.translation.distance(LOCAL[i])>1e-4
            ||!local.rotation.is_finite()||local.rotation.dot(Quat::IDENTITY).abs()<1.-1e-5
            ||!local.scale.is_finite()||local.scale.distance(Vec3::ONE)>1e-4
            ||!point.is_finite()||point.distance(p.pose.transform_point(BODY_POINTS[i]))>0.002{return None;}
        points[i]=point;
    }
    Some([points[2],points[4]])
}
fn current_window(world:&mut World)->bool{
    let focused={let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();windows.single(world).ok().is_some_and(|w|w.focused)};
    let active={let mut cameras=world.query_filtered::<&Camera,With<GlobalCamera>>();cameras.single(world).ok().is_some_and(|c|c.is_active)};
    focused&&active
}
fn pulse(world:&mut World,state:&mut Presentation,clip:Handle<pcm::PcmClip>,base:f32,group:f32){
    despawn(world,state.transient.take().map(|v|v.entity));
    let entity=world.spawn((AudioPlayer(clip),PlaybackSettings::DESPAWN.with_volume(Volume::Linear(base*group)))).id();
    state.transient=Some(TransientVoice{entity,base});
}
/// Actual existing owned source, normal Bevy creation vs live absolute sink.
fn sync_voice(world:&mut World,e:Entity,local:f32,master:f32)->bool{
    if world.get_entity(e).is_err(){return false;}
    if let Some(mut sink)=world.get_mut::<AudioSink>(e){let absolute=local*master;
        if sink.volume().to_linear()!=absolute{sink.set_volume(Volume::Linear(absolute));}
    }else if let Some(mut settings)=world.get_mut::<PlaybackSettings>(e){
        if settings.volume.to_linear()!=local{settings.volume=Volume::Linear(local);}
    }
    true
}
fn audio(world:&mut World,state:&mut Presentation,read:PaidRead,eligible:bool,cues:Option<&[Handle<pcm::PcmClip>;3]>){
    let gain=world.get_resource::<GlobalVolume>().map_or(1.,|v|v.volume.to_linear());
    let group=native_audio::group_gain(world,native_audio::AudioGroup::Tools);
    let prior=state.seen.replace(Seen{world:read.world,source:read.source,clock:read.clock,ignition:read.ignition});
    let ordered=prior.is_some_and(|old|old.world==read.world&&old.source<=read.source&&old.ignition<=read.ignition
        &&old.clock.validate_successor(read.clock).is_ok());
    let advanced=ordered&&prior.is_some_and(|old|old.clock.confirmed_frame<read.clock.confirmed_frame);
    let new_ignition=advanced&&prior.is_some_and(|old|old.ignition<read.ignition);
    let mix_changed=state.mix!=Some((gain,group));state.mix=Some((gain,group));
    if !ordered{state.stop_audio(world);}
    let Some(cues)=cues.filter(|_|eligible&&gain.is_finite()&&gain>0.&&group.is_finite()&&group>0.)else{state.stop_audio(world);return;};
    // Observe real current record even when hidden, muted, or model missing.
    // Rejoin/restore and a non-advancing frame never replay ignition/release.
    if !ordered{state.stop_audio(world);return;}
    if let Some(v)=state.transient{if !sync_voice(world,v.entity,v.base*group,gain){state.transient=None;}}
    let powered=read.power>0.&&!read.grounded;
    if powered{
        if new_ignition{pulse(world,state,cues[0].clone(),0.20,group);}
        let local=(0.10+0.20*read.power)*group;
        if let Some(e)=state.loop_voice.filter(|&e|world.get_entity(e).is_ok()){
            let _=sync_voice(world,e,local,gain);
        }else if advanced{
            // Bevy applies the sole existing master to a new source. Only
            // real World×Tools enters its local group gain at spawn.
            state.loop_voice=Some(world.spawn((AudioPlayer(cues[1].clone()),PlaybackSettings::LOOP.with_volume(Volume::Linear(local)))).id());
        }
        state.audible_power=state.loop_voice.is_some_and(|e|world.get_entity(e).is_ok());
    }else{
        let release=advanced&&state.audible_power&&!mix_changed;
        despawn(world,state.loop_voice.take());state.audible_power=false;
        if release{pulse(world,state,cues[2].clone(),0.18,group);}
    }
}
fn present(world:&mut World){
    world.remove_resource::<OriginalJetpackVisualRead>();
    let Some(original)=world.get_resource::<Originals>().cloned()else{return;};
    let read=paid_read(world,&original);
    let listener=current_window(world);
    let eligible=read.is_some_and(|r|listener&&scene_current(world,r));
    world.resource_scope(|world,mut state:Mut<Presentation>|{
        let Some(read)=read else{state.remove_pack(world);state.stop_audio(world);state.seen=None;return;};
        let visible=if eligible{
            state.root.zip(state.prepared).filter(|((id,_),p)|*id==read.world&&Some(*p)==Prepared::new(read))
                .and_then(|((_,e),p)|actual_outlets(world,e,p,&original).map(|outlets|(e,outlets)))
        }else{None};
        if let Some((root,outlets))=visible{
            world.insert_resource(OriginalJetpackVisualRead{world:read.world,frame:read.frame,source:read.source,
                confirmed_frame:read.clock.confirmed_frame,root,outlets,power:if read.grounded{0.}else{read.power},ignition:read.ignition});
        }else{state.hide(world);}
        audio(world,&mut state,read,eligible,original.cues.as_ref());
    });
}
/// Explicit native lifecycle hook. Call on the existing book teardown before
/// any selected restart, even if a cold restore has the same world identity.
pub(super) fn clear(world:&mut World){
    world.remove_resource::<OriginalJetpackVisualRead>();
    if world.contains_resource::<Presentation>(){world.resource_scope(|world,mut state:Mut<Presentation>|{
        state.remove_pack(world);state.stop_audio(world);state.seen=None;state.mix=None;
    });}
}
/// Register only on the explicit selected existing V7 Fieldbook. Apply before
/// normal transforms; late read uses actual book/current object publication,
/// never a second camera, stale local matrices or an extra light/pulse system.
pub(super) fn install(app:&mut App,root:PathBuf){
    app.insert_resource(OriginalRoot(root)).init_resource::<Presentation>()
        .add_systems(Startup,load_originals)
        .add_systems(Update,prepare.after(finish_native_extended_frame).after(sync_snow))
        .add_systems(PostUpdate,present.after(native_book::NativeBookVisibilityReady)
            .after(bevy::transform::TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
}

/// Explicit selected V17 only. Both roles load the same one original
/// source; the existing presentation only consumes an actual local paid
/// Host read. No independent wallet, pose transport or Guest wearable.
pub(super) fn install_combined(app:&mut App,root:PathBuf)->Result<(),String>{
    if app.world().contains_resource::<OriginalRoot>()||app.world().contains_resource::<CombinedOriginals>(){
        return Err("duplicate actual Jetpack original source".into());
    }
    let pins=COMBINED_PINS.iter().map(|&(path,bytes,oid)|VerifiedPinnedAsset::verify(&root,path,bytes,oid))
        .collect::<Result<Vec<_>,_>>()?;
    app.insert_resource(CombinedOriginals{pins});
    install(app,root);
    Ok(())
}
