//! V17 original paid Station geometry, one actual visible copy per peer.
//! No Guest wallet, purchase trait, simulated stage, ACK or Grant producer.
use super::*;
use crate::global_extended_owner::{GuestHdCombinedTopologyRead,HdCombinedGuestTerms,HostHdCombinedTopologyRequest};
use crate::transport::{CombinedStationRead,CombinedStationStage,HdCombinedTopologyChallenge,SessionBinding};
use crate::global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank;

#[derive(Clone)]
enum Scope {
    Host(Arc<()>),
    Guest{binding:SessionBinding,challenge:HdCombinedTopologyChallenge,lease:Arc<()>},
}
impl Scope {
    fn same(&self,next:&Self)->bool{match(self,next){
        (Self::Host(a),Self::Host(b))=>Arc::ptr_eq(a,b),
        (Self::Guest{binding:a,challenge:ac,lease:al},Self::Guest{binding:b,challenge:bc,lease:bl})=>a==b&&ac==bc&&Arc::ptr_eq(al,bl),
        _=>false,
    }}
}
struct StageFrontier{scope:Scope,stage:StationStage,source:u64,frame:u64,peer:Option<(SessionBinding,HdCombinedTopologyChallenge)>}
impl StageFrontier {
    fn contains_clear_prefix(&self,current:&Self)->bool{
        self.scope.same(&current.scope)&&self.stage==current.stage&&self.source<=current.source&&self.frame<=current.frame
    }
}
/// Actual selected base + paid original support, exact current authoritative
/// frontier. This opaque read is only ONE half of a future full topology
/// proof. No dynamic robot/Fleet or remote contact admission is implied.
pub(crate) struct CombinedStationPhysicalRead{
    world:WorldIdentity,terms:Vec<u8>,frontier:StageFrontier,
}
impl CombinedStationPhysicalRead{
    pub(crate) fn world(&self)->WorldIdentity{self.world}
    pub(crate) fn stage(&self)->StationStage{self.frontier.stage}
    pub(crate) fn source(&self)->u64{self.frontier.source}
    pub(crate) fn frame(&self)->u64{self.frontier.frame}
    pub(crate) fn terms(&self)->&[u8]{&self.terms}
    pub(crate) fn matches_host_pending(&self,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner)->bool{
        let Scope::Host(lifetime)=&self.frontier.scope else{return false;};
        let Ok(current)=owner.station_read(bridge)else{return false;};
        bridge.role()==SessionRole::Host&&bridge.hd_network_quarantined()&&owner.station_activation_pending()
            &&self.world==owner.world_identity()&&current.world()==self.world&&current.confirmed_frame()==0
            &&self.frontier.peer.is_none()&&Arc::ptr_eq(lifetime,current.authority_lifetime())
            &&self.frontier.stage==current.paid_stage()&&self.frontier.source==current.source_sequence()
            &&bridge.source_sequence()==Some(self.frontier.source)&&bridge.confirmed_world_time().map(|t|t.confirmed_frame)==Some(self.frontier.frame)
            &&current.selected_station_terms()==Some(self.terms.as_slice())
            &&bridge.hd_combined_network_terms().is_some_and(|(_,s,_)|s==self.terms.as_slice())
    }
    pub(crate) fn matches_host_live(&self,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner)->bool{
        let Scope::Host(lifetime)=&self.frontier.scope else{return false;};
        let Ok(current)=owner.station_read(bridge)else{return false;};
        bridge.role()==SessionRole::Host&&!bridge.hd_network_quarantined()&&!owner.station_activation_pending()
            &&bridge.extended_active_frame().is_none()&&owner.fault().is_none()&&self.world==owner.world_identity()
            &&current.world()==self.world&&current.confirmed_frame()==0&&Arc::ptr_eq(lifetime,current.authority_lifetime())
            &&self.frontier.peer.is_none()&&self.frontier.stage==current.paid_stage()&&self.frontier.source==current.source_sequence()
            &&bridge.source_sequence()==Some(self.frontier.source)&&bridge.confirmed_world_time().map(|t|t.confirmed_frame)==Some(self.frontier.frame)
            &&current.selected_station_terms()==Some(self.terms.as_slice())
            &&bridge.hd_combined_network_terms().is_some_and(|(_,s,_)|s==self.terms.as_slice())
    }
    pub(crate) fn matches_host_request(&self,bridge:&GlobalSessionBridge,request:&HostHdCombinedTopologyRequest)->bool{
        let Scope::Host(lifetime)=&self.frontier.scope else{return false;};
        self.world==request.binding().world&&self.frontier.peer==Some((request.binding(),request.challenge()))
            &&Arc::ptr_eq(lifetime,request.lifetime())&&self.frontier.stage==stage(request.structural().station())
            &&self.frontier.source==request.structural().source()&&self.frontier.frame==request.clock().confirmed_frame
            &&bridge.source_sequence()==Some(self.frontier.source)&&bridge.confirmed_world_time()==Some(request.clock())
            &&bridge.pending_host_hd_combined_topology_ack()==self.frontier.peer
            &&bridge.hd_combined_network_terms().is_some_and(|(_,s,_)|s==self.terms.as_slice())
    }
    pub(crate) fn matches_guest(&self,bridge:&GlobalSessionBridge,read:&GuestHdCombinedTopologyRead)->bool{
        let Scope::Guest{binding,challenge,lease}=&self.frontier.scope else{return false;};
        let Some(candidate)=read.candidate(bridge)else{return false;};
        let Some((b,c,source,clock,current_lease))=bridge.guest_hd_combined_topology_frontier()else{return false;};
        self.world==b.world&&*binding==b&&*challenge==c&&Arc::ptr_eq(lease,&current_lease)
            &&candidate.binding()==b&&candidate.challenge()==c&&Arc::ptr_eq(lease,candidate.lease())
            &&self.frontier.peer==Some((b,c))&&self.frontier.stage==stage(candidate.structural().station())
            &&self.frontier.source==source&&self.frontier.frame==clock.confirmed_frame
            &&bridge.hd_combined_network_terms().is_some_and(|(_,s,_)|s==self.terms.as_slice())
    }
}
fn stage(s:CombinedStationRead)->StationStage{match s.stage{
    CombinedStationStage::Base=>StationStage::Base,CombinedStationStage::Workshop=>StationStage::Workshop,CombinedStationStage::Hangar=>StationStage::Hangar,
}}
/// Actual source cache for V17 only. Holds the immutable selected originals
/// and visible geometry state, never authoritative ownership or money.
#[derive(Resource)]
pub(crate) struct CombinedStationScene{
    world:WorldIdentity,role:SessionRole,host_lifetime:Option<Arc<()>>,sources:DetachedStationSources,
    clear_prefix:Option<StageFrontier>,scene_scope:Option<Scope>,frost_scan:Option<StationFrostScan>,
}
impl CombinedStationScene{
    fn prepare(world:&World,root:&Path,plan:&NormalHomebasePlan,bridge:&GlobalSessionBridge,selection:&FrozenStationSelection,
        host_lifetime:Option<Arc<()>>)->Result<Self,String>{
        let (identity,plan_bytes,tree_tag)=bridge.hd_network_scene_selection().ok_or("actual V17 HD scene missing")?;
        let (_,station_bytes,_)=bridge.hd_combined_network_terms().ok_or("actual V17 combined selection missing")?;
        let role=bridge.role();let bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual V17 Fleet bank missing")?;
        if identity.epoch==0||identity.profile==0||bridge.extended_world_identity()!=Some(identity)||bridge.network_world()!=Some(identity)
            ||bridge.fault().is_some()||!bridge.hd_network_quarantined()||bridge.extended_active_frame().is_some()
            ||role==SessionRole::Solo||(role==SessionRole::Host)!=host_lifetime.is_some()
            ||plan.frozen_selection_bytes().as_slice()!=plan_bytes||selection.frozen_bytes()!=station_bytes
            ||!selection.matches_plan(plan)||!selection.matches_verified_fleet_bank(root,bank)
            ||world.get_resource::<VerifiedOwnerTreeBank>().is_none_or(|b|b.profile_tag()!=Some(tree_tag)||!b.matches_root(root)){
            return Err("foreign actual V17 station source".into());
        }
        if world.contains_resource::<NativeStationInspection>()||world.contains_resource::<Self>(){
            return Err("duplicate actual native station owner".into());
        }
        let view=world.get_resource::<WorldView>().ok_or("actual V17 terrain missing")?;
        let sources=DetachedStationSources::prepare(root,world.resource::<AssetServer>(),selection.clone(),plan.clone(),&view.terrain,&view.layout)?;
        Ok(Self{world:identity,role,host_lifetime,sources,clear_prefix:None,scene_scope:None,frost_scan:None})
    }
    pub(crate) fn prepare_host(world:&World,root:&Path,plan:&NormalHomebasePlan,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner)->Result<Self,String>{
        let read=owner.station_read(bridge)?;
        if bridge.role()!=SessionRole::Host||!owner.station_activation_pending()||owner.fault().is_some()||read.confirmed_frame()!=0
            ||read.world()!=owner.world_identity(){return Err("actual dormant V17 Host station authority missing".into());}
        Self::prepare(world,root,plan,bridge,owner.station_selection().ok_or("actual V17 owner station missing")?,Some(read.authority_lifetime().clone()))
    }
    pub(crate) fn prepare_guest(world:&World,root:&Path,plan:&NormalHomebasePlan,bridge:&GlobalSessionBridge,terms:&HdCombinedGuestTerms)->Result<Self,String>{
        if bridge.role()!=SessionRole::Guest||bridge.extended_world_identity()!=Some(terms.world())||bridge.economy().is_some()
            ||world.contains_resource::<ExtendedSessionOwner>()||world.contains_resource::<fleet::Fleet>(){
            return Err("V17 Guest must be read only".into());
        }
        Self::prepare(world,root,plan,bridge,terms.station_selection(),None)
    }
    fn binding(&self,world:&World,view:&WorldView,play:&NativeSessionPlay)->bool{
        let bridge=&play.bridge;let sel=&self.sources.selection;let plan=&self.sources.plan;
        let Some((identity,plan_bytes,tree_tag))=bridge.hd_network_scene_selection()else{return false;};
        let Some((_,station_bytes,_))=bridge.hd_combined_network_terms()else{return false;};
        !play.fatal_visual&&bridge.fault().is_none()&&bridge.role()==self.role&&identity==self.world
            &&bridge.extended_world_identity()==Some(self.world)&&bridge.network_world()==Some(self.world)
            &&play.normal_tree_tag==Some(tree_tag)&&plan_bytes==plan.frozen_selection_bytes().as_slice()&&station_bytes==sel.frozen_bytes()
            &&play.root.canonicalize().ok().as_ref()==Some(&self.sources.asset_root)&&plan.matches(&view.terrain,&view.layout)
            &&!world.contains_resource::<NativeStationInspection>()
            &&world.get_resource::<VerifiedOwnerTreeBank>().is_some_and(|b|b.profile_tag()==Some(tree_tag)&&b.matches_root(&play.root))
            &&world.get_resource::<VerifiedHdFleetModelBank>().is_some_and(|b|b.matches_root(&play.root)&&b.profile_tag()==Some(sel.fleet_model_tag())
                &&b.frozen_bytes()==Some(sel.fleet_model_terms()))
            &&(self.role!=SessionRole::Guest||(!world.contains_resource::<ExtendedSessionOwner>()&&!world.contains_resource::<fleet::Fleet>()&&bridge.economy().is_none()))
    }
    fn reset(&mut self,world:&mut World,view:&mut WorldView)->Result<(),String>{
        let had_published=self.sources.models.iter().any(|e|e.published);
        self.clear_prefix=None;self.scene_scope=None;self.frost_scan=None;
        let mut foreign=false;
        for entry in &mut self.sources.models{
            if let Some(root)=entry.root.take(){
                if world.get_entity(root).is_ok(){
                    if world.get::<NativeOriginalStationRoot>(root).is_some_and(|t|t.world==self.world&&t.target==entry.target){let _=world.despawn(root);}
                    else{foreign=true;}
                }
            }
            entry.live=None;entry.published=false;entry.visible_confirmed=false;entry.cloth=None;entry.cloth_attempted=false;
        }
        // Clear only the same actual selected support set. The normal Base
        // owner rebinds its own original geometry on its next native sync.
        if had_published{view.support.clear_normal_homebase(&self.sources.plan)?;}
        if foreign{return Err("actual V17 station root ownership lost".into());}Ok(())
    }
    pub(crate) fn clear(&mut self,world:&mut World,view:&mut WorldView)->Result<(),String>{self.reset(world,view)}
    fn sync_guarded(&mut self,world:&mut World,view:&mut WorldView,play:&NativeSessionPlay,current:StageFrontier)->Result<Option<CombinedStationPhysicalRead>,String>{
        let result=self.sync_current(world,view,play,current);
        if result.is_err(){self.reset(world,view)?;}result
    }
    fn sync_current(&mut self,world:&mut World,view:&mut WorldView,play:&NativeSessionPlay,current:StageFrontier)->Result<Option<CombinedStationPhysicalRead>,String>{
        let bridge=&play.bridge;
        if !self.binding(world,view,play)||bridge.source_sequence()!=Some(current.source)
            ||bridge.confirmed_world_time().map(|t|t.confirmed_frame)!=Some(current.frame){return Err("foreign/stale actual V17 station frame".into());}
        if self.scene_scope.as_ref().is_some_and(|s|!s.same(&current.scope)){
            self.reset(world,view)?;return Ok(None);
        }
        self.scene_scope=Some(current.scope.clone());
        if self.clear_prefix.as_ref().is_some_and(|p|p.source>current.source||p.frame>current.frame||p.stage>current.stage){
            return Err("V17 station source or paid stage regressed".into());
        }
        let frost=bridge.surface().ok_or("actual V17 applied frost missing")?;
        let frame=world.get_resource::<Pilot>().ok_or("actual V17 frame missing")?.frame;
        let plan=&self.sources.plan;
        // The actual Base owner must already have materialized and measured
        // its visible source, with the station-capable vehicle surface. It
        // alone owns this base; Wings never replace it or fabricate a floor.
        if ![0,1,2].into_iter().any(|n|view.support.normal_vehicle_support_ready(plan,n)){return Ok(None);}
        if !self.sources.refresh_through(world,&view.terrain,&view.layout,current.stage)?{return Ok(None);}
        if self.sources.required_terrain_fit(current.stage)!=Some(true){return Err("actual V17 paid station terrain differs".into());}
        if self.sources.models.iter().any(|e|stamp(&e.file).ok()!=Some(e.stamp)||e.target>current.stage&&e.published){return Err("actual V17 station source/unpaid wing differs".into());}
        let paid=current.stage.paid_wings();
        for &target in paid{
            let entry=&self.sources.models[NativeStationInspection::index(target).expect("paid stage")];
            if !source_witness_current(world,entry){return Err("actual V17 paid station original source changed".into());}
        }
        // One cold bounded full footprint scan per exact stage and lease.
        // Canonical Frost can only thaw in this lifetime; recovery/binding
        // replacement invalidates the cache, never synthesize paid tiles.
        if self.clear_prefix.as_ref().is_none_or(|p|!p.contains_clear_prefix(&current)){
            if !self.sources.confirms(current.stage,&self.sources.selection,frost,&view.terrain,&view.layout,world){
                return Err("actual V17 paid station full Frost footprint differs".into());
            }
            self.clear_prefix=Some(StageFrontier{scope:current.scope.clone(),stage:current.stage,source:current.source,frame:current.frame,peer:current.peer});
        }
        let plan=&self.sources.plan;let selection=&self.sources.selection;
        let mut ready=true;
        for &target in paid{
            let e=&mut self.sources.models[NativeStationInspection::index(target).expect("paid stage")];
            ready&=stage_original_entry(world,e,self.world,selection,plan,frame)?;
        }
        if !ready{return Ok(None);}
        // Atomically show the already paid complete original stage. Keep
        // movement/heat quarantined until the next real propagation pass.
        if paid.iter().any(|&t|!self.sources.models[NativeStationInspection::index(t).expect("paid stage")].published){
            for &target in paid{
                let e=&mut self.sources.models[NativeStationInspection::index(target).expect("paid stage")];
                if !e.published{let root=e.root.ok_or("actual V17 staged wing missing")?;
                    world.entity_mut(root).insert(Visibility::Inherited);e.published=true;e.visible_confirmed=false;}
            }
            return Ok(None);
        }
        // No invisible floor: support follows actual inherited visibility
        // and propagated mesh transforms, not just a successful source load.
        for &target in paid{
            let e=&self.sources.models[NativeStationInspection::index(target).expect("paid stage")];
            if !e.visible_confirmed||!paid_station_presentation_current(world,e,plan,frame)?{return Ok(None);}
        }
        for &target in paid{
            let e=&self.sources.models[NativeStationInspection::index(target).expect("paid stage")];
            let g=e.live.as_ref().ok_or("actual V17 paid geometry missing")?.geometry.physical_support();
            let (path,pin)=g.source();
            if !view.support.normal_station_support_matches(plan,g.wing(),path,pin){
                view.support.prepare_normal_station_support(&view.terrain,&view.layout,plan,g)?.publish();
            }
        }
        if !view.support.normal_vehicle_support_ready(plan,paid.len()){return Err("actual V17 required paid support closure differs".into());}
        Ok(Some(CombinedStationPhysicalRead{world:self.world,terms:selection.frozen_bytes().to_vec(),frontier:current}))
    }
    pub(crate) fn sync_host_pending(&mut self,world:&mut World,view:&mut WorldView,play:&NativeSessionPlay,owner:&ExtendedSessionOwner)->Result<Option<CombinedStationPhysicalRead>,String>{
        let bridge=&play.bridge;
        let result=(||->Result<Option<StageFrontier>,String>{
            let auth=owner.station_read(bridge)?;
            if self.role!=SessionRole::Host||!bridge.hd_network_quarantined()||!owner.station_activation_pending()||auth.confirmed_frame()!=0
                ||auth.world()!=self.world||owner.fault().is_some()||!self.host_lifetime.as_ref().is_some_and(|l|Arc::ptr_eq(l,auth.authority_lifetime()))
                ||auth.selected_station_terms()!=Some(self.sources.selection.frozen_bytes()){return Err("foreign actual V17 dormant Host station".into());}
            let Some(plan)=native_homebase::ready_plan_with_owner(world,bridge,owner)else{return Ok(None);};
            if plan!=&self.sources.plan{return Err("actual V17 Base differs".into());}
            let clock=bridge.confirmed_world_time().ok_or("actual V17 Host clock missing")?;
            Ok(Some(StageFrontier{scope:Scope::Host(auth.authority_lifetime().clone()),stage:auth.paid_stage(),source:auth.source_sequence(),frame:clock.confirmed_frame,peer:None}))
        })();
        match result{Ok(Some(read))=>self.sync_guarded(world,view,play,read),Ok(None)=>Ok(None),Err(e)=>{self.reset(world,view)?;Err(e)}}
    }
    /// Actual original Host purchase review. It uses this same imported
    /// scene/cache; no second NativeStationInspection or additional root.
    fn purchase_scene(&mut self)->Result<StationPurchaseScene<'_>,String>{
        if self.role!=SessionRole::Host{return Err("Guest station is read only".into());}
        let lifetime=self.host_lifetime.as_ref().ok_or("actual V17 Host lifetime missing")?;
        Ok(StationPurchaseScene{world:self.world,authority_lifetime:lifetime,selection:&self.sources.selection,
            models:&mut self.sources.models,terrain_fit:&mut self.sources.terrain_fit,frost_scan:&mut self.frost_scan})
    }
    pub(crate) fn stage_next_hidden(&mut self,world:&mut World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,target:StationStage)->Result<bool,String>{
        let bridge=&play.bridge;let read=owner.station_read(bridge)?;
        if self.role!=SessionRole::Host||!station_purchase_role(bridge,owner)||bridge.extended_active_frame().is_none()
            ||read.confirmed_frame()==0||read.world()!=self.world||read.selected_station_terms()!=Some(self.sources.selection.frozen_bytes())
            ||!self.host_lifetime.as_ref().is_some_and(|l|Arc::ptr_eq(l,read.authority_lifetime()))
            ||target.predecessor()!=Some(read.paid_stage()){
            return Err("foreign or connected original V17 Station purchase".into());
        }
        let view=world.get_resource::<WorldView>().ok_or("actual V17 Station terrain missing")?;
        if !self.binding(world,view,play){return Err("actual selected V17 Station binding differs".into());}
        let Some(plan)=native_homebase::ready_plan_with_owner(world,bridge,owner).cloned()else{return Ok(false);};
        if plan!=self.sources.plan||!view.support.normal_vehicle_support_ready(&plan,read.paid_stage().paid_wings().len()){return Ok(false);}
        let frame=world.get_resource::<Pilot>().ok_or("actual V17 local frame missing")?.frame;
        let idx=NativeStationInspection::index(target).ok_or("invalid V17 Station target")?;
        stage_original_entry(world,&mut self.sources.models[idx],self.world,&self.sources.selection,&plan,frame)
    }
    pub(crate) fn quote_next(&mut self,world:&World,play:&NativeSessionPlay,authority:&dyn StationAuthorityRead,target:StationStage)
        ->Result<NativeStationQuote,String>{
        self.purchase_scene()?.quote(world,play,Some(authority),target)
    }
    pub(crate) fn current_purchase_witness(&mut self,world:&World,play:&NativeSessionPlay,authority:&dyn StationAuthorityRead,target:StationStage)
        ->Result<StationSiteWitness,String>{
        self.purchase_scene()?.current_physical_witness(world,play,authority,target)
    }
    pub(crate) fn prepare_purchase_publication<'a>(&'a mut self,world:&'a mut World,view:&'a mut WorldView,plan:&NormalHomebasePlan,
        authority:&dyn StationAuthorityRead,witness:&StationSiteWitness,target:StationStage,frame:LocalFrame)->Result<PreparedStationPublication<'a>,String>{
        if plan!=&self.sources.plan{return Err("foreign actual V17 Station plan".into());}
        self.purchase_scene()?.prepare_publication_current(world,view,plan,authority,witness,target,frame)
    }
    fn host_live_frontier(&self,play:&NativeSessionPlay,owner:&ExtendedSessionOwner)->Result<StageFrontier,String>{
        let bridge=&play.bridge;let auth=owner.station_read(bridge)?;
        if self.role!=SessionRole::Host||bridge.hd_network_quarantined()||owner.station_activation_pending()
            ||bridge.extended_active_frame().is_some()||owner.fault().is_some()||auth.confirmed_frame()!=0
            ||auth.world()!=self.world||!self.host_lifetime.as_ref().is_some_and(|l|Arc::ptr_eq(l,auth.authority_lifetime()))
            ||auth.selected_station_terms()!=Some(self.sources.selection.frozen_bytes()){
            return Err("foreign actual live V17 Host Station authority".into());
        }
        let clock=bridge.confirmed_world_time().ok_or("actual live Station time missing")?;
        Ok(StageFrontier{scope:Scope::Host(auth.authority_lifetime().clone()),stage:auth.paid_stage(),source:auth.source_sequence(),frame:clock.confirmed_frame,peer:None})
    }
    /// Keep the exact already paid scene/support real after release even with
    /// no pending Guest request. No stage publication/purchase here.
    pub(crate) fn sync_host_live(&mut self,world:&mut World,view:&mut WorldView,play:&NativeSessionPlay,owner:&ExtendedSessionOwner)->Result<Option<CombinedStationPhysicalRead>,String>{
        let current=match self.host_live_frontier(play,owner){Ok(c)=>c,Err(e)=>{self.reset(world,view)?;return Err(e);}};
        let Some(plan)=native_homebase::ready_plan_with_owner(world,&play.bridge,owner)else{return Ok(None);};
        if plan!=&self.sources.plan{self.reset(world,view)?;return Err("actual V17 live original Base differs".into());}
        self.sync_guarded(world,view,play,current)
    }
    /// Exact current already-published source read. No rescan or new
    /// claim at save; the original stable clear prefix is same owner only.
    pub(crate) fn current_host_live(&self,world:&World,view:&WorldView,play:&NativeSessionPlay,owner:&ExtendedSessionOwner)->Option<CombinedStationPhysicalRead>{
        let current=self.host_live_frontier(play,owner).ok()?;
        if native_homebase::ready_plan_with_owner(world,&play.bridge,owner)!=Some(&self.sources.plan){return None;}
        self.current_published(world,view,play,current)
    }
    pub(crate) fn current_guest(&self,world:&World,view:&WorldView,play:&NativeSessionPlay,read:&GuestHdCombinedTopologyRead)->Option<CombinedStationPhysicalRead>{
        let bridge=&play.bridge;let candidate=read.candidate(bridge)?;
        let(binding,challenge,source,clock,lease)=bridge.guest_hd_combined_topology_frontier()?;
        if candidate.binding()!=binding||candidate.challenge()!=challenge||!Arc::ptr_eq(candidate.lease(),&lease)
            ||candidate.structural().world()!=self.world||candidate.structural().source()>source
            ||candidate.structural().frame()>clock.confirmed_frame||native_homebase::ready_plan_network_in_view(world,play,view)!=Some(&self.sources.plan){return None;}
        self.current_published(world,view,play,StageFrontier{scope:Scope::Guest{binding,challenge,lease},stage:stage(candidate.structural().station()),
            source,frame:clock.confirmed_frame,peer:Some((binding,challenge))})
    }
    fn current_published(&self,world:&World,view:&WorldView,play:&NativeSessionPlay,current:StageFrontier)->Option<CombinedStationPhysicalRead>{
        let plan=&self.sources.plan;
        if !self.binding(world,view,play)||!self.scene_scope.as_ref().is_some_and(|s|s.same(&current.scope))
            ||!self.clear_prefix.as_ref().is_some_and(|a|a.contains_clear_prefix(&current))
            ||self.sources.required_terrain_fit(current.stage)!=Some(true)
            ||!view.support.normal_vehicle_support_ready(plan,current.stage.paid_wings().len()){
            return None;
        }
        let frame=world.get_resource::<Pilot>()?.frame;
        for entry in &self.sources.models{
            if stamp(&entry.file).ok()!=Some(entry.stamp)||entry.target>current.stage&&entry.published{return None;}
        }
        for &target in current.stage.paid_wings(){
            let e=&self.sources.models[NativeStationInspection::index(target)?];
            if !e.published||!e.visible_confirmed||!source_witness_current(world,e)||paid_station_presentation_current(world,e,plan,frame).ok()!=Some(true){return None;}
            let g=e.live.as_ref()?.geometry.physical_support();let(path,pin)=g.source();
            if !view.support.normal_station_support_matches(plan,g.wing(),path,pin){return None;}
        }
        Some(CombinedStationPhysicalRead{world:self.world,terms:self.sources.selection.frozen_bytes().to_vec(),frontier:current})
    }
    pub(crate) fn live_checkpoint_sources(&self)->&DetachedStationSources{&self.sources}
    /// Existing future live Host path, exact typed actually pending peer
    /// request only. No raw offer or a second local station ledger.
    pub(crate) fn sync_host_request(&mut self,world:&mut World,view:&mut WorldView,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,
        request:&HostHdCombinedTopologyRequest)->Result<Option<CombinedStationPhysicalRead>,String>{
        let bridge=&play.bridge;let Some(lifetime)=self.host_lifetime.clone()else{return Err("foreign actual V17 Host station".into());};
        let r=request.structural();
        if self.role!=SessionRole::Host||owner.world_identity()!=self.world||owner.fault().is_some()||r.world()!=self.world
            ||!Arc::ptr_eq(&lifetime,request.lifetime())||bridge.pending_host_hd_combined_topology_ack()!=Some((request.binding(),request.challenge()))
            ||request.binding().world!=self.world||bridge.confirmed_world_time()!=Some(request.clock())
            ||bridge.source_sequence()!=Some(r.source())||r.frame()!=request.clock().confirmed_frame{
            return Err("stale actual V17 Host topology request".into());
        }
        let Some(plan)=native_homebase::ready_plan_with_owner(world,bridge,owner)else{return Ok(None);};
        if plan!=&self.sources.plan{return Err("actual V17 Host original Base differs".into());}
        self.sync_guarded(world,view,play,StageFrontier{scope:Scope::Host(lifetime),stage:stage(r.station()),source:r.source(),frame:r.frame(),peer:Some((request.binding(),request.challenge()))})
    }
    /// Same actual closed published geometry for the exact pending peer
    /// request. This is a physical read, not an ACK/Grant or movement offer.
    pub(crate) fn current_host_request(&self,world:&World,view:&WorldView,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,
        request:&HostHdCombinedTopologyRequest)->Option<CombinedStationPhysicalRead>{
        let bridge=&play.bridge;let live=self.host_live_frontier(play,owner).ok()?;
        if native_homebase::ready_plan_with_owner(world,bridge,owner)!=Some(&self.sources.plan)
            ||bridge.pending_host_hd_combined_topology_ack()!=Some((request.binding(),request.challenge()))
            ||bridge.confirmed_world_time()!=Some(request.clock())||request.structural().world()!=self.world
            ||request.structural().source()!=live.source||request.structural().frame()!=live.frame
            ||stage(request.structural().station())!=live.stage
            ||!self.host_lifetime.as_ref().is_some_and(|l|Arc::ptr_eq(l,request.lifetime())){return None;}
        self.current_published(world,view,play,StageFrontier{peer:Some((request.binding(),request.challenge())),..live})
            .filter(|read|read.matches_host_request(bridge,request))
    }
    pub(crate) fn sync_guest(&mut self,world:&mut World,view:&mut WorldView,play:&NativeSessionPlay,read:&GuestHdCombinedTopologyRead)->Result<Option<CombinedStationPhysicalRead>,String>{
        let bridge=&play.bridge;
        if self.role!=SessionRole::Guest||!self.binding(world,view,play){self.reset(world,view)?;return Err("foreign actual V17 Guest station".into());}
        let Some(candidate)=read.candidate(bridge)else{self.reset(world,view)?;return Ok(None);};
        let Some((binding,challenge,source,clock,lease))=bridge.guest_hd_combined_topology_frontier()else{self.reset(world,view)?;return Ok(None);};
        let r=candidate.structural();let selected=r.station();
        if binding.world!=self.world||candidate.binding()!=binding||candidate.challenge()!=challenge||!Arc::ptr_eq(candidate.lease(),&lease)
            ||r.world()!=self.world||r.source()>source||r.frame()>clock.confirmed_frame
            ||selected.fleet_model_tag!=self.sources.selection.fleet_model_tag()
            ||crate::transport::hd_combined_station_terms_stamp(self.sources.selection.frozen_bytes()).ok()!=Some(selected.terms_stamp){
            self.reset(world,view)?;return Err("stale actual V17 Guest paid stage".into());
        }
        let scope=Scope::Guest{binding,challenge,lease};
        if self.scene_scope.as_ref().is_some_and(|old|!old.same(&scope)){
            self.reset(world,view)?;return Ok(None);
        }
        let Some(plan)=native_homebase::ready_plan_network_in_view(world,play,view)else{return Ok(None);};
        if plan!=&self.sources.plan{self.reset(world,view)?;return Err("actual V17 Guest original Base differs".into());}
        self.sync_guarded(world,view,play,StageFrontier{scope,stage:stage(selected),source,frame:clock.confirmed_frame,peer:Some((binding,challenge))})
    }
}
