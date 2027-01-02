//! One bounded, pure configured-ground thaw worker. The actual session
//! owns acceptance, current scene validation, story/wallet and publication.
//! No worker-side ECS, economy, marks, receipt payment or authority access.
use super::ValidatedGroundThaw;
use crate::thaw::{BeforeTiles,FrostSurface,ThawDelta};
use bevy::tasks::{AsyncComputeTaskPool,Task,futures::check_ready};
use std::sync::atomic::{AtomicBool,Ordering};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct GroundThawStamp {
    /// Exact owner WorldIdentity epoch/profile bits, no standalone replica dependency.
    pub world:(u64,u64),
    pub actor:u64,
    pub mount_generation:u64,
    pub serial:u64,
    pub source:u64,
}
impl GroundThawStamp {
    fn valid(self)->bool{self.world.0!=0&&self.world.1!=0&&self.actor!=0&&self.mount_generation!=0&&self.serial!=0}
}

/// Private detached result: exact predecessor cut plus one candidate from
/// the existing scalar kernel. A move into owner commit consumes it once.
pub(crate) struct GroundThawCandidate {
    stamp:GroundThawStamp,
    command:ValidatedGroundThaw,
    base:FrostSurface,
    next:FrostSurface,
    delta:ThawDelta,
    before:BeforeTiles,
}
impl GroundThawCandidate {
    pub(crate) fn command(&self)->ValidatedGroundThaw{self.command}
    /// Typed owner-only predecessor check; no authority or receipt grant.
    pub(crate) fn matches_live_predecessor(&self,live:&FrostSurface)->bool{self.base.same_compact_cut(live)}
    pub(super) fn into_exact_successor(self,stamp:GroundThawStamp,fresh:ValidatedGroundThaw,live:&FrostSurface)
        ->Result<(FrostSurface,ThawDelta,BeforeTiles),String>{
        if !stamp.valid()||self.stamp!=stamp||!self.command.same_command(&fresh){return Err("stale configured ground candidate identity/contact".into());}
        if !self.matches_live_predecessor(live){return Err("stale configured ground canonical predecessor".into());}
        // Both candidate cuts were built locally by the existing exact kernel;
        // nevertheless retain a cheap structural check before transferring
        // ownership. No separate area computation can make a receipt.
        if !self.next.is_compact()||self.delta.radius_m.to_bits()!=live.radius_m().to_bits()
            ||self.delta.face_resolution!=live.face_resolution()||self.before.face_resolution()!=live.face_resolution()
            ||self.next.radius_m().to_bits()!=live.radius_m().to_bits()||self.next.face_resolution()!=live.face_resolution()
            ||self.before.len()!=self.delta.changed_tiles.len()||!self.delta.newly_thawed_m2.is_finite()
            ||self.delta.newly_thawed_m2<0.{return Err("invalid configured ground candidate shape".into());}
        Ok((self.next,self.delta,self.before))
    }
}

fn compute_candidate(base:FrostSurface,stamp:GroundThawStamp,command:ValidatedGroundThaw)->Result<GroundThawCandidate,String>{
    if !stamp.valid()||!command.ground_reach.validates(command.pulse,command.contact){return Err("invalid configured ground worker request".into());}
    let mut next=base.pin_compact_cut()?;
    #[cfg(feature="perf-chrome-trace")]
    let _span=bevy::log::info_span!("forest_heat_async_ground_worker").entered();
    let(delta,before)=next.apply_budgeted_disc_with_before(command.contact.direction,f64::from(command.pulse.radius_m),command.pulse.budget_m2)?;
    Ok(GroundThawCandidate{stamp,command,base,next,delta,before})
}

