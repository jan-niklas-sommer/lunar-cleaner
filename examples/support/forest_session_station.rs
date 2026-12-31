//! Native selected original Workshop/Hangar preparation and actual local
//! inspection for ForestSurfaceV1. Actual hidden original instances and
//! physical support preflight; no central purchase/role activation here.
//! No independent mutable paid stage, balance or second authority.
use super::*;
use crate::global_extended_checkpoint::station::{self as global_station,ClearStationTiles,FrozenStationSelection,StationAssetPin,StationAuthorityRead,
    StationBounds,StationFrostRead,StationFrostScan,StationImportMeasurement,StationPurchaseIntent,StationQuoteRead,
    StationQuoteStatus,StationReference,StationSiteWitness,StationStage,VerifiedStationGeometry,PreparedStationPublication};
use bevy::{asset::AssetId,math::Affine3A,mesh::{PrimitiveTopology,VertexAttributeValues},
    world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use global_extended_owner::{ExtendedSessionOwner,StationActivationGuard};
use crate::global_extended_checkpoint::{ExtendedSceneWitness,CombinedStationIndustryRead,robot_contact_plane::FrozenRobotTrackProfile};
use global_research::ResearchTrack;
use preview_world_support::{BuildingFrame,NormalHomebasePlan,NormalStationWing,PreparedNormalStationSupport,StationPhysicalGeometry,FoundationReference,StationFoundationPlan,FoundationPart,FoundationArt};
use replica::WorldIdentity;
use native_homebase::station_cloth::StationCloth;
use std::{collections::BTreeSet,io::Read as _,sync::Arc,time::SystemTime};
const MAX_SCENE_VERTICES:usize=800_000;
const MAX_COLLIDER_INDICES:usize=150_000;
const MAX_NODES:usize=4096;
#[path="forest_session_hd_combined_station.rs"]
mod hd_combined;
pub(super) use hd_combined::{CombinedStationScene,CombinedStationPhysicalRead};
#[path="forest_session_station_qa.rs"]
pub(crate) mod qa;
#[path="forest_session_station_autoproof.rs"]
pub(crate) mod autoproof;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct FileStamp{bytes:u64,modified:SystemTime}
fn stamp(p:&Path)->Result<FileStamp,String>{let m=std::fs::metadata(p).map_err(|e|e.to_string())?;
    if !m.is_file(){return Err("selected original station path isn't a file".into());}
    Ok(FileStamp{bytes:m.len(),modified:m.modified().map_err(|e|e.to_string())?})}
fn verify_bytes(asset_root:&Path,pin:StationAssetPin)->Result<(PathBuf,FileStamp),String>{
    let root=asset_root.canonicalize().map_err(|e|e.to_string())?;let file=root.join(pin.path).canonicalize().map_err(|e|e.to_string())?;
    if !file.starts_with(&root){return Err("selected station path escapes actual root".into());}
    let before=stamp(&file)?;if before.bytes!=pin.bytes{return Err("selected original station byte count changed".into());}
    let mut f=std::fs::File::open(&file).map_err(|e|e.to_string())?;let mut hash=0xcbf29ce484222325u64;let mut total=0u64;let mut buf=[0;64*1024];
    loop{let n=f.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break;}
        total=total.checked_add(n as u64).ok_or("station original bytes overflow")?;if total>pin.bytes{return Err("selected station source changed during read".into());}
        for &b in &buf[..n]{hash=(hash^u64::from(b)).wrapping_mul(0x100000001b3);}
    }
    if total!=pin.bytes||hash!=pin.fnv64||stamp(&file)?!=before{return Err("selected original station source identity changed".into());}Ok((file,before))
}
#[derive(Component)]
struct NativeOriginalStationRoot{world:WorldIdentity,target:StationStage}
struct LiveStationMesh{entity:Entity,mesh:AssetId<Mesh>,material:Option<AssetId<StandardMaterial>>,pose:Affine3A,collider:bool,
    // Only verified original V2 ramp trimming creates a derived mesh. Keep
    // exact source id for the still-visible unchanged roof triangles.
    derived_from:Option<AssetId<Mesh>>,generated_foundation:bool}
struct LiveStationModel{geometry:VerifiedStationGeometry,physical:StationPhysicalGeometry,meshes:Vec<LiveStationMesh>,
    adjusted_markers:Vec<(Entity,String,DVec3)>}
#[derive(Clone,Debug,PartialEq)]
struct SourceNodeStamp{entity:Entity,name:Option<String>,parent:Option<Entity>,pose:Affine3A,visibility:Option<Visibility>,
    mesh:Option<AssetId<Mesh>>,material:Option<AssetId<StandardMaterial>>}
