//! Original paid industry geometry staging for eventual mandatory co-op
//! topology readiness. An optional V14 observation is NOT a collider,
//! replicated purchase, structural ACK, or permission to move. This module
//! prepares exact current-source detached evidence only, without spawning
//! ECS roots, changing either authority, or enabling any command.
use super::*;
use crate::{global_industry_state::{IndustryStructuralRead,IndustryView},
    global_extended_owner::{ExtendedSessionOwner,GuestIndustryRead},transport::SessionBinding};
use std::sync::Arc;

// Bound the expensive existing complete cold-topology pair/segment pass.
// A large genuine candidate is explicitly deferred to future staged exact
// validation, not considered valid or truncated. No calling every frame.
const MAX_TOPOLOGY_COMPARISONS:usize=4_000_000;
const MAX_ROUTE_BOXES:usize=65;
fn bounded_topology_comparisons(rows:usize,links:usize)->Option<usize>{
    if rows>global_supply::MAX_BUILDINGS||links>rows{return None;}
    let pair=|n:usize|n.checked_mul(n.saturating_sub(1)).map(|n|n/2);
    let route_terms=links.checked_mul(rows)?.checked_mul(MAX_ROUTE_BOXES)?;
    let per_route_pair=MAX_ROUTE_BOXES.checked_mul(MAX_ROUTE_BOXES)?.checked_add(rows.checked_mul(2)?)?;
    let route_pairs=pair(links)?.checked_mul(per_route_pair)?;
    let total=pair(rows)?.checked_add(route_terms)?.checked_add(route_pairs)?;
    (total<=MAX_TOPOLOGY_COMPARISONS).then_some(total)
}

#[derive(Clone)]
enum CandidateRole{Host,Guest{binding:SessionBinding,lease:Arc<()>}}
impl CandidateRole{
    // Only the actual Guest presentation lease can prove the same current
    // session across a cached preparation. No presumed Host owner lifetime
    // from an address or profile: Host proof is one-shot here.
    fn reusable(&self,current:&Self)->bool{
        match (self,current){
            (Self::Guest{binding:a,lease:l},Self::Guest{binding:b,lease:r})=>a==b&&Arc::ptr_eq(l,r),
            _=>false,
        }
    }
}
struct ModelWitness{model:Model,scene:Handle<WorldAsset>,shape:Shape}
fn same_shape(a:Shape,b:Shape)->bool{
    a.bounds.min==b.bounds.min&&a.bounds.max==b.bounds.max&&a.connector_center==b.connector_center
        &&a.connector_edge==b.connector_edge&&a.connector_bounds.min==b.connector_bounds.min
        &&a.connector_bounds.max==b.connector_bounds.max&&a.under_pedestal==b.under_pedestal
}
fn original_witnesses(world:&World)->Option<Vec<ModelWitness>>{
    let bank=world.get_resource::<IndustryModels>()?;
    Model::ALL.into_iter().map(|model|{
        let e=bank.part(world,model)?;
        Some(ModelWitness{model,scene:e.scene.clone(),shape:e.shape?})
    }).collect()
}
fn same_models(old:&[ModelWitness],next:&[ModelWitness])->bool{
    old.len()==Model::ALL.len()&&old.len()==next.len()
        &&old.iter().zip(next).all(|(a,b)|a.model==b.model&&a.scene==b.scene&&same_shape(a.shape,b.shape))
}

/// Opaque detached physical candidate. It deliberately exposes no scene
/// installation, movement block, collider readiness or ACK constructor.
/// The later mandatory structural exchange must separately authorize
/// exact activation and prove actual propagated resident roots.
pub(crate) struct PreparedIndustryTopology{
    structural:IndustryStructuralRead,role:CandidateRole,home:DVec3,
    forest:save::ForestWorldIdentity,terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>,
    originals:Vec<ModelWitness>,comparison_bound:usize,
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
        let bridge=&play.bridge;
        if play.fatal_visual||bridge.fault().is_some()||!bridge.compact_extended_network_selected()
            ||bridge.extended_active_frame().is_some()||bridge.extended_world_identity()!=Some(view.world())
            ||bridge.source_sequence()!=Some(view.source_sequence()){
            return Err("industry topology preparation needs exact actual closed network Frost source".into());
        }
        let frost=bridge.surface().ok_or("actual confirmed Frost surface missing")?;
        let forest=bridge.profile().identity();
        if !frost.is_compact()||frost.radius_m().to_bits()!=forest.radius_m.to_bits()
            ||frost.face_resolution()!=FINE_FACE_RESOLUTION{return Err("foreign actual compact Frost geometry".into());}
        let structural=view.structural_read()?; // explicitly rejects any paid remote robot
        let rows=structural.buildings().len();
        let links=structural.buildings().iter().filter(|b|link_id(b.kind).is_some()).count();
        let comparison_bound=bounded_topology_comparisons(rows,links)
            .ok_or("exact saved-topology checks exceed staging work bound; incremental proof required")?;
        let scene=world.get_resource::<WorldView>().ok_or("actual original forest terrain/layout missing")?;
        let home=crate::native_industry_runtime::home_direction(world)?;
        let originals=original_witnesses(world).ok_or("original industry model sources not current")?;
        // Never reuse proof from a changed Frost source, topology, real
        // authenticated lease, loaded source handles or immutable world.
        // Caller only prepares on a changed structural candidate/demand.
        if let Some(mut old)=previous{
            if old.role.reusable(&role)&&old.structural.source_sequence()==structural.source_sequence()
                &&old.structural.same_topology(&structural)&&old.forest==*forest&&old.home==home
                &&Arc::ptr_eq(&old.terrain,&scene.terrain)&&Arc::ptr_eq(&old.layout,&scene.layout)
                &&same_models(&old.originals,&originals){
                old.structural=structural;return Ok(old);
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
            };
            // Same original support, authored mesh envelope and actual
            // canonical Frost/cable/pipe route proof as cold restore.
            if !witness.confirmed_saved_building(b,link,frost){return Err("actual original building/connector/Frost proof unavailable".into());}
        }
        if !witness.confirmed_saved_topology(&buildings,frost){
            return Err("actual complete original paid topology intersects or lacks a physical connection".into());
        }
        Ok(Self{structural,role,home,forest:forest.clone(),terrain:scene.terrain.clone(),layout:scene.layout.clone(),
            originals,comparison_bound})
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
}
