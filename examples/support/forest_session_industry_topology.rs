//! Original paid industry geometry for mandatory co-op topology readiness.
//! An optional V14 observation is NOT a collider, replicated purchase,
//! structural ACK or permission to move. Only an authenticated V15 frozen
//! candidate may enter the existing original scene and paid obstacle set.
use super::*;
use crate::{global_industry_state::{IndustryStructuralRead,IndustryView},
    global_extended_owner::{ExtendedSessionOwner,GuestIndustryRead,GuestIndustryTopologyRead,
        HostIndustryTopologyRequest,GuestIndustryTopologyRequest,HostIndustryTopologyProof,GuestIndustryTopologyProof},
    transport::{SessionBinding,IndustryTopologyChallenge}};
use std::sync::Arc;

// Bound the expensive existing complete cold-topology pair/segment pass.
// A large genuine candidate is explicitly deferred to future staged exact
// validation, not considered valid or truncated. No calling every frame.
const MAX_TOPOLOGY_COMPARISONS:usize=4_000_000;
const MAX_ROUTE_BOXES:usize=65;
pub(super) fn bounded_topology_comparisons(rows:usize,links:usize)->Option<usize>{
    if links>rows{return None;}
    bounded_route_comparisons(rows,links)
}
/// The selected generator contributes TWO physical routes even within one
/// canonical building row. Count both before any exact geometry walk, never
/// truncate the expensive pair/segment pass or expand the historical V15 bound.
pub(super) fn bounded_combined_topology_comparisons(rows:usize,links:usize,generators:usize)->Option<usize>{
    if links.checked_add(generators)?>rows{return None;}
    bounded_route_comparisons(rows,links.checked_add(generators.checked_mul(2)?)?)
}
fn bounded_route_comparisons(rows:usize,links:usize)->Option<usize>{
    if rows>global_supply::MAX_BUILDINGS||links>rows.checked_mul(2)?{return None;}
    let pair=|n:usize|n.checked_mul(n.saturating_sub(1)).map(|n|n/2);
    let route_terms=links.checked_mul(rows)?.checked_mul(MAX_ROUTE_BOXES)?;
    let per_route_pair=MAX_ROUTE_BOXES.checked_mul(MAX_ROUTE_BOXES)?.checked_add(rows.checked_mul(2)?)?;
    let route_pairs=pair(links)?.checked_mul(per_route_pair)?;
    let total=pair(rows)?.checked_add(route_terms)?.checked_add(route_pairs)?;
    (total<=MAX_TOPOLOGY_COMPARISONS).then_some(total)
}

#[derive(Clone)]
enum CandidateRole{
    Host,Guest{binding:SessionBinding,lease:Arc<()>},
    MandatoryHost{binding:SessionBinding,lifetime:Arc<()>},
    MandatoryGuest{binding:SessionBinding,challenge:IndustryTopologyChallenge,lease:Arc<()>},
}
impl CandidateRole{
    fn mandatory(&self)->bool{matches!(self,Self::MandatoryHost{..}|Self::MandatoryGuest{..})}
    fn guest_mandatory(&self)->bool{matches!(self,Self::MandatoryGuest{..})}
    // Only the actual same immutable owner/authenticated presentation lease
    // permits reuse across a monotone Frost frontier. The optional V14
    // candidate remains exact-source only, the unbound Host one-shot.
    fn reusable(&self,current:&Self)->bool{
        match (self,current){
            (Self::Guest{binding:a,lease:l},Self::Guest{binding:b,lease:r})=>a==b&&Arc::ptr_eq(l,r),
            (Self::MandatoryHost{binding:a,lifetime:l},Self::MandatoryHost{binding:b,lifetime:r})=>a==b&&Arc::ptr_eq(l,r),
            (Self::MandatoryGuest{binding:a,challenge:c,lease:l},Self::MandatoryGuest{binding:b,challenge:d,lease:r})=>a==b&&c==d&&Arc::ptr_eq(l,r),
            _=>false,
        }
    }
}
pub(super) struct ModelWitness{model:Model,scene:Handle<WorldAsset>,shape:Shape}
fn same_shape(a:Shape,b:Shape)->bool{
    a.bounds.min==b.bounds.min&&a.bounds.max==b.bounds.max&&a.connector_center==b.connector_center
        &&a.connector_edge==b.connector_edge&&a.connector_bounds.min==b.connector_bounds.min
        &&a.connector_bounds.max==b.connector_bounds.max&&a.under_pedestal==b.under_pedestal
}
pub(super) fn original_witnesses(world:&World)->Option<Vec<ModelWitness>>{
    let bank=world.get_resource::<IndustryModels>()?;
    Model::ALL.into_iter().map(|model|{
        let e=bank.part(world,model)?;
        Some(ModelWitness{model,scene:e.scene.clone(),shape:e.shape?})
    }).collect()
}
pub(super) fn same_models(old:&[ModelWitness],next:&[ModelWitness])->bool{
    old.len()==Model::ALL.len()&&old.len()==next.len()
        &&old.iter().zip(next).all(|(a,b)|a.model==b.model&&a.scene==b.scene&&same_shape(a.shape,b.shape))
}

