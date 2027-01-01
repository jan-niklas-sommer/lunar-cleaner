//! E266 bounded owner-only queue for fictional delayed snow-restoration
//! effects. This is presentation-duration scheduling of an accepted game
//! action, NOT another heat/cooldown/physics authority. The real game scene
//! and the canonical frost/economy receipt are validated only by the owner at
//! execution. No old read-only surface hint authorizes future area.
use crate::{
    global_gameplay_runtime::RuntimeHeatAim,
    global_coop_adapter::{ConfiguredVisualAction,ConfiguredVisualEvent,ConfiguredVisualStage},
    preview_economy::{ConfiguredHeatEffect, ForestEconomy, ForestHeatEffect, HeatPulse},
};
use std::collections::BTreeMap;

const MAX_PENDING: usize = 64;
const MAX_VISUAL_EVENTS:usize=256;
const MAX_ACTORS: usize = 8;
const PATH_TOL_M: f64 = 0.001;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ConfiguredHeatOwner {
    pub actor: u64,
    pub mount_generation: u64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QueueError {
    StaleEpoch,
    InvalidClock,
    DuplicateAction,
    ActorLimit,
    PendingLimit,
    InvalidOffer,
    InvalidSceneWitness,
}

/// Private accepted event snapshot; no contact point, mark, area delta,
/// mutable economy or authorization to mutate. Only the authoritative owner
/// can revalidate a real current scene and commit its one canonical receipt.
#[derive(Debug)]
struct Pending {
    epoch: u64,
    owner: ConfiguredHeatOwner,
    serial: u64,
    tool_index: usize,
    effect: ConfiguredHeatEffect,
    pulse: HeatPulse,
    aim: RuntimeHeatAim,
    observed_path_m: f64,
    // Actual admitted initial scene endpoint is presentation only, never a
    // later contact/area authorization.
    visual_end_body:bevy::math::DVec3,
    launched_s:f64,
    due_s: f64,
}
impl Pending {
    fn visual(&self)->ConfiguredVisualAction {
        ConfiguredVisualAction{actor:self.owner.actor,mount_generation:self.owner.mount_generation,serial:self.serial,
            tool_index:self.tool_index,origin_body:self.aim.camera.origin_body,
            end_body:self.visual_end_body,
            launched_owner_s:self.launched_s,due_owner_s:self.due_s}
    }
}

/// One-shot owner handoff. Intentionally non-Clone/non-Copy. The queue
/// removes it before dispatch; an error must discard it, never retry/mint
/// another action. No untrusted network command can construct this token.
#[derive(Debug)]
pub struct DueConfiguredHeat(Pending);
impl DueConfiguredHeat {
    pub fn owner(&self) -> ConfiguredHeatOwner { self.0.owner }
    pub(crate) fn visual(&self)->ConfiguredVisualAction{self.0.visual()}
    pub fn serial(&self) -> u64 { self.0.serial }
    pub fn tool_index(&self) -> usize { self.0.tool_index }
    pub fn pulse(&self) -> HeatPulse { self.0.pulse }
    pub fn aim(&self) -> RuntimeHeatAim { self.0.aim }
    pub fn effect(&self) -> &ConfiguredHeatEffect { &self.0.effect }
    pub fn observed_path_m(&self) -> f64 { self.0.observed_path_m }
    /// Recheck owner/epoch/installed route and exact frozen profile before
    /// using this event. Caller supplies its actual current actor equipment.
    pub fn matches_current(
        &self, epoch:u64, owner:ConfiguredHeatOwner, tool_index:usize,
        economy:&ForestEconomy,
    ) -> bool {
        epoch==self.0.epoch && owner==self.0.owner && tool_index==self.0.tool_index
            && installed_effect(economy,tool_index,self.0.pulse)
                .is_some_and(|effect| effect==&self.0.effect)
    }
    /// Apply only after a NEW read-only real scene query using the accepted
    /// action's original world-space camera. Do not extend the admitted game
    /// effect beyond its observed visual path; a blocker, unavailable scene,
    /// expired actor or already-cleared surface remains a no-op.
    pub fn allows_current_surface(&self, distance_m:f64) -> bool {
        distance_m.is_finite() && distance_m>0.
            && distance_m<=self.0.observed_path_m+PATH_TOL_M
            && distance_m<=f64::from(self.0.pulse.reach_m)
    }
}

fn exact(a:HeatPulse,b:HeatPulse)->bool {
    a.budget_m2.to_bits()==b.budget_m2.to_bits()
        && a.reach_m.to_bits()==b.reach_m.to_bits()
        && a.radius_m.to_bits()==b.radius_m.to_bits()
}
fn installed_effect(e:&ForestEconomy,i:usize,pulse:HeatPulse)->Option<&ConfiguredHeatEffect> {
    let tool=e.tools().get(i)?;
    if !tool.supported || !e.is_owned(i) { return None; }
    let ForestHeatEffect::Configured(effect)=&tool.effect else { return None; };
    // Already effective owner-created consumed terms. Inspect, don't apply
    // the paid factor twice. Factor-changing rank purchases are gated while
    // an accepted delayed effect remains pending in the actual owner.
    let (canonical,_)=e.server_configured_profile(i)?;
    exact(canonical,pulse).then_some(effect)
}

#[derive(Default)]
pub struct ConfiguredHeatQueue {
    epoch:Option<u64>,
    last_owner_s:f64,
    // Source actor action serial persists across tool/mount changes; a
    // cancelled or rejected already-accepted action cannot be replayed.
    frontier:BTreeMap<u64,u64>,
    pending:Vec<Pending>,
    visual_events:Vec<ConfiguredVisualEvent>,
    visual_reset:bool,
}
impl ConfiguredHeatQueue {
    pub(crate) const fn visual_capacity()->usize{MAX_VISUAL_EVENTS}
    /// Explicit new authority session. Never clear a same/older epoch's
    /// serial frontier, which would let a previous action be accepted twice.
    pub fn begin_epoch(&mut self,epoch:u64,owner_now_s:f64)->Result<(),QueueError>{
        if self.epoch.is_some_and(|old|epoch<=old) { return Err(QueueError::StaleEpoch); }
        if !owner_now_s.is_finite() || owner_now_s<0. { return Err(QueueError::InvalidClock); }
        self.epoch=Some(epoch);
        self.last_owner_s=owner_now_s;
        self.frontier.clear();
        self.pending.clear();
        self.visual_events.clear();self.visual_reset=true;
        Ok(())
    }
    fn check_clock(&mut self,epoch:u64,now:f64)->Result<(),QueueError> {
        if self.epoch!=Some(epoch) { return Err(QueueError::StaleEpoch); }
        if !now.is_finite() || now<self.last_owner_s {
            self.pending.clear(); // unusable clock cannot later grant stale heat
            self.visual_events.clear();self.visual_reset=true;
            return Err(QueueError::InvalidClock);
        }
        self.last_owner_s=now;
        Ok(())
    }
    fn claim(&mut self,owner:ConfiguredHeatOwner,serial:u64)->Result<(),QueueError>{
        if self.frontier.get(&owner.actor).is_some_and(|&last|serial<=last) {
            return Err(QueueError::DuplicateAction);
        }
        if !self.frontier.contains_key(&owner.actor) && self.frontier.len()>=MAX_ACTORS {
            return Err(QueueError::ActorLimit);
        }
        self.frontier.insert(owner.actor,serial);
        self.cancel_where(|p|p.owner.actor==owner.actor && p.owner!=owner);
        Ok(())
    }
    /// Call ONLY after the same canonical session/economy cadence has
    /// accepted this configured fictional heat action. There is intentionally
    /// no public raw constructor, action producer or gameplay mutation.
    /// observed_path_m is the actual initial eligible visual path length
    /// from the current real scene, not a future hit grant or cached contact.
    /// A miss/unsupported route has no queued action. A rejected/overflow
    /// accepted action remains consumed; no resubmission/refund.
    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_accepted(
        &mut self,epoch:u64,owner_now_s:f64,owner:ConfiguredHeatOwner,
        serial:u64,tool_index:usize,economy:&ForestEconomy,pulse:HeatPulse,
        aim:RuntimeHeatAim,observed_path_m:f64,visual_end_body:bevy::math::DVec3,
    )->Result<(),QueueError>{
        self.check_clock(epoch,owner_now_s)?;
        self.claim(owner,serial)?;
        let effect=installed_effect(economy,tool_index,pulse)
            .ok_or(QueueError::InvalidOffer)?.clone();
        if !observed_path_m.is_finite() || observed_path_m<=0.
            || observed_path_m>f64::from(pulse.reach_m)
            || !aim.camera.origin_body.is_finite() || !aim.camera.forward.is_finite()
            || !visual_end_body.is_finite()
            || ((visual_end_body-aim.camera.origin_body).length()-observed_path_m).abs() > 0.005 // existing scene contact conversion tolerance
            || !aim.snow_depth_m.is_finite() || aim.snow_depth_m<0.
        { return Err(QueueError::InvalidSceneWitness); }
        // This is the existing configured cosmetic travel duration in game
        // units. No flight physics, aim prediction or collision simulation.
        let due_s=owner_now_s+observed_path_m/f64::from(effect.visual_travel_m_per_s);
        if !due_s.is_finite() || due_s<=owner_now_s {
            return Err(QueueError::InvalidSceneWitness);
        }
        let event=Pending{epoch,owner,serial,tool_index,effect,pulse,aim,observed_path_m,visual_end_body,launched_s:owner_now_s,due_s};
        let visual=event.visual();
        self.store(event)?;
        self.note_visual(visual,ConfiguredVisualStage::Started,owner_now_s);
        Ok(())
    }
    /// One actual consumed configured activation with no eligible contact.
    /// Identity shares the same ordered visual frontier as accepted paths;
    /// never install a Pending, hit position, paid area, or delayed action.
    pub(crate) fn note_activation_only(&mut self,epoch:u64,now:f64,owner:ConfiguredHeatOwner,
        serial:u64,tool_index:usize,economy:&ForestEconomy,pulse:HeatPulse)->Result<(),QueueError>{
        self.check_clock(epoch,now)?;
        self.claim(owner,serial)?;
        installed_effect(economy,tool_index,pulse).ok_or(QueueError::InvalidOffer)?;
        self.push_visual(ConfiguredVisualEvent::ActivationOnly{actor:owner.actor,mount_generation:owner.mount_generation,
            serial,tool_index,observed_owner_s:now});
        Ok(())
    }
    fn store(&mut self,event:Pending)->Result<(),QueueError>{
        if self.pending.len()>=MAX_PENDING { return Err(QueueError::PendingLimit); }
        self.pending.push(event);
        Ok(())
    }
    /// Remove exactly once, in stable due-time/actor/serial order. The caller
    /// must immediately execute through the sole canonical scene/receipt path
    /// or discard. No queue acknowledgement can generate an area receipt.
    pub fn take_due(&mut self,epoch:u64,owner_now_s:f64)->Result<Vec<DueConfiguredHeat>,QueueError>{
        self.check_clock(epoch,owner_now_s)?;
        if !self.pending.iter().any(|e|e.due_s<=owner_now_s) { return Ok(Vec::new()); }
        let mut due=Vec::new();
        let mut remaining=Vec::new();
        for event in self.pending.drain(..) {
            if event.due_s<=owner_now_s { due.push(event); } else { remaining.push(event); }
        }
        self.pending=remaining;
        due.sort_by(|a,b|a.due_s.total_cmp(&b.due_s)
            .then(a.owner.cmp(&b.owner)).then(a.serial.cmp(&b.serial)));
        Ok(due.into_iter().map(DueConfiguredHeat).collect())
    }
    /// Async owner admission removes at most one exact earliest due event.
    /// Remaining events keep their original deadline and accepted serial.
    /// The caller must commit or explicitly cancel the one in-flight token.
    pub(crate) fn take_due_one(&mut self,epoch:u64,now:f64)->Result<Option<DueConfiguredHeat>,QueueError>{
        self.check_clock(epoch,now)?;
        let index=self.pending.iter().enumerate().filter(|(_,e)|e.due_s<=now)
            .min_by(|(_,a),(_,b)|a.due_s.total_cmp(&b.due_s)
                .then(a.owner.cmp(&b.owner)).then(a.serial.cmp(&b.serial))).map(|(i,_)|i);
        Ok(index.map(|i|DueConfiguredHeat(self.pending.remove(i))))
    }
    /// Explicit scene/owner/equipment readiness invalidation. Retain the
    /// frontier: even a cancelled heat effect cannot replay that action ID.
    pub fn cancel_actor(&mut self,actor:u64) {self.cancel_where(|p|p.owner.actor==actor);}
    fn cancel_where(&mut self,mut cancel:impl FnMut(&Pending)->bool){
        let mut removed=Vec::new();
        self.pending.retain(|p|{if cancel(p){removed.push(p.visual());false}else{true}});
        for action in removed{self.note_visual(action,ConfiguredVisualStage::Cancelled,self.last_owner_s);}
    }
    pub(crate) fn note_visual(&mut self,action:ConfiguredVisualAction,stage:ConfiguredVisualStage,now:f64){
        self.push_visual(ConfiguredVisualEvent::Path{action,stage,observed_owner_s:now});
    }
    fn push_visual(&mut self,event:ConfiguredVisualEvent){
        if self.visual_events.len()>=MAX_VISUAL_EVENTS {
            // Fail closed only in presentation: drop stale visible paths. The
            // accepted action/receipt queue and its deadlines are unchanged.
            self.visual_events.clear();self.visual_reset=true;
        }
        self.visual_events.push(event);
    }
    pub(crate) fn current_owner_s(&self)->Option<f64>{self.epoch.map(|_|self.last_owner_s)}
    pub(crate) fn reset_visual(&mut self){self.visual_events.clear();self.visual_reset=true;}
    pub(crate) fn take_visual(&mut self)->(bool,Vec<ConfiguredVisualEvent>,Option<f64>){
        (std::mem::take(&mut self.visual_reset),std::mem::take(&mut self.visual_events),self.epoch.map(|_|self.last_owner_s))
    }
    pub fn pending_count(&self)->usize { self.pending.len() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::global_movement::CameraPose;
    use bevy::math::DVec3;
    // Internal synthetic scheduling fixture only; not an unlocked catalog,
    // flight simulation, real contact, real snow mutation or paid hit.
    fn event(serial:u64,actor:u64,due_s:f64)->Pending {
        Pending {
            epoch:1,owner:ConfiguredHeatOwner{actor,mount_generation:1},
            serial,tool_index:10,
            effect:ConfiguredHeatEffect{profile_id:"fixture".into(),area_per_activation_m2:1.,
                visual_travel_m_per_s:1.},
            pulse:HeatPulse{budget_m2:1.,reach_m:2.,radius_m:0.5},
            aim:RuntimeHeatAim{camera:CameraPose{origin_body:DVec3::Y,forward:DVec3::X,
                up:DVec3::Y,right:DVec3::Z},standing_eye_m:None,snow_depth_m:0.3},
            observed_path_m:1.,visual_end_body:DVec3::Y+DVec3::X,launched_s:0.,due_s,
        }
    }
    #[test]
    fn one_shot_due_order_and_epoch_cancel() {
        let mut queue=ConfiguredHeatQueue::default();
        queue.begin_epoch(1,0.).unwrap();
        for e in [event(1,2,1.),event(2,1,1.),event(2,2,2.)] {
            queue.claim(e.owner,e.serial).unwrap(); queue.store(e).unwrap();
        }
        assert!(queue.take_due(1,0.5).unwrap().is_empty());
        let ready=queue.take_due(1,1.).unwrap();
        assert_eq!(ready.iter().map(|e|e.owner().actor).collect::<Vec<_>>(),[1,2]);
        assert!(ready[0].allows_current_surface(0.9));
        assert!(!ready[0].allows_current_surface(1.2));
        assert!(queue.take_due(1,1.).unwrap().is_empty());
        assert_eq!(queue.claim(ConfiguredHeatOwner{actor:2,mount_generation:2},2),
            Err(QueueError::DuplicateAction));
        queue.begin_epoch(2,0.).unwrap();
        assert_eq!(queue.pending_count(),0);
        assert!(matches!(queue.take_due(1,2.),Err(QueueError::StaleEpoch)));
    }
    #[test]
    fn reviewed_100m_profile_runs_one_actual_accepted_configured_queue_deadline(){
        let root=std::env::var_os("FOREST_ASSET_ROOT").map(std::path::PathBuf::from)
            .unwrap_or_else(||std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
        let mut eco=ForestEconomy::load_for_extended(&root,true).unwrap();
        let index=13;
        assert_eq!(eco.tools()[index].id,"plasmawerfer");
        let cost=eco.tools()[0].price+eco.tools()[index].price;
        eco.restore_persisted_state(100_000.,cost,&[0,index],index).unwrap();
        let (pulse,_)=eco.server_configured_profile(index).unwrap();assert_eq!(pulse.reach_m,100.);
        let offered=eco.tick_routed_heat(0.01,true,true);assert_eq!(offered,vec![pulse]);
        let owner=ConfiguredHeatOwner{actor:2,mount_generation:1};
        let mut queue=ConfiguredHeatQueue::default();queue.begin_epoch(1,1.).unwrap();
        let aim=RuntimeHeatAim{camera:CameraPose{origin_body:DVec3::Y*2001.7,forward:DVec3::X,
            up:DVec3::Y,right:DVec3::Z},standing_eye_m:None,snow_depth_m:0.15};
        queue.enqueue_accepted(1,1.,owner,1,index,&eco,offered[0],100.,aim.camera.origin_body+DVec3::X*100.).unwrap();
        // The real configured plasmaball rate is 40m/s; no second payment
        // until its unique accepted event is returned to the actual dispatcher.
        assert!(queue.take_due(1,3.499).unwrap().is_empty());
        let due=queue.take_due(1,3.5).unwrap();
        assert_eq!(due.len(),1);assert_eq!(due[0].observed_path_m(),100.);
        assert_eq!(due[0].pulse(),pulse);assert!(queue.take_due(1,3.5).unwrap().is_empty());
    }
    #[test]
    fn async_due_admission_preserves_exact_order_and_remaining_events() {
        let mut queue=ConfiguredHeatQueue::default();
        queue.begin_epoch(1,0.).unwrap();
        for e in [event(1,2,1.),event(2,1,1.),event(2,2,2.)] {
            queue.claim(e.owner,e.serial).unwrap(); queue.store(e).unwrap();
        }
        assert!(queue.take_due_one(1,0.5).unwrap().is_none());
        let a=queue.take_due_one(1,1.).unwrap().unwrap();
        assert_eq!((a.owner().actor,a.serial()),(1,2));
        assert_eq!(queue.pending_count(),2);
        assert_eq!(queue.take_due_one(1,1.).unwrap().unwrap().owner().actor,2);
        assert!(queue.take_due_one(1,1.).unwrap().is_none());
        assert_eq!(queue.pending_count(),1);
        queue.cancel_actor(2);
        assert!(queue.take_due_one(1,3.).unwrap().is_none());
    }
    #[test]
    fn overflow_and_cancel_consume_action_serial() {
        let mut queue=ConfiguredHeatQueue::default();
        queue.begin_epoch(1,0.).unwrap();
        for serial in 0..MAX_PENDING as u64 {
            let e=event(serial,1,1.);
            queue.claim(e.owner,serial).unwrap(); queue.store(e).unwrap();
        }
        let e=event(MAX_PENDING as u64,1,1.);
        queue.claim(e.owner,e.serial).unwrap();
        assert_eq!(queue.store(e),Err(QueueError::PendingLimit));
        queue.cancel_actor(1);
        assert_eq!(queue.pending_count(),0);
        assert_eq!(queue.claim(ConfiguredHeatOwner{actor:1,mount_generation:1},MAX_PENDING as u64),
            Err(QueueError::DuplicateAction));
        assert_eq!(queue.begin_epoch(1,0.),Err(QueueError::StaleEpoch));
    }
}
