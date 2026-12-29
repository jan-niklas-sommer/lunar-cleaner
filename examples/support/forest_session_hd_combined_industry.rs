//! V17 exact stationary original paid industry source. No independent
//! renderer, wallet, station stage, robot/Fleet movement, ACK or Grant.
//! Called only by the actual combined native activation coordinator.
use super::*;
use super::paid_topology::{bounded_topology_comparisons,original_witnesses,same_models,ModelWitness};
use crate::{
    global_extended_checkpoint::station::StationStage,
    global_extended_owner::{ExtendedSessionOwner,GuestHdCombinedTopologyRead,HdCombinedStaticRead,HostHdCombinedTopologyRequest},
    native_station::CombinedStationPhysicalRead,replica::WorldIdentity,
    transport::{HdCombinedTopologyChallenge,SessionBinding},
};
use std::sync::Arc;

#[derive(Clone)]
enum Scope{
    HostPending(Arc<()>),
    HostLive(Arc<()>),
    Host{binding:SessionBinding,challenge:HdCombinedTopologyChallenge,lifetime:Arc<()>},
    Guest{binding:SessionBinding,challenge:HdCombinedTopologyChallenge,lease:Arc<()>},
}
impl Scope{
    fn same(&self,next:&Self)->bool{match(self,next){
        (Self::HostPending(a),Self::HostPending(b))|(Self::HostLive(a),Self::HostLive(b))=>Arc::ptr_eq(a,b),
        (Self::Host{binding:a,challenge:ac,lifetime:al},Self::Host{binding:b,challenge:bc,lifetime:bl})=>a==b&&ac==bc&&Arc::ptr_eq(al,bl),
        (Self::Guest{binding:a,challenge:ac,lease:al},Self::Guest{binding:b,challenge:bc,lease:bl})=>a==b&&ac==bc&&Arc::ptr_eq(al,bl),_=>false,
    }}
    fn guest(&self)->bool{matches!(self,Self::Guest{..})}
}
#[derive(Clone)]
struct Subject{
    scope:Scope,world:WorldIdentity,source:u64,frame:u64,stage:StationStage,terms:Vec<u8>,
    static_read:Option<HdCombinedStaticRead>,fields:BTreeMap<GasFieldId,DVec3>,buildings:BTreeMap<BuildingId,Building>,
}
impl Subject{
    fn same_topology(&self,next:&Self)->bool{
        self.scope.same(&next.scope)&&self.world==next.world&&self.stage==next.stage&&self.terms==next.terms
            &&same_fields(&self.fields,&next.fields)&&same_buildings(&self.buildings,&next.buildings)
            &&match (&self.static_read,&next.static_read){
                (None,None)=>true,(Some(a),Some(b))=>a.same_topology(b),_=>false}
    }
    fn same(&self,next:&Self)->bool{self.same_topology(next)&&self.source==next.source&&self.frame==next.frame}
}
fn same_fields(a:&BTreeMap<GasFieldId,DVec3>,b:&BTreeMap<GasFieldId,DVec3>)->bool{
    a.len()==b.len()&&a.iter().zip(b).all(|((i,x),(j,y))|i==j&&same_ground(*x,*y))
}
fn same_buildings(a:&BTreeMap<BuildingId,Building>,b:&BTreeMap<BuildingId,Building>)->bool{
    a.len()==b.len()&&a.iter().zip(b).all(|((i,x),(j,y))|i==j&&x.id==*i&&y.id==*j&&x.kind==y.kind&&same_ground(x.ground,y.ground))
}
fn rows(r:&HdCombinedStaticRead)->Option<(BTreeMap<GasFieldId,DVec3>,BTreeMap<BuildingId,Building>)>{
    if r.fields().len()>512||r.buildings().len()>global_supply::MAX_BUILDINGS{return None;}
    let mut fields=BTreeMap::new();let mut buildings=BTreeMap::new();
    for &(id,bits) in r.fields(){
        let ground=DVec3::from_array(bits.map(f64::from_bits));
        if !ground.is_finite()||ground.length_squared()<=0.||fields.insert(id,ground).is_some(){return None;}
    }
    for (i,&(id,kind,bits)) in r.buildings().iter().enumerate(){
        let ground=DVec3::from_array(bits.map(f64::from_bits));
        if usize::try_from(id.0).ok()!=Some(i)||!ground.is_finite()||ground.length_squared()<=0.
            ||matches!(kind,BuildKind::GasGenerator{..})||buildings.insert(id,Building{id,kind,ground}).is_some(){return None;}
    }
    Some((fields,buildings))
}
fn host_rows(owner:&ExtendedSessionOwner)->Option<(BTreeMap<GasFieldId,DVec3>,BTreeMap<BuildingId,Building>)>{
    let supply=owner.industry()?.supply();
    if supply.generator_enabled()||supply.revealed_fields().len()>512||supply.buildings().len()>global_supply::MAX_BUILDINGS
        ||supply.buildings().values().any(|b|matches!(b.kind,BuildKind::GasGenerator{..})){return None;}
    Some((supply.revealed_fields().clone(),supply.buildings().clone()))
}
fn pending_subject(bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,station:&CombinedStationPhysicalRead)->Option<Subject>{
    if !station.matches_host_pending(bridge,owner){return None;}
    let auth=owner.station_read(bridge).ok()?;
    let (fields,buildings)=host_rows(owner)?;
    Some(Subject{scope:Scope::HostPending(auth.authority_lifetime().clone()),world:owner.world_identity(),
        source:station.source(),frame:station.frame(),stage:station.stage(),terms:station.terms().to_vec(),
        static_read:None,fields,buildings})
}
/// The released local Host continues to prove the actual canonical paid
/// rows even with no peer or no pending ACK. A live read is never a
/// challenge-bound grant witness; that still requires host_subject.
fn live_subject(bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,station:&CombinedStationPhysicalRead)->Option<Subject>{
    if !station.matches_host_live(bridge,owner){return None;}
    let auth=owner.station_read(bridge).ok()?;
    let (fields,buildings)=host_rows(owner)?;
    Some(Subject{scope:Scope::HostLive(auth.authority_lifetime().clone()),world:owner.world_identity(),
        source:station.source(),frame:station.frame(),stage:station.stage(),terms:station.terms().to_vec(),
        static_read:None,fields,buildings})
}
fn host_subject(bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,request:&HostHdCombinedTopologyRequest,station:&CombinedStationPhysicalRead)->Option<Subject>{
    if !station.matches_host_request(bridge,request)||owner.world_identity()!=request.binding().world||owner.fault().is_some(){return None;}
    let (fields,buildings)=rows(request.structural())?;
    let (f,b)=host_rows(owner)?;
    if !same_fields(&fields,&f)||!same_buildings(&buildings,&b){return None;}
    Some(Subject{scope:Scope::Host{binding:request.binding(),challenge:request.challenge(),lifetime:request.lifetime().clone()},
        world:request.binding().world,source:station.source(),frame:station.frame(),stage:station.stage(),terms:station.terms().to_vec(),
        static_read:Some(request.structural().clone()),fields,buildings})
}
fn guest_subject(bridge:&GlobalSessionBridge,read:&GuestHdCombinedTopologyRead,station:&CombinedStationPhysicalRead)->Option<Subject>{
    if !station.matches_guest(bridge,read){return None;}
    let candidate=read.candidate(bridge)?;let (fields,buildings)=rows(candidate.structural())?;
    Some(Subject{scope:Scope::Guest{binding:candidate.binding(),challenge:candidate.challenge(),lease:candidate.lease().clone()},
        world:candidate.binding().world,source:station.source(),frame:station.frame(),stage:station.stage(),terms:station.terms().to_vec(),
        static_read:Some(candidate.structural().clone()),fields,buildings})
}
fn exact_frontier(bridge:&GlobalSessionBridge,s:&Subject)->bool{
    bridge.fault().is_none()&&bridge.extended_world_identity()==Some(s.world)&&bridge.network_world()==Some(s.world)
        &&bridge.source_sequence()==Some(s.source)&&bridge.confirmed_world_time().map(|t|t.confirmed_frame)==Some(s.frame)
        &&bridge.extended_active_frame().is_none()&&bridge.hd_combined_network_terms().is_some_and(|(_,terms,_)|terms==s.terms.as_slice())
        &&match &s.scope{Scope::HostPending(_)=>bridge.role()==SessionRole::Host&&bridge.hd_network_quarantined(),
            Scope::HostLive(_)=>bridge.role()==SessionRole::Host&&!bridge.hd_network_quarantined(),
            Scope::Host{binding,challenge,..}=>bridge.role()==SessionRole::Host&&!bridge.hd_network_quarantined()
                &&bridge.pending_host_hd_combined_topology_ack()==Some((*binding,*challenge)),
            Scope::Guest{binding,challenge,lease}=>bridge.role()==SessionRole::Guest&&bridge.guest_hd_combined_topology_frontier().is_some_and(|(b,c,source,clock,l)|
                b==*binding&&c==*challenge&&Arc::ptr_eq(lease,&l)&&source==s.source&&clock.confirmed_frame==s.frame)}
}
fn static_geometry(world:&World,forest:&save::ForestWorldIdentity,plan:&NormalHomebasePlan,s:&Subject,frost:&FrostSurface)->bool{
    let Some(home)=plan.base().frame.origin.try_normalize()else{return false;};
    let witness=IndustryRestore{world,home,allow_robots:false};
    if !witness.confirmed_scanner_catalogue(forest){return false;}
    for (&id,&ground) in &s.fields{
        if plan.blocks_unrelated(ground,global_gas_sites::GAS_SITE_RADIUS_M)||!witness.confirmed_saved_field(id,ground,frost){return false;}
    }
    for (&id,b) in &s.buildings{
        if id!=b.id{return false;}
        let link=match b.kind{
            BuildKind::Solarzelle{speicher}=>match s.buildings.get(&speicher){
                Some(q) if speicher<id&&q.kind==BuildKind::Speicher=>Some(q.ground),_=>return false},
            BuildKind::Pipeline{from}=>match s.buildings.get(&from){
                Some(q) if from<id&&matches!(q.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..})=>Some(q.ground),_=>return false},
            BuildKind::Gasanschluss{field}=>{if !s.fields.get(&field).is_some_and(|p|same_ground(*p,b.ground)){return false;}None},
            BuildKind::Speicher=>None,BuildKind::GasGenerator{..}=>return false,
        };
        if !witness.confirmed_saved_building(b,link,frost)||!station_build_clear(world,plan,home,b.ground,b.kind,link){return false;}
    }
    let buildings:Vec<_>=s.buildings.values().cloned().collect();
    witness.confirmed_saved_topology(&buildings,frost)
}
struct Prepared{
    subject:Subject,home:DVec3,plan:NormalHomebasePlan,
    forest:save::ForestWorldIdentity,terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>,
    originals:Vec<ModelWitness>,gas_original:(Handle<WorldAsset>,Vec3,Vec3),
}
impl Prepared{
    fn same_source(&self,world:&World,play:&NativeSessionPlay,plan:&NormalHomebasePlan)->bool{
        world.get_resource::<WorldView>().is_some_and(|v|Arc::ptr_eq(&v.terrain,&self.terrain)&&Arc::ptr_eq(&v.layout,&self.layout))
            &&play.bridge.profile().identity()==&self.forest&&plan==&self.plan
            &&original_witnesses(world).is_some_and(|a|same_models(&self.originals,&a))
            &&world.get_resource::<native_gas::NativeGasSites>().and_then(|g|g.network_original(world)).as_ref()==Some(&self.gas_original)
    }
}
/// Actual stationary half of the combined native physical proof. Dynamic
/// Fleet/robot/body/Jetpack/contact readiness must be separately supplied.
pub(crate) struct CombinedIndustryPhysicalRead{subject:Subject}
impl CombinedIndustryPhysicalRead{
    pub(crate) fn world(&self)->WorldIdentity{self.subject.world}
    pub(crate) fn source(&self)->u64{self.subject.source}
    pub(crate) fn frame(&self)->u64{self.subject.frame}
    pub(crate) fn matches_host_pending(&self,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,station:&CombinedStationPhysicalRead)->bool{
        pending_subject(bridge,owner,station).is_some_and(|s|self.subject.same(&s)&&exact_frontier(bridge,&s))
    }
    pub(crate) fn matches_host_live(&self,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,station:&CombinedStationPhysicalRead)->bool{
        live_subject(bridge,owner,station).is_some_and(|s|self.subject.same(&s)&&exact_frontier(bridge,&s))
    }
    pub(crate) fn matches_host_request(&self,bridge:&GlobalSessionBridge,request:&HostHdCombinedTopologyRequest,station:&CombinedStationPhysicalRead)->bool{
        if !station.matches_host_request(bridge,request)||!exact_frontier(bridge,&self.subject){return false;}
        let Scope::Host{binding,challenge,lifetime}=&self.subject.scope else{return false;};
        self.subject.world==request.binding().world&&*binding==request.binding()&&*challenge==request.challenge()
            &&Arc::ptr_eq(lifetime,request.lifetime())&&self.subject.source==station.source()&&self.subject.frame==station.frame()
            &&self.subject.stage==station.stage()&&self.subject.terms.as_slice()==station.terms()
            &&self.subject.static_read.as_ref().is_some_and(|r|r.same_topology(request.structural()))
    }
    pub(crate) fn matches_guest(&self,bridge:&GlobalSessionBridge,read:&GuestHdCombinedTopologyRead,station:&CombinedStationPhysicalRead)->bool{
        guest_subject(bridge,read,station).is_some_and(|s|self.subject.same(&s)&&exact_frontier(bridge,&s))
    }
}
/// Immutable staged proof/cache only. The existing IndustryPresentation and
/// NativeGasSites resources own all original roots and real paid obstacles.
#[derive(Resource,Default)]
pub(crate) struct CombinedIndustryScene{
    prepared:Option<Prepared>,rejected:Option<Subject>,guest_rows_owned:bool,
}
impl CombinedIndustryScene{
    pub(crate) fn clear(&mut self,world:&mut World){
        if world.contains_resource::<IndustryPresentation>(){world.resource_scope(|w,mut p:Mut<IndustryPresentation>|{
            if self.guest_rows_owned{p.clear(w);}else{p.clear_network_fields();}
        });}
        if self.guest_rows_owned&&world.contains_resource::<native_gas::NativeGasSites>(){
            world.resource_scope(|w,mut g:Mut<native_gas::NativeGasSites>|g.clear(w));
        }
        self.prepared=None;self.rejected=None;self.guest_rows_owned=false;
    }
    fn sync(&mut self,world:&mut World,play:&NativeSessionPlay,plan:NormalHomebasePlan,s:Subject)->Result<bool,String>{
        if !exact_frontier(&play.bridge,&s)||play.fatal_visual{self.clear(world);return Err("foreign current V17 stationary industry source".into());}
        if self.prepared.as_ref().is_some_and(|p|!p.subject.same_topology(&s)||!p.same_source(world,play,&plan)
            ||p.subject.source>s.source||p.subject.frame>s.frame){self.clear(world);}
        if self.rejected.as_ref().is_some_and(|p|p.same_topology(&s)){return Err("actual immutable V17 stationary industry topology rejected".into());}
        self.rejected=None;
        if !IndustryModels::ready(world)||!native_gas::NativeGasSites::ready(world){return Ok(false);}
        let result=(||->Result<(),String>{
            let bridge=&play.bridge;
            let frost=bridge.surface().ok_or("actual V17 applied Frost missing")?;
            let forest=bridge.profile().identity();
            let view=world.get_resource::<WorldView>().ok_or("actual V17 terrain/layout unavailable")?;
            if !frost.is_compact()||frost.radius_m().to_bits()!=forest.radius_m.to_bits()||frost.face_resolution()!=FINE_FACE_RESOLUTION
                ||!plan.matches(&view.terrain,&view.layout)||bridge.hd_network_scene_selection().is_none_or(|(id,bytes,_)|
                    id!=s.world||bytes!=plan.frozen_selection_bytes().as_slice()){return Err("foreign V17 industry geometry source".into());}
            let home=plan.base().frame.origin.try_normalize().ok_or("actual selected original base missing")?;
            if self.prepared.is_none(){
                let links=s.buildings.values().filter(|b|link_id(b.kind).is_some()).count();
                bounded_topology_comparisons(s.buildings.len(),links).ok_or("V17 exact immutable topology staging work bound exceeded")?;
                if !static_geometry(world,forest,&plan,&s,frost){return Err("actual V17 paid stationary Frost/placement/route proof unavailable".into());}
                let originals=original_witnesses(world).ok_or("actual original industry sources unavailable")?;
                let gas_original=world.get_resource::<native_gas::NativeGasSites>().and_then(|g|g.network_original(world))
                    .ok_or("actual original gas source unavailable")?;
                self.prepared=Some(Prepared{subject:s.clone(),home,plan,forest:forest.clone(),terrain:view.terrain.clone(),layout:view.layout.clone(),originals,gas_original});
            }else if let Some(p)=self.prepared.as_mut(){p.subject=s.clone();}
            let p=world.get_resource::<Pilot>().ok_or("actual V17 observer missing")?;let (frame,observer)=(p.frame,p.dir);
            if !world.contains_resource::<IndustryPresentation>()||!world.contains_resource::<native_gas::NativeGasSites>(){
                return Err("actual V17 stationary industry presentation missing".into());}
            self.guest_rows_owned=s.scope.guest();
            // Idempotent same physical renderer for already restored Host
            // and authenticated Guest. Never create an IndustryState or
            // duplicate a paid original entity. Host's usual rows remain.
            world.resource_scope(|w,mut p:Mut<IndustryPresentation>|p.sync(w,home,frame,&s.buildings))?;
            world.resource_scope(|w,mut g:Mut<native_gas::NativeGasSites>|g.sync(w,frame,observer,&s.fields,&s.buildings))?;
            world.resource_scope(|w,mut p:Mut<IndustryPresentation>|if p.network_fields_current(w,&s.fields,&s.buildings){Ok(())}
                else{p.bind_network_fields(w,&s.fields,&s.buildings)})?;
            Ok(())
        })();
        if let Err(e)=result{self.clear(world);self.rejected=Some(s);return Err(e);}
        Ok(true) // staged/synchronized, NOT propagated or granted
    }
    fn current(&self,world:&World,play:&NativeSessionPlay,plan:&NormalHomebasePlan,s:Subject)->Option<CombinedIndustryPhysicalRead>{
        let p=self.prepared.as_ref()?;let bridge=&play.bridge;
        if !p.subject.same(&s)||!exact_frontier(bridge,&s)||!p.same_source(world,play,plan)||play.fatal_visual
            ||!play.history_ready||!play.snow_ready{return None;}
        let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;
        if view.center.is_none()||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp.is_none()
            ||bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())!=play.object_stamp
            ||bridge.guest_session()!=play.object_guest_session||!world.get_resource::<GlobalStreamRender>().is_some_and(|r|r.observers_ready()){return None;}
        let gas=world.get_resource::<native_gas::NativeGasSites>()?;
        let presentation=world.get_resource::<IndustryPresentation>()?;
        if !gas.network_rows_current(world,pilot.frame,pilot.dir,&s.fields,&s.buildings,true)
            ||!presentation.network_fields_current(world,&s.fields,&s.buildings)
            ||!presentation.combined_rows_current(world,p.home,pilot.frame,&s.buildings,true){return None;}
        Some(CombinedIndustryPhysicalRead{subject:s})
    }
    pub(crate) fn sync_host_pending(&mut self,world:&mut World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,station:&CombinedStationPhysicalRead)->Result<bool,String>{
        let Some(s)=pending_subject(&play.bridge,owner,station)else{self.clear(world);return Ok(false);};
        let Some(plan)=native_homebase::ready_plan_with_owner(world,&play.bridge,owner).cloned()else{return Ok(false);};
        self.sync(world,play,plan,s)
    }
    pub(crate) fn sync_host_live(&mut self,world:&mut World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,station:&CombinedStationPhysicalRead)->Result<bool,String>{
        let Some(s)=live_subject(&play.bridge,owner,station)else{self.clear(world);return Ok(false);};
        let Some(plan)=native_homebase::ready_plan_with_owner(world,&play.bridge,owner).cloned()else{return Ok(false);};
        self.sync(world,play,plan,s)
    }
    pub(crate) fn sync_host_request(&mut self,world:&mut World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,request:&HostHdCombinedTopologyRequest,
        station:&CombinedStationPhysicalRead)->Result<bool,String>{
        let Some(s)=host_subject(&play.bridge,owner,request,station)else{self.clear(world);return Ok(false);};
        let Some(plan)=native_homebase::ready_plan_with_owner(world,&play.bridge,owner).cloned()else{return Ok(false);};
        self.sync(world,play,plan,s)
    }
    pub(crate) fn sync_guest(&mut self,world:&mut World,play:&NativeSessionPlay,read:&GuestHdCombinedTopologyRead,station:&CombinedStationPhysicalRead)->Result<bool,String>{
        let Some(s)=guest_subject(&play.bridge,read,station)else{self.clear(world);return Ok(false);};
        let Some(plan)=native_homebase::ready_plan_network(world,play).cloned()else{return Ok(false);};
        self.sync(world,play,plan,s)
    }
    pub(crate) fn current_host_pending(&self,world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,station:&CombinedStationPhysicalRead)->Option<CombinedIndustryPhysicalRead>{
        self.current(world,play,native_homebase::ready_plan_with_owner(world,&play.bridge,owner)?,pending_subject(&play.bridge,owner,station)?)
    }
    pub(crate) fn current_host_live(&self,world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,station:&CombinedStationPhysicalRead)->Option<CombinedIndustryPhysicalRead>{
        self.current(world,play,native_homebase::ready_plan_with_owner(world,&play.bridge,owner)?,live_subject(&play.bridge,owner,station)?)
    }
    pub(crate) fn current_host_request(&self,world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,request:&HostHdCombinedTopologyRequest,
        station:&CombinedStationPhysicalRead)->Option<CombinedIndustryPhysicalRead>{
        self.current(world,play,native_homebase::ready_plan_with_owner(world,&play.bridge,owner)?,host_subject(&play.bridge,owner,request,station)?)
    }
    pub(crate) fn current_guest(&self,world:&World,play:&NativeSessionPlay,read:&GuestHdCombinedTopologyRead,station:&CombinedStationPhysicalRead)->Option<CombinedIndustryPhysicalRead>{
        self.current(world,play,native_homebase::ready_plan_network(world,play)?,guest_subject(&play.bridge,read,station)?)
    }
}