/// Opaque detached physical candidate. The existing optional V14 entry
/// cannot install it. Mandatory installation separately verifies exact
/// authenticated rows, physical source, owner lifetime and original geometry.
pub(crate) struct PreparedIndustryTopology{
    structural:IndustryStructuralRead,role:CandidateRole,home:DVec3,checked_source:u64,
    forest:save::ForestWorldIdentity,terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>,
    originals:Vec<ModelWitness>,gas_original:(Handle<WorldAsset>,Vec3,Vec3),comparison_bound:usize,
    fields:BTreeMap<GasFieldId,DVec3>,buildings:BTreeMap<BuildingId,Building>,
}
impl PreparedIndustryTopology{
    pub(crate) fn structural(&self)->&IndustryStructuralRead{&self.structural}
    pub(crate) fn comparison_bound(&self)->usize{self.comparison_bound}
    /// Actual selected current Guest read only. The optional snapshot
    /// provides an as-of structural candidate, NOT a current structural
    /// lease. Even after preparation it must not drive collision/scene.
    pub(crate) fn prepare_guest(world:&World,previous:Option<Self>)->Result<Self,String>{
        let play=world.get_resource::<NativeSessionPlay>().ok_or("actual Guest session missing")?;
        if play.bridge.role()!=SessionRole::Guest||play.fatal_visual{return Err("actual presentation Guest unavailable".into());}
        let (binding,source,clock,lease)=play.bridge.guest_industry_frontier().ok_or("current authenticated Guest Frost/time unavailable")?;
        let view=world.get_resource::<GuestIndustryRead>().and_then(|r|r.view(&play.bridge))
            .ok_or("current confirmed read-only industry unavailable")?;
        if view.world()!=binding.world||view.source_sequence()!=source||view.confirmed_frame()>clock.confirmed_frame{
            return Err("foreign/stale Guest industry staging source".into());
        }
        Self::prepare(world,play,view,CandidateRole::Guest{binding,lease},previous)
    }
    /// Actual closed local Host capture via the same ledger/frost/story
    /// owner, no invented Guest binding or detached wallet.
    pub(crate) fn prepare_closed_host(world:&World)->Result<Self,String>{
        let play=world.get_resource::<NativeSessionPlay>().ok_or("actual Host session missing")?;
        let owner=world.get_resource::<ExtendedSessionOwner>().ok_or("actual extended Host owner missing")?;
        if play.bridge.role()!=SessionRole::Host||play.fatal_visual{return Err("actual presentation Host unavailable".into());}
        let(_,view)=owner.confirmed_industry_view(&play.bridge)?.ok_or("actual selected Host industry missing")?;
        Self::prepare(world,play,&view,CandidateRole::Host,None)
    }
    fn prepare(world:&World,play:&NativeSessionPlay,view:&IndustryView,role:CandidateRole,previous:Option<Self>)->Result<Self,String>{
        let structural=view.structural_read()?; // explicitly rejects any paid remote robot
        Self::prepare_structural(world,play,&structural,role,previous)
    }
    fn prepare_structural(world:&World,play:&NativeSessionPlay,structural:&IndustryStructuralRead,
        role:CandidateRole,previous:Option<Self>)->Result<Self,String>{
        let bridge=&play.bridge;
        let source=bridge.source_sequence().ok_or("actual confirmed Frost source missing")?;
        if play.fatal_visual||bridge.fault().is_some()||!bridge.compact_extended_network_selected()
            ||bridge.extended_active_frame().is_some()||bridge.extended_world_identity()!=Some(structural.world())
            ||source<structural.source_sequence()||(!role.mandatory()&&source!=structural.source_sequence()){
            return Err("industry topology preparation needs exact actual closed network Frost source".into());
        }
        let frost=bridge.surface().ok_or("actual confirmed Frost surface missing")?;
        let forest=bridge.profile().identity();
        if !frost.is_compact()||!bridge.profile().matches_frost_geometry(frost){
            return Err("foreign actual compact Frost geometry".into());}
        let rows=structural.buildings().len();
        let links=structural.buildings().iter().filter(|b|link_id(b.kind).is_some()).count();
        let comparison_bound=bounded_topology_comparisons(rows,links)
            .ok_or("exact saved-topology checks exceed staging work bound; incremental proof required")?;
        let scene=world.get_resource::<WorldView>().ok_or("actual original forest terrain/layout missing")?;
        let home=crate::native_industry_runtime::home_direction(world)?;
        let originals=original_witnesses(world).ok_or("original industry model sources not current")?;
        let gas_original=world.get_resource::<native_gas::NativeGasSites>().and_then(|g|g.network_original(world))
            .ok_or("original gas source shape not current")?;
        // A mandatory same-owner/same-challenge monotone confirmed Frost
        // frontier cannot make previously cleared support snowy again.
        // Recovery/reconnect rotates the Guest lease, and replacement of
        // a real Host owner rotates its own lifetime. No optional shortcut.
        if let Some(mut old)=previous{
            if old.role.reusable(&role)&&old.structural.source_sequence()==structural.source_sequence()
                &&old.structural.confirmed_frame()==structural.confirmed_frame()
                &&old.structural.same_topology(structural)&&old.forest==*forest&&old.home==home
                &&Arc::ptr_eq(&old.terrain,&scene.terrain)&&Arc::ptr_eq(&old.layout,&scene.layout)
                &&same_models(&old.originals,&originals)&&old.gas_original==gas_original
                &&(role.mandatory()&&source>=old.checked_source||source==old.checked_source){
                old.checked_source=source;return Ok(old);
            }
        }
        let witness=IndustryRestore{world,home,allow_robots:false};
        if !witness.confirmed_scanner_catalogue(forest){
            return Err("actual deterministic industry field catalogue / terrain / layout differs".into());
        }
        for f in structural.fields(){
            if !witness.confirmed_saved_field(f.id,f.ground,frost){return Err("actual field original anchor/Frost proof unavailable".into());}
        }
        // Detached immutable original model placement rows only. This is
        // not an IndustryState or a Guest payment/automation ledger.
        let buildings:Vec<_>=structural.buildings().iter().map(|b|Building{id:b.id,kind:b.kind,ground:b.ground}).collect();
        for (i,b) in buildings.iter().enumerate(){
            if usize::try_from(b.id.0).ok()!=Some(i){return Err("noncanonical paid building row order".into());}
            let link=match b.kind{
                BuildKind::Solarzelle{speicher}=>Some(buildings.get(speicher.0 as usize)
                    .filter(|s|s.id==speicher&&speicher.0<b.id.0&&s.kind==BuildKind::Speicher)
                    .ok_or("missing actual paid storage connector")?.ground),
                BuildKind::Pipeline{from}=>Some(buildings.get(from.0 as usize)
                    .filter(|s|s.id==from&&from.0<b.id.0&&matches!(s.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}))
                    .ok_or("missing actual paid upstream connector")?.ground),
                BuildKind::Gasanschluss{field}=>{
                    if !structural.fields().iter().any(|f|f.id==field&&f.ground.to_array().map(f64::to_bits)==b.ground.to_array().map(f64::to_bits)){
                        return Err("foreign actual field connector anchor".into());
                    }None
                },
                BuildKind::Speicher=>None,
                BuildKind::GasGenerator{..}=>return Err("generator two-link topology is not part of the selected V15 network profile".into()),
            };
            // Same original support, authored mesh envelope and actual
            // canonical Frost/cable/pipe route proof as cold restore.
            if !witness.confirmed_saved_building(b,link,frost){return Err("actual original building/connector/Frost proof unavailable".into());}
        }
        if !witness.confirmed_saved_topology(&buildings,frost){
            return Err("actual complete original paid topology intersects or lacks a physical connection".into());
        }
        let fields=structural.fields().iter().map(|f|(f.id,f.ground)).collect::<BTreeMap<_,_>>();
        if fields.len()!=structural.fields().len(){return Err("duplicate actual gas field placement".into());}
        let buildings=buildings.into_iter().map(|b|(b.id,b)).collect();
        Ok(Self{structural:structural.clone(),role,home,checked_source:source,forest:forest.clone(),terrain:scene.terrain.clone(),layout:scene.layout.clone(),
            originals,gas_original,comparison_bound,fields,buildings})
    }
}
/// Opaque actual native witnesses. Only this module creates these after
/// checking the same real renderer/obstacle set; no public Boolean claims.
pub(crate) struct NativeHostIndustryTopologyRead{request:HostIndustryTopologyRequest}
impl NativeHostIndustryTopologyRead{
    pub(crate) fn matches(&self,request:&HostIndustryTopologyRequest)->bool{self.request.same(request)}
}
pub(crate) struct NativeGuestIndustryTopologyRead{request:GuestIndustryTopologyRequest}
impl NativeGuestIndustryTopologyRead{
    pub(crate) fn matches(&self,request:&GuestIndustryTopologyRequest)->bool{self.request.same(request)}
}