struct ModelEntry{
    target:StationStage,scene:Handle<WorldAsset>,file:PathBuf,stamp:FileStamp,geometry:Option<VerifiedStationGeometry>,
    source_nodes:Vec<SourceNodeStamp>,foundation:Option<StationFoundationPlan>,foundation_witness:Option<Vec<u8>>,
    root:Option<Entity>,live:Option<LiveStationModel>,published:bool,visible_confirmed:bool,confirmed_frame:Option<LocalFrame>,
    cloth:Option<StationCloth>,cloth_attempted:bool,
}
fn prepare_source_entries(asset_root:&Path,server:&AssetServer,selection:&FrozenStationSelection)->Result<[ModelEntry;2],String>{
    let mut models=Vec::new();for target in [StationStage::Workshop,StationStage::Hangar]{
        let pin=selection.reference(target).ok_or("missing actual selected station reference")?.asset();
        let (file,stamp)=verify_bytes(asset_root,pin)?;let scene=server.load(GltfAssetLabel::Scene(0).from_asset(pin.path));
        models.push(ModelEntry{target,scene,file,stamp,geometry:None,source_nodes:Vec::new(),foundation:None,foundation_witness:None,root:None,live:None,published:false,visible_confirmed:false,confirmed_frame:None,cloth:None,cloth_attempted:false});
    }models.try_into().map_err(|_|"station source entry count changed".into())
}
/// Exact selected source cache independent of any wallet/owner/session.
/// Used before a real detached checkpoint is admitted. No root/entity is
/// spawned and nothing is added to WorldSupport by loading these assets.
/// Both actual original file pins checked initially; required paid stages
/// alone need measured geometry and strict actual terrain fit for restore.
pub(super) struct DetachedStationSources{
    asset_root:PathBuf,plan:NormalHomebasePlan,selection:FrozenStationSelection,models:[ModelEntry;2],terrain_fit:[Option<bool>;2],
}
impl DetachedStationSources{
    pub(super) fn prepare(asset_root:&Path,server:&AssetServer,selection:FrozenStationSelection,plan:NormalHomebasePlan,
        terrain:&ForestTerrain,layout:&ForestLayout)->Result<Self,String>{
        if !selection.matches_plan(&plan)||!plan.matches(terrain,layout){return Err("foreign detached original station selection".into());}
        let asset_root=asset_root.canonicalize().map_err(|e|e.to_string())?;
        let models=prepare_source_entries(&asset_root,server,&selection)?;
        Ok(Self{asset_root,plan,selection,models,terrain_fit:[None;2]})
    }
    pub(super) fn frozen_selection(&self)->&FrozenStationSelection{&self.selection}
    /// Explicit source-load/terrain distinction for a future cold menu.
    /// Base needs no paid-wing terrain match. False is actual mismatched
    /// original footing; None means the required measurement not ready.
    pub(super) fn required_terrain_fit(&self,stage:StationStage)->Option<bool>{
        let mut fit=true;for &target in stage.paid_wings(){fit&=self.terrain_fit[NativeStationInspection::index(target)?]?;}Some(fit)
    }
    /// A menu/cold caller may preload through Hangar before selecting a save.
    /// Wait asynchronously for actual dependencies, measure each once. Do
    /// not require unpurchased sides for a Base save; they may still be
    /// unsuitable for later purchase on this exact actual terrain.
    pub(super) fn refresh_through(&mut self,world:&World,terrain:&ForestTerrain,layout:&ForestLayout,stage:StationStage)->Result<bool,String>{
        if !self.plan.matches(terrain,layout)||!self.selection.matches_plan(&self.plan){return Err("foreign detached station terrain".into());}
        let mut loaded=true;
        for &target in stage.paid_wings(){
            let idx=NativeStationInspection::index(target).expect("paid station stage");
            if !refresh_source_entry(world,&self.selection,&mut self.models[idx])?{loaded=false;continue;}
            if self.terrain_fit[idx].is_none(){
                let reference=self.selection.reference(target).ok_or("detached original station reference unavailable")?;
                self.terrain_fit[idx]=Some(prepare_foundation_fit(&mut self.models[idx],terrain,&self.plan,reference));
            }
        }Ok(loaded)
    }
    /// Exact candidate permitted only with its own paid-stage closure and
    /// real source/geometry/terrain; no visible-root assertion is made.
    pub(super) fn confirms(&self,stage:StationStage,selection:&FrozenStationSelection,frost:&FrostSurface,
        terrain:&ForestTerrain,layout:&ForestLayout,world:&World)->bool{
        source_stage_ready(world,&self.plan,&self.selection,selection,&self.models,&self.terrain_fit,terrain,layout,stage,frost)
    }
    /// Transfer the exact already measured handle cache to the ACTUAL new
    /// prepared/restored authority; compare its immutable selection and
    /// exact candidate Frost again, then bind the fresh owner lifetime.
    /// This does not publish roots, support, or any debit/purchase.
    pub(super) fn bind_to_owner(self,asset_root:&Path,selection:FrozenStationSelection,actual:&dyn StationAuthorityRead,
        frost:&FrostSurface,terrain:&ForestTerrain,layout:&ForestLayout,world:&World)->Result<NativeStationInspection,String>{
        let root=asset_root.canonicalize().map_err(|e|e.to_string())?;let identity=actual.world();
        if root!=self.asset_root||identity.epoch==0||identity.profile==0||actual.selected_station_terms()!=Some(selection.frozen_bytes())
            ||self.models.iter().any(|e|e.root.is_some()||e.live.is_some()||e.published||e.visible_confirmed)
            ||!self.confirms(actual.paid_stage(),&selection,frost,terrain,layout,world){
            return Err("foreign or unproven actual detached station owner bind".into());
        }
        Ok(NativeStationInspection{world:identity,authority_lifetime:actual.authority_lifetime().clone(),selection,
            models:self.models,terrain_fit:self.terrain_fit,frost_scan:None})
    }
}
fn source_stage_ready(world:&World,plan:&NormalHomebasePlan,prepared:&FrozenStationSelection,actual:&FrozenStationSelection,
    models:&[ModelEntry;2],fits:&[Option<bool>;2],terrain:&ForestTerrain,layout:&ForestLayout,stage:StationStage,frost:&FrostSurface)->bool{
    if prepared.frozen_bytes()!=actual.frozen_bytes()||!actual.matches_plan(plan)||!plan.matches(terrain,layout){return false;}
    // The full explicit selected station profile pins both source files.
    // A lower paid stage needs the same immutable originals but not its
    // later unpurchased geometry, terrain fit or cleared frost.
    if models.iter().any(|m|stamp(&m.file).ok()!=Some(m.stamp)){return false;}
    for &target in stage.paid_wings(){
        let idx=NativeStationInspection::index(target).expect("paid station stage");let entry=&models[idx];
        if fits[idx]!=Some(true)||!source_witness_current(world,entry)||!foundation_source_matches(entry,terrain,plan)
            ||entry.geometry.as_ref().is_none_or(|g|actual.reference(target).is_none_or(|r|g.reference().asset()!=r.asset())){return false;}
    }
    global_station::confirmed_station_footprint_clear(actual,plan,terrain,layout,stage,frost).is_ok()
}
/// Actual selected source/presentation, bound to one authority lifetime.
/// `published` is only a local scene lifecycle bit; confirmed paid stage
/// always belongs to the existing shared external ledger.
/// Drop on leave/restore (same epoch is not permission to reuse a mask scan).
#[derive(Resource)]
pub(super) struct NativeStationInspection {
    world:WorldIdentity,authority_lifetime:Arc<()>,selection:FrozenStationSelection,models:[ModelEntry;2],terrain_fit:[Option<bool>;2],
    frost_scan:Option<StationFrostScan>,
}
#[derive(Clone,Copy,Debug)]
pub(super) struct NativeStationQuote {pub quote:StationQuoteRead,pub checked_tiles:Option<(u64,u64)>,pub physical_ready:bool}
/// Opaque actual prepared paid-root/readiness half of the future combined
/// station activation proof. Not a Fleet/tree-collision proof by itself;
/// must remain bound to the exact quarantined owner and unchanged guard.
pub(super) struct NativeStationPaidReady{world:WorldIdentity,lifetime:Arc<()>,source:u64,confirmed_frame:u64,stage:StationStage,terms:Vec<u8>}
impl NativeStationPaidReady{
    pub(super) fn matches(&self,guard:&StationActivationGuard,actual:&ExtendedSessionOwner,bridge:&GlobalSessionBridge)->bool{
        let Ok(read)=actual.station_read(bridge)else{return false;};
        actual.station_activation_pending()&&bridge.station_solo_pending()&&guard.world()==self.world&&guard.source()==self.source&&guard.confirmed_frame()==self.confirmed_frame
            &&guard.stage()==self.stage&&guard.station_terms()==self.terms.as_slice()&&read.world()==self.world
            &&Arc::ptr_eq(read.authority_lifetime(),&self.lifetime)&&read.source_sequence()==self.source&&read.paid_stage()==self.stage
            &&read.selected_station_terms()==Some(self.terms.as_slice())&&bridge.confirmed_world_time().is_some_and(|t|t.confirmed_frame==self.confirmed_frame)
    }
}
impl NativeStationInspection {
    pub(super) fn prepare(asset_root:&Path,server:&AssetServer,selection:FrozenStationSelection,actual:&dyn StationAuthorityRead)->Result<Self,String>{
        let world=actual.world();
        if world.epoch==0||world.profile==0||actual.selected_station_terms()!=Some(selection.frozen_bytes()){
            return Err("foreign selected station authority".into());
        }
        let authority_lifetime=actual.authority_lifetime().clone();
        let models=prepare_source_entries(asset_root,server,&selection)?;
        Ok(Self{world,authority_lifetime,selection,models,terrain_fit:[None;2],frost_scan:None})
    }
    pub(super) fn frozen_selection(&self)->&FrozenStationSelection{&self.selection}
    fn index(target:StationStage)->Option<usize>{match target{StationStage::Workshop=>Some(0),StationStage::Hangar=>Some(1),StationStage::Base=>None}}
    /// Real source WorldAsset with actual loaded mesh/materials, once per
    /// stage. Never instantiate duplicate WorldEntities or scan per tick.
    pub(super) fn refresh(&mut self,world:&World,target:StationStage)->Result<bool,String>{
        let idx=Self::index(target).ok_or("invalid paid station target")?;
        refresh_source_entry(world,&self.selection,&mut self.models[idx])
    }
    pub(super) fn verified_geometry(&self,target:StationStage)->Option<&VerifiedStationGeometry>{self.models.get(Self::index(target)?)?.geometry.as_ref()}
    /// Original source is loaded and measured once, then its actual one
    /// WorldAssetRoot instance is staged hidden at the exact same base
    /// frame. No physical support, no heat/render blockers before eligible
    /// paid publication. Only the next or already paid stage may be staged.
    pub(super) fn stage_hidden_original(&mut self,world:&mut World,play:&NativeSessionPlay,actual:&ExtendedSessionOwner,target:StationStage)
        ->Result<bool,String>{
        let idx=Self::index(target).ok_or("invalid actual station stage")?;
        let bridge=&play.bridge;
        // Actual owner may be held by the caller's resource_scope while
        // World must remain mutable. Read this exact owner once; never
        // re-read a scoped-out resource or trust an unrelated authority.
        let authority=actual.station_read(bridge)?;
        let stage=authority.paid_stage();
        if play.fatal_visual||bridge.role()!=SessionRole::Solo||bridge.extended_world_identity()!=Some(self.world)||bridge.fault().is_some()
            ||authority.world()!=self.world||authority.selected_station_terms()!=Some(self.selection.frozen_bytes())
            ||!Arc::ptr_eq(authority.authority_lifetime(),&self.authority_lifetime)
            ||target>stage&&target.predecessor()!=Some(stage){return Err("foreign or out-of-order hidden actual station".into());}
        if actual.world_identity()!=self.world||actual.station_selection().map(FrozenStationSelection::frozen_bytes)!=Some(self.selection.frozen_bytes()){
            return Err("actual selected station profile differs".into());
        }
        let Some(plan)=native_homebase::ready_plan_with_owner(world,bridge,actual).cloned()else{return Ok(false);};
        let frame=world.get_resource::<Pilot>().ok_or("actual station local frame missing")?.frame;
        if !self.selection.matches_plan(&plan){return Err("foreign original station placement".into());}
        let view=world.get_resource::<WorldView>().ok_or("actual station terrain missing")?;
        if curated_station(&view.terrain){
            // V2 local detached preparation must have proved this actual
            // foundation before even staging its original hidden instance.
            if self.terrain_fit[idx]!=Some(true)||!foundation_source_matches(&self.models[idx],&view.terrain,&plan){return Ok(false);}
        }
        stage_original_entry(world,&mut self.models[idx],self.world,&self.selection,&plan,frame)
    }
    /// Restore-only stage publication in the ONE actually quarantined
    /// canonical Solo pair. The existing typed ledger already paid each
    /// stage; this function never quotes, buys, spends, allocates a receipt
    /// or advances the bridge clock. Stage only owned originals, using the
    /// same hidden original instance verifier and exact candidate Frost.
    /// Real normal base support must already be current. No regular input,
    /// heat, ticking, save, vehicle or release while this is pending.
    pub(super) fn publish_restored_paid(&mut self,world:&mut World,view:&mut WorldView,play:&NativeSessionPlay,
        actual:&ExtendedSessionOwner,frame:LocalFrame)->Result<bool,String>{
        let bridge=&play.bridge;let authority=actual.station_read(bridge)?;
        if !actual.station_activation_pending()||!bridge.station_solo_pending()||play.fatal_visual||bridge.station_solo_world()!=Some(self.world)
            ||bridge.extended_active_frame().is_some()||authority.confirmed_frame()!=0
            ||authority.world()!=self.world||!Arc::ptr_eq(authority.authority_lifetime(),&self.authority_lifetime)
            ||authority.selected_station_terms()!=Some(self.selection.frozen_bytes()){
            return Err("foreign or already-live station cold publication".into());
        }
        let Some(plan)=native_homebase::ready_plan_with_owner(world,bridge,actual).cloned()else{return Ok(false);};
        let actual_selection=actual.station_selection().ok_or("actual restored station selection missing")?;
        let frost=bridge.surface().ok_or("actual restored station FrostSurface missing")?;
        let stage=authority.paid_stage();let paid=stage.paid_wings();
        if !actual_selection.matches_plan(&plan)||!plan.matches(&view.terrain,&view.layout){return Err("actual restored station plan differs".into());}
        if self.models.iter().any(|e|e.target>stage&&e.published){return Err("unpaid original station root illegally published".into());}
        if paid.is_empty(){
            // Base selected but neither paid wing may gain support by
            // restore. The same exact selected/candidate profile still
            // needs to pass the source proof (no unbought Frost requirement).
            if !self.confirms_detached_stage(world,view,&plan,stage,actual_selection,frost){return Err("actual restored base station profile differs".into());}
            return self.resync_paid_support(world,view,&plan,&authority,frame);
        }
        let already=paid.iter().filter(|&&t|self.models[Self::index(t).expect("paid stage")].published).count();
        if already==paid.len(){return self.resync_paid_support(world,view,&plan,&authority,frame);}
        if already!=0{return Err("partial previously published restored station stage".into());}
        // Preflight both required actual hidden original instances before
        // any support or root is published. Source loading and ordinary
        // propagation remain loading; a lost verified original fails.
        for &target in paid{
            if self.terrain_fit[Self::index(target).expect("paid stage")]!=Some(true){return Err("actual restored original terrain fit not verified".into());}
            if !self.stage_hidden_original(world,play,actual,target)?{return Ok(false);}
        }
        // Exactly the same actual candidate mask as the cold owner, not a
        // live purchase scan prefix or frame invented solely to restore it.
        if !self.confirms_detached_stage(world,view,&plan,stage,actual_selection,frost){
            return Err("actual restored paid station original geometry/terrain/frost differs".into());
        }
        // Current base plus actual already-paid wing sources are proven;
        // install physical contacts in true prerequisite order while the
        // one native pair is still quarantined. No root visible until all
        // supports are ready. If anything unexpectedly differs, fail
        // closed and clear only the matching selected base/support set.
        let installed=(||->Result<(),String>{
            for &target in paid{self.prepare_actual_support(world,view,&plan,target,frame)?.publish();}Ok(())
        })();
        if let Err(e)=installed{view.support.clear_normal_homebase(&plan)?;return Err(e);}
        for &target in paid{
            // Root/geometry checked above under this exclusive World and
            // no intervening actual gameplay or world mutation.
            let entry=&mut self.models[Self::index(target).expect("paid stage")];
            let root=entry.root.expect("actual prevalidated restored root");
            world.entity_mut(root).insert(Visibility::Inherited);entry.published=true;entry.visible_confirmed=false;entry.confirmed_frame=None;
        }
        // First reveal must wait until actual inherited visibility and all
        // propagated GlobalTransforms agree. Native must stay quarantined.
        self.resync_paid_support(world,view,&plan,&authority,frame)
    }
    /// Exact current station side of final native activation only after
    /// actual already-paid roots, physical support and current propagated
    /// neutral mesh state. The central release also needs actual matching
    /// original Fleet handles and HD stationary collision clearance.
    pub(super) fn paid_scene_activation_read(&self,guard:&StationActivationGuard,world:&World,view:&WorldView,play:&NativeSessionPlay,
        actual:&ExtendedSessionOwner)->Option<NativeStationPaidReady>{
        let bridge=&play.bridge;let read=actual.station_read(bridge).ok()?;let selection=actual.station_selection()?;
        let candidate=bridge.surface()?;let clock=bridge.confirmed_world_time()?;
        if !actual.station_activation_pending()||!self.confirms_live_paid_stage(read.paid_stage(),selection,candidate,world,view,play,actual){return None;}
        let result=NativeStationPaidReady{world:read.world(),lifetime:read.authority_lifetime().clone(),source:read.source_sequence(),
            confirmed_frame:clock.confirmed_frame,stage:read.paid_stage(),terms:selection.frozen_bytes().to_vec()};
        result.matches(guard,actual,bridge).then_some(result)
    }
    /// Actual selected original support guard after the current physical
    /// site witness has been checked and the hidden scene fully remeasured.
    /// No state changes until the later canonical prepared paid publication.
    fn prepare_actual_support<'a>(&self,world:&World,view:&'a mut WorldView,plan:&NormalHomebasePlan,target:StationStage,frame:LocalFrame)
        ->Result<PreparedNormalStationSupport<'a>,String>{
        let idx=Self::index(target).ok_or("invalid original station stage")?;let entry=&self.models[idx];
        if !self.selection.matches_plan(plan)||!plan.matches(&view.terrain,&view.layout)||self.terrain_fit[idx]!=Some(true)
            ||!live_station_local_ready(world,entry,self.world,plan,frame){return Err("actual original station support not prepared".into());}
        let support=entry.live.as_ref().ok_or("actual neutral station geometry unavailable")?.physical.clone();
        view.support.prepare_normal_station_support(&view.terrain,&view.layout,plan,support)
    }
    /// Immediate current native physical witness before the same exclusive
    /// transaction scopes out its actual owner/view. It includes the real
    /// still-hidden instantiated neutral original, actual terrain, complete
    /// current frost scan, local actor and paid occupancy checks. It is not
    /// permission to buy or an independently payable quote.
    pub(super) fn current_physical_witness(&mut self,world:&World,play:&NativeSessionPlay,authority:&dyn StationAuthorityRead,target:StationStage)
        ->Result<StationSiteWitness,String>{
        self.purchase_scene().current_physical_witness(world,play,authority,target)
    }
    /// A real prepared publication, following `current_physical_witness`
    /// immediately in the same exclusive native command (no intervening
    /// movement/scene/state change, only disjoint resource scopes). Holds
    /// actual World + WorldSupport + inspection exclusively until the
    /// existing canonical station intent/debit commits or is denied. Root
    /// and supports are still hidden/uninstalled while money is checked.
    /// The central native route is not registered here; it must also settle
    /// exact Fleet+HD and only use the typed owner admission/payment API.
    pub(super) fn prepare_publication_current<'a>(&'a mut self,world:&'a mut World,view:&'a mut WorldView,plan:&NormalHomebasePlan,
        authority:&dyn StationAuthorityRead,witness:&StationSiteWitness,target:StationStage,frame:LocalFrame)->Result<PreparedStationPublication<'a>,String>{
        self.purchase_scene().prepare_publication_current(world,view,plan,authority,witness,target,frame)
    }
    /// Actual already-paid scene support read/re-registration after village
    /// streaming replaces the whole WorldSupport and the real selected base
    /// has been restored. No purchase/receipt fabricated. A cold restored
    /// paid stage must first install its actual verified original roots
    /// through the future cold scene publication; it is not revealed here.
    /// False means actual published root visibility is still propagating;
    /// native must pause movement/heat until true. Lost prior visibility or
    /// source/neutral pose is an error, never invisible collider authority.
    pub(super) fn resync_paid_support(&mut self,world:&mut World,view:&mut WorldView,plan:&NormalHomebasePlan,
        authority:&dyn StationAuthorityRead,frame:LocalFrame)->Result<bool,String>{
        if authority.world()!=self.world||!Arc::ptr_eq(authority.authority_lifetime(),&self.authority_lifetime)
            ||authority.selected_station_terms()!=Some(self.selection.frozen_bytes())||!self.selection.matches_plan(plan)
            ||!plan.matches(&view.terrain,&view.layout){return Err("foreign actual paid station support mirror".into());}
        let paid=authority.paid_stage();let mut ready=true;
        for entry in &mut self.models{
            if entry.target>paid{if entry.published{return Err("unpaid station root is visible".into());}continue;}
            if !entry.published||!root_binding(world,entry,self.world,plan){return Err("actual paid station original root missing".into());}
            let root=entry.root.ok_or("actual paid station instance missing")?;
            world.entity_mut(root).insert(station_entry_pose(plan,entry).transform(frame));
            if !live_station_local_ready(world,entry,self.world,plan,frame){return Err("actual paid station neutral geometry/pose lost".into());}
            // A previously visible V2 wing is still the exact same owned
            // original at every moving foot's floating-origin rebase. Update
            // its actual child GlobalTransforms before the unchanged seal;
            // initial reveal and unverified/corrupt previous roots still wait.
            if curated_station(&view.terrain)&&entry.visible_confirmed{
                let current=station_entry_pose(plan,entry).transform(frame).compute_affine();
                let old=entry.confirmed_frame.filter(|old|*old!=frame)
                    .map(|old|station_entry_pose(plan,entry).transform(old).compute_affine());
                let actual=world.get::<GlobalTransform>(root).map(|g|g.affine());
                if previous_paid_rebase(old,actual,current){
                    let live=entry.live.as_ref().ok_or("actual paid station rebase meshes missing")?;
                    let additions=live.meshes.iter().filter(|m|m.generated_foundation).map(|m|m.entity).collect::<Vec<_>>();
                    if additions.len()>4||entry.foundation.is_some()!=!additions.is_empty(){
                        return Err("actual paid station foundation rebase seals differ".into());
                    }
                    native_homebase::propagate_owned_scene_rebase_with_additions(world,root,&additions)?;
                }
            }
            let visible=paid_station_presentation_current(world,entry,plan,frame)?;
            entry.visible_confirmed|=visible;if visible{entry.confirmed_frame=Some(frame);}ready&=visible;
        }
        // Any still-unproven propagation (including the first actual paid
        // reveal) remains Loading for the whole paid scene. Never register
        // invisible support or let stale mesh-ray coordinates authorize work.
        if !ready{return Ok(false);}
        for entry in self.models.iter_mut().filter(|e|e.target<=paid){
            let live=entry.live.as_ref().ok_or("actual paid station contact missing")?;
            let geometry=live.physical.clone();
            let (path,pin)=geometry.source();let wing=geometry.wing();
            if !view.support.normal_station_support_matches_with_foundation(plan,wing,path,pin,entry.foundation_witness.as_deref()){
                view.support.prepare_normal_station_support(&view.terrain,&view.layout,plan,geometry)?.publish();
            }
            // Only already paid, actually visible, originally admitted
            // station originals receive the optional cloth binding. The
            // detached source and paid physical geometry are never changed.
            if !entry.cloth_attempted&&entry.visible_confirmed{
                entry.cloth_attempted=true;
                let root=entry.root.ok_or("actual paid station cloth root missing")?;
                let cloth=StationCloth::bind(world,root,path,station_entry_pose(plan,entry).transform(frame).compute_affine(),
                    |entity,mesh,material,neutral|live.meshes.iter().any(|m|m.entity==entity&&!m.collider
                        &&m.mesh==mesh&&m.material==Some(material)&&native_homebase::propagated_affine_matches(m.pose,neutral)));
                if cloth.is_none(){eprintln!("E255_CLOTH original paid station fabric unavailable: {:?}; keeping neutral original",entry.target);}
                entry.cloth=cloth;
            }
        }
        // Diagnostic evidence only after every actual visible paid original
        // and exact installed contact has passed the same support mirror.
        if qa::enabled()&&view.support.normal_vehicle_support_ready(plan,paid.paid_wings().len()){
            for entry in self.models.iter().filter(|e|e.target<=paid){
                if let Some((live,witness))=entry.live.as_ref().zip(entry.foundation_witness.as_deref()){
                    let (path,pin)=live.physical.source();
                    let key=match entry.target{StationStage::Workshop=>1,StationStage::Hangar=>2,StationStage::Base=>0};
                    if entry.visible_confirmed&&view.support.normal_station_support_matches_with_foundation(plan,live.physical.wing(),path,pin,Some(witness)){
                        qa::station_live(self.world.profile,key,path,pin,witness);
                    }
                }
            }
        }
        Ok(true)
    }
    /// Detached old/new slot source proof for writer readback: deliberately
    /// independent of the current live paid stage/root existence. A valid
    /// older Workshop checkpoint may be validated while live Hangar. The
    /// actual candidate Frost, not the current visual mask, must be clear.
    fn confirms_detached_stage(&self,world:&World,view:&WorldView,plan:&NormalHomebasePlan,stage:StationStage,
        selection:&FrozenStationSelection,frost:&FrostSurface)->bool{
        source_stage_ready(world,plan,&self.selection,selection,&self.models,&self.terrain_fit,&view.terrain,&view.layout,stage,frost)
    }
    /// A live write must additionally prove exactly the actually paid
    /// *currently visible* neutral original stage, matching installed
    /// physical support, the real owner/bridge frame and the SAME frost
    /// instance as the canonical checkpoint capture. This read remains
    /// valid while exploring away from base; no fabricated local-view pose.
    pub(super) fn confirms_live_paid_stage(&self,stage:StationStage,selection:&FrozenStationSelection,frost:&FrostSurface,
        world:&World,view:&WorldView,play:&NativeSessionPlay,actual:&ExtendedSessionOwner)->bool{
        let bridge=&play.bridge;let Ok(authority)=actual.station_read(bridge)else{return false;};
        if play.fatal_visual||bridge.fault().is_some()||bridge.extended_world_identity()!=Some(self.world)
            ||bridge.extended_active_frame().is_some()||authority.world()!=self.world||authority.paid_stage()!=stage
            ||!Arc::ptr_eq(authority.authority_lifetime(),&self.authority_lifetime)
            ||authority.selected_station_terms()!=Some(selection.frozen_bytes())
            ||bridge.surface().is_none_or(|current|!std::ptr::eq(current,frost)){return false;}
        let Some(plan)=native_homebase::ready_plan_with_owner(world,bridge,actual)else{return false;};
        let Some(frame)=world.get_resource::<Pilot>().map(|p|p.frame)else{return false;};
        // Stage Base also requires the actual installed original structural
        // vehicle surface; visible art alone is not physical readiness.
        if !view.support.normal_vehicle_support_ready(plan,stage.paid_wings().len())
            ||!self.confirms_detached_stage(world,view,plan,stage,selection,frost){return false;}
        for entry in &self.models{
            let Some(reference)=selection.reference(entry.target)else{return false;};let pin=reference.asset();
            let wing=match entry.target{StationStage::Workshop=>NormalStationWing::Workshop,StationStage::Hangar=>NormalStationWing::Hangar,StationStage::Base=>return false};
            let support=view.support.normal_station_support_matches_with_foundation(plan,wing,pin.path,pin.fnv64,entry.foundation_witness.as_deref());
            if entry.target>stage{if entry.published||support{return false;}continue;}
            if !entry.published||!entry.visible_confirmed||!support||!live_station_local_ready(world,entry,self.world,plan,frame)
                ||paid_station_presentation_current(world,entry,plan,frame).ok()!=Some(true){return false;}
        }
        let movement=*bridge.runtime().movement();
        !view.support.station_blocks_body(movement.foot_body(),bridge.runtime().settings().body(movement.crouched()))
    }
    /// Clear only roots belonging to this selected inspection; its support
    /// is cleared alongside the selected original base by the native owner.
    pub(super) fn clear_roots(&mut self,world:&mut World){
        for entry in &mut self.models{if let Some(root)=entry.root.take(){let _=world.despawn(root);}entry.live=None;entry.foundation=None;entry.foundation_witness=None;entry.published=false;entry.visible_confirmed=false;entry.confirmed_frame=None;entry.cloth=None;entry.cloth_attempted=false;}
        self.terrain_fit=[None,None];self.frost_scan=None;
    }
    /// Actual current native read only. The future external paid ledger must
    /// provide `StationAuthorityRead`; absent in today's tools-only profile.
    pub(super) fn quote(&mut self,world:&World,play:&NativeSessionPlay,authority:Option<&dyn StationAuthorityRead>,target:StationStage)
        ->Result<NativeStationQuote,String>{
        self.purchase_scene().quote(world,play,authority,target)
    }
    /// Recompute physical/authorization witness on the actual confirmed
    /// click, not a held UI preview. Produces no debit; caller must use the
    /// one canonical future shared ledger and atomic installed stage.
    pub(super) fn current_admission(&mut self,world:&World,play:&NativeSessionPlay,authority:&dyn StationAuthorityRead,target:StationStage)
        ->Result<StationPurchaseIntent,String>{
        let preliminary=global_station::quote_station(&self.selection,target,Some(authority),None,StationQuoteStatus::AwaitingAsset);
        if preliminary.status!=StationQuoteStatus::AwaitingAsset{return Err(format!("actual station admission denied: {:?}",preliminary.status));}
        let (status,_,witness)=self.inspect_actual(world,play,authority,target)?;
        let actual=witness.ok_or_else(||format!("actual station scene admission denied: {status:?}"))?;
        StationPurchaseIntent::admit(&self.selection,target,authority,actual)
    }
    fn inspect_actual(&mut self,world:&World,play:&NativeSessionPlay,authority:&dyn StationAuthorityRead,target:StationStage)
        ->Result<(StationQuoteStatus,Option<(u64,u64)>,Option<StationSiteWitness>),String>{
        self.purchase_scene().inspect_actual(world,play,authority,target)
    }
    fn purchase_scene(&mut self)->StationPurchaseScene<'_>{
        StationPurchaseScene{world:self.world,authority_lifetime:&self.authority_lifetime,selection:&self.selection,
            models:&mut self.models,terrain_fit:&mut self.terrain_fit,frost_scan:&mut self.frost_scan}
    }

}

