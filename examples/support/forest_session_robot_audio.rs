//! E268/E270 original robot loops in the existing native audio owner.
//! Same confirmed paid robot row, real moving imported pose and current
//! audible listener. No synthetic engine, independent clock or music.
use super::*;
use bevy::ecs::system::SystemParam;
use global_automation::{RobotActivity,RobotId,RobotKind};
use std::collections::BTreeMap;

/// Keep the same stable distance/ID order as sort-then-truncate, but hold
/// only the audible prefix. K is 3 (robots) or 12 (supply witnesses).
/// Callers prefilter non-finite/out-of-range candidates. No allocation if silent.
pub(super) fn retain_nearest<I: Ord,P>(out:&mut Vec<(I,P,f64)>, limit:usize, item:(I,P,f64)) {
    if limit==0 {return;}
    let order=|old:&(I,P,f64)|old.2.total_cmp(&item.2).then_with(||old.0.cmp(&item.0));
    if out.len()==limit {
        if !order(out.last().expect("nonzero prefix")).is_gt(){return;}
        out.pop();
    } else if out.is_empty() {out.reserve_exact(limit);}
    let at=out.partition_point(|old|!order(old).is_gt());
    out.insert(at,item);
}

const MAX_VOICES:usize=3;
const ROBOT_BUS:f32=0.22;
const RANGE_M:f64=32.;

