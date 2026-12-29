//! E249 opt-in native original remote optical SOURCE worker. No live ray,
//! heat permit, source of money, added decor root, movement or router.
//! Register only through a later explicit native selected candidate. The
//! existing AssetServer supplies at most one original root source at a time;
//! the worker releases its own handle after measuring source metadata.
use super::*;
use bevy::{animation::AnimationPlayer,asset::{AssetEvent,AssetId,LoadState,RecursiveDependencyLoadState,VisitAssetDependencies},
    diagnostic::FrameCount,gltf::GltfAssetLabel,mesh::VertexAttributeValues,
    world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use crate::{
    global_decor_render::{building_paths,nature_path,DecorApproachStep,DecorBodyPose,DecorIdentity,DecorScene,
        ice_material::{IceMaterial,IcePalette,IceSettings}},
    global_decor_stream::{DecorAnchor,DecorId,DecorResident},
    global_extended_owner::ExtendedSessionOwner,
    global_object_frost::{active_geometry,DeformedObjectMesh,DeformedObjectRestMap,ObjectPresentationStamp,
        ObjectSurface,VegetationFrostAttachment,IceFrostAttachment},
    global_peer_open_ground::{ICE_SKIN_MAX_MODEL_M,OriginalNatureEnvelopeBuilder,VerifiedOriginalNatureEnvelopes,
        structures::{OriginalStructureEnvelopeBuilder,VerifiedOriginalStructureEnvelopes},
        patch::{OriginalWorldStructureBuilder,OriginalWorldStructureIndex}},
    global_session_controls::HdRemoteMotionFrontier,
    global_vegetation_icicles::owner_tree_bank::VerifiedOwnerTreeBank,
    global_world_time::WorldTimeSnapshot,
    preview_world_support::{NormalHomebasePlan,HOMEBASE_MODEL_PATH},
};
use std::{collections::{BTreeMap,BTreeSet},fs,path::{Path,PathBuf},sync::Arc,time::SystemTime};

const NATURE_SOURCES:usize=132;
const STRUCTURE_SOURCES:usize=49;
const MAX_SOURCE_NODES:usize=8192;
const MAX_SOURCE_MESHES:usize=512;
const MAX_SOURCE_IMAGE_DEPS:usize=32;
const MAX_TRACKED_IDS:usize=16384;
const MAX_TRACKED_IMAGE_FILES:usize=4096;
const MAX_EVENTS:usize=16384;
const MAX_LIVE_TAGS:usize=32768;
const MAX_LIVE_ANIMATIONS:usize=2048;
const MAX_STEP_VERTICES:usize=4096;
const MAX_STEP_TOTAL_VERTICES:usize=65536;
const MAX_PARENT_DEPTH:usize=64;
const STEP_PAD_M:f32=0.005;

#[derive(Clone,Debug,Eq,PartialEq)]
struct Selected{
    world:replica::WorldIdentity,root:PathBuf,plan:Vec<u8>,bank_tag:u64
}
fn selected(world:&World)->Option<Selected>{
    let book=world.get_resource::<native_book::NativeBookController>()?;
    let play=world.get_resource::<NativeSessionPlay>()?;
    let (identity,plan,tag)=native_homebase::selected_hd_network_binding(world,play)?;
    let owner=world.get_resource::<ExtendedSessionOwner>()?;
    if !book.hd_remote_movement_enabled()||play.bridge.role()!=SessionRole::Host||play.bridge.hd_network_quarantined()
        ||play.fatal_visual||play.bridge.fault().is_some()||play.controls.fault().is_some()||owner.fault().is_some()
        ||owner.world_identity()!=identity||owner.hd_network_scene_selection()!=Some((plan,tag))
        ||owner.industry().is_some()||owner.fleet_profile().is_some()||owner.station_selection().is_some()
        ||owner.storage_power_enabled()||owner.jetpack_selected(){return None;}
    Some(Selected{world:identity,root:play.root.clone(),plan:plan.to_vec(),bank_tag:tag})
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct FileStamp{len:u64,modified:SystemTime}
fn file_stamp(path:&Path)->Result<FileStamp,String>{
    let m=fs::metadata(path).map_err(|e|format!("original optical dependency metadata: {e}"))?;
    if !m.is_file()||m.len()==0{return Err("original optical dependency is not a regular nonempty file".into());}
    Ok(FileStamp{len:m.len(),modified:m.modified().map_err(|e|e.to_string())?})
}
#[derive(Default)]
struct SourceAudit{
    paths:BTreeSet<PathBuf>,worlds:BTreeSet<AssetId<WorldAsset>>,meshes:BTreeSet<AssetId<Mesh>>,
    materials:BTreeSet<AssetId<StandardMaterial>>,images:BTreeSet<AssetId<Image>>,
    image_paths:BTreeSet<PathBuf>,image_files:BTreeMap<PathBuf,FileStamp>,
}
struct SourceAuditRow{
    path:PathBuf,scene:AssetId<WorldAsset>,meshes:BTreeSet<AssetId<Mesh>>,
    materials:BTreeSet<AssetId<StandardMaterial>>,images:BTreeSet<AssetId<Image>>,
    image_paths:BTreeSet<PathBuf>,image_files:BTreeMap<PathBuf,FileStamp>,
}
/// The default real native renderer installs the new ice palette, not
/// merely an optional screenshot effect. Require its actually loaded current
/// terms and both installed material handles; no absent/unknown ice bypass.
/// The cold exclusion bounds cover EVERY thickness accepted by the pinned
/// settings recipe, not just the current Low/Medium/High appearance.
#[derive(Clone,Copy,Debug,PartialEq)]
struct ActiveIceOpticalStamp{
    settings:IceSettings,level:usize,near:AssetId<IceMaterial>,distant:AssetId<IceMaterial>,shader:AssetId<Shader>,
}
fn active_ice_stamp(world:&World)->Option<ActiveIceOpticalStamp>{
    let p=world.get_resource::<IcePalette>()?;
    p.settings.validate().ok()?;
    if p.level>=3||p.near.id()==p.distant.id()||[p.settings.baum_m,p.settings.fels_m,p.settings.haus_m]
        .into_iter().any(|m|!m.is_finite()||f64::from(m)>ICE_SKIN_MAX_MODEL_M){return None;}
    let materials=world.get_resource::<Assets<IceMaterial>>()?;
    let shaders=world.get_resource::<Assets<Shader>>()?;
    let server=world.get_resource::<AssetServer>()?;
    let shader_path=server.get_path(p.shader.id())?;
    if !materials.contains(p.near.id())||!materials.contains(p.distant.id())||!shaders.contains(p.shader.id())
        ||shader_path.source().as_str().is_some()||shader_path.label().is_some()
        ||shader_path.path()!=Path::new("forest_preview/ice_shell.wesl")||!server.is_loaded_with_dependencies(p.shader.id()){
        return None;
    }
    Some(ActiveIceOpticalStamp{settings:p.settings,level:p.level,near:p.near.id(),distant:p.distant.id(),shader:p.shader.id()})
}
fn source_path<A:bevy::asset::Asset>(server:&AssetServer,id:AssetId<A>,expected:&Path,
    label:impl FnOnce(&str)->bool)->bool{
    server.get_path(id).is_some_and(|p|p.source().as_str().is_none()&&p.path()==expected
        &&p.label().is_some_and(label))
}
fn primitive_label(label:&str)->bool{
    label.strip_prefix("Mesh").and_then(|x|x.split_once("/Primitive"))
        .is_some_and(|(m,p)|!m.is_empty()&&!p.is_empty()&&m.bytes().all(|b|b.is_ascii_digit())&&p.bytes().all(|b|b.is_ascii_digit()))
}
fn material_label(label:&str)->bool{
    // Bevy 0.20.1 GltfAssetLabel names the source GltfMaterial; the PBR
    // extension registers the actual imported StandardMaterial as {label}/std.
    let Some(label)=label.strip_suffix("/std")else{return false;};
    if label=="DefaultMaterial"{return true;}
    label.strip_prefix("Material").is_some_and(|x|{
        let n=x.strip_suffix(" (inverted)").unwrap_or(x);
        !n.is_empty()&&n.bytes().all(|b|b.is_ascii_digit())
    })
}
fn image_path(world:&World,root:&Path,path:&Path,id:AssetId<Image>)->Result<(PathBuf,Option<(PathBuf,FileStamp)>),String>{
    let server=world.get_resource::<AssetServer>().ok_or("actual optical AssetServer missing")?;
    if !world.get_resource::<Assets<Image>>().ok_or("actual optical images missing")?.contains(id)||!server.is_loaded_with_dependencies(id){
        return Err("actual original material image dependency unavailable".into());
    }
    let p=server.get_path(id).ok_or("actual original material image path absent")?;
    if p.source().as_str().is_some(){return Err("foreign original source image AssetServer".into());}
    if p.path()==path{
        let label=p.label().ok_or("original embedded image source label missing")?;
        if label.strip_prefix("Texture").is_none_or(|n|n.is_empty()||!n.bytes().all(|b|b.is_ascii_digit())){
            return Err("foreign embedded image source label".into());
        }
        // GLB exact bytes already pinned by the source builders.
        return Ok((p.path().to_path_buf(),None));
    }
    // Actual external material image is a local selected root dependency.
    // The full geometry envelope includes even transparent original source
    // triangles; no image alpha is ever used to infer a clear corridor.
    if p.path().is_absolute()||p.label().is_some(){return Err("foreign external original image path".into());}
    let real=root.join(p.path()).canonicalize().map_err(|e|format!("original material image path: {e}"))?;
    if !real.starts_with(root){return Err("original material image escapes selected asset root".into());}
    Ok((p.path().to_path_buf(),Some((real.clone(),file_stamp(&real)?))))
}
/// One actual imported original source graph, never a scene instance.
/// Validate every mesh's true source label and actual loaded StandardMaterial
/// plus ALL its feature-gated image dependencies, as the existing decor
/// asset gate does. No strong extra material/image/mesh handles are kept.
fn audit_loaded(world:&World,root:&Path,path:&Path,handle:&Handle<WorldAsset>)->Result<SourceAuditRow,String>{
    let server=world.get_resource::<AssetServer>().ok_or("actual optical AssetServer missing")?;
    if !source_path(server,handle.id(),path,|l|l=="Scene0")||!server.is_loaded_with_dependencies(handle.id()){
        return Err("actual original optical Scene0 changed/not ready".into());
    }
    let graph=&world.get_resource::<Assets<WorldAsset>>().and_then(|a|a.get(handle)).ok_or("actual original optical scene absent")?.world;
    let mut query=graph.try_query::<(Entity,Option<&Mesh3d>,Option<&MeshMaterial3d<StandardMaterial>>)>()
        .ok_or("actual original optical graph query unavailable")?;
    let materials=world.get_resource::<Assets<StandardMaterial>>().ok_or("actual original materials missing")?;
    let meshes=world.get_resource::<Assets<Mesh>>().ok_or("actual original meshes missing")?;
    let mut out=SourceAuditRow{path:path.to_path_buf(),scene:handle.id(),meshes:BTreeSet::new(),materials:BTreeSet::new(),
        images:BTreeSet::new(),image_paths:BTreeSet::new(),image_files:BTreeMap::new()};
    let mut nodes=0usize;let mut parts=0usize;
    for (entity,mesh,material) in query.iter(graph){
        nodes+=1;
        // An original frost/plant scene may never register AnimationPlayer
        // in its isolated WorldAsset graph. Per-entity lookup handles that
        // genuine absence without making an optional QueryState fail.
        if nodes>MAX_SOURCE_NODES||graph.get::<AnimationPlayer>(entity).is_some_and(|p|p.playing_animations().next().is_some()){
            return Err("unbounded original source graph/active authored clip".into());
        }
        let Some(mesh)=mesh else{continue;};
        parts+=1;
        if parts>MAX_SOURCE_MESHES||!source_path(server,mesh.0.id(),path,primitive_label)||meshes.get(&mesh.0).is_none(){
            return Err("actual original optical mesh path/budget differs".into());
        }
        let mat=material.ok_or("actual original mesh material missing")?;
        if !source_path(server,mat.0.id(),path,material_label)||!server.is_loaded_with_dependencies(mat.0.id()){
            return Err("actual original mesh material source differs".into());
        }
        let actual=materials.get(&mat.0).ok_or("actual original material absent")?;
        out.meshes.insert(mesh.0.id());
        if !out.materials.insert(mat.0.id()){continue;}
        let mut deps=BTreeSet::new();let mut valid=true;let mut count=0usize;
        actual.visit_dependencies(&mut |id|{
            count+=1;
            if count>MAX_SOURCE_IMAGE_DEPS{valid=false;return;}
            if let Ok(image)=id.try_typed::<Image>(){deps.insert(image);}else{valid=false;}
        });
        if !valid{return Err("unexpected/unbounded original material dependency".into());}
        for image in deps{
            if out.images.insert(image){
                let (asset,file)=image_path(world,root,path,image)?;
                out.image_paths.insert(asset);
                if let Some((file,stamp))=file{
                    if out.image_files.insert(file,stamp).is_some_and(|old|old!=stamp){
                        return Err("original image dependency changed during source capture".into());
                    }
                }
            }
        }
    }
    if nodes==0||parts==0||out.meshes.is_empty()||out.materials.is_empty(){
        return Err("empty original optical source graph".into());
    }
    Ok(out)
}
impl SourceAudit{
    fn add(&mut self,row:SourceAuditRow)->Result<(),String>{
        if self.paths.contains(&row.path)||self.worlds.contains(&row.scene)
            ||self.paths.len()>=NATURE_SOURCES+STRUCTURE_SOURCES
            ||self.meshes.len()+row.meshes.difference(&self.meshes).count()>MAX_TRACKED_IDS
            ||self.materials.len()+row.materials.difference(&self.materials).count()>MAX_TRACKED_IDS
            ||self.images.len()+row.images.difference(&self.images).count()>MAX_TRACKED_IDS
            ||self.image_paths.len()+row.image_paths.difference(&self.image_paths).count()>MAX_TRACKED_IMAGE_FILES
            ||self.image_files.len()+row.image_files.keys().filter(|p|!self.image_files.contains_key(*p)).count()>MAX_TRACKED_IMAGE_FILES{
            return Err("duplicate/unbounded original optical dependency inventory".into());
        }
        for (file,stamp) in &row.image_files{
            if self.image_files.get(file).is_some_and(|old|old!=stamp)||file_stamp(file)?!=*stamp{
                return Err("actual external original material dependency changed".into());
            }
        }
        self.paths.insert(row.path);self.worlds.insert(row.scene);self.meshes.extend(row.meshes);
        self.materials.extend(row.materials);self.images.extend(row.images);self.image_paths.extend(row.image_paths);
        self.image_files.extend(row.image_files);Ok(())
    }
    fn files_unchanged(&self)->bool{self.image_files.iter().all(|(p,s)|file_stamp(p).ok()==Some(*s))}
    fn path_known(&self,path:&Path)->bool{
        self.paths.contains(path)||self.image_paths.contains(path)||VerifiedOwnerTreeBank::known_path(path)
    }
}
enum Stage{
    Idle,Nature(OriginalNatureEnvelopeBuilder),Structures(OriginalStructureEnvelopeBuilder),
    StructuresReady,Placements(OriginalWorldStructureBuilder),Ready,Fault,
}
struct PendingSource{path:PathBuf,handle:Handle<WorldAsset>}
#[derive(Resource)]
pub(super) struct NativePeerOpticalSources{
    selected:Option<Selected>,generation:Arc<()>,asset_events_epoch:u64,stage:Stage,pending:Option<PendingSource>,
    audit:SourceAudit,last_frame:Option<u32>,error:Option<String>,poisoned:bool,event_frontier:Option<[usize;4]>,
    owns_nature:Option<usize>,owns_structures:Option<usize>,owns_placements:Option<usize>,
    terrain:Option<Arc<ForestTerrain>>,layout:Option<Arc<ForestLayout>>,
}
impl Default for NativePeerOpticalSources{
    fn default()->Self{Self{selected:None,generation:Arc::new(()),asset_events_epoch:0,stage:Stage::Idle,pending:None,
        audit:SourceAudit::default(),last_frame:None,error:None,poisoned:false,event_frontier:None,
        owns_nature:None,owns_structures:None,owns_placements:None,terrain:None,layout:None}}
}
fn resource_address<R:Resource>(world:&World)->Option<usize>{world.get_resource::<R>().map(|r|r as *const R as usize)}
impl NativePeerOpticalSources{
    fn owns_current_sources(&self,world:&World)->bool{
        self.owns_nature.is_some_and(|p|resource_address::<VerifiedOriginalNatureEnvelopes>(world)==Some(p))
            &&self.owns_structures.is_some_and(|p|resource_address::<VerifiedOriginalStructureEnvelopes>(world)==Some(p))
            &&self.owns_placements.is_some_and(|p|resource_address::<OriginalWorldStructureIndex>(world)==Some(p))
    }
    fn revoke(&mut self,message:String,poisoned:bool){
        self.stage=Stage::Fault;self.pending=None;self.error=Some(message);self.poisoned|=poisoned;
        self.generation=Arc::new(());
    }
    fn reset(&mut self,world:&mut World){
        // Sole installer: never remove an independently existing source
        // resource that this worker did not publish.
        if self.owns_placements.is_some_and(|p|resource_address::<OriginalWorldStructureIndex>(world)==Some(p)){world.remove_resource::<OriginalWorldStructureIndex>();}
        if self.owns_structures.is_some_and(|p|resource_address::<VerifiedOriginalStructureEnvelopes>(world)==Some(p)){world.remove_resource::<VerifiedOriginalStructureEnvelopes>();}
        if self.owns_nature.is_some_and(|p|resource_address::<VerifiedOriginalNatureEnvelopes>(world)==Some(p)){world.remove_resource::<VerifiedOriginalNatureEnvelopes>();}
        let poisoned=self.poisoned;let error=self.error.take().filter(|_|poisoned);
        *self=Self::default();self.poisoned=poisoned;self.error=error;
        if poisoned{self.stage=Stage::Fault;}
    }
    fn request(&mut self,world:&World,path:PathBuf)->Result<(),String>{
        if self.pending.is_some(){return Err("competing original optical source load".into());}
        let handle=world.get_resource::<AssetServer>().ok_or("actual optical AssetServer missing")?.load(GltfAssetLabel::Scene(0).from_asset(path.clone()));
        self.pending=Some(PendingSource{path,handle});Ok(())
    }
    fn pending_ready(&self,world:&World)->Result<bool,String>{
        let p=self.pending.as_ref().ok_or("actual original optical source request missing")?;
        let server=world.get_resource::<AssetServer>().ok_or("actual optical AssetServer missing")?;
        if matches!(server.get_load_state(p.handle.id()),Some(LoadState::Failed(_)))
            ||matches!(server.get_recursive_dependency_load_state(p.handle.id()),Some(RecursiveDependencyLoadState::Failed(_))){
            return Err(format!("actual original optical source failed: {}",p.path.display()));
        }
        Ok(server.is_loaded_with_dependencies(p.handle.id()))
    }
}
/// Explicit opt-in only. This function is not called by current entry or
/// default startup. Future central schedules prepare after current actual
/// remote motion and original scene publication; no automatic registration
/// of another renderer, authority, input or new optical grant here.
pub(super) fn install(app:&mut App)->Result<(),String>{
    if app.world().contains_resource::<NativePeerOpticalSources>()
        ||app.world().contains_resource::<VerifiedOriginalNatureEnvelopes>()
        ||app.world().contains_resource::<VerifiedOriginalStructureEnvelopes>()
        ||app.world().contains_resource::<OriginalWorldStructureIndex>(){
        return Err("competing native original optical source owner".into());
    }
    app.init_resource::<NativePeerOpticalSources>().add_systems(PreUpdate,watch_sources);
    Ok(())
}
pub(super) fn clear(world:&mut World){
    if world.contains_resource::<NativePeerOpticalSources>(){
        world.resource_scope(|w,mut state:Mut<NativePeerOpticalSources>|state.reset(w));
    }
}
fn original_namespace(path:&Path)->bool{
    path==Path::new(HOMEBASE_MODEL_PATH)||path.starts_with("forest/nature")||path.starts_with("forest/claude/villages")
        ||path.starts_with("forest/texturen")||path.starts_with("forest/claude/texturen")
}
fn message_end<M:bevy::ecs::message::Message>(m:&bevy::ecs::message::Messages<M>)->Option<usize>{
    m.oldest_message_count().checked_add(m.len())
}
fn asset_event_frontier(world:&World)->Option<[usize;4]>{
    Some([message_end(world.get_resource::<bevy::ecs::message::Messages<AssetEvent<WorldAsset>>>()?)?,
        message_end(world.get_resource::<bevy::ecs::message::Messages<AssetEvent<Mesh>>>()?)?,
        message_end(world.get_resource::<bevy::ecs::message::Messages<AssetEvent<StandardMaterial>>>()?)?,
        message_end(world.get_resource::<bevy::ecs::message::Messages<AssetEvent<Image>>>()?)?])
}
fn watch_sources(mut state:ResMut<NativePeerOpticalSources>,server:Res<AssetServer>,
    mut nature:Option<ResMut<VerifiedOriginalNatureEnvelopes>>,mut structures:Option<ResMut<VerifiedOriginalStructureEnvelopes>>,
    mut scenes:MessageReader<AssetEvent<WorldAsset>>,mut meshes:MessageReader<AssetEvent<Mesh>>,
    mut materials:MessageReader<AssetEvent<StandardMaterial>>,mut images:MessageReader<AssetEvent<Image>>,
    scene_events:Res<bevy::ecs::message::Messages<AssetEvent<WorldAsset>>>,
    mesh_events:Res<bevy::ecs::message::Messages<AssetEvent<Mesh>>>,
    material_events:Res<bevy::ecs::message::Messages<AssetEvent<StandardMaterial>>>,
    image_events:Res<bevy::ecs::message::Messages<AssetEvent<Image>>>){
    state.event_frontier=message_end(&scene_events).zip(message_end(&mesh_events))
        .zip(message_end(&material_events)).zip(message_end(&image_events)).map(|(((a,b),c),d)|[a,b,c,d]);
    if scenes.len()>MAX_EVENTS||meshes.len()>MAX_EVENTS||materials.len()>MAX_EVENTS||images.len()>MAX_EVENTS{
        scenes.clear();meshes.clear();materials.clear();images.clear();
        if let Some(v)=nature.as_mut(){v.invalidate();}if let Some(v)=structures.as_mut(){v.invalidate();}
        state.revoke("original optical asset event frontier exceeds bound".into(),true);return;
    }
    let mut changed=false;
    for ev in scenes.read(){match *ev{
        AssetEvent::Modified{id}=>changed|=state.audit.worlds.contains(&id)
            ||server.get_path(id).is_some_and(|p|original_namespace(p.path())||state.audit.path_known(p.path())),
        // Intentional release of a captured source handle may unload it.
        // Removal of our one actually pending strong source is NOT normal.
        AssetEvent::Removed{id}=>changed|=state.pending.as_ref().is_some_and(|p|p.handle.id()==id),_=>{}
    }}
    for ev in meshes.read(){if let AssetEvent::Modified{id}=*ev{
        changed|=state.audit.meshes.contains(&id)||server.get_path(id).is_some_and(|p|original_namespace(p.path())||state.audit.path_known(p.path()));
    }}
    for ev in materials.read(){if let AssetEvent::Modified{id}=*ev{
        changed|=state.audit.materials.contains(&id)||server.get_path(id).is_some_and(|p|original_namespace(p.path())||state.audit.path_known(p.path()));
    }}
    for ev in images.read(){if let AssetEvent::Modified{id}=*ev{
        changed|=state.audit.images.contains(&id)||server.get_path(id).is_some_and(|p|original_namespace(p.path())||state.audit.path_known(p.path()));
    }}
    if changed{
        state.asset_events_epoch=state.asset_events_epoch.saturating_add(1);
        if let Some(v)=nature.as_mut(){v.invalidate();}if let Some(v)=structures.as_mut(){v.invalidate();}
        state.revoke("actual original optical asset changed; fresh verified source session required".into(),true);
    }
}
/// One actual prep operation per real render-frame counter. No startup
/// blocking all-sources import; no work before the selected Host actually
/// has a current remote motion frontier. Ordinary missing scene/source
/// remains Loading, not a gameplay fault or a phantom permission.
pub(super) fn prepare(world:&mut World){
    if !world.contains_resource::<NativePeerOpticalSources>(){return;}
    world.resource_scope(|w,mut state:Mut<NativePeerOpticalSources>|{
        let Some(frame)=w.get_resource::<FrameCount>().map(|n|n.0)else{return;};
        if state.last_frame==Some(frame){return;}state.last_frame=Some(frame);
        let selected=selected(w);
        if state.selected.is_some()&&state.selected!=selected{state.reset(w);state.last_frame=Some(frame);}
        let Some(selected)=selected else{return;};
        if state.poisoned||matches!(&state.stage,Stage::Fault|Stage::Ready){return;}
        if native_hd_network_activation::remote_motion_read(w).is_none(){return;}
        if state.selected.is_none(){
            if w.contains_resource::<VerifiedOriginalNatureEnvelopes>()||w.contains_resource::<VerifiedOriginalStructureEnvelopes>()
                ||w.contains_resource::<OriginalWorldStructureIndex>(){
                state.revoke("competing actual native original optical source resources".into(),false);return;
            }
            let Some(view)=w.get_resource::<WorldView>()else{return;};
            state.terrain=Some(view.terrain.clone());state.layout=Some(view.layout.clone());
            state.selected=Some(selected.clone());state.generation=Arc::new(());
        }
        let result=prepare_one(w,&mut state,&selected);
        if let Err(error)=result{state.revoke(error,false);}
    });
}
fn prepare_one(world:&mut World,state:&mut NativePeerOpticalSources,selected:&Selected)->Result<(),String>{
    let view=world.get_resource::<WorldView>().ok_or("actual selected original terrain/layout absent")?;
    if state.terrain.as_ref().is_none_or(|t|!Arc::ptr_eq(t,&view.terrain))
        ||state.layout.as_ref().is_none_or(|l|!Arc::ptr_eq(l,&view.layout)){
        return Err("actual selected original optical terrain/layout owner replaced".into());
    }
    // Canonical root checked by both original source banks; external image
    // file stamps below refer to this actual selected asset root only.
    let root=selected.root.canonicalize().map_err(|e|e.to_string())?;
    let stage=std::mem::replace(&mut state.stage,Stage::Idle);
    let next=match stage{
        Stage::Idle=>Stage::Nature(OriginalNatureEnvelopeBuilder::begin(world,&root)?),
        Stage::Nature(mut builder)=>{
            if state.pending.is_none(){
                let (_,_,path)=builder.next().ok_or("actual original nature source list exhausted unexpectedly")?;
                let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("actual original nature bank absent")?;
                if !bank.unchanged_file(&path){return Err("actual original nature source stamp changed".into());}
                state.request(world,path)?;Stage::Nature(builder)
            }else if !state.pending_ready(world)?{Stage::Nature(builder)}
            else{
                let pending=state.pending.as_ref().ok_or("actual pending nature source absent")?;
                let audit=audit_loaded(world,&root,&pending.path,&pending.handle)?;
                builder.capture_loaded(world,&pending.handle)?;state.audit.add(audit)?;
                state.pending=None; // drop only this worker's one strong handle
                if builder.remaining()==0{
                    let verified=builder.finish(world)?;
                    if world.contains_resource::<VerifiedOriginalNatureEnvelopes>(){return Err("competing original nature envelope publication".into());}
                    world.insert_resource(verified);state.owns_nature=resource_address::<VerifiedOriginalNatureEnvelopes>(world);
                    Stage::Structures(OriginalStructureEnvelopeBuilder::begin(world,&root)?)
                }else{Stage::Nature(builder)}
            }
        }
        Stage::Structures(mut builder)=>{
            if state.pending.is_none(){
                let path=PathBuf::from(builder.prepare_next(world)?);
                state.request(world,path)?;Stage::Structures(builder)
            }else if !state.pending_ready(world)?{Stage::Structures(builder)}
            else{
                let pending=state.pending.as_ref().ok_or("actual pending structure source absent")?;
                let audit=audit_loaded(world,&root,&pending.path,&pending.handle)?;
                builder.capture_loaded(world,&pending.handle)?;state.audit.add(audit)?;
                state.pending=None;
                if builder.remaining()==0{
                    let verified=builder.finish(world)?;
                    if state.audit.paths.len()!=NATURE_SOURCES+STRUCTURE_SOURCES||!state.audit.files_unchanged(){
                        return Err("complete original material source inventory/stamps required".into());
                    }
                    if world.contains_resource::<VerifiedOriginalStructureEnvelopes>(){return Err("competing original structure envelope publication".into());}
                    world.insert_resource(verified);state.owns_structures=resource_address::<VerifiedOriginalStructureEnvelopes>(world);
                    // Placement preparation requires the actual visible
                    // selected original Base plan; wait for its own owner.
                    Stage::StructuresReady
                }else{Stage::Structures(builder)}
            }
        }
        Stage::StructuresReady=>{
            let play=world.get_resource::<NativeSessionPlay>().ok_or("actual selected Host absent")?;
            if let Some(plan)=native_homebase::ready_plan_network(world,play){
                let owner=world.get_resource::<ExtendedSessionOwner>().ok_or("actual selected Host owner absent")?;
                let terrain=state.terrain.as_ref().ok_or("actual optical terrain missing")?.clone();
                let layout=state.layout.as_ref().ok_or("actual optical layout missing")?.clone();
                Stage::Placements(OriginalWorldStructureBuilder::begin(world,&play.bridge,owner,terrain,layout,plan)?)
            }else{Stage::StructuresReady}
        }
        Stage::Placements(mut builder)=>{
            let play=world.get_resource::<NativeSessionPlay>().ok_or("actual selected Host absent")?;
            if let Some(plan)=native_homebase::ready_plan_network(world,play){
                let owner=world.get_resource::<ExtendedSessionOwner>().ok_or("actual selected Host owner absent")?;
                builder.step(world,&play.bridge,owner,plan)?;
                if builder.remaining()==0{
                    let index=builder.finish(world,&play.bridge,owner,plan)?;
                    if world.contains_resource::<OriginalWorldStructureIndex>(){return Err("competing original structure world publication".into());}
                    world.insert_resource(index);state.owns_placements=resource_address::<OriginalWorldStructureIndex>(world);Stage::Ready
                }else{Stage::Placements(builder)}
            }else{Stage::Placements(builder)}
        }
        Stage::Ready=>Stage::Ready,
        Stage::Fault=>Stage::Fault,
    };
    state.stage=next;Ok(())
}


fn visible(world:&World,e:Entity)->bool{
    world.get_entity(e).is_ok()&&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
        &&!world.get::<Visibility>(e).is_some_and(|v|*v==Visibility::Hidden)
}
fn ancestor(world:&World,mut e:Entity,mut matches:impl FnMut(Entity)->bool)->Option<Entity>{
    for _ in 0..MAX_PARENT_DEPTH{
        if matches(e){return Some(e);}
        e=world.get::<ChildOf>(e)?.parent();
    }
    None
}
fn base_root(world:&World)->Option<Entity>{
    let mut query=world.try_query::<(Entity,&SolidSceneRoot,&WorldAssetRoot)>()?;
    let server=world.get_resource::<AssetServer>()?;let mut found=None;
    for (e,_,h) in query.iter(world){
        if visible(world,e)&&source_path(server,h.0.id(),Path::new(HOMEBASE_MODEL_PATH),|l|l=="Scene0"){
            if found.replace(e).is_some()||!server.is_loaded_with_dependencies(h.0.id())
                ||!world.get_resource::<WorldInstanceSpawner>()?.instance_is_ready(**world.get::<WorldInstance>(e)?){
                return None;
            }
        }
    }
    found
}
fn original_pose(world:&World,root:Entity,expected:DecorBodyPose,frame:LocalFrame)->bool{
    world.get::<DecorBodyPose>(root).is_some_and(|p|p.origin==expected.origin&&p.x==expected.x&&p.y==expected.y
        &&p.z==expected.z&&p.scale==expected.scale)
        &&world.get::<GlobalTransform>(root).is_some_and(|t|
            native_homebase::propagated_affine_matches(t.affine(),expected.transform(frame).compute_affine()))
}
fn scene_original_path(world:&World,scene:Entity,desc:DecorScene,expected:&Path,audit:&SourceAudit)->bool{
    let Some(h)=world.get::<WorldAssetRoot>(scene)else{return false;};
    let Some(server)=world.get_resource::<AssetServer>()else{return false;};
    let Some(spawner)=world.get_resource::<WorldInstanceSpawner>()else{return false;};
    audit.paths.contains(expected)&&world.get::<DecorScene>(scene).copied().is_some_and(|d|d.id==desc.id&&d.lod==desc.lod&&d.frost==desc.frost)
        &&visible(world,scene)&&source_path(server,h.0.id(),expected,|l|l=="Scene0")
        &&server.is_loaded_with_dependencies(h.0.id())
        &&world.get::<WorldInstance>(scene).is_some_and(|id|spawner.instance_is_ready(**id))
}
fn original_expected_path(view:&WorldView,resident:&DecorResident,desc:DecorScene)->Option<PathBuf>{
    if resident.id()!=desc.id{return None;}
    Some(match &resident.anchor{
        DecorAnchor::Vegetation(a) if !desc.frost=>PathBuf::from(nature_path(a,desc.lod)),
        DecorAnchor::Building(b)=>{
            let actual=view.support.buildings().find(|row|row.id==b.id&&row.model==b.model)?;
            let (base,frost)=building_paths(actual.model,desc.lod);
            PathBuf::from(if desc.frost{frost}else{base})
        }
        _=>return None,
    })
}
fn expected_root_pose(view:&WorldView,resident:&DecorResident)->Option<DecorBodyPose>{
    match &resident.anchor{
        DecorAnchor::Vegetation(anchor)=>DecorBodyPose::plant(anchor,&view.terrain).ok(),
        DecorAnchor::Building(b)=>{
            let actual=view.support.buildings().find(|row|row.id==b.id&&row.model==b.model)?;
            Some(DecorBodyPose{origin:actual.frame.origin,x:actual.frame.right,y:actual.frame.up,z:actual.frame.back,scale:Vec3::ONE})
        }
        _=>None,
    }
}
/// Actual generated approach geometry belongs to the exact current
/// canonical building. Check its bounded real CPU vertices in that
/// building-local chart; an arbitrary unregistered mesh with a step name
/// is not enough. This is a rare separate small generated subset, never
/// a re-scan of all original mesh vertices.
fn exact_approach(world:&World,e:Entity,id:DecorId,root:Entity,view:&WorldView,
    meshes:&Assets<Mesh>,budget:&mut usize)->bool{
    let DecorId::Building(id)=id else{return false;};
    let Some(b)=view.support.buildings().find(|row|row.id==id)else{return false;};
    if world.get::<ChildOf>(e).map(ChildOf::parent)!=Some(root){return false;}
    let (Some(local),Some(actual),Some(root_world),Some(h))=(world.get::<Transform>(e),world.get::<GlobalTransform>(e),
        world.get::<GlobalTransform>(root),world.get::<Mesh3d>(e))else{return false;};
    let at=local.compute_affine();
    if !native_homebase::propagated_affine_matches(actual.affine(),root_world.affine()*at){return false;}
    let Some(mesh)=meshes.get(&h.0)else{return false;};
    let Ok(VertexAttributeValues::Float32x3(p))=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)else{return false;};
    if p.is_empty()||p.len()>MAX_STEP_VERTICES||p.len()>*budget{return false;}*budget-=p.len();
    let mut lo=Vec3::splat(f32::INFINITY);let mut hi=Vec3::splat(f32::NEG_INFINITY);
    for &p in p{
        let p=at.transform_point3(Vec3::from_array(p));if !p.is_finite(){return false;}
        lo=lo.min(p);hi=hi.max(p);
    }
    b.approach.iter().any(|s|{
        let [x0,x1,y0,y1,z0,z1]=s.bounds;
        let low=Vec3::new(x0 as f32,y0 as f32,z0 as f32)-Vec3::splat(STEP_PAD_M);
        let high=Vec3::new(x1 as f32,y1 as f32,z1 as f32)+Vec3::splat(STEP_PAD_M);
        lo.cmpge(low).all()&&hi.cmple(high).all()
    })
}
/// Recognize actual current contact-source topology; this is deliberately
/// not original ray clearance and does not synthesize a remote scene.
/// Derivative vegetation/frost meshes must carry the real existing
/// ownership and current frame witness; unknown visible solids deny.
fn live_contact_sources(world:&World,view:&WorldView,frame:LocalFrame,
    state:&NativePeerOpticalSources,marks:ObjectPresentationStamp,ice:ActiveIceOpticalStamp)->Result<usize,String>{
    let bridge=world.get_resource::<GlobalDecorBridge>().ok_or("actual original decor bridge absent")?;
    let decor=bridge.decor();
    let base=base_root(world).ok_or("actual unique visible original Base source absent")?;
    let mut residents=BTreeMap::new();
    for row in decor.residents(){
        if residents.len()>=MAX_SOURCE_NODES||residents.insert(row.id(),row).is_some(){
            return Err("unbounded/duplicate actual current original decor placement".into());
        }
    }
    // Explicit no arbitrary authored animation on the actual world-source
    // scene hierarchies. Existing pure cosmetic smoke contact exclusion is
    // respected; we still deny an active authored clip on any original
    // source rather than guessing its translation/scale envelope.
    if let Some(mut animations)=world.try_query::<(Entity,&AnimationPlayer)>(){
        let mut anim_count=0usize;
        for (e,p) in animations.iter(world){
            anim_count+=1;if anim_count>MAX_LIVE_ANIMATIONS{return Err("actual animation inventory budget exceeded".into());}
            if p.playing_animations().next().is_some()&&ancestor(world,e,|n|n==base||world.get::<DecorScene>(n).is_some()).is_some(){
                return Err("actual original optical source has active authored animation".into());
            }
        }
    }
    let meshes=world.get_resource::<Assets<Mesh>>().ok_or("actual visible optics meshes missing")?;
    let materials=world.get_resource::<Assets<StandardMaterial>>().ok_or("actual visible optics materials missing")?;
    let images=world.get_resource::<Assets<Image>>().ok_or("actual visible optics images missing")?;
    let server=world.get_resource::<AssetServer>().ok_or("actual visible optics AssetServer missing")?;
    let mut tagged=world.try_query::<(Entity,&SceneContactTag,&Mesh3d,Option<&InheritedVisibility>,Option<&GlobalTransform>)>()
        .ok_or("actual contact topology query unavailable")?;
    let mut total=0usize;let mut recognized=0usize;let mut step_budget=MAX_STEP_TOTAL_VERTICES;
    // Cache the real stable root/source topology per actual scene; do not
    // repeat a canonical placement/AssetServer proof for every primitive.
    let mut scene_paths:BTreeMap<Entity,(DecorId,PathBuf)>=BTreeMap::new();
    let mut ice_passes=BTreeSet::new();
    let visuals=world.get_resource::<NativeObjectVisuals>().ok_or("actual ice coating owner missing")?;
    if active_ice_stamp(world)!=Some(ice){return Err("actual ice source changed before native census".into());}
    for (e,tag,mesh,v,global) in tagged.iter(world){
        total+=1;if total>MAX_LIVE_TAGS{return Err("actual contact topology query budget exceeded".into());}
        if *tag==SceneContactTag::Ignore||v.is_some_and(|v|!v.get()){continue;}
        if v.is_none()||global.is_none_or(|t|!t.affine().is_finite())||meshes.get(&mesh.0).is_none(){
            return Err("actual visible optical contact lacks current geometry".into());
        }
        if matches!(*tag,SceneContactTag::SnowSurface(x)|SceneContactTag::ShaderVertexAlpha(x) if x!=e.to_bits()){
            return Err("actual visible optical contact token differs".into());
        }
        // This is the actual new original-derived skin, with its own
        // ExtendedMaterial near/far passes in root coordinates. Do not treat
        // it as an ordinary static StandardMaterial primitive and do not
        // ignore it because its own near pass is translucent.
        if world.get::<IceFrostAttachment>(e).is_some(){
            let (g,main,paired,far)=visuals.buildings.optical_ice_read(world,e,frame,marks)
                .ok_or("actual ice attachment no longer belongs to the confirmed current coating")?;
            let row=residents.get(&g.id).ok_or("actual ice original canonical resident missing")?;
            let presence=decor.presence(g.id).ok_or("actual ice original source presence absent")?;
            if presence.root!=g.root||presence.visible!=Some(g.lod)||presence.active_main!=Some(main)
                ||presence.active_frost!=paired||!expected_root_pose(view,row).is_some_and(|p|original_pose(world,g.root,p,frame))
                ||!matches!((g.id,g.surface,paired),
                    (DecorId::Vegetation(_),ObjectSurface::VegetationSnow,None)|(DecorId::Building(_),ObjectSurface::BuildingShell,Some(_)))
                ||!ice_passes.insert(e)||!ice_passes.insert(far){
                return Err("foreign current ice source/pose/pass identity".into());
            }
            for (scene,frost) in std::iter::once((main,false)).chain(paired.map(|f|(f,true))){
                let desc=*world.get::<DecorScene>(scene).ok_or("actual ice original source marker absent")?;
                if desc.id!=g.id||desc.lod!=g.lod||desc.frost!=frost{return Err("actual ice original pair differs".into());}
                let path=original_expected_path(view,row,desc).ok_or("actual ice original source path missing")?;
                if !scene_original_path(world,scene,desc,&path,&state.audit){return Err("actual ice original source no longer current".into());}
            }
            recognized+=1;continue;
        }
        let mat=world.get::<MeshMaterial3d<StandardMaterial>>(e).and_then(|h|materials.get(&h.0))
            .ok_or("actual visible optics material absent")?;
        let mut complete=true;let mut deps=0usize;
        mat.visit_dependencies(&mut |id|{
            deps+=1;complete &= deps<=MAX_SOURCE_IMAGE_DEPS&&id.try_typed::<Image>().ok().is_some_and(|id|images.contains(id));
        });
        if !complete{return Err("actual visible optics material dependency unavailable".into());}
        if ancestor(world,e,|n|n==base).is_some(){
            if !source_path(server,mesh.0.id(),Path::new(HOMEBASE_MODEL_PATH),primitive_label){
                return Err("unknown actual Base contact primitive".into());
            }
            recognized+=1;continue;
        }
        if world.get::<DecorApproachStep>(e).is_some(){
            let root=world.get::<ChildOf>(e).map(ChildOf::parent).ok_or("actual approach root absent")?;
            let id=world.get::<DecorIdentity>(root).ok_or("actual approach stable identity absent")?.0;
            let row=residents.get(&id).ok_or("actual approach canonical resident missing")?;
            if !decor.presence(id).is_some_and(|p|p.root==root&&p.visible.is_some())
                ||!expected_root_pose(view,row).is_some_and(|p|original_pose(world,root,p,frame))
                ||!exact_approach(world,e,id,root,view,meshes,&mut step_budget){
                return Err("unknown actual generated approach contact geometry".into());
            }
            recognized+=1;continue;
        }
        let generated=world.get::<VegetationFrostAttachment>(e);
        let scene=if let Some(attachment)=generated{
            if attachment.produced_frame!=frame{return Err("actual generated vegetation contact frame stale".into());}
            let actual=active_geometry(world,e).map_err(|_|"actual generated vegetation source ownership missing")?;
            if actual.surface!=ObjectSurface::VegetationSnow||actual.scene!=attachment.source_scene||actual.id!=attachment.id{
                return Err("foreign actual generated vegetation contact".into());
            }
            actual.scene
        }else{
            ancestor(world,e,|n|world.get::<DecorScene>(n).is_some()).ok_or("unknown visible optical contact source")?
        };
        let desc=*world.get::<DecorScene>(scene).ok_or("actual original decor scene marker missing")?;
        let (id,path)=if let Some((id,path))=scene_paths.get(&scene){(*id,path.clone())}else{
            let row=residents.get(&desc.id).ok_or("canonical actual original decor resident missing")?;
            let presence=decor.presence(desc.id).ok_or("stable actual decor source presence absent")?;
            let expected=original_expected_path(view,row,desc).ok_or("actual decor source path differs")?;
            if presence.visible!=Some(desc.lod)||Some(scene)!=(if desc.frost{presence.active_frost}else{presence.active_main})
                ||!expected_root_pose(view,row).is_some_and(|p|original_pose(world,presence.root,p,frame))
                ||!scene_original_path(world,scene,desc,&expected,&state.audit){
                return Err("actual original decor source/presence/pose differs".into());
            }
            scene_paths.insert(scene,(desc.id,expected.clone()));(desc.id,expected)
        };
        if id!=desc.id{return Err("foreign actual cached scene identity".into());}
        if generated.is_none()&&!source_path(server,mesh.0.id(),&path,primitive_label){
            // Genuine current generated building frost deformation uses its
            // original RestMap + actual current paired BuildingShell, never
            // an arbitrary generated mesh under a matching root.
            if !desc.frost||!matches!(id,DecorId::Building(_))
                ||world.get::<DeformedObjectMesh>(e).is_none()||world.get::<DeformedObjectRestMap>(e).is_none()
                ||!active_geometry(world,e).is_ok_and(|g|g.id==id&&g.scene==scene&&g.surface==ObjectSurface::BuildingShell){
                return Err("unknown current original/derived contact primitive".into());
            }
        }
        recognized+=1;
    }
    // Every visible installed ice pass must belong to one of the privately
    // confirmed pairs above. An arbitrary copied material/unregistered shell
    // is not declared clear. No full vertex scan or second coating renderer.
    if let Some(mut passes)=world.try_query::<(Entity,&MeshMaterial3d<IceMaterial>,Option<&InheritedVisibility>)>(){
        let mut count=0usize;
        for (e,_,v) in passes.iter(world){
            count+=1;if count>MAX_LIVE_TAGS*2{return Err("actual ice pass inventory exceeds bound".into());}
            if v.is_none_or(|v|v.get())&&!ice_passes.contains(&e){return Err("unknown visible actual ice pass".into());}
        }
    }
    if recognized==0||active_ice_stamp(world)!=Some(ice){return Err("no actual current original contact geometry/ice terms".into());}
    Ok(recognized)
}

/// Exact current source lease, not an optical permit and not an independent
/// peer camera. Private construction only from the actual source worker,
/// current native scene ownership and separately authenticated prior
/// remote movement read. Future dispatch must pair actual *post-peer*
/// camera and the conditional complete terrain corridor, then separately
/// prove current actor/geometry capability and canonical Router consume.
#[derive(Clone,Debug)]
pub(super) struct NativePeerOpticalSourceLease{
    selected:Selected,generation:Arc<()>,asset_events_epoch:u64,event_frontier:[usize;4],frame:u32,
    frontier:HdRemoteMotionFrontier,tree_read:native_owner_trees::AuthenticatedOwnerTreeRead,
    local_scene:global_decor_bridge::DecorBridgeView,marks:ObjectPresentationStamp,
    time:WorldTimeSnapshot,source:u64,recognized_contact_sources:usize,ice:ActiveIceOpticalStamp,
}
impl NativePeerOpticalSourceLease{
    pub(super) fn frontier(&self)->HdRemoteMotionFrontier{self.frontier}
    pub(super) fn tree_read(&self)->native_owner_trees::AuthenticatedOwnerTreeRead{self.tree_read}
    pub(super) fn recognized_contact_sources(&self)->usize{self.recognized_contact_sources}
    /// Cheap same actual pre-dispatch scalar/current owner check. This
    /// does not certify a later post-motion peer ray or reuse a previous
    /// frame's native contact census.
    pub(super) fn matches_before_dispatch(&self,world:&World,play:&NativeSessionPlay)->bool{
        let Some(state)=world.get_resource::<NativePeerOpticalSources>()else{return false;};
        let Some((world_id,plan,tag))=play.bridge.hd_network_scene_selection()else{return false;};
        let Some(decor)=world.get_resource::<GlobalDecorBridge>()else{return false;};
        let Some(collision)=world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>()else{return false;};
        let Some(owner)=world.get_resource::<ExtendedSessionOwner>()else{return false;};
        matches!(&state.stage,Stage::Ready)&&state.selected.as_ref()==Some(&self.selected)&&state.owns_current_sources(world)
            &&state.event_frontier==Some(self.event_frontier)&&asset_event_frontier(world)==Some(self.event_frontier)
            &&owner.world_identity()==world_id&&owner.hd_network_scene_selection()==Some((plan,tag))&&owner.fault().is_none()
            &&owner.industry().is_none()&&owner.fleet_profile().is_none()&&owner.station_selection().is_none()
            &&!owner.storage_power_enabled()&&!owner.jetpack_selected()
            &&Arc::ptr_eq(&state.generation,&self.generation)&&state.asset_events_epoch==self.asset_events_epoch&&!state.poisoned
            &&world.get_resource::<FrameCount>().is_some_and(|f|f.0==self.frame)
            &&play.bridge.role()==SessionRole::Host&&!play.bridge.hd_network_quarantined()&&!play.fatal_visual
            &&play.bridge.fault().is_none()&&play.controls.fault().is_none()
            &&world_id==self.selected.world&&plan==self.selected.plan.as_slice()&&tag==self.selected.bank_tag
            &&play.root==self.selected.root&&play.bridge.source_sequence()==Some(self.source)
            &&play.object_stamp==Some(self.marks)&&play.bridge.confirmed_world_time()==Some(self.time)
            &&play.controls.hd_remote_motion_frontier(&play.bridge)==Some(self.frontier)
            &&decor.status().view==Some(self.local_scene)&&active_ice_stamp(world)==Some(self.ice)
            &&collision.authenticated_read(self.frontier.peer(),self.frontier.source())==Some(self.tree_read)
    }
}
/// Invoke at most once in an actual selected optical dispatch frame, before
/// the real owner/World resources are exclusively scoped apart. Read-only
/// bounded live contact census, no file rehash/original mesh rescan, no new
/// ray or physics. This function is not scheduled by current entry.
pub(super) fn current(world:&World)->Result<Option<NativePeerOpticalSourceLease>,String>{
    let Some(state)=world.get_resource::<NativePeerOpticalSources>()else{return Ok(None);};
    if !matches!(&state.stage,Stage::Ready)||state.poisoned{return Ok(None);}
    let Some(selected)=selected(world)else{return Ok(None);};
    if state.selected.as_ref()!=Some(&selected)||!state.owns_current_sources(world)
        ||state.event_frontier.is_none()||state.event_frontier!=asset_event_frontier(world){
        return Ok(None);
    }
    let play=world.get_resource::<NativeSessionPlay>().ok_or("actual native Host missing")?;
    let view=world.get_resource::<WorldView>().ok_or("actual native terrain/layout missing")?;
    let pilot=world.get_resource::<Pilot>().ok_or("actual native observer missing")?;
    let stream=world.get_resource::<GlobalStreamRender>().ok_or("actual native stream missing")?;
    let decor=world.get_resource::<GlobalDecorBridge>().ok_or("actual native decor missing")?;
    let Some(scene)=decor.status().view else{return Ok(None);};
    let Some((frontier,tree_read))=native_hd_network_activation::remote_motion_read(world)else{return Ok(None);};
    let Some(source)=play.bridge.source_sequence()else{return Ok(None);};
    let Some(marks)=play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())else{return Ok(None);};
    let Some(time)=play.bridge.confirmed_world_time()else{return Ok(None);};
    let Some(frame)=world.get_resource::<FrameCount>().map(|n|n.0)else{return Ok(None);};
    time.validate(selected.world.profile).map_err(str::to_string)?;
    if state.terrain.as_ref().is_none_or(|t|!Arc::ptr_eq(t,&view.terrain))
        ||state.layout.as_ref().is_none_or(|l|!Arc::ptr_eq(l,&view.layout))
        ||world.get_resource::<VerifiedOriginalNatureEnvelopes>().is_none_or(|v|!v.matches_bank(world))
        ||world.get_resource::<VerifiedOriginalStructureEnvelopes>().is_none_or(|v|!v.matches_bank(world))
        ||world.get_resource::<OriginalWorldStructureIndex>().is_none_or(|v|v.village_count()!=view.layout.villages().len())
        ||!stream.observers_ready()||decor.status().error.is_some()||!decor.status().terrain_ready
        ||scene.frame!=pilot.frame||scene.stream_tick!=stream.stats().ticks||view.center!=Some(pilot.dir)
        ||!play.history_ready||!play.snow_ready||marks.generation!=0||play.object_stamp!=Some(marks)
        ||play.object_scene_frame!=Some(pilot.frame)||play.object_guest_session!=play.bridge.guest_session()
        ||frontier.source()!=source||tree_read.peer()!=frontier.peer()||tree_read.source()!=source
        ||native_hd_network_activation::current_local_foot(world,play).is_none(){
        return Ok(None);
    }
    let Some(ice)=active_ice_stamp(world)else{return Ok(None);};
    let recognized=live_contact_sources(world,view,pilot.frame,state,marks,ice)?;
    let Some(event_frontier)=state.event_frontier else{return Ok(None);};
    let lease=NativePeerOpticalSourceLease{selected,generation:state.generation.clone(),asset_events_epoch:state.asset_events_epoch,
        event_frontier,frame,frontier,tree_read,local_scene:scene,marks,time,source,recognized_contact_sources:recognized,ice};
    Ok(lease.matches_before_dispatch(world,play).then_some(lease))
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub(super) struct NativePeerOpticalProgress{pub loaded:usize,pub total:usize,pub ready:bool,pub pending:Option<PathBuf>,pub error:Option<String>}
pub(super) fn progress(world:&World)->Option<NativePeerOpticalProgress>{
    let state=world.get_resource::<NativePeerOpticalSources>()?;
    Some(NativePeerOpticalProgress{loaded:state.audit.paths.len(),total:NATURE_SOURCES+STRUCTURE_SOURCES,
        ready:matches!(&state.stage,Stage::Ready)&&!state.poisoned,pending:state.pending.as_ref().map(|p|p.path.clone()),error:state.error.clone()})
}