// A dropped/replaced bridge releases its logical candidate immediately, but
// the old physical task may still be unwinding/computing. A process-local
// RAII lease prevents a new worker from starting until the old one exits.
static PHYSICAL_BUSY:AtomicBool=AtomicBool::new(false);
struct PhysicalLease;
impl PhysicalLease {
    fn acquire()->Option<Self>{PHYSICAL_BUSY.compare_exchange(false,true,Ordering::AcqRel,Ordering::Acquire).ok().map(|_|Self)}
}
impl Drop for PhysicalLease {fn drop(&mut self){PHYSICAL_BUSY.store(false,Ordering::Release);}}
struct Flight {stamp:GroundThawStamp,task:Task<Result<GroundThawCandidate,String>>,cancelled:bool}
pub(crate) struct GroundThawCompletion {
    pub stamp:GroundThawStamp,
    pub result:Result<GroundThawCandidate,String>,
}
#[derive(Default)]
pub(crate) struct GroundThawWorker {flight:Option<Flight>}
impl GroundThawWorker {
    pub(crate) fn is_busy(&self)->bool{self.flight.is_some()||PHYSICAL_BUSY.load(Ordering::Acquire)}
    pub(crate) fn submit(&mut self,frost:&FrostSurface,stamp:GroundThawStamp,command:ValidatedGroundThaw)->Result<(),String>{
        if self.flight.is_some()||!stamp.valid(){return Err("configured ground worker occupied or invalid stamp".into());}
        let lease=PhysicalLease::acquire().ok_or("configured ground physical worker occupied")?;
        let base=frost.pin_compact_cut()?;
        let task=AsyncComputeTaskPool::get().spawn(async move{
            let _lease=lease;
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(||compute_candidate(base,stamp,command)))
                .unwrap_or_else(|_|Err("configured ground worker panicked".into()))
        });
        self.flight=Some(Flight{stamp,task,cancelled:false});
        Ok(())
    }
    /// A single nonblocking poll: unfinished work is never joined or awaited.
    /// Cancelled results are discarded only when physically complete.
    pub(crate) fn poll(&mut self)->Option<GroundThawCompletion>{
        let flight=self.flight.as_mut()?;
        let result=check_ready(&mut flight.task)?;
        let stamp=flight.stamp;let cancelled=flight.cancelled;
        self.flight=None;
        (!cancelled).then_some(GroundThawCompletion{stamp,result})
    }
    pub(crate) fn cancel(&mut self){if let Some(flight)=self.flight.as_mut(){flight.cancelled=true;}}
}
impl Drop for GroundThawWorker {
    fn drop(&mut self){if let Some(flight)=self.flight.take(){flight.task.detach();}}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{global_heat::{GroundContact,GroundReachWitness},preview_economy::HeatPulse,
        thaw::{CompactFrostLimits,FINE_FACE_RESOLUTION,FrostFace,FrostCell}};
    use bevy::math::DVec3;
    fn stamp()->GroundThawStamp{GroundThawStamp{world:(1,7),actor:1,mount_generation:2,serial:3,source:0}}
    fn command()->ValidatedGroundThaw{
        ValidatedGroundThaw{aim:crate::global_object_heat::BodyHeatAim{frame:crate::preview_streaming_mesh::LocalFrame::from_radial(DVec3::Z*2010.,DVec3::Z).unwrap(),origin:DVec3::Z*2010.,forward:-DVec3::Z,eye_height_m:1.75},thickness_bits:0.6f64.to_bits(),contact:GroundContact{direction:DVec3::Z,point:DVec3::Z*2000.,distance_m:10.},
            pulse:HeatPulse{reach_m:100.,radius_m:0.35,budget_m2:0.3},ground_reach:GroundReachWitness::nominal(),tool_index:13}
    }
    #[test]
    fn detached_candidate_matches_exact_sync_and_before_then_requires_current_predecessor(){
        let live=FrostSurface::new_compact(2000.,FINE_FACE_RESOLUTION).unwrap();
        let mut expected=live.pin_compact_cut().unwrap();let cmd=command();
        let (delta,before)=expected.apply_budgeted_disc_with_before(cmd.contact.direction,f64::from(cmd.pulse.radius_m),cmd.pulse.budget_m2).unwrap();
        let candidate=compute_candidate(live.pin_compact_cut().unwrap(),stamp(),cmd).unwrap();
        assert_eq!(live.stored_tiles(),0);
        assert_eq!(candidate.delta,delta);assert_eq!(candidate.delta.newly_thawed_m2.to_bits(),delta.newly_thawed_m2.to_bits());
        assert!(delta.changed_cells>0);
        for tile in &delta.changed_tiles{
            assert_eq!(candidate.before.was_pristine_tile(tile.key),before.was_pristine_tile(tile.key));
            let e=live.tile_edge();
            for y in 0..e{for x in 0..e{let cell=FrostCell{face:tile.key.face,x:tile.key.x*e+x,y:tile.key.y*e+y};
                assert_eq!(candidate.before.frost_cell(cell),before.frost_cell(cell));}}
        }
        let limits=CompactFrostLimits{clear_runs:100_000,mixed_tiles:100_000,mixed_bytes:64*1024*1024};
        let (next,got,_) =candidate.into_exact_successor(stamp(),cmd,&live).unwrap();
        assert_eq!(got,delta);assert_eq!(next.compact_snapshot(limits).unwrap(),expected.compact_snapshot(limits).unwrap());
        let stale=compute_candidate(live.pin_compact_cut().unwrap(),stamp(),cmd).unwrap();
        let mut other=live.pin_compact_cut().unwrap();other.apply_budgeted_disc(DVec3::X,0.35,0.3).unwrap();
        assert!(stale.into_exact_successor(stamp(),cmd,&other).is_err());
        let stale=compute_candidate(live.pin_compact_cut().unwrap(),stamp(),cmd).unwrap();
        let mut changed=stamp();changed.serial+=1;
        assert!(stale.into_exact_successor(changed,cmd,&live).is_err());
        let stale=compute_candidate(live.pin_compact_cut().unwrap(),stamp(),cmd).unwrap();
        let mut moved=cmd;moved.contact.point.x=0.001;
        assert!(stale.into_exact_successor(stamp(),moved,&live).is_err());
        assert_eq!(live.frost_cell(FrostCell{face:FrostFace::PosZ,x:0,y:0}),Some(255));
    }
    #[test]
    fn worker_is_send_and_sync(){fn assert_send_sync<T:Send+Sync>(){}assert_send_sync::<GroundThawWorker>();}
}