#[derive(Resource)]
pub(super) struct RobotAudioCues{small:Handle<pcm::PcmClip>,large:Handle<pcm::PcmClip>}
impl RobotAudioCues{
    pub(super) fn original(root:&Path,clips:&mut Assets<pcm::PcmClip>)->Result<Self,String>{
        let mut load=|path:&str|{
            let bytes=std::fs::read(root.join(path)).map_err(|e|format!("{path}: {e}"))?;
            let clip=pcm::PcmClip::from_wav(&bytes).map_err(|e|format!("{path}: {e}"))?;
            Ok::<_,String>(clips.add(clip))
        };
        Ok(Self{small:load("audio/world/robot_small.wav")?,large:load("audio/world/robot_large.wav")?})
    }
    fn clip(&self,kind:RobotKind)->Handle<pcm::PcmClip>{
        match kind{RobotKind::Small=>self.small.clone(),RobotKind::Large=>self.large.clone()}
    }
}
struct Voice{entity:Entity,kind:RobotKind,local_gain:f32}
#[derive(Default)]
struct RobotAudio{
    generation:Option<(u64,replica::WorldIdentity)>,
    voices:BTreeMap<RobotId,Voice>,
}
#[derive(SystemParam)]
pub(super) struct RobotAudioContext<'w,'s>{
    bank:Option<Res<'w,RobotAudioCues>>,
    owner:Option<Res<'w,global_extended_owner::ExtendedSessionOwner>>,
    presentation:Option<Res<'w,native_robots::RobotPresentation>>,
    mix:Local<'s,RobotAudio>,
}
impl RobotAudio{
    fn clear(&mut self,commands:&mut Commands){
        for (_,voice) in std::mem::take(&mut self.voices){commands.entity(voice.entity).try_despawn();}
        self.generation=None;
    }
}
impl RobotAudioContext<'_,'_>{
    pub(super) fn present(&mut self,commands:&mut Commands,sinks:&mut Query<&mut AudioSink>,
        current:Option<&NativeSessionPlay>,read:Option<&SessionAudioRead>,generation:u64,master:f32,group:f32){
        let Some((play,read,bank,owner,view))=current.zip(read).zip(self.bank.as_deref())
            .zip(self.owner.as_deref()).zip(self.presentation.as_deref())
            .map(|((((p,r),b),o),v)|(p,r,b,o,v))
            else{self.mix.clear(commands);return;};
        let bridge=&play.bridge;
        if bridge.role()!=SessionRole::Solo||bridge.extended_world_identity()!=Some(owner.world_identity())
            ||owner.fault().is_some()||read.generation!=generation||generation==0
            ||!read.dt_s.is_finite()||read.dt_s<=0.||!master.is_finite()||master<=0.
            ||!group.is_finite()||!(0. ..=1.).contains(&group)||group==0.{
            self.mix.clear(commands);return;
        }
        let Some(industry)=owner.industry() else{self.mix.clear(commands);return;};
        let Some(time)=bridge.confirmed_world_time() else{self.mix.clear(commands);return;};
        if industry.last_tick()!=Some(time.confirmed_frame){
            self.mix.clear(commands);return;
        }
        let Some(camera)=play.controls.presentation_camera(bridge) else{self.mix.clear(commands);return;};
        let listener=camera.origin_body;
        if !listener.is_finite(){self.mix.clear(commands);return;}
        let identity=(generation,owner.world_identity());
        if self.mix.generation!=Some(identity){self.mix.clear(commands);self.mix.generation=Some(identity);}
        let mut desired=Vec::new();
        for (&id,robot) in industry.robots().robots(){
            let level=match robot.activity{
                RobotActivity::Travelling=>0.12,
                RobotActivity::Working if robot.last_confirmed_m2>0.=>0.18,
                _=>continue,
            };
            // Only a genuinely moved original paid root in the latest
            // confirmed sync, never assign/restore's nominal Travelling flag.
            if !view.ready_for_audio(id,robot.ground){continue;}
            let distance=listener.distance(robot.ground);
            if !distance.is_finite()||distance>=RANGE_M{continue;}
            let proximity=(1.-distance/RANGE_M).clamp(0.,1.);
            let gain=(level*proximity*proximity) as f32;
            if gain>0.0001{retain_nearest(&mut desired,MAX_VOICES,(id,(robot.kind,gain),distance));}
        }
        self.mix.voices.retain(|id,v|{
            let retain=desired.iter().any(|(wanted,_,_)|wanted==id);
            if !retain{commands.entity(v.entity).try_despawn();}
            retain
        });
        let total:f32=desired.iter().map(|(_,(_,gain),_)|gain).sum();
        let scale=if total>ROBOT_BUS{ROBOT_BUS/total}else{1.};
        let alpha=1.-(-read.dt_s.min(0.25)/0.10).exp();
        for (id,(kind,gain),_) in desired{
            // The one existing real robot-bus budget is scaled once by
            // World × Machines, never by the master a second time at spawn.
            let goal=gain*scale*group;
            if self.mix.voices.get(&id).is_some_and(|v|v.kind!=kind){
                if let Some(v)=self.mix.voices.remove(&id){commands.entity(v.entity).try_despawn();}
            }
            if let Some(v)=self.mix.voices.get_mut(&id){
                // Immediate downward trim respects the shared bus even when
                // nearest voices change. Smooth upward gain on real motion.
                v.local_gain=if goal<v.local_gain{goal}else{v.local_gain+(goal-v.local_gain)*alpha};
                let absolute=v.local_gain*master;
                if let Ok(mut sink)=sinks.get_mut(v.entity){if sink.volume().to_linear()!=absolute{sink.set_volume(Volume::Linear(absolute));}}
            }else{
                let local_gain=goal*alpha;
                // Bevy applies GlobalVolume to newly created sinks once.
                // Live existing gain above updates the absolute mix once.
                let entity=commands.spawn((AudioPlayer(bank.clip(kind)),
                    PlaybackSettings::LOOP.with_volume(Volume::Linear(local_gain)))).id();
                self.mix.voices.insert(id,Voice{entity,kind,local_gain});
            }
        }
    }
}

#[cfg(test)]
mod bounded_selection_tests {
    use super::retain_nearest;
    #[test]
    fn bounded_selection_matches_stable_sort_for_audio_and_supply_caps() {
        let all:Vec<_>=(0u32..513).rev().map(|i|(i%31, i, f64::from(i%7))).collect();
        for limit in [0,1,3,12,513] {
            let mut reference=all.clone();
            reference.sort_by(|a,b|a.2.total_cmp(&b.2).then_with(||a.0.cmp(&b.0)));
            reference.truncate(limit);
            let mut actual=Vec::new();
            for &x in &all {retain_nearest(&mut actual,limit,x);assert!(actual.len()<=limit);}
            assert_eq!(actual,reference);
        }
    }
}