/// Only the actual released local authority can make an original paid wing.
/// Selected V17 currently freezes physical topology for the *entire* life
/// of an authenticated peer; no Guest or pending network release can buy.
pub(super) fn station_purchase_role(bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner)->bool{
    !owner.station_activation_pending()&&owner.fault().is_none()&&bridge.fault().is_none()
        &&bridge.extended_world_identity()==Some(owner.world_identity())&&match bridge.role(){
            SessionRole::Solo=>!bridge.station_solo_pending(),
            SessionRole::Host=>bridge.hd_combined_network_terms().is_some()&&!bridge.hd_network_quarantined()
                &&!bridge.host_industry_topology_locked()&&bridge.host_industry_topology_binding().is_none(),
            SessionRole::Guest=>false,
        }
}
/// Borrow the original geometry/scan storage of the actual selected scene.
/// Solo and network Host must use the SAME physical admission checks; this
/// neither creates another scene owner nor stores an authoritative stage.
struct StationPurchaseScene<'a>{
    world:WorldIdentity,authority_lifetime:&'a Arc<()>,selection:&'a FrozenStationSelection,
    models:&'a mut [ModelEntry;2],terrain_fit:&'a mut [Option<bool>;2],frost_scan:&'a mut Option<StationFrostScan>,
}
impl<'a> StationPurchaseScene<'a>{
    fn quote(&mut self,world:&World,play:&NativeSessionPlay,authority:Option<&dyn StationAuthorityRead>,target:StationStage)
        ->Result<NativeStationQuote,String>{
        let preliminary=global_station::quote_station(self.selection,target,authority,None,StationQuoteStatus::AwaitingAsset);
        if preliminary.status!=StationQuoteStatus::AwaitingAsset{return Ok(NativeStationQuote{quote:preliminary,checked_tiles:None,physical_ready:false});}
        let (status,checked_tiles,witness)=self.inspect_actual(world,play,authority.ok_or("actual station owner unavailable")?,target)?;
        let quote=global_station::quote_station(self.selection,target,authority,witness.as_ref(),status);
        // Explicit physical witness only. A generic blocked support/checkpoint
        // status alone is not a real reviewed worksite or a purchase button.
        let physical_ready=witness.is_some()&&quote.status==StationQuoteStatus::AwaitingSupportAndCheckpoint;
        Ok(NativeStationQuote{quote,checked_tiles,physical_ready})
    }
    fn current_physical_witness(&mut self,world:&World,play:&NativeSessionPlay,authority:&dyn StationAuthorityRead,target:StationStage)
        ->Result<StationSiteWitness,String>{
        let preliminary=global_station::quote_station(self.selection,target,Some(authority),None,StationQuoteStatus::AwaitingAsset);
        if preliminary.status!=StationQuoteStatus::AwaitingAsset{return Err(format!("actual station admission denied: {:?}",preliminary.status));}
        let (status,_,witness)=self.inspect_actual(world,play,authority,target)?;
        witness.ok_or_else(||format!("actual station physical admission denied: {status:?}"))
    }
    fn inspect_actual(&mut self,world:&World,play:&NativeSessionPlay,authority:&dyn StationAuthorityRead,target:StationStage)
        ->Result<(StationQuoteStatus,Option<(u64,u64)>,Option<StationSiteWitness>),String>{
        let no=|reason|Ok((reason,None,None));
        let bridge=&play.bridge;
        let Some(frame)=bridge.extended_active_frame()else{return no(StationQuoteStatus::AwaitingActualFrame);};
        let source=bridge.source_sequence().ok_or("missing actual station source")?;
        if bridge.extended_world_identity()!=Some(self.world)||bridge.fault().is_some()||play.fatal_visual
            ||authority.world()!=self.world||!Arc::ptr_eq(self.authority_lifetime,authority.authority_lifetime())
            ||authority.source_sequence()!=source||authority.confirmed_frame()!=frame.frame
            ||authority.selected_station_terms()!=Some(self.selection.frozen_bytes()){
            return no(StationQuoteStatus::ForeignSelection);
        }
        let owner=world.get_resource::<ExtendedSessionOwner>().ok_or("actual extended station owner missing")?;
        let research=owner.research().ok_or("actual frozen station research missing")?;
        let economy=bridge.economy().ok_or("actual station wallet missing")?;
        if !station_purchase_role(bridge,owner)||owner.world_identity()!=self.world||!self.selection.matches_research(research)?
            ||authority.engineering_rank()!=research.rank(ResearchTrack::Engineering)||authority.balance().to_bits()!=economy.balance().to_bits(){return no(StationQuoteStatus::ForeignSelection);}
        let Some(plan)=native_homebase::ready_plan(world,bridge)else{return no(StationQuoteStatus::AwaitingBase);};
        if !self.selection.matches_plan(plan){return no(StationQuoteStatus::ForeignSelection);}
        let Some(view)=world.get_resource::<WorldView>()else{return no(StationQuoteStatus::AwaitingBase);};
        let Some(pilot)=world.get_resource::<Pilot>()else{return no(StationQuoteStatus::AwaitingBase);};
        let Some(center)=view.center else{return no(StationQuoteStatus::AwaitingBase);};
        if !plan.matches(&view.terrain,&view.layout){return no(StationQuoteStatus::ForeignSelection);}
        let movement=*bridge.runtime().movement();let actor=movement.foot_body();let local=plan.base().frame.to_local(actor);
        // Actual actor stands on the original populated central deck. Not
        // merely somewhere near the seeded village or an old road radius.
        if !movement.grounded()||!local.is_finite()||(local.y-2.8).abs()>0.22||local.x.abs()>5.8||!(-6.8..=6.8).contains(&local.z){return no(StationQuoteStatus::Occupied);}
        let fleet_required=owner.fleet_profile().is_some();let fleet_active=world.get_resource::<native_fleet::NativeFleetFrame>().is_some_and(|f|f.is_active(play));
        if fleet_required!=fleet_active{return no(StationQuoteStatus::Occupied);}
        let fleet=if fleet_required{let Some(f)=world.get_resource::<fleet::Fleet>()else{return no(StationQuoteStatus::Occupied);};
            if f.seated()||f.garage_open(){return no(StationQuoteStatus::Occupied);}Some(f)}else{None};
        let idx=NativeStationInspection::index(target).ok_or("invalid actual station target")?;
        if !refresh_source_entry(world,self.selection,&mut self.models[idx])?{return no(StationQuoteStatus::AwaitingAsset);}
        if curated_station(&view.terrain)&&self.terrain_fit[idx]!=Some(true){return no(StationQuoteStatus::AwaitingTerrainFit);}
        if self.models[idx].published||!live_station_local_ready(world,&self.models[idx],self.world,plan,pilot.frame){
            return no(StationQuoteStatus::AwaitingAsset);
        }
        let reference=self.selection.reference(target).ok_or("actual selected station reference missing")?;
        let safety=actual_station_safety(&self.models[idx],reference);
        let base=plan.base().frame;let mut reach=1_f64;
        for b in &safety{for x in [b.min.x,b.max.x]{for z in [b.min.z,b.max.z]{
            let q=base.to_body(DVec3::new(x,0.,z)).normalize();reach=reach.max(center.angle_between(q)*view.terrain.radius_m()+1.);
        }}}
        if !world.get_resource::<GlobalDecorBridge>().is_some_and(|d|d.local_ready_current(world,center,pilot.frame,reach)){return no(StationQuoteStatus::AwaitingBase);}
        // Immutable exact real foundation fit calculated once for this
        // selected live terrain. If old nominal E81 feet/ramp/berths do not
        // meet the actual earth, no quote until genuine support adaptation.
        let fits=if let Some(fits)=self.terrain_fit[idx]{fits}else{
            let fits=prepare_foundation_fit(&mut self.models[idx],&view.terrain,plan,reference);
            self.terrain_fit[idx]=Some(fits);fits
        };
        if !fits{return no(StationQuoteStatus::AwaitingTerrainFit);}
        let frost=bridge.surface().ok_or("actual station frost surface missing")?;
        // Only explicit combined Station+Industry may coexist with paid
        // rows. Check exact current canonical rows and actual current original
        // roots, then the real target safety bounds against all loaded original
        // principal/pipe/cable envelopes, robots and revealed gas. No blanket
        // deny merely because an unrelated, correctly placed solar/robot exists.
        if owner.combined_station_industry_enabled(){
            let Some(industry)=owner.industry()else{return no(StationQuoteStatus::AwaitingSupportAndCheckpoint);};
            let (Some(buildings),Some(robots),Some(gas))=(world.get_resource::<native_industry_scene::IndustryPresentation>(),
                world.get_resource::<native_robots::RobotPresentation>(),world.get_resource::<native_gas::NativeGasSites>())else{
                return no(StationQuoteStatus::AwaitingSupportAndCheckpoint);};
            let Some(home)=plan.base().frame.origin.try_normalize()else{return no(StationQuoteStatus::ForeignSelection);};
            let supply=industry.supply();let bots=industry.robots().robots();
            let buildings_ready=if owner.generator_terms().is_some(){
                let (Some(time),Some(selection))=(bridge.confirmed_world_time(),owner.station_selection())else{return no(StationQuoteStatus::AwaitingSupportAndCheckpoint);};
                let read=CombinedStationIndustryRead::new(authority.world(),authority.source_sequence(),time.confirmed_frame,authority.paid_stage(),selection,industry,frost);
                native_industry_scene::generator_profile_matches(world,bridge.profile().identity(),read.generator_terms)
                    &&buildings.combined_rows_current_with_generator(world,home,pilot.frame,&read,plan,false)
            }else{buildings.combined_rows_current(world,home,pilot.frame,supply.buildings(),false)};
            if !buildings_ready||!robots.combined_rows_current(world,pilot.frame,frost,bots,false)
                ||!gas.combined_rows_current(world,plan,pilot.frame,pilot.dir,supply.revealed_fields(),supply.buildings(),false){
                return no(StationQuoteStatus::AwaitingSupportAndCheckpoint);}
            if !buildings.station_safety_clear(plan,&safety)||!robots.station_safety_clear(plan,&safety)
                ||supply.revealed_fields().values().any(|&ground|plan.blocks_unrelated(ground,global_gas_sites::GAS_SITE_RADIUS_M)||{
                    let mut foot=base.to_local(ground);foot.y-=0.34;
                    safety.iter().any(|s|s.contains_body(foot,global_gas_sites::GAS_SITE_RADIUS_M,1.30))
                }){return no(StationQuoteStatus::Occupied);}
        }else{
            // Historic Station-only capability must not acquire unrelated
            // present industry/robot state through an unproved side path.
            if owner.industry().is_some_and(|s|!s.supply().buildings().is_empty()||!s.robots().robots().is_empty()){
                return no(StationQuoteStatus::AwaitingSupportAndCheckpoint);}
            if world.get_resource::<native_robots::RobotPresentation>().is_some_and(|r|r.has_rows())
                ||world.get_resource::<native_industry_scene::IndustryPresentation>().is_some_and(|r|r.has_rows()){
                return no(StationQuoteStatus::Occupied);}
        }
        for b in &safety{
            if b.contains_body(local,0.30,1.74){return no(StationQuoteStatus::Occupied);}
            if let Some(f)=fleet{
                let c=base.to_body(b.center());let h=b.half();let r=h.x.hypot(h.z)+0.10;
                // Conservative actual body-space sweep using verified paid
                // chassis geometry. Never treat the reference zone as a wall.
                if f.blocks_paid_body(view,frost,c,r,h.y+0.15){return no(StationQuoteStatus::Occupied);}
            }
        }
        if self.frost_scan.as_ref().is_none_or(|scan|!scan.matches(self.world,self.selection,target,authority.authority_lifetime(),frost)){
            *self.frost_scan=Some(StationFrostScan::new(self.world,self.selection,target,authority.authority_lifetime(),plan,frost)?);
        }
        let clear:ClearStationTiles=match self.frost_scan.as_mut().unwrap().step(self.world,source,frame.frame,authority.authority_lifetime(),frost)?{
            StationFrostRead::Checking{checked,total}=>return Ok((StationQuoteStatus::CheckingSnow,Some((checked,total)),None)),
            StationFrostRead::RetainedSnow{checked,total,..}=>return Ok((StationQuoteStatus::RetainedSnow,Some((checked,total)),None)),
            StationFrostRead::Clear(clear)=>clear,
        };
        let geometry=&self.models[idx].live.as_ref().ok_or("actual selected instantiated station geometry unavailable")?.geometry;
        let proof=StationSiteWitness::from_actual_scene(self.selection,geometry,clear,frost,authority.authority_lifetime(),self.world,source,frame.frame)?;
        // This is a true physical admission witness, not a Ready purchase:
        // quote_station still checks actual support/atomic V5 owner gate.
        Ok((StationQuoteStatus::Ready,None,Some(proof)))
    }
    fn prepare_publication_current(self,world:&'a mut World,view:&'a mut WorldView,plan:&NormalHomebasePlan,
        authority:&dyn StationAuthorityRead,witness:&StationSiteWitness,target:StationStage,frame:LocalFrame)->Result<PreparedStationPublication<'a>,String>{
        let idx=NativeStationInspection::index(target).ok_or("invalid actual station stage")?;
        if self.models[idx].published||authority.world()!=self.world||!Arc::ptr_eq(authority.authority_lifetime(),self.authority_lifetime)
            ||authority.selected_station_terms()!=Some(self.selection.frozen_bytes())||authority.confirmed_frame()==0{
            return Err("foreign or already published original station transaction".into());
        }
        let selection=self.selection.clone();
        let entry=&self.models[idx];
        if !selection.matches_plan(plan)||!plan.matches(&view.terrain,&view.layout)||self.terrain_fit[idx]!=Some(true)
            ||!live_station_local_ready(world,entry,self.world,plan,frame){return Err("actual original station support not prepared".into());}
        let physical=entry.live.as_ref().ok_or("actual neutral station geometry unavailable")?.physical.clone();
        let support=view.support.prepare_normal_station_support(&view.terrain,&view.layout,plan,physical)?;
        let entry=&mut self.models[idx];let root=entry.root.ok_or("actual prepared station root missing")?;
        let geometry=entry.live.as_ref().ok_or("actual prepared neutral station geometry missing")?.geometry.clone();
        // Exclusive mutable World/entry makes the already-proven root
        // insertion infallible. Visibility propagation must settle before
        // any further movement; resync returns Loading until it has.
        PreparedStationPublication::from_actual_prepared(&selection,witness,&geometry,authority,support,move |_receipt|{
            world.entity_mut(root).insert(Visibility::Inherited);entry.published=true;entry.visible_confirmed=false;entry.confirmed_frame=None;
        })
    }
}