/// Only immutable presentation rows and the exact authenticated physical
/// preparation are retained here. Existing IndustryPresentation and
/// NativeGasSites own all actual roots/obstacles, and the original Host
/// alone owns the industry economy. Nothing is installed from V14.
struct RejectedPhysicalCandidate{role:CandidateRole,rows:IndustryStructuralRead,reason:String}
#[derive(Resource,Default)]
pub(crate) struct NetworkIndustryScene{
    prepared:Option<PreparedIndustryTopology>,proof_sent:bool,guest_rows_owned:bool,
    rejected:Option<RejectedPhysicalCandidate>,
}
impl NetworkIndustryScene{
    fn selected_subject(world:&World)->Option<(CandidateRole,&IndustryStructuralRead)>{
        let play=world.get_resource::<NativeSessionPlay>()?;
        let bridge=&play.bridge;
        if !bridge.industry_topology_selected(){return None;}
        match bridge.role(){
            SessionRole::Host=>{
                let owner=world.get_resource::<ExtendedSessionOwner>()?;
                let (binding,rows)=owner.offered_industry_topology(bridge)?;
                let lifetime=owner.offered_industry_topology_lifetime(bridge)?;
                Some((CandidateRole::MandatoryHost{binding,lifetime},rows))
            }
            SessionRole::Guest=>{
                let (binding,challenge,_,_,lease)=bridge.guest_industry_topology_frontier()?;
                let candidate=world.get_resource::<GuestIndustryTopologyRead>()?.candidate(bridge)?;
                (candidate.binding()==binding&&candidate.challenge()==challenge).then_some((
                    CandidateRole::MandatoryGuest{binding,challenge,lease},candidate.structural()))
            }
            _=>None,
        }
    }
    fn clear_views(&mut self,world:&mut World){
        // Host's actual original paid rows belong to its existing runtime.
        // Only V15's additional measured gas obstacle rows are ours there.
        if world.contains_resource::<IndustryPresentation>(){
            world.resource_scope(|w,mut p:Mut<IndustryPresentation>|{
                if self.guest_rows_owned{p.clear(w);}else{p.clear_network_fields();}
            });
        }
        if self.guest_rows_owned&&world.contains_resource::<native_gas::NativeGasSites>(){
            world.resource_scope(|w,mut g:Mut<native_gas::NativeGasSites>|g.clear(w));
        }
        self.guest_rows_owned=false;self.prepared=None;self.proof_sent=false;
    }
    /// Real mandatory Guest input is accepted only through its actual
    /// reliable typed offer. Called after actual socket poll / confirmed
    /// Host frame close, before Bevy propagation. No terrain tick here.
    pub(crate) fn synchronize(world:&mut World)->Result<(),String>{
        // V17 owns its different authenticated combined physical proof.
        // Never clear its same original industry roots or touch V15 wires.
        if world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.hd_combined_network_terms().is_some()){return Ok(());}
        if !world.contains_resource::<Self>(){return Err("native V15 scene coordinator not installed".into());}
        world.resource_scope(|w,mut state:Mut<Self>|state.sync(w))
    }
    fn sync(&mut self,world:&mut World)->Result<(),String>{
        let selected=world.get_resource::<NativeSessionPlay>().filter(|p|p.bridge.industry_topology_selected())
            .map(|p|p.bridge.role());
        if selected.is_none(){self.clear_views(world);self.rejected=None;return Ok(());}
        if selected==Some(SessionRole::Guest)&&!world.contains_resource::<GuestIndustryTopologyRead>(){
            let result=if let Some(role)=self.prepared.as_ref().map(|p|p.role.clone()){self.revoke_role(world,&role)}else{Ok(false)};
            self.clear_views(world);result?;return Err("actual mandatory Guest topology read missing".into());
        }
        if selected==Some(SessionRole::Guest){
            let result=world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|w.resource_scope(|_,mut read:Mut<GuestIndustryTopologyRead>|read.sync(&mut play.bridge)));
            if let Err(e)=result{self.clear_views(world);return Err(e);}
        }
        // Root visibility or obstacle loss AFTER a real sent proof must
        // revoke before replacing the prepared candidate. Do not silently
        // make a failing old proof usable by reacquiring a new source.
        let prior=self.prepared.as_ref().map(|p|(p.role.clone(),p.structural.source_sequence(),p.structural.confirmed_frame()));
        let current=Self::selected_subject(world);
        let same_identity=prior.as_ref().zip(current.as_ref()).is_some_and(|((old,source,frame),(next,rows))|
            old.reusable(next)&&*source==rows.source_sequence()&&*frame==rows.confirmed_frame()
                &&self.prepared.as_ref().is_some_and(|p|p.structural.same_topology(rows)));
        if !same_identity{
            // Same binding but lost owner/row witness is a real revocation,
            // not permission to drop the state while the wire grant lives.
            let revoked=if let Some((role,_,_))=prior.as_ref(){self.revoke_role(world,role)}else{Ok(false)};
            self.clear_views(world);revoked?;
        }
        // Host lower grant can disappear on a same-binding recovery before
        // a new challenge is ACKed, even if the captured physical rows and
        // source stayed equal. Do not retain our prior sent-proof latch.
        if self.proof_sent&&self.prepared.as_ref().is_some_and(|p|matches!(&p.role,
            CandidateRole::MandatoryHost{binding,..} if !world.resource::<NativeSessionPlay>().bridge.host_industry_topology_control_ready(*binding))){
            self.proof_sent=false;
        }
        // Never silently reuse an old sent proof across replaced original
        // model handles/shapes or immutable terrain/layout. A legitimate
        // pilot rebase alone need not revoke the stable body-space rows.
        if self.proof_sent&&self.prepared.as_ref().is_some_and(|p|{
            !original_witnesses(world).is_some_and(|v|same_models(&p.originals,&v))
                ||world.get_resource::<native_gas::NativeGasSites>().and_then(|g|g.network_original(world)).as_ref()!=Some(&p.gas_original)
                ||world.get_resource::<WorldView>().is_none_or(|v|!Arc::ptr_eq(&p.terrain,&v.terrain)||!Arc::ptr_eq(&p.layout,&v.layout))
        }){
            let role=self.prepared.as_ref().unwrap().role.clone();let result=self.revoke_role(world,&role);
            self.clear_views(world);result?;return Ok(());
        }
        let Some((role,rows))=Self::selected_subject(world)else{self.rejected=None;return Ok(());};
        if let Some(rejected)=self.rejected.as_ref().filter(|r|r.role.reusable(&role)
            &&r.rows.source_sequence()==rows.source_sequence()&&r.rows.confirmed_frame()==rows.confirmed_frame()
            &&r.rows.same_topology(rows)){
            // This exact fully sourced frozen physical candidate failed.
            // Retrying its expensive immutable geometry at render FPS
            // cannot make invalid authored topology correct. Wait for a
            // distinct authenticated offer/owner; original loading below
            // is NOT classified as a rejected physical candidate.
            return Err(rejected.reason.clone());
        }
        self.rejected=None;
        if !IndustryModels::ready(world)||!native_gas::NativeGasSites::ready(world){return Ok(());}
        let rejected_role=role.clone();
        let candidate=PreparedIndustryTopology::prepare_structural(world,world.resource::<NativeSessionPlay>(),rows,role,self.prepared.take());
        let candidate=match candidate{Ok(p)=>p,Err(e)=>{
            self.rejected=Some(RejectedPhysicalCandidate{role:rejected_role,rows:rows.clone(),reason:e.clone()});
            // Keep a sent proof's actual identity available for immediate
            // revocation even when the new physical preparation fails.
            let result=if let Some((role,_,_))=prior.as_ref(){self.revoke_role(world,role)}else{Ok(false)};
            self.clear_views(world);result?;return Err(e);
        }};
        let guest=candidate.role.guest_mandatory();
        self.guest_rows_owned=guest;
        let Some(pilot)=world.get_resource::<Pilot>()else{
            let result=self.revoke_role(world,&candidate.role);self.clear_views(world);result?;return Err("actual topology observer missing".into());};
        let (frame,observer)=(pilot.frame,pilot.dir);
        let result=(||->Result<(),String>{
            if !world.contains_resource::<IndustryPresentation>()||!world.contains_resource::<native_gas::NativeGasSites>(){
                return Err("actual original industry presentation/obstacle resource missing".into());}
            // Host already uses these same original resources. Calling the
            // existing idempotent native sync here is needed only for Guest;
            // Host's existing confirmed runtime maintains its paid roots.
            if guest{
                world.resource_scope(|w,mut p:Mut<IndustryPresentation>|p.sync(w,candidate.home,frame,&candidate.buildings))?;
                world.resource_scope(|w,mut gas:Mut<native_gas::NativeGasSites>|gas.sync(w,frame,observer,&candidate.fields,&candidate.buildings))?;
            }
            world.resource_scope(|w,mut p:Mut<IndustryPresentation>|{
                if p.network_fields_current(w,&candidate.fields,&candidate.buildings){Ok(())}
                else{p.bind_network_fields(w,&candidate.fields,&candidate.buildings)}
            })
        })();
        if let Err(e)=result{
            let revoked=self.revoke_role(world,&candidate.role);self.clear_views(world);revoked?;return Err(e);
        }
        self.prepared=Some(candidate);Ok(())
    }
    fn current_originals(&self,world:&World,deep:bool)->bool{
        let Some(p)=self.prepared.as_ref()else{return false;};
        let Some((role,rows))=Self::selected_subject(world)else{return false;};
        let Some(play)=world.get_resource::<NativeSessionPlay>()else{return false;};
        let bridge=&play.bridge;
        if !p.role.mandatory()||!p.role.reusable(&role)||!p.structural.same_topology(rows)
            ||p.structural.source_sequence()!=rows.source_sequence()||p.structural.confirmed_frame()!=rows.confirmed_frame()
            ||bridge.source_sequence().is_none_or(|s|s<p.checked_source)||bridge.extended_active_frame().is_some()
            ||bridge.fault().is_some()||bridge.profile().identity()!=&p.forest||play.fatal_visual||!play.history_ready||!play.snow_ready{
            return false;}
        let (Some(pilot),Some(view))=(world.get_resource::<Pilot>(),world.get_resource::<WorldView>())else{return false;};
        if !Arc::ptr_eq(&view.terrain,&p.terrain)||!Arc::ptr_eq(&view.layout,&p.layout)
            ||crate::native_industry_runtime::home_direction(world).ok()!=Some(p.home)
            ||view.center.is_none()||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp.is_none()
            ||bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())!=play.object_stamp
            ||bridge.guest_session()!=play.object_guest_session
            ||!world.get_resource::<GlobalStreamRender>().is_some_and(|s|s.observers_ready()){
            return false;}
        if !original_witnesses(world).is_some_and(|v|same_models(&p.originals,&v)){return false;}
        let Some(gas)=world.get_resource::<native_gas::NativeGasSites>()else{return false;};
        if gas.network_original(world).as_ref()!=Some(&p.gas_original)
            ||!gas.network_rows_current(world,pilot.frame,pilot.dir,&p.fields,&p.buildings,deep){return false;}
        world.get_resource::<IndustryPresentation>().is_some_and(|presentation|
            presentation.network_fields_current(world,&p.fields,&p.buildings)
            &&presentation.combined_rows_current(world,p.home,pilot.frame,&p.buildings,deep))
    }
    fn revoke_role(&mut self,world:&mut World,role:&CandidateRole)->Result<bool,String>{
        if !self.proof_sent{return Ok(false);}
        self.proof_sent=false;
        if !world.contains_resource::<NativeSessionPlay>(){return Ok(false);}
        world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|{
            match role{
                CandidateRole::MandatoryHost{binding,..} if play.bridge.host_industry_topology_binding()==Some(*binding)=>
                    play.bridge.revoke_host_industry_topology(*binding),
                CandidateRole::MandatoryGuest{binding,challenge,lease} if play.bridge.guest_industry_topology_frontier()
                    .is_some_and(|(b,c,_,_,l)|b==*binding&&c==*challenge&&Arc::ptr_eq(&l,lease))=>{
                    if w.contains_resource::<GuestIndustryTopologyRead>(){
                        w.resource_scope(|_,mut read:Mut<GuestIndustryTopologyRead>|read.revoke(&mut play.bridge))
                    }else{play.bridge.revoke_guest_industry_topology()}
                },
                _=>Ok(false),
            }
        })
    }
    /// No actual granted binding (nor a Guest ACK awaiting its Grant) may
    /// outlive its native witness, even if Resource/read/latch is reset.
    /// Consult the real current wire ACK/grant, not our cached role.
    fn revoke_unwitnessed_grant(world:&mut World)->Result<bool,String>{
        let Some(play)=world.get_resource::<NativeSessionPlay>()else{return Ok(false);};
        if !play.bridge.industry_topology_selected(){return Ok(false);}
        let needs_revoke=match play.bridge.role(){
            SessionRole::Host=>play.bridge.host_industry_topology_binding().is_some_and(|b|play.bridge.host_industry_topology_control_ready(b)),
            SessionRole::Guest=>play.bridge.guest_industry_topology_acknowledged()||play.bridge.guest_industry_topology_control_ready(),
            SessionRole::Solo=>false,
        };
        if !needs_revoke{return Ok(false);}
        world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|{
            match play.bridge.role(){
                SessionRole::Host=>{
                    let binding=play.bridge.host_industry_topology_binding().ok_or("lost actual granted Host topology binding")?;
                    let _=play.bridge.revoke_host_industry_topology(binding)?;Ok(true)
                },
                SessionRole::Guest=>{
                    if w.contains_resource::<GuestIndustryTopologyRead>(){
                        let _=w.resource_scope(|_,mut read:Mut<GuestIndustryTopologyRead>|read.revoke(&mut play.bridge))?;
                    }else{let _=play.bridge.revoke_guest_industry_topology()?;}
                    Ok(true)
                },
                SessionRole::Solo=>Ok(false),
            }
        })
    }
    /// Call in the actual native pre-dispatch path while the previous
    /// propagated frame still describes the current observer. A lost
    /// original readiness after ACK/Grant immediately closes that binding;
    /// no stale command admission awaiting another render/receipt.
    pub(crate) fn recheck_before_dispatch(world:&mut World)->Result<bool,String>{
        if world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.hd_combined_network_terms().is_some()){return Ok(true);}
        if !world.contains_resource::<Self>(){
            let _=Self::revoke_unwitnessed_grant(world)?;
            return Err("native V15 scene coordinator not installed".into());
        }
        world.resource_scope(|w,mut state:Mut<Self>|{
            if !state.proof_sent{
                let result=Self::revoke_unwitnessed_grant(w);
                match result{
                    Ok(false)=>return Ok(true),Ok(true)=>{state.clear_views(w);return Ok(false);},
                    Err(e)=>{state.clear_views(w);return Err(e);}
                }
            }
            if state.current_originals(w,false){return Ok(true);}
            let result=if let Some(role)=state.prepared.as_ref().map(|p|p.role.clone()){state.revoke_role(w,&role)}else{Ok(false)};
            // If that cached role is stale, also close any different actual
            // granted binding now present without our current proof. Both
            // lower revoke paths locally close before attempting enqueue.
            let unbacked=Self::revoke_unwitnessed_grant(w);
            state.clear_views(w);result?;unbacked?;Ok(false)
        })
    }
    /// Actual AFTER Transform and Visibility propagation. Deep original
    /// drawable/pipe/cable check only for a new ACK/Grant; stable readiness
    /// is polled cheaply and fails closed before dispatch.
    pub(crate) fn prove_pending(world:&mut World)->Result<bool,String>{
        if world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.hd_combined_network_terms().is_some()){return Ok(false);}
        if !world.contains_resource::<Self>(){
            let _=Self::revoke_unwitnessed_grant(world)?;
            return Err("native V15 scene coordinator not installed".into());
        }
        world.resource_scope(|w,mut state:Mut<Self>|state.prove(w))
    }
    fn prove(&mut self,world:&mut World)->Result<bool,String>{
        if self.proof_sent{
            if !self.current_originals(world,false){
                let result=if let Some(role)=self.prepared.as_ref().map(|p|p.role.clone()){self.revoke_role(world,&role)}else{Ok(false)};
                let unbacked=Self::revoke_unwitnessed_grant(world);
                self.clear_views(world);result?;unbacked?;
            }
            return Ok(false);
        }
        match Self::revoke_unwitnessed_grant(world){
            Ok(false)=>{},Ok(true)=>{self.clear_views(world);return Ok(false);},
            Err(e)=>{self.clear_views(world);return Err(e);}
        }
        let Some(p)=self.prepared.as_ref()else{return Ok(false);};
        let role=p.role.clone();
        let changed=match &role{
            CandidateRole::MandatoryHost{binding,lifetime}=>{
                let proof={
                    let (Some(play),Some(owner))=(world.get_resource::<NativeSessionPlay>(),world.get_resource::<ExtendedSessionOwner>())else{return Ok(false);};
                    let Some(request)=owner.pending_industry_topology_native_request(&play.bridge)?else{return Ok(false);};
                    if request.binding()!=*binding||!Arc::ptr_eq(request.lifetime(),lifetime)
                        ||!p.structural.same_topology(request.structural())||!self.current_originals(world,true){return Ok(false);}
                    let read=NativeHostIndustryTopologyRead{request};
                    HostIndustryTopologyProof::from_actual_native_read(&read,owner,&play.bridge)?
                };
                world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|w.resource::<ExtendedSessionOwner>().grant_industry_topology(&mut play.bridge,proof))?
            },
            CandidateRole::MandatoryGuest{binding,challenge,lease}=>{
                let proof={
                    let (Some(play),Some(guest))=(world.get_resource::<NativeSessionPlay>(),world.get_resource::<GuestIndustryTopologyRead>())else{return Ok(false);};
                    let Some(request)=guest.native_request(&play.bridge)else{return Ok(false);};
                    if request.binding()!=*binding||request.challenge()!=*challenge||!Arc::ptr_eq(request.lease(),lease)
                        ||!p.structural.same_topology(request.structural())||!self.current_originals(world,true){return Ok(false);}
                    let read=NativeGuestIndustryTopologyRead{request};
                    GuestIndustryTopologyProof::from_actual_native_read(&read,guest,&play.bridge)?
                };
                world.resource_scope(|w,mut play:Mut<NativeSessionPlay>|w.resource::<GuestIndustryTopologyRead>().acknowledge(&mut play.bridge,proof))?
            },
            _=>return Err("optional industry observation cannot acknowledge structural topology".into()),
        };
        // A replayed ACK/Grant returns false; only a successfully queued
        // real first message here installs this local ready witness.
        if changed{self.proof_sent=true;}
        Ok(changed)
    }
    pub(crate) fn clear(world:&mut World){
        if world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.hd_combined_network_terms().is_some()){return;}
        if world.contains_resource::<Self>(){world.resource_scope(|w,mut state:Mut<Self>|{
            if let Some(role)=state.prepared.as_ref().map(|p|p.role.clone()){let _=state.revoke_role(w,&role);}
            let _=Self::revoke_unwitnessed_grant(w);
            state.clear_views(w);state.rejected=None;
        });}
        else{let _=Self::revoke_unwitnessed_grant(world);}
    }
}
#[cfg(test)]
mod tests{
    #[test]
    fn exact_work_bound_never_truncates_structural_rows(){
        assert_eq!(super::bounded_topology_comparisons(0,0),Some(0));
        assert!(super::bounded_topology_comparisons(512,0).is_some());
        assert!(super::bounded_topology_comparisons(512,512).is_none());
        assert!(super::bounded_topology_comparisons(513,0).is_none());
        assert!(super::bounded_topology_comparisons(2,3).is_none());
    }
    #[test]
    fn generator_two_links_have_an_exact_bounded_route_cost(){
        assert_eq!(super::bounded_combined_topology_comparisons(0,0,0),Some(0));
        assert_eq!(super::bounded_combined_topology_comparisons(8,3,0),super::bounded_topology_comparisons(8,3));
        assert_eq!(super::bounded_combined_topology_comparisons(8,1,1),super::bounded_topology_comparisons(8,3));
        assert!(super::bounded_combined_topology_comparisons(1,0,1).is_some());
        assert!(super::bounded_combined_topology_comparisons(2,1,2).is_none());
        assert!(super::bounded_combined_topology_comparisons(512,0,512).is_none());
        assert!(super::bounded_combined_topology_comparisons(512,usize::MAX,1).is_none());
    }
}