/// Actual selected cold source/terrain/frost adapter. No live owner/scene
/// published yet. Used only for detached checkpoint restore/readback; it
/// cannot assert live scene readiness even for an unpaid Base stage.
pub(super) struct DetachedStationCheckpointWitness<'a>{
    pub sources:&'a DetachedStationSources,pub world:&'a World,pub terrain:&'a ForestTerrain,pub layout:&'a ForestLayout,
}
impl crate::global_extended_checkpoint::ExtendedSceneWitness for DetachedStationCheckpointWitness<'_>{
    fn confirmed_field(&self,_:crate::global_supply::GasFieldId,_:DVec3)->bool{false}
    fn confirmed_building(&self,_:&crate::global_supply::Building,_:Option<DVec3>)->bool{false}
    fn confirmed_robot(&self,_:crate::global_automation::RobotId,_:crate::global_automation::RobotKind,_:DVec3)->bool{false}
    fn confirmed_saved_station(&self,_:StationStage,_:&FrozenStationSelection,_:&FrostSurface)->bool{false}
    fn confirmed_detached_station_source(&self,stage:StationStage,selection:&FrozenStationSelection,candidate:&FrostSurface)->bool{
        self.sources.confirms(stage,selection,candidate,self.terrain,self.layout,self.world)
    }
}
/// Real live witness. Existing shared writer uses the same witness to
/// independently validate candidate old/new slots too; its detached hook
/// does NOT equate those stages with the currently published stage.
pub(super) struct LiveStationCheckpointWitness<'a>{
    pub inspection:&'a NativeStationInspection,pub world:&'a World,pub view:&'a WorldView,
    pub play:&'a NativeSessionPlay,pub owner:&'a ExtendedSessionOwner,
}
impl crate::global_extended_checkpoint::ExtendedSceneWitness for LiveStationCheckpointWitness<'_>{
    fn confirmed_field(&self,_:crate::global_supply::GasFieldId,_:DVec3)->bool{false}
    fn confirmed_building(&self,_:&crate::global_supply::Building,_:Option<DVec3>)->bool{false}
    fn confirmed_robot(&self,_:crate::global_automation::RobotId,_:crate::global_automation::RobotKind,_:DVec3)->bool{false}
    fn confirmed_saved_station(&self,stage:StationStage,selection:&FrozenStationSelection,frost:&FrostSurface)->bool{
        self.inspection.confirms_live_paid_stage(stage,selection,frost,self.world,self.view,self.play,self.owner)
    }
    fn confirmed_detached_station_source(&self,stage:StationStage,selection:&FrozenStationSelection,candidate:&FrostSurface)->bool{
        native_homebase::ready_plan_with_owner(self.world,&self.play.bridge,self.owner).is_some_and(|plan|
            self.inspection.confirms_detached_stage(self.world,self.view,plan,stage,selection,candidate))
    }
}
/// Original selected combined source readiness, not a live publication.
/// Both the detached checkpoint and the eventual sole quarantined native
/// owner use these same real source banks and exact normal Base plan.
pub(super) fn combined_sources_ready(world:&World,plan:&NormalHomebasePlan)->bool{
    world.get_resource::<WorldView>().is_some_and(|view|plan.matches(&view.terrain,&view.layout))
        &&native_industry_runtime::originals_ready(world)
}
/// Exact distinct cold composite. No current paid roots or owner are
/// borrowed from another session to verify a detached candidate.
pub(super) struct CombinedDetachedStationCheckpointWitness<'a>{
    station:DetachedStationCheckpointWitness<'a>,industry:native_industry_scene::IndustryRestore<'a>,plan:&'a NormalHomebasePlan,
}
impl<'a> CombinedDetachedStationCheckpointWitness<'a>{
    pub(super) fn new(sources:&'a DetachedStationSources,world:&'a World,terrain:&'a ForestTerrain,layout:&'a ForestLayout,plan:&'a NormalHomebasePlan)->Result<Self,String>{
        let view=world.get_resource::<WorldView>().ok_or("actual combined detached terrain/layout missing")?;
        let home=plan.base().frame.origin.try_normalize().ok_or("actual combined selected Base direction missing")?;
        if &sources.plan!=plan||!sources.selection.matches_plan(plan)||!plan.matches(terrain,layout)
            ||!std::ptr::eq(terrain,view.terrain.as_ref())||!std::ptr::eq(layout,view.layout.as_ref())||!combined_sources_ready(world,plan){
            return Err("foreign or unavailable actual combined detached station/industry sources".into());}
        Ok(Self{station:DetachedStationCheckpointWitness{sources,world,terrain,layout},
            industry:native_industry_scene::IndustryRestore{world,home,allow_robots:true},plan})
    }
}
/// Same actual IndustryRestore checks for both composed witnesses; the
/// original independent Station-only and Industry-only adapters are intact.
macro_rules! combined_industry_witness_methods {()=>{
    fn confirmed_field(&self,id:crate::global_supply::GasFieldId,ground:DVec3)->bool{self.industry.confirmed_field(id,ground)}
    fn confirmed_building(&self,b:&crate::global_supply::Building,link:Option<DVec3>)->bool{self.industry.confirmed_building(b,link)}
    fn confirmed_robot(&self,id:crate::global_automation::RobotId,kind:crate::global_automation::RobotKind,ground:DVec3)->bool{self.industry.confirmed_robot(id,kind,ground)}
    fn confirmed_saved_field(&self,id:crate::global_supply::GasFieldId,ground:DVec3,frost:&FrostSurface)->bool{self.industry.confirmed_saved_field(id,ground,frost)}
    fn confirmed_saved_building(&self,b:&crate::global_supply::Building,link:Option<DVec3>,frost:&FrostSurface)->bool{self.industry.confirmed_saved_building(b,link,frost)}
    fn confirmed_saved_building_links(&self,b:&crate::global_supply::Building,links:crate::global_supply::BuildLinks,
        rows:&BTreeMap<crate::global_supply::BuildingId,crate::global_supply::Building>,frost:&FrostSurface)->bool{
        self.industry.confirmed_saved_building_links(b,links,rows,frost)
    }
    fn confirmed_generator_profile(&self,forest:&crate::save::ForestWorldIdentity,expected:Option<crate::global_supply::gas_generator::FrozenGasGeneratorTerms>)->bool{
        self.industry.confirmed_generator_profile(forest,expected)
    }
    fn confirmed_saved_topology(&self,buildings:&[crate::global_supply::Building],frost:&FrostSurface)->bool{self.industry.confirmed_saved_topology(buildings,frost)}
    fn confirmed_scanner_catalogue(&self,forest:&crate::save::ForestWorldIdentity)->bool{self.industry.confirmed_scanner_catalogue(forest)}
    fn confirmed_robot_consumer(&self,forest:&crate::save::ForestWorldIdentity)->bool{self.industry.confirmed_robot_consumer(forest)}
    fn confirmed_robot_support_profile(&self,forest:&crate::save::ForestWorldIdentity,expected:Option<&FrozenRobotTrackProfile>)->bool{self.industry.confirmed_robot_support_profile(forest,expected)}
    fn confirmed_saved_robot_topology(&self,robots:&BTreeMap<crate::global_automation::RobotId,crate::global_automation::Robot>,
        buildings:&BTreeMap<crate::global_supply::BuildingId,crate::global_supply::Building>,frost:&FrostSurface)->bool{
        self.industry.confirmed_saved_robot_topology(robots,buildings,frost)}
}}
impl ExtendedSceneWitness for CombinedDetachedStationCheckpointWitness<'_>{
    combined_industry_witness_methods!();
    fn confirmed_saved_station(&self,_:StationStage,_:&FrozenStationSelection,_:&FrostSurface)->bool{false}
    fn confirmed_detached_station_source(&self,stage:StationStage,selection:&FrozenStationSelection,frost:&FrostSurface)->bool{
        self.station.confirmed_detached_station_source(stage,selection,frost)
    }
    fn confirmed_combined_station_industry(&self,read:&CombinedStationIndustryRead<'_>)->bool{
        self.station.confirmed_detached_station_source(read.stage,read.selection,read.frost)
            &&native_industry_scene::combined_station_topology(self.station.world,self.plan,read)
    }
}
/// Actual selected live composite. The existing save writer also uses its
/// detached hook to validate old/new candidate payloads; do not infer an
/// old stage/row from the current ECS or an unrelated live FrostSurface.
pub(super) struct CombinedLiveStationCheckpointWitness<'a>{
    station:LiveStationCheckpointWitness<'a>,industry:native_industry_scene::IndustryRestore<'a>,plan:&'a NormalHomebasePlan,
}
impl<'a> CombinedLiveStationCheckpointWitness<'a>{
    pub(super) fn new(inspection:&'a NativeStationInspection,world:&'a World,view:&'a WorldView,play:&'a NativeSessionPlay,owner:&'a ExtendedSessionOwner)->Result<Self,String>{
        let plan=native_homebase::ready_plan_with_owner(world,&play.bridge,owner).ok_or("actual combined original Base is not current")?;
        let home=plan.base().frame.origin.try_normalize().ok_or("actual combined selected Base direction missing")?;
        if !owner.combined_station_industry_enabled()||owner.world_identity()!=play.bridge.extended_world_identity().ok_or("actual combined world missing")?
            ||!world.get_resource::<WorldView>().is_some_and(|v|std::ptr::eq(v,view))||!combined_sources_ready(world,plan){
            return Err("foreign or unavailable actual combined live station/industry sources".into());}
        Ok(Self{station:LiveStationCheckpointWitness{inspection,world,view,play,owner},
            industry:native_industry_scene::IndustryRestore{world,home,allow_robots:true},plan})
    }
}
impl ExtendedSceneWitness for CombinedLiveStationCheckpointWitness<'_>{
    combined_industry_witness_methods!();
    fn confirmed_saved_station(&self,stage:StationStage,selection:&FrozenStationSelection,frost:&FrostSurface)->bool{
        self.station.confirmed_saved_station(stage,selection,frost)
    }
    fn confirmed_detached_station_source(&self,stage:StationStage,selection:&FrozenStationSelection,frost:&FrostSurface)->bool{
        self.station.confirmed_detached_station_source(stage,selection,frost)
    }
    fn confirmed_combined_station_industry(&self,read:&CombinedStationIndustryRead<'_>)->bool{
        self.station.confirmed_detached_station_source(read.stage,read.selection,read.frost)
            &&native_industry_scene::combined_station_topology(self.station.world,self.plan,read)
    }
    fn confirmed_live_combined_station_industry(&self,read:&CombinedStationIndustryRead<'_>)->bool{
        self.station.confirmed_saved_station(read.stage,read.selection,read.frost)
            &&combined_actual_rows_current(self.station.world,self.station.view,self.station.play,self.station.owner,self.plan,read,true)
    }
}
/// For the live-only clause require the CURRENT exact authoritative borrowed
/// rows, world, source, confirmed time and Frost instance. An older valid
/// detached geometry can never stand in for the actual publication.
fn combined_actual_rows_current(world:&World,view:&WorldView,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,
    plan:&NormalHomebasePlan,read:&CombinedStationIndustryRead<'_>,deep:bool)->bool{
    let bridge=&play.bridge;let Some(industry)=owner.industry()else{return false;};let Ok(station)=owner.station_read(bridge)else{return false;};
    let Some(selection)=owner.station_selection()else{return false;};let Some(pilot)=world.get_resource::<Pilot>()else{return false;};
    let Some(home)=plan.base().frame.origin.try_normalize()else{return false;};
    if !owner.combined_station_industry_enabled()||bridge.role()!=SessionRole::Solo||play.fatal_visual||bridge.fault().is_some()||owner.fault().is_some()
        ||bridge.extended_world_identity()!=Some(read.world)||station.world()!=read.world||bridge.source_sequence()!=Some(read.source_sequence)
        ||bridge.extended_active_frame().is_some()||bridge.confirmed_world_time().is_none_or(|t|t.confirmed_frame!=read.confirmed_frame)
        ||station.paid_stage()!=read.stage||selection.frozen_bytes()!=read.selection.frozen_bytes()||!selection.matches_plan(plan)
        ||!world.get_resource::<WorldView>().is_some_and(|v|std::ptr::eq(v,view))||view.center.is_none()
        ||bridge.surface().is_none_or(|f|!std::ptr::eq(f,read.frost))||!std::ptr::eq(industry.supply().buildings(),read.buildings)
        ||!std::ptr::eq(industry.supply().revealed_fields(),read.fields)||!std::ptr::eq(industry.robots().robots(),read.robots)
        ||!combined_sources_ready(world,plan)||!native_robots::RobotModels::matches_support_profile(world,owner.robot_track_profile())
        ||read.generator_terms!=owner.generator_terms()||!native_industry_scene::generator_profile_matches(world,bridge.profile().identity(),read.generator_terms)
        ||!view.support.normal_vehicle_support_ready(plan,read.stage.paid_wings().len()){return false;}
    world.get_resource::<native_industry_scene::IndustryPresentation>().is_some_and(|p|p.combined_rows_current_with_generator(world,home,pilot.frame,read,plan,deep))
        &&world.get_resource::<native_robots::RobotPresentation>().is_some_and(|p|p.combined_rows_current(world,pilot.frame,read.frost,read.robots,deep))
        &&world.get_resource::<native_gas::NativeGasSites>().is_some_and(|p|p.combined_rows_current(world,plan,pilot.frame,pilot.dir,read.fields,read.buildings,deep))
}
/// Cheap actual initial staging poll. The later one-time actual combined
/// StationActivationProof additionally asks for complete candidate topology
/// and deep current original instance proof through the composite witness.
pub(super) fn combined_live_ready(world:&World,view:&WorldView,play:&NativeSessionPlay,owner:&ExtendedSessionOwner)->bool{
    let Some(plan)=native_homebase::ready_plan_with_owner(world,&play.bridge,owner)else{return false;};
    let Ok(station)=owner.station_read(&play.bridge)else{return false;};let Some(industry)=owner.industry()else{return false;};
    let (Some(time),Some(frost),Some(selection))=(play.bridge.confirmed_world_time(),play.bridge.surface(),owner.station_selection())else{return false;};
    let read=CombinedStationIndustryRead::new(station.world(),station.source_sequence(),time.confirmed_frame,station.paid_stage(),selection,industry,frost);
    combined_actual_rows_current(world,view,play,owner,plan,&read,false)
}
fn station_pose(plan:&NormalHomebasePlan)->BodyPose{
    let f=plan.base().frame;BodyPose{origin:f.origin,x:f.right,y:f.up,z:f.back,scale:Vec3::ONE}
}
fn station_entry_pose(plan:&NormalHomebasePlan,entry:&ModelEntry)->BodyPose{
    let mut pose=station_pose(plan);
    if let Some(foundation)=entry.foundation.as_ref(){pose.origin+=plan.base().frame.up*foundation.lift_m;}
    pose
}
/// Current paid native presentation owner only. No hidden or merely quoted
/// wing, no change to physical support/ledger/activation, no new scene.
pub(super) fn drive_cloth(world:&mut World,input:Option<(u64,&global_living_nature::LivingNatureInput<'_>)>)->Result<bool,String>{
    if !world.contains_resource::<NativeStationInspection>(){return Ok(false);}
    world.resource_scope(|world,mut station:Mut<NativeStationInspection>|{
        let station=&mut *station;
        let (plan,paid,frame,accepted,support)={
            let Some(play)=world.get_resource::<NativeSessionPlay>()else{return Ok(false);};
            let Some(actual)=world.get_resource::<ExtendedSessionOwner>()else{return Ok(false);};
            let Some(view)=world.get_resource::<WorldView>()else{return Ok(false);};
            let Some(frame)=world.get_resource::<Pilot>().map(|p|p.frame)else{return Ok(false);};
            let Ok(authority)=actual.station_read(&play.bridge)else{return Ok(false);};
            if actual.station_activation_pending()||play.bridge.station_solo_pending()
                ||authority.world()!=station.world||!Arc::ptr_eq(authority.authority_lifetime(),&station.authority_lifetime)
                ||authority.selected_station_terms()!=Some(station.selection.frozen_bytes())||play.bridge.fault().is_some(){return Ok(false);}
            let Some(plan)=native_homebase::selected_station_reservation(world,&play.bridge).cloned()else{return Ok(false);};
            if !station.selection.matches_plan(&plan)||!plan.matches(&view.terrain,&view.layout){return Ok(false);}
            let accepted=input.filter(|(seed,i)|*seed==play.bridge.profile().identity().seed
                &&i.frame==frame&&!play.fatal_visual&&!play.shop&&!play.bridge.station_solo_pending()
            &&play.history_ready&&play.snow_ready&&play.object_scene_frame==Some(frame)&&play.object_stamp.is_some()
            &&play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())==play.object_stamp
                &&play.bridge.confirmed_world_time().is_some_and(|t|
                    (t.phase_tick as f64/f64::from(global_world_time::WORLD_TICK_HZ)-i.visual_time_s).abs()<=1e-8));
            let support=station.models.each_ref().map(|entry|entry.live.as_ref().is_some_and(|live|{
                let geometry=live.physical.clone();let (path,pin)=geometry.source();
                view.support.normal_station_support_matches_with_foundation(&plan,geometry.wing(),path,pin,entry.foundation_witness.as_deref())
            }));
            (plan,authority.paid_stage(),frame,accepted,support)
        };
        let mut drove=false;
        for (index,entry) in station.models.iter_mut().enumerate(){
            if entry.target>paid||!entry.published||!entry.visible_confirmed||!support[index]||entry.cloth.is_none(){continue;}
            if !root_binding(world,entry,station.world,&plan){return Err("actual paid original cloth root changed".into());}
            let root=entry.root.ok_or("actual paid original cloth root lost")?;
            let root_pose=station_entry_pose(&plan,entry).transform(frame).compute_affine();
            drove|=entry.cloth.as_mut().expect("checked owned paid cloth").drive(world,root,root_pose,accepted)?;
        }
        Ok(drove)
    })
}
/// Actual paid, visible original wing only. Its unchanged physical support
/// candidate is not enough: bind the same immutable owner/plan/source and
/// exact current propagated root before accepting any optical roof triangle.
pub(super) fn weather_roof_owner_current(station:&NativeStationInspection,source:native_homebase::OriginalRoofSource,
    candidate:preview_world_support::OriginalShelterCandidate,bridge:&GlobalSessionBridge,actual:&ExtendedSessionOwner)->bool{
    use preview_world_support::OriginalShelterKind;
    let OriginalShelterKind::StationWing(wing)=candidate.kind else{return false;};
    let target=match wing{NormalStationWing::Workshop=>StationStage::Workshop,NormalStationWing::Hangar=>StationStage::Hangar};
    let Ok(authority)=actual.station_read(bridge)else{return false;};
    if source.world!=station.world||bridge.scene_world_identity()!=Some(station.world)||bridge.fault().is_some()||actual.fault().is_some()
        ||actual.station_activation_pending()||bridge.station_solo_pending()||authority.world()!=station.world
        ||!Arc::ptr_eq(authority.authority_lifetime(),&station.authority_lifetime)||authority.paid_stage()<target
        ||authority.selected_station_terms()!=Some(station.selection.frozen_bytes()){return false;}
    let Some(pin)=station.selection.reference(target).map(|r|r.asset())else{return false;};
    candidate.source_path==pin.path&&candidate.source_fnv64==pin.fnv64&&station.models.iter().any(|entry|entry.target==target
        &&entry.root==Some(source.root)&&entry.scene.id()==source.scene&&entry.published&&entry.visible_confirmed
        &&entry.live.as_ref().is_some_and(|live|entry.geometry.as_ref().is_some_and(|g|g.matches_loaded_original(&live.geometry))))
}
pub(super) fn weather_roof_source(world:&World,candidate:preview_world_support::OriginalShelterCandidate,frame:LocalFrame)
    ->Option<native_homebase::OriginalRoofSource>{
    use preview_world_support::OriginalShelterKind;
    let OriginalShelterKind::StationWing(wing)=candidate.kind else{return None;};
    let target=match wing{NormalStationWing::Workshop=>StationStage::Workshop,NormalStationWing::Hangar=>StationStage::Hangar};
    let station=world.get_resource::<NativeStationInspection>()?;let play=world.get_resource::<NativeSessionPlay>()?;
    let actual=world.get_resource::<ExtendedSessionOwner>()?;let view=world.get_resource::<WorldView>()?;
    let authority=actual.station_read(&play.bridge).ok()?;let plan=native_homebase::selected_station_reservation(world,&play.bridge)?;
    if actual.station_activation_pending()||play.bridge.station_solo_pending()||play.bridge.fault().is_some()||actual.fault().is_some()
        ||authority.world()!=station.world||play.bridge.scene_world_identity()!=Some(station.world)
        ||!Arc::ptr_eq(authority.authority_lifetime(),&station.authority_lifetime)||authority.paid_stage()<target
        ||authority.selected_station_terms()!=Some(station.selection.frozen_bytes())||!station.selection.matches_plan(plan)
        ||candidate.frame!=plan.base().frame||!plan.matches(&view.terrain,&view.layout){return None;}
    let entry=station.models.iter().find(|e|e.target==target)?;let root=entry.root?;let live=entry.live.as_ref()?;
    let pin=station.selection.reference(target)?.asset();
    if candidate.source_path!=pin.path||candidate.source_fnv64!=pin.fnv64||!entry.published||!entry.visible_confirmed
        ||entry.geometry.as_ref().is_none_or(|g|!g.matches_loaded_original(&live.geometry))
        ||!view.support.normal_station_support_matches_with_foundation(plan,wing,pin.path,pin.fnv64,entry.foundation_witness.as_deref())
        ||!root_binding(world,entry,station.world,plan)||!instance_ready(world,root)
        ||stamp(&entry.file).ok()!=Some(entry.stamp)||world.get::<InheritedVisibility>(root)!=Some(&InheritedVisibility::VISIBLE)
        ||!native_homebase::propagated_affine_matches(world.get::<GlobalTransform>(root)?.affine(),station_entry_pose(plan,entry).transform(frame).compute_affine()){
        return None;
    }
    let server=world.get_resource::<AssetServer>()?;
    if !server.is_loaded_with_dependencies(entry.scene.id())||!native_homebase::roof_asset_path(server,entry.scene.id(),pin.path,|l|l=="Scene0"){return None;}
    Some(native_homebase::OriginalRoofSource{root,scene:entry.scene.id(),world:station.world})
}
pub(super) fn weather_roof_primitives(world:&World,source:native_homebase::OriginalRoofSource,only:Option<Entity>)
    ->Vec<native_homebase::OriginalRoofPrimitive>{
    let Some(station)=world.get_resource::<NativeStationInspection>().filter(|s|s.world==source.world)else{return Vec::new();};
    let Some(entry)=station.models.iter().find(|e|e.root==Some(source.root)&&e.scene.id()==source.scene)else{return Vec::new();};
    let Some(live)=entry.live.as_ref()else{return Vec::new();};
    let Some(pin)=station.selection.reference(entry.target).map(|r|r.asset())else{return Vec::new();};
    let (art,parent,index,ids):(&str,&str,usize,&[usize])=match entry.target{
        StationStage::Workshop=>("Art / WorkshopAssembly","WorkshopAssembly",8,&[0,5,8,12]),
        StationStage::Hangar=>("Art / Architektur","Architektur",9,&[4,5,6,7]),
        StationStage::Base=>return Vec::new(),
    };
    live.meshes.iter().filter(|p|!p.collider&&only.is_none_or(|e|e==p.entity)).filter_map(|p|{
        if let Some(original)=p.derived_from{
            // V2 trimmed source still contains unchanged authored roof faces.
            // The original pinned asset/path and exact removed ramp ranges
            // were proven before publication. Use the actual derived mesh
            // (never the hidden original or generated foundation as roof).
            if entry.foundation.is_none()||entry.target!=StationStage::Workshop{return None;}
            derived_station_roof_primitive(world,source,p,pin.path,original,art,parent,index,ids)
        }else{native_homebase::roof_primitive(world,source,pin.path,p.entity,p.mesh,p.material?,p.pose,art,parent,index,ids)}
    }).collect()
}
fn derived_station_roof_primitive(world:&World,source:native_homebase::OriginalRoofSource,p:&LiveStationMesh,path:&str,
    original:AssetId<Mesh>,art:&str,parent:&str,index:usize,ids:&[usize])->Option<native_homebase::OriginalRoofPrimitive>{
    let art_entity=world.get::<ChildOf>(p.entity)?.parent();let art_parent=world.get::<ChildOf>(art_entity)?.parent();let material=p.material?;
    if world.get::<Name>(art_entity)?.as_str()!=art||world.get::<Name>(art_parent)?.as_str()!=parent
        ||world.get::<Mesh3d>(p.entity)?.0.id()!=p.mesh||world.get::<MeshMaterial3d<StandardMaterial>>(p.entity)?.0.id()!=material
        ||world.get::<SceneContactTag>(p.entity)!=Some(&SceneContactTag::SolidBlocker)
        ||world.get::<InheritedVisibility>(p.entity)!=Some(&InheritedVisibility::VISIBLE){return None;}
    let pose=local_pose(world,p.entity,Some(source.root))?;
    if !native_homebase::propagated_affine_matches(pose,p.pose)
        ||!native_homebase::propagated_affine_matches(world.get::<GlobalTransform>(p.entity)?.affine(),world.get::<GlobalTransform>(source.root)?.affine()*p.pose){return None;}
    let server=world.get_resource::<AssetServer>()?;
    if !native_homebase::roof_asset_path(server,original,path,|label|ids.iter().any(|i|label==format!("Mesh{index}/Primitive{i}")))
        ||!native_homebase::roof_asset_path(server,material,path,|label|label.starts_with("Material")&&label.ends_with("/std")){return None;}
    let actual=world.get_resource::<Assets<StandardMaterial>>()?.get(material)?;
    if !matches!(actual.alpha_mode,AlphaMode::Opaque)||actual.specular_transmission!=0.
        ||world.get_resource::<Assets<Mesh>>()?.get(p.mesh)?.primitive_topology()!=PrimitiveTopology::TriangleList{return None;}
    Some(native_homebase::OriginalRoofPrimitive{entity:p.entity,mesh:p.mesh,material,pose:p.pose})
}
/// Shared geometry-only staging. Callers must separately prove their actual
/// role, selected paid stage and lifetime; this never admits a purchase or
/// installs support. Both native roles use the identical neutral importer.
fn stage_original_entry(world:&mut World,entry:&mut ModelEntry,identity:WorldIdentity,selection:&FrozenStationSelection,plan:&NormalHomebasePlan,frame:LocalFrame)->Result<bool,String>{
        if !refresh_source_entry(world,selection,entry)?{return Ok(false);}
        let target=entry.target;let pose=station_entry_pose(plan,entry);
        if entry.root.is_none(){
            let root=world.spawn((Name::new(format!("Original neutral paid station {:?}",target)),NativeOriginalStationRoot{world:identity,target},
                SolidSceneRoot,pose.transform(frame),pose,WorldAssetRoot(entry.scene.clone()),Visibility::Hidden)).id();
            entry.root=Some(root);return Ok(false);
        }
        let root=entry.root.ok_or("actual hidden station root missing")?;
        if !root_binding(world,entry,identity,plan){return Err("original hidden station root identity lost".into());}
        // Actual BodyPose follows the current floating-origin frame; it is
        // still the exact immutable original base, not a second placement.
        world.entity_mut(root).insert(pose.transform(frame));
        if !instance_ready(world,root){if entry.live.is_some(){return Err("verified station instance lost".into());}return Ok(false);}
        if entry.live.is_none(){
            let entities=station_descendants(world,root)?;
            let reference=selection.reference(target).ok_or("selected station reference missing")?;
            let (measured,roles)=measure_model(world,&entities,Some(root),world.resource::<Assets<Mesh>>(),world.resource::<Assets<StandardMaterial>>(),reference)?;
            let actual=VerifiedStationGeometry::verify(selection,target,measured)?;
            let source=entry.geometry.as_ref().ok_or("verified original station source missing")?;
            if !source.matches_loaded_original(&actual){return Err("instantiated neutral station differs from verified original source".into());}
            let meshes=roles.iter().map(|role|live_mesh_stamp(world,root,*role)).collect::<Result<Vec<_>,_>>()?;
            // Original COL helper material is alpha-zero; make it explicitly
            // hidden and ignored by actual scene ray contacts. The analytic
            // physical COL proof remains, visible real Art gets real contact.
            // No invisible helper may block the player's actual heat target.
            for m in &meshes{let mut ent=world.entity_mut(m.entity);if m.collider{
                ent.insert((Visibility::Hidden,SceneContactTag::Ignore));
            }else{ent.insert(SceneContactTag::SolidBlocker);}}
            let (physical,meshes,adjusted_markers)=if let Some(foundation)=entry.foundation.as_ref(){
                // The neutral imported geometry above is independently sealed.
                // Build and validate the actual adaptive art/markers before
                // binding the exact same analytic support; still hidden.
                bind_foundation_art(world,root,plan,reference,&actual,meshes,foundation)?
            }else{(actual.physical_support(),meshes,Vec::new())};
            entry.live=Some(LiveStationModel{geometry:actual,physical,meshes,adjusted_markers});
        }
        if !live_station_local_ready(world,entry,identity,plan,frame){return Err("verified neutral station mesh/pose changed".into());}
        if entry.published{
            let visible=paid_station_presentation_current(world,entry,plan,frame)?;
            entry.visible_confirmed|=visible;if visible{entry.confirmed_frame=Some(frame);}return Ok(visible);
        }
        Ok(true)
}
/// Both authored Workshop sides were independently audited on their exact
/// original binary primitive triangle ordering. Only connected ramp pieces
/// are removed from the *instance-local clone*; original source, other
/// triangles, COL refs, joints and unrelated parts stay unchanged.
// Exact whole primitive triangle counts, connected ramp range and measured
// aggregate Y/Z bounds for both mirrored original sides. X bounds follow side.
const WORKSHOP_RAMP_TRIANGLES:[(usize,usize,usize,usize,[f64;4]);4]=[
    (0,3028,1324,2108,[-0.551546,2.727469,6.956086,23.285166]),
    (1,1132,368,1040,[-0.030765,2.794654,6.997650,21.111832]),
    (3,7828,2280,3288,[-0.453498,2.688971,7.540984,23.285166]),
    (4,12560,2940,4004,[-0.453498,2.688971,7.540984,23.285166]),
];
fn without_triangle_range(indices:&[u32],first:usize,end:usize)->Result<Vec<u32>,String>{
    let a=first.checked_mul(3).ok_or("invalid reviewed ramp triangle start")?;let b=end.checked_mul(3).ok_or("invalid reviewed ramp triangle end")?;
    if indices.len()%3!=0||a>=b||b>indices.len()||b-a==indices.len(){return Err("actual original ramp triangle closure differs".into());}
    let mut out=Vec::with_capacity(indices.len()-(b-a));out.extend_from_slice(&indices[..a]);out.extend_from_slice(&indices[b..]);Ok(out)
}
fn trim_workshop_ramp(world:&mut World,root:Entity,reference:&StationReference,meshes:&mut [LiveStationMesh])->Result<Handle<StandardMaterial>,String>{
    let path=reference.asset().path;
    if !matches!(path,"forest/claude/infrastructure/workshop/workshop_right_lod0.glb"|"forest/claude/infrastructure/workshop/workshop_left_lod0.glb"){
        return Err("unreviewed Workshop native ramp source".into());}
    let mut timber=None;
    for (primitive,total,first,end,yz) in WORKSHOP_RAMP_TRIANGLES{
        let label=format!("Mesh8/Primitive{primitive}");
        let mut candidates=meshes.iter().enumerate().filter(|(_,m)|!m.collider&&native_homebase::roof_asset_path(world.resource::<AssetServer>(),m.mesh,path,|l|l==label));
        let Some((idx,m))=candidates.next()else{return Err("actual reviewed Workshop ramp primitive missing".into());};
        if candidates.next().is_some(){return Err("nonunique reviewed Workshop ramp primitive".into());}
        let art=world.get::<ChildOf>(m.entity).ok_or("reviewed ramp Art parent missing")?.parent();
        let parent=world.get::<ChildOf>(art).ok_or("reviewed ramp assembly parent missing")?.parent();
        if !under(world,m.entity,root)||world.get::<Name>(art).is_none_or(|n|n.as_str()!="Art / WorkshopAssembly")
            ||world.get::<Name>(parent).is_none_or(|n|n.as_str()!="WorkshopAssembly")||m.derived_from.is_some(){
            return Err("actual reviewed Workshop source hierarchy changed".into());}
        let original_id=m.mesh;
        let original=world.resource::<Assets<Mesh>>().get(original_id).ok_or("reviewed original Workshop mesh unavailable")?;
        if original.primitive_topology()!=PrimitiveTopology::TriangleList{return Err("reviewed Workshop primitive not triangles".into());}
        let all:Vec<u32>=original.indices().ok_or("reviewed indexed Workshop primitive missing")?.iter().map(|i|i as u32).collect();
        if all.len()!=total*3{return Err("actual reviewed original Workshop primitive triangle count differs".into());}
        let trimmed=without_triangle_range(&all,first,end)?;
        let (points,_)=mesh_positions(world,m.entity,Some(root),world.resource::<Assets<Mesh>>(),&mut 0usize)?;
        // Independent source audit proved these exact connected components
        // lie on the ramp, not roof/door joints. Recheck the real imported
        // positions in the base chart before mutating this instance.
        let mut min=DVec3::splat(f64::INFINITY);let mut max=DVec3::splat(f64::NEG_INFINITY);
        for &i in &all[first*3..end*3]{let p=*points.get(i as usize).ok_or("reviewed ramp position missing")?;
            if !p.is_finite(){return Err("reviewed imported Workshop ramp position invalid".into());}min=min.min(p);max=max.max(p);}
        let (xmin,xmax)=if path.ends_with("workshop_left_lod0.glb"){(-26.242001,-6.708)}else{(6.708,26.242001)};
        if min.distance(DVec3::new(xmin,yz[0],yz[2]))>0.001||max.distance(DVec3::new(xmax,yz[1],yz[3]))>0.001{
            return Err("reviewed imported Workshop ramp component bounds differ".into());}
        let mut cloned=original.clone();cloned.insert_indices(bevy::mesh::Indices::U32(trimmed));
        if primitive==4{timber=Some(world.get::<MeshMaterial3d<StandardMaterial>>(m.entity).ok_or("original ramp timber material missing")?.0.clone());}
        let entity=m.entity;let handle=world.resource_mut::<Assets<Mesh>>().add(cloned);
        world.entity_mut(entity).insert(Mesh3d(handle.clone()));
        meshes[idx].mesh=handle.id();meshes[idx].derived_from=Some(original_id);
    }
    timber.ok_or("actual original Workshop ramp timber not bound".into())
}
#[derive(Default)]
struct FoundationMeshRows{points:Vec<[f32;3]>,normals:Vec<[f32;3]>,uvs:Vec<[f32;2]>}
fn foundation_rows(parts:&[FoundationPart],lift:f64)->Result<[FoundationMeshRows;4],String>{
    let mut rows:[FoundationMeshRows;4]=std::array::from_fn(|_|FoundationMeshRows::default());
    if parts.is_empty()||parts.len()>1024||!lift.is_finite(){return Err("actual foundation render part budget invalid".into());}
    for part in parts{
        let i=match part.art{FoundationArt::StoneFoot=>0,FoundationArt::TimberPier=>1,FoundationArt::GroundPlatform=>2,FoundationArt::GroundRamp=>3};
        append_foundation_vertices(&mut rows[i],part.vertices().map(|p|p-DVec3::Y*lift))?;
    }Ok(rows)
}
fn append_foundation_vertices(row:&mut FoundationMeshRows,v:[DVec3;8])->Result<(),String>{
    if v.iter().any(|p|!p.is_finite()){return Err("actual generated foundation vertices invalid".into());}
    for triangle in FoundationPart::TRIANGLES{let [a,b,c]=triangle.map(|i|v[i as usize]);
        let normal=(b-a).cross(c-a).try_normalize().ok_or("actual generated foundation face degenerate")?;
        // Flat outward faces and metre-scale UVs. Same exact original
        // eight physical vertices, no art-only rounding of the slopes.
        let n=normal.as_vec3().to_array();let axis=normal.abs();
        for p in [a,b,c]{row.points.push(p.as_vec3().to_array());row.normals.push(n);
            row.uvs.push(if axis.y>=axis.x.max(axis.z){[p.x as f32,p.z as f32]}else if axis.x>=axis.z{[p.z as f32,p.y as f32]}else{[p.x as f32,p.y as f32]});}
    }Ok(())
}
fn bind_foundation_art(world:&mut World,root:Entity,plan:&NormalHomebasePlan,reference:&StationReference,
    actual:&VerifiedStationGeometry,mut meshes:Vec<LiveStationMesh>,foundation:&StationFoundationPlan)
    ->Result<(StationPhysicalGeometry,Vec<LiveStationMesh>,Vec<(Entity,String,DVec3)>),String>{
    if !foundation.matches(plan,&actual.physical_support())||foundation.adjusted_markers.len()!=reference.markers().len(){return Err("foreign actual adaptive original station foundation".into());}
    let rows=foundation_rows(&foundation.parts,foundation.lift_m)?;
    let timber=if actual.target()==StationStage::Workshop{Some(trim_workshop_ramp(world,root,reference,&mut meshes)?)}else{None};
    let entities=station_descendants(world,root)?;let mut markers=Vec::new();
    for (name,expected) in &foundation.adjusted_markers{
        let original=reference.markers().get(name).ok_or("adjusted marker absent in verified original")?;
        let mut candidates=entities.iter().copied().filter(|e|world.get::<Name>(*e).is_some_and(|n|n.as_str()==name));
        let entity=candidates.next().ok_or("actual adjusted station marker missing")?;
        if candidates.next().is_some()||world.get::<Mesh3d>(entity).is_some()||!expected.is_finite(){return Err("invalid actual adjusted station marker".into());}
        let neutral=local_pose(world,entity,Some(root)).ok_or("actual neutral station marker pose missing")?.transform_point3(Vec3::ZERO).as_dvec3();
        if neutral.distance(*original)>0.001{return Err("actual neutral station marker differs before adaptive binding".into());}
        let target=*expected-DVec3::Y*foundation.lift_m;
        let parent=world.get::<ChildOf>(entity).ok_or("station marker hierarchy missing")?.parent();
        let parent_pose=if parent==root{Affine3A::IDENTITY}else{local_pose(world,parent,Some(root)).ok_or("invalid station marker parent pose")?};
        let local=parent_pose.inverse().transform_point3(target.as_vec3());
        if !local.is_finite(){return Err("invalid adaptive station marker inverse pose".into());}
        world.get_mut::<Transform>(entity).ok_or("actual station marker transform missing")?.translation=local;
        let moved=local_pose(world,entity,Some(root)).ok_or("actual adjusted marker pose unavailable")?.transform_point3(Vec3::ZERO).as_dvec3();
        if moved.distance(target)>0.001{return Err("actual adapted station marker position differs".into());}
        markers.push((entity,name.clone(),target));
    }
    for (i,row) in rows.into_iter().enumerate(){if row.points.is_empty(){continue;}
        let material=if i==3&&timber.is_some(){timber.as_ref().unwrap().clone()}else{
            let color=match i{0=>Color::srgb(0.39,0.42,0.40),1=>Color::srgb(0.37,0.23,0.14),2=>Color::srgb(0.50,0.40,0.28),_=>Color::srgb(0.58,0.44,0.30)};
            world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial{base_color:color,perceptual_roughness:0.91,..default()})};
        let mesh=Mesh::new(PrimitiveTopology::TriangleList,bevy::asset::RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,row.points.clone()).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,row.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0,row.uvs);
        let handle=world.resource_mut::<Assets<Mesh>>().add(mesh);
        let entity=world.spawn((Name::new(format!("Verified V2 station physical foundation {i}")),Mesh3d(handle.clone()),MeshMaterial3d(material.clone()),
            Transform::IDENTITY,Visibility::Inherited,SceneContactTag::SolidBlocker,ChildOf(root))).id();
        let (points,_)=mesh_positions(world,entity,Some(root),world.resource::<Assets<Mesh>>(),&mut 0usize)?;
        if points.len()!=row.points.len()||points.iter().zip(&row.points).any(|(a,b)|a.distance(Vec3::from_array(*b).as_dvec3())>1e-6){
            return Err("actual visible generated foundation mesh differs from exact physical vertices".into());}
        let mut seal=live_mesh_stamp(world,root,MeasuredMeshRole{entity,collider:false})?;
        seal.generated_foundation=true;meshes.push(seal);
    }
    let physical=actual.physical_support().with_adaptive_foundation(plan,foundation.clone())?;
    Ok((physical,meshes,markers))
}
fn live_foundation_matches(w:&World,entry:&ModelEntry,_plan:&NormalHomebasePlan,live:&LiveStationModel,root:Entity)->bool{
    match (entry.foundation.as_ref(),live.physical.adaptive_foundation()){
        (None,None)=>entry.foundation_witness.is_none()&&live.adjusted_markers.is_empty(),
        (Some(expected),Some(actual))=>entry.foundation_witness.is_some()&&actual==expected
            &&live.adjusted_markers.len()==expected.adjusted_markers.len()
            &&live.adjusted_markers.iter().all(|(e,name,point)|w.get::<Name>(*e).is_some_and(|n|n.as_str()==name)
                &&w.get::<Mesh3d>(*e).is_none()&&local_pose(w,*e,Some(root)).is_some_and(|p|p.transform_point3(Vec3::ZERO).as_dvec3().distance(*point)<=0.001)),
        _=>false,
    }
}
fn root_binding(w:&World,entry:&ModelEntry,world:WorldIdentity,plan:&NormalHomebasePlan)->bool{
    let Some(root)=entry.root else{return false;};let expected=station_entry_pose(plan,entry);
    w.get::<NativeOriginalStationRoot>(root).is_some_and(|s|s.world==world&&s.target==entry.target)
        &&w.get::<SolidSceneRoot>(root).is_some()&&w.get::<ChildOf>(root).is_none()&&w.get::<WorldAssetRoot>(root).is_some_and(|s|s.0==entry.scene)
        &&w.get::<BodyPose>(root).is_some_and(|p|p.origin==expected.origin&&p.x==expected.x&&p.y==expected.y&&p.z==expected.z&&p.scale==expected.scale)
        &&w.get::<Visibility>(root)==Some(&if entry.published{Visibility::Inherited}else{Visibility::Hidden})
}
fn instance_ready(w:&World,root:Entity)->bool{
    w.get::<WorldInstance>(root).is_some_and(|id|w.get_resource::<WorldInstanceSpawner>().is_some_and(|s|s.instance_is_ready(**id)))
}
fn live_mesh_stamp(w:&World,root:Entity,role:MeasuredMeshRole)->Result<LiveStationMesh,String>{
    let entity=role.entity;let mesh=w.get::<Mesh3d>(entity).ok_or("actual station instance mesh missing")?.0.id();
    let material=w.get::<MeshMaterial3d<StandardMaterial>>(entity).map(|m|m.0.id());
    let pose=local_pose(w,entity,Some(root)).ok_or("actual neutral station instance relative pose missing")?;
    if !w.get_resource::<Assets<Mesh>>().is_some_and(|a|a.get(mesh).is_some())||!role.collider&&material.is_none(){
        return Err("actual station instance mesh/material not loaded".into());
    }
    Ok(LiveStationMesh{entity,mesh,material,pose,collider:role.collider,derived_from:None,generated_foundation:false})
}
fn station_cloth_pose(w:&World,entry:&ModelEntry,root:Entity,m:&LiveStationMesh)->Result<Option<Affine3A>,String>{
    // The full neutral original mesh seal is immutable. No unpaid/staged
    // scene or physical helper can ever admit a cloth pose.
    if m.collider||!entry.published{return Ok(None);}
    entry.cloth.as_ref().map(|cloth|cloth.expected_pose(w,root,m.entity,m.pose)).transpose().map(Option::flatten)
}
/// Structural/local proof also valid for an intentionally hidden staged
/// instance. Published movement/ray readiness additionally requires its
/// actual current propagated root and every measured mesh below.
fn live_station_local_ready(w:&World,entry:&ModelEntry,world:WorldIdentity,plan:&NormalHomebasePlan,frame:LocalFrame)->bool{
    let Some(root)=entry.root else{return false;};let Some(live)=entry.live.as_ref()else{return false;};
    let expected=station_entry_pose(plan,entry).transform(frame);
    if !root_binding(w,entry,world,plan)||!instance_ready(w,root)||stamp(&entry.file).ok()!=Some(entry.stamp)
        ||!w.get_resource::<AssetServer>().is_some_and(|s|s.is_loaded_with_dependencies(entry.scene.id()))
        ||!w.get::<Transform>(root).is_some_and(|t|t.translation==expected.translation&&t.rotation==expected.rotation&&t.scale==expected.scale)
        ||entry.geometry.as_ref().is_none_or(|g|!g.matches_loaded_original(&live.geometry))
        ||!live_foundation_matches(w,entry,plan,live,root){return false;}
    !live.meshes.is_empty()&&live.meshes.iter().all(|m|{
        let local_current=match station_cloth_pose(w,entry,root,m){
            Ok(Some(expected))=>local_pose(w,m.entity,Some(root)).is_some_and(|actual|native_homebase::propagated_affine_matches(actual,expected)),
            Ok(None)=>local_pose(w,m.entity,Some(root))==Some(m.pose),
            Err(_)=>false,
        };
        w.get::<Mesh3d>(m.entity).is_some_and(|s|s.0.id()==m.mesh)
            &&w.get_resource::<Assets<Mesh>>().is_some_and(|a|a.get(m.mesh).is_some())
            &&w.get::<MeshMaterial3d<StandardMaterial>>(m.entity).map(|s|s.0.id())==m.material
            &&m.material.is_none_or(|id|w.get_resource::<Assets<StandardMaterial>>().is_some_and(|a|a.get(id).is_some()))
            &&local_current
            &&if m.collider{w.get::<Visibility>(m.entity)==Some(&Visibility::Hidden)&&w.get::<SceneContactTag>(m.entity)==Some(&SceneContactTag::Ignore)}
                else{visible(w,m.entity,Some(root))&&w.get::<SceneContactTag>(m.entity)==Some(&SceneContactTag::SolidBlocker)}
    })
}
/// Only a real previous confirmed chart and its actual still-propagated
/// root can request early subtree propagation. If normal Bevy propagation
/// already reached the new chart, the original seal alone is sufficient.
fn previous_paid_rebase(old:Option<Affine3A>,actual:Option<Affine3A>,current:Affine3A)->bool{
    current.is_finite()&&old.zip(actual).is_some_and(|(old,actual)|
        native_homebase::propagated_affine_matches(actual,old)
        &&!native_homebase::propagated_affine_matches(actual,current))
}
/// Independently check the ACTUAL propagated scene transforms used by the
/// renderer and native ray queries. A correct local BodyPose alone is not
/// sufficient directly after the floating-origin frame changes. Missing
/// prior visible entities/tags/assets are already structural errors above;
/// ordinary finite transform lag yields Loading, not a disappearance fault.
fn paid_station_presentation_current(w:&World,entry:&ModelEntry,plan:&NormalHomebasePlan,frame:LocalFrame)->Result<bool,String>{
    let root=entry.root.ok_or("actual paid station root missing")?;
    let live=entry.live.as_ref().ok_or("actual paid station verified meshes missing")?;
    if !entry.published{return Err("unpaid hidden station has no published scene readiness".into());}
    let expected=station_entry_pose(plan,entry).transform(frame).compute_affine();
    let check_global=|e:Entity,pose:Affine3A|->Result<bool,String>{
        match w.get::<GlobalTransform>(e){
            Some(g) if g.affine().is_finite()=>Ok(native_homebase::propagated_affine_matches(g.affine(),pose)),
            None if !entry.visible_confirmed=>Ok(false),
            _=>Err("actual paid station propagated transform lost".into()),
        }
    };
    let mut pending=!check_global(root,expected)?;
    if w.get::<InheritedVisibility>(root)!=Some(&InheritedVisibility::VISIBLE){
        if entry.visible_confirmed{return Err("previously visible paid station root disappeared".into());}pending=true;
    }
    for mesh in &live.meshes{
        let current=station_cloth_pose(w,entry,root,mesh)?.unwrap_or(mesh.pose);
        pending|=!check_global(mesh.entity,expected*current)?;
        // COL remains a hidden physical helper, never an actual visible
        // scene ray target. Its propagated visibility must also settle.
        let wanted=!mesh.collider;
        if w.get::<InheritedVisibility>(mesh.entity).map(|v|v.get())!=Some(wanted){
            if entry.visible_confirmed{return Err("previously confirmed paid station mesh visibility changed".into());}pending=true;
        }
    }
    for (marker,_,_) in &live.adjusted_markers{
        let pose=local_pose(w,*marker,Some(root)).ok_or("actual adaptive station marker pose missing")?;
        pending|=!check_global(*marker,expected*pose)?;
    }
    Ok(!pending)
}
fn local_pose(w:&World,mut e:Entity,root:Option<Entity>)->Option<Affine3A>{let mut a=Affine3A::IDENTITY;
    for _ in 0..64{if Some(e)==root{return Some(a);}if let Some(t)=w.get::<Transform>(e){a=t.compute_affine()*a;}
        match w.get::<ChildOf>(e){Some(parent)=>e=parent.parent(),None=>return root.is_none().then_some(a)}}None}
fn under(w:&World,mut e:Entity,ancestor:Entity)->bool{for _ in 0..64{if e==ancestor{return true;}
    let Some(parent)=w.get::<ChildOf>(e)else{return false;};e=parent.parent();}false}
fn visible(w:&World,mut e:Entity,root:Option<Entity>)->bool{for _ in 0..64{if Some(e)==root{return true;}
    if w.get::<Visibility>(e)==Some(&Visibility::Hidden){return false;}
    match w.get::<ChildOf>(e){Some(parent)=>e=parent.parent(),None=>return root.is_none()}}false}
fn loaded_material(w:&World,e:Entity,materials:&Assets<StandardMaterial>)->bool{w.get::<MeshMaterial3d<StandardMaterial>>(e).is_some_and(|m|materials.get(&m.0).is_some())}
fn mesh_positions(w:&World,e:Entity,root:Option<Entity>,meshes:&Assets<Mesh>,budget:&mut usize)->Result<(Vec<DVec3>,Vec<usize>),String>{
    let data=meshes.get(&w.get::<Mesh3d>(e).ok_or("station source mesh missing")?.0).ok_or("actual loaded station mesh missing")?;
    if data.primitive_topology()!=PrimitiveTopology::TriangleList{return Err("actual station mesh isn't triangles".into());}
    let Ok(VertexAttributeValues::Float32x3(p))=data.try_attribute(Mesh::ATTRIBUTE_POSITION)else{return Err("actual station mesh lacks positions".into());};
    *budget=budget.checked_add(p.len()).ok_or("station source vertex count overflow")?;if *budget>MAX_SCENE_VERTICES||p.is_empty(){return Err("station source vertex budget exceeded".into());}
    let m=local_pose(w,e,root).ok_or("actual station mesh bad transform chain")?;
    let vertices:Vec<_>=p.iter().map(|p|m.transform_point3(Vec3::from_array(*p)).as_dvec3()).collect();
    let indices=data.indices().map_or_else(||(0..p.len()).collect::<Vec<_>>(),|i|i.iter().collect());
    if vertices.iter().any(|v|!v.is_finite())||indices.len()<3||indices.len()%3!=0||indices.iter().any(|i|*i>=vertices.len()){
        return Err("invalid loaded station mesh indices/vertices".into());}
    Ok((vertices,indices))
}
fn source_entities(w:&World)->Result<Vec<Entity>,String>{
    let mut entities=BTreeSet::new();
    let mut names=w.try_query::<(Entity,&Name)>().ok_or("station source named nodes missing")?;
    for (e,_) in names.iter(w){entities.insert(e);if entities.len()>MAX_NODES{return Err("station source node budget exceeded".into());}}
    let mut mesh_query=w.try_query::<(Entity,&Mesh3d)>().ok_or("source station mesh query missing")?;
    for (e,_) in mesh_query.iter(w){entities.insert(e);if entities.len()>MAX_NODES{return Err("station source node budget exceeded".into());}}
    if entities.is_empty(){return Err("actual selected station source is empty".into());}Ok(entities.into_iter().collect())
}
fn source_node_stamp(w:&World,e:Entity)->Result<SourceNodeStamp,String>{
    let pose=local_pose(w,e,None).filter(|p|p.is_finite()).ok_or("actual station source node pose missing")?;
    Ok(SourceNodeStamp{entity:e,name:w.get::<Name>(e).map(|n|n.as_str().to_string()),parent:w.get::<ChildOf>(e).map(|p|p.parent()),pose,
        visibility:w.get::<Visibility>(e).cloned(),mesh:w.get::<Mesh3d>(e).map(|m|m.0.id()),material:w.get::<MeshMaterial3d<StandardMaterial>>(e).map(|m|m.0.id())})
}
/// Actual selected source WorldAsset. The same importer measure also runs
/// independently on the one real hidden instance, relative to its root.
/// Store exact original node/handle witness so the detached save proof
/// checks the very same still-loaded source, not a stale measured table.
fn measure_source(scene:&WorldAsset,meshes:&Assets<Mesh>,materials:&Assets<StandardMaterial>,reference:&StationReference)
    ->Result<(StationImportMeasurement,Vec<SourceNodeStamp>),String>{
    let w=&scene.world;let entities=source_entities(w)?;
    let (measured,_)=measure_model(w,&entities,None,meshes,materials,reference)?;
    let nodes=entities.into_iter().map(|e|source_node_stamp(w,e)).collect::<Result<Vec<_>,_>>()?;
    Ok((measured,nodes))
}
fn source_witness_current(world:&World,entry:&ModelEntry)->bool{
    if entry.geometry.is_none()||entry.source_nodes.is_empty()||stamp(&entry.file).ok()!=Some(entry.stamp)
        ||!world.get_resource::<AssetServer>().is_some_and(|s|s.is_loaded_with_dependencies(entry.scene.id())){return false;}
    let Some(source)=world.get_resource::<Assets<WorldAsset>>().and_then(|a|a.get(&entry.scene))else{return false;};
    let Ok(entities)=source_entities(&source.world)else{return false;};
    if entities.len()!=entry.source_nodes.len(){return false;}
    let Some(meshes)=world.get_resource::<Assets<Mesh>>()else{return false;};let Some(materials)=world.get_resource::<Assets<StandardMaterial>>()else{return false;};
    entry.source_nodes.iter().zip(entities).all(|(stored,e)|stored.entity==e
        &&source_node_stamp(&source.world,e).is_ok_and(|actual|&actual==stored)
        &&stored.mesh.is_none_or(|id|meshes.get(id).is_some())&&stored.material.is_none_or(|id|materials.get(id).is_some()))
}
fn refresh_source_entry(world:&World,selection:&FrozenStationSelection,entry:&mut ModelEntry)->Result<bool,String>{
    if stamp(&entry.file)?!=entry.stamp{return Err("selected original station file changed after verification".into());}
    let server=world.get_resource::<AssetServer>().ok_or("station source asset server missing")?;
    if !server.is_loaded_with_dependencies(entry.scene.id()){
        if entry.geometry.is_some(){return Err("verified station source scene no longer loaded".into());}return Ok(false);
    }
    if entry.geometry.is_some(){
        if entry.source_nodes.is_empty(){return Err("verified station original source witness absent".into());}
        return Ok(true);
    }
    let source=world.get_resource::<Assets<WorldAsset>>().and_then(|a|a.get(&entry.scene)).ok_or("actual station source scene missing")?;
    let meshes=world.get_resource::<Assets<Mesh>>().ok_or("station source mesh assets missing")?;
    let materials=world.get_resource::<Assets<StandardMaterial>>().ok_or("station source material assets missing")?;
    let expected=selection.reference(entry.target).ok_or("actual station source reference missing")?;
    let (measured,nodes)=measure_source(source,meshes,materials,expected)?;
    let geometry=VerifiedStationGeometry::verify(selection,entry.target,measured)?;
    entry.geometry=Some(geometry);entry.source_nodes=nodes;Ok(true)
}
/// Bounded actual instance descendants only, never scan the resident world.
fn station_descendants(w:&World,root:Entity)->Result<Vec<Entity>,String>{
    let Some(children)=w.get::<Children>(root)else{return Err("actual station instance descendants unavailable".into());};
    let mut work:Vec<Entity>=children.iter().collect();let mut result=Vec::new();let mut seen=BTreeSet::new();
    while let Some(e)=work.pop(){if !seen.insert(e)||seen.len()>MAX_NODES{return Err("actual station hierarchy exceeds original bound".into());}
        result.push(e);if let Some(c)=w.get::<Children>(e){work.extend(c.iter());}}
    if result.is_empty(){return Err("actual empty station instance".into());}Ok(result)
}
#[derive(Clone,Copy)]
struct MeasuredMeshRole{entity:Entity,collider:bool}
fn measure_model(w:&World,entities:&[Entity],root:Option<Entity>,meshes:&Assets<Mesh>,materials:&Assets<StandardMaterial>,reference:&StationReference)
    ->Result<(StationImportMeasurement,Vec<MeasuredMeshRole>),String>{
    if entities.is_empty()||entities.len()>MAX_NODES{return Err("actual station model node bound exceeded".into());}
    let mut names:BTreeMap<String,Vec<Entity>>=BTreeMap::new();
    for &e in entities{if let Some(n)=w.get::<Name>(e){names.entry(n.as_str().to_string()).or_default().push(e);}}
    let named=|name:&str|->Result<Entity,String>{let row=names.get(name).ok_or_else(||format!("missing actual station node {name}"))?;
        if row.len()!=1{return Err(format!("nonunique actual station node {name}"));}Ok(row[0])};
    let mut anchors=BTreeMap::new();
    for name in reference.markers().keys(){let e=named(name)?;
        if w.get::<Mesh3d>(e).is_some(){return Err(format!("station anchor {name} isn't an empty reference"));}
        anchors.insert(name.clone(),local_pose(w,e,root).ok_or("invalid station marker ancestry")?.transform_point3(Vec3::ZERO).as_dvec3());
    }
    let collider_nodes:Vec<_>=reference.solids().iter().map(|s|named(s.name())).collect::<Result<_,_>>()?;
    for (name,row) in &names{if name.starts_with("COL_")&&row.iter().any(|&e|!collider_nodes.iter().any(|&c|under(w,e,c))){
        return Err("unexpected original station COL root".into());}}
    let joints:Vec<_>=reference.joints().iter().map(|j|named(&j.name)).collect::<Result<_,_>>()?;
    let mut collider_triangles:BTreeMap<String,Vec<[DVec3;3]>>=reference.solids().iter().map(|s|(s.name().to_string(),Vec::new())).collect();
    let mut joint_bounds:BTreeMap<String,StationBounds>=BTreeMap::new();let mut neutral_parts=Vec::new();let mut mesh_roles=Vec::new();
    let mut budget=0usize;let mut visible_meshes=0usize;let mut visible_top=f64::NEG_INFINITY;
    for &e in entities{if w.get::<Mesh3d>(e).is_none(){continue;}
        let collider=collider_nodes.iter().position(|&n|under(w,e,n));
        if collider.is_none()&&!visible(w,e,root){continue;}
        let (vertices,indices)=mesh_positions(w,e,root,meshes,&mut budget)?;
        mesh_roles.push(MeasuredMeshRole{entity:e,collider:collider.is_some()});
        if let Some(i)=collider{
            if indices.len()>MAX_COLLIDER_INDICES{return Err("station actual COL index bound exceeded".into());}
            let key=reference.solids()[i].name();let out=collider_triangles.get_mut(key).ok_or("station actual COL destination missing")?;
            if out.len()+indices.len()/3>MAX_COLLIDER_INDICES/3{return Err("station actual COL triangle bound exceeded".into());}
            out.extend(indices.chunks_exact(3).map(|t|[vertices[t[0]],vertices[t[1]],vertices[t[2]]]));continue;
        }
        if !loaded_material(w,e,materials){return Err("actual visible station material missing".into());}
        visible_meshes+=1;let mut min=DVec3::splat(f64::INFINITY);let mut max=DVec3::splat(f64::NEG_INFINITY);
        for p in vertices {min=min.min(p);max=max.max(p);visible_top=visible_top.max(p.y);}
        for (i,&joint) in joints.iter().enumerate(){if under(w,e,joint){let key=&reference.joints()[i].name;
            joint_bounds.entry(key.clone()).and_modify(|b|{b.min=b.min.min(min);b.max=b.max.max(max);}).or_insert(StationBounds{min,max});
            if neutral_parts.len()>=42{return Err("actual neutral station primitive bound exceeded".into());}
            neutral_parts.push((key.clone(),min,max));
        }}
    }
    Ok((StationImportMeasurement{asset:reference.asset(),anchors,triangles:collider_triangles,joints:joint_bounds,neutral_parts,visible_meshes,visible_top},mesh_roles))
}
fn curated_station(terrain:&ForestTerrain)->bool{
    terrain.selected_planet_recipe().is_some_and(|r|r.version()==global_save_adapter::planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION)
}
fn foundation_input(reference:&StationReference)->FoundationReference{
    let b=reference.ground_bounds();
    FoundationReference{markers:reference.markers().clone(),zones:reference.zones().iter().map(|(name,b)|(name.clone(),(b.min,b.max))).collect(),
        ground_bounds:(b.min,b.max),lane_width_m:reference.detail("lane_width_m"),aircraft_height_m:reference.detail("cessna_height_m")}
}
fn prepare_foundation_fit(entry:&mut ModelEntry,terrain:&ForestTerrain,plan:&NormalHomebasePlan,reference:&StationReference)->bool{
    if !curated_station(terrain){return terrain_fit(terrain,plan.base().frame,reference)&&entry.foundation.is_none();}
    let Some(geometry)=entry.geometry.as_ref()else{return false;};
    // Only the exact reviewed workshop-side primitive recipe may adapt its
    // original ramp art. Another side remains unavailable rather than
    // removing unrelated source components based on approximate bounds.
    if entry.target==StationStage::Workshop&&!matches!(reference.asset().path,"forest/claude/infrastructure/workshop/workshop_right_lod0.glb"|"forest/claude/infrastructure/workshop/workshop_left_lod0.glb"){
        eprintln!("V2 original station workshop side has no reviewed native ramp adaptation: {}",reference.asset().path);return false;
    }
    match geometry.physical_support().prepare_adaptive_foundation(terrain,plan,&foundation_input(reference)){
        Ok(f)=>{entry.foundation_witness=Some(f.witness_bytes());entry.foundation=Some(f);true},
        Err(error)=>{eprintln!("V2 actual station foundation unavailable {:?}: {error}",entry.target);false}
    }
}
fn foundation_source_matches(entry:&ModelEntry,terrain:&ForestTerrain,plan:&NormalHomebasePlan)->bool{
    if !curated_station(terrain){return entry.foundation.is_none()&&entry.foundation_witness.is_none();}
    entry.foundation.as_ref().zip(entry.geometry.as_ref()).is_some_and(|(f,g)|
        entry.foundation_witness.is_some()&&f.matches(plan,&g.physical_support()))
}
fn actual_station_safety(entry:&ModelEntry,reference:&StationReference)->Vec<StationBounds>{
    let mut bounds:Vec<_>=reference.safety_bounds().collect();
    if let Some(f)=entry.foundation.as_ref(){
        for b in &mut bounds{b.min.y=b.min.y.min(b.min.y+f.lift_m);b.max.y=b.max.y.max(b.max.y+f.lift_m);}
        for part in &f.parts{let v=part.vertices();let min=v.iter().fold(DVec3::splat(f64::INFINITY),|a,p|a.min(*p));
            let max=v.iter().fold(DVec3::splat(f64::NEG_INFINITY),|a,p|a.max(*p));bounds.push(StationBounds{min,max});}
    }bounds
}
fn real_ground(terrain:&ForestTerrain,frame:BuildingFrame,x:f64,z:f64)->Option<(f64,f64)>{
    let dir=frame.to_body(DVec3::new(x,0.,z)).try_normalize()?;let s=terrain.sample(dir)?;
    (s.water==terrain::WaterKind::Dry).then(|| (frame.to_local(s.ground_position()).y,s.slope_radians().to_degrees()))
}
/// Strict original physical post/ramp/berth terrain-fit witness. Existing
/// old E81 nominal foot heights are not automatically true on the new
/// planet. When they don't match, the corresponding actual support meshes
/// and colliders need coherent adjustment BEFORE any paid scene is allowed.
fn terrain_fit(terrain:&ForestTerrain,frame:BuildingFrame,r:&StationReference)->bool{
    let mut posts=0usize;
    for (name,p) in r.markers(){if name.starts_with("Post_Foot_"){
        posts+=1;if real_ground(terrain,frame,p.x,p.z).is_none_or(|(y,slope)|(y-p.y).abs()>0.06||slope>14.){return false;}
    }}
    let expected_posts=if r.target()==StationStage::Workshop{4}else{8};if posts!=expected_posts{return false;}
    if r.target()==StationStage::Workshop{
        let Some(p)=r.markers().get("Ramp_Toe")else{return false;};let Some(width)=r.detail("lane_width_m")else{return false;};
        if !width.is_finite()||width<1.0||width>12.0{return false;}
        for x in [-width*0.42,0.,width*0.42]{if real_ground(terrain,frame,p.x+x,p.z).is_none_or(|(y,slope)|(y-p.y).abs()>0.12||slope>14.){return false;}}
    }else{
        for (name,p) in r.markers(){if name.starts_with("Berth_")||name.starts_with("Exit_"){
            if real_ground(terrain,frame,p.x,p.z).is_none_or(|(y,slope)|(y-p.y).abs()>0.12||slope>12.){return false;}
        }}
    }
    let b=r.ground_bounds();let d=b.max-b.min;let nx=(d.x/1.5).ceil() as usize;let nz=(d.z/1.5).ceil() as usize;
    if nx==0||nz==0||nx>100||nz>100{return false;}
    let roof=r.solids().iter().find(|s|s.name()=="COL_Roof");let aircraft=r.detail("cessna_height_m");
    for i in 0..=nx{for j in 0..=nz{
        let x=b.min.x+d.x*i as f64/nx as f64;let z=b.min.z+d.z*j as f64/nz as f64;
        let Some((y,slope))=real_ground(terrain,frame,x,z)else{return false;};
        if slope>14.{return false;}
        for solid in r.solids().iter().filter(|s|matches!(s.name(),"COL_Ramp"|"COL_Deck")){
            let q=solid.bounds();if x>=q.min.x&&x<=q.max.x&&z>=q.min.z&&z<=q.max.z&&y>solid.top_y(z)+0.04{return false;}
        }
        if r.target()==StationStage::Hangar{
            for (name,zone) in r.zones(){if name.starts_with("Bay_Aircraft_")&&x>=zone.min.x&&x<=zone.max.x&&z>=zone.min.z&&z<=zone.max.z{
                let (Some(roof),Some(h))=(roof,aircraft)else{return false;};
                let rb=roof.bounds();if x>=rb.min.x&&x<=rb.max.x&&z>=rb.min.z&&z<=rb.max.z&&y+h+0.10>roof.bottom_y(z){return false;}
            }}
        }
    }}true
}

#[cfg(test)]
mod adaptive_native_station_tests{
    use super::*;
    #[test]
    fn paid_rebase_requires_real_previous_chart_not_startup_or_foreign_pose(){
        let old=Affine3A::from_translation(Vec3::new(1.,2.,3.));
        let new=Affine3A::from_translation(Vec3::new(1.2,2.,3.));
        let foreign=Affine3A::from_translation(Vec3::new(10.,2.,3.));
        assert!(previous_paid_rebase(Some(old),Some(old),new));
        assert!(!previous_paid_rebase(None,Some(old),new));
        assert!(!previous_paid_rebase(Some(old),None,new));
        assert!(!previous_paid_rebase(Some(old),Some(foreign),new));
        assert!(!previous_paid_rebase(Some(old),Some(new),new));
        assert!(!previous_paid_rebase(Some(old),Some(old),old));
        let tiny=Affine3A::from_translation(Vec3::new(1.0001,2.,3.));
        assert!(!previous_paid_rebase(Some(old),Some(old),tiny));
        let invalid=Affine3A::from_translation(Vec3::splat(f32::NAN));
        assert!(!previous_paid_rebase(Some(old),Some(invalid),new));
        assert!(!previous_paid_rebase(Some(old),Some(old),invalid));
    }
    #[test]
    fn original_ramp_range_removes_only_selected_triangle_ordinals(){
        let input:Vec<u32>=(0..60).collect();
        let kept=without_triangle_range(&input,4,12).unwrap();
        assert_eq!(&kept[..12],&input[..12]);assert_eq!(&kept[12..],&input[36..]);
        assert!(without_triangle_range(&input,0,20).is_err());
        assert!(without_triangle_range(&input,4,21).is_err());
        assert!(without_triangle_range(&input,4,4).is_err());
    }
    #[test]
    fn exact_foundation_vertices_are_rendered_with_outward_normals(){
        let v=[DVec3::new(0.,0.,0.),DVec3::new(1.,0.,0.),DVec3::new(0.,1.,0.),DVec3::new(1.,1.,0.),
            DVec3::new(0.,0.,2.),DVec3::new(1.,0.,2.),DVec3::new(0.,1.5,2.),DVec3::new(1.,1.5,2.)];
        let mut row=FoundationMeshRows::default();append_foundation_vertices(&mut row,v).unwrap();
        assert_eq!(row.points.len(),36);assert_eq!(row.normals.len(),36);assert_eq!(row.uvs.len(),36);
        let center=v.iter().copied().sum::<DVec3>()/8.;
        for (tri,points) in FoundationPart::TRIANGLES.iter().zip(row.points.chunks_exact(3)){
            for (idx,p) in tri.iter().zip(points){assert_eq!(*p,v[*idx as usize].as_vec3().to_array());}
        }
        for (p,n) in row.points.chunks_exact(3).zip(row.normals.chunks_exact(3)){
            let face=p.iter().map(|p|Vec3::from_array(*p).as_dvec3()).sum::<DVec3>()/3.;
            let normal=Vec3::from_array(n[0]).as_dvec3();assert!(normal.dot(face-center)>0.0);assert!((normal.length()-1.).abs()<1e-6);
        }
        assert!(append_foundation_vertices(&mut FoundationMeshRows::default(),[DVec3::ZERO;8]).is_err());
    }
}
