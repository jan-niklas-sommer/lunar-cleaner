//! E269 read-only progress observer. Real accepted FrostSurfaceV1 receipts,
//! actual measured simulation time and canonical wallet evidence only; never
//! estimates production from advertised tool/robot rates or mutates gameplay.
use crate::{
    global_research::AuthorityMode,
    replica::WorldIdentity,
    save::ForestWorldIdentity,
    thaw::{FINE_FACE_RESOLUTION, FINE_FROST_VERSION, ThawDelta},
};
use serde::{Deserialize,Serialize};
use std::collections::VecDeque;

pub const PROGRESS_STATS_SCHEMA:u16=1;
pub const MAX_STATS_BYTES:usize=64*1024;
const MAX_RECEIPTS_PER_FRAME:usize=512;
const MAX_FRAME_SECONDS:f64=1.0; // bound actual observation, no catch-up simulation
const BIN_SECONDS:f64=5.0;
const ETA_BINS:usize=6; // actual 30-second E124 observation
const HISTORY_BINS:usize=24; // retain last 120 completed seconds at most

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum StatsActor { Player(u8), Automation, Shared }
impl StatsActor {
    fn index(self)->Option<usize> {
        match self { Self::Player(0)=>Some(0),Self::Player(1)=>Some(1),
            Self::Automation=>Some(2),Self::Shared=>Some(3),_=>None }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Scope { Team, HostPlayer, GuestPlayer, Automation, Shared }
impl Scope {
    fn index(self)->Option<usize> {
        match self {Self::Team=>None,Self::HostPlayer=>Some(0),Self::GuestPlayer=>Some(1),
            Self::Automation=>Some(2),Self::Shared=>Some(3)}
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum HostRole { Solo, Host }
fn role(mode:AuthorityMode)->Option<HostRole> {
    match mode {
        AuthorityMode::NormalSolo=>Some(HostRole::Solo),
        AuthorityMode::NormalHost=>Some(HostRole::Host),
        AuthorityMode::Guest|AuthorityMode::Sandbox=>None,
    }
}
#[derive(Clone,Copy,Debug)]
pub struct FrameClock {
    /// Actual confirmed authority tick, not presentation frame number.
    pub tick:u64,
    /// Real observed simulation duration of this tick, inclusive of idle time.
    /// Paused/non-advancing frames contribute zero measured seconds.
    pub elapsed_s:f64,
}
pub struct ReceiptRef<'a> {
    pub sequence:u64,
    pub delta:&'a ThawDelta,
}
#[derive(Clone,Copy,Debug)]
pub struct ReceiptAttribution {
    pub actor:StatsActor,
    /// Real host tick at which this accepted receipt was committed.
    pub confirmed_tick:u64,
    /// Real canonical cumulative paid area immediately after this receipt.
    pub paid_after_m2:f64,
    /// Actual newly credited euros (including any real milestone credit
    /// attached to this receipt), NOT a guessed rate x area or gross balance.
    pub credited_euros:f64,
}
pub trait ProgressAuthority {
    fn mode(&self)->AuthorityMode;
    fn world_identity(&self)->WorldIdentity;
    fn forest_identity(&self)->&ForestWorldIdentity;
    /// Existing fixtures and legacy authority retain the exact fine raster.
    fn frost_face_resolution(&self)->u32 {FINE_FACE_RESOLUTION}
    fn frame_clock(&self)->FrameClock;
    fn confirmed_source_sequence(&self)->u64;
    fn paid_area_m2(&self)->f64;
    fn available_team_balance(&self)->f64;
    /// Return actual accepted metadata from the canonical receipt/ledger
    /// path for this sequence AND delta. Never use a guest's claimed cause,
    /// UI progress, snapshot-only data or manufactured attribution.
    fn confirmed_receipt(&self,sequence:u64,delta:&ThawDelta)->Option<ReceiptAttribution>;
}
fn area_matches(a:f64,b:f64)->bool {
    a.is_finite() && b.is_finite() && (a-b).abs()<=(a.abs().max(b.abs())*2e-12).clamp(1e-10,1e-4)
}
#[derive(Clone,Copy,Debug,Default,PartialEq,Serialize,Deserialize)]
pub struct Amounts { pub area_m2:f64, pub earned_euros:f64 }
impl Amounts {
    fn valid(self)->bool {
        self.area_m2.is_finite() && self.area_m2>=0.0 && self.earned_euros.is_finite() && self.earned_euros>=0.0
    }
}
/// Compensated attribution counters (as E123). No payout from counters.
#[derive(Clone,Copy,Debug,Default,Serialize,Deserialize)]
struct Sum { value:f64, correction:f64 }
impl Sum {
    fn add(&mut self,v:f64)->Result<(),String> {
        if !v.is_finite() || v<0.0 {return Err("invalid observed progress amount".into());}
        let adjusted=v-self.correction;
        let next=self.value+adjusted;
        self.correction=(next-self.value)-adjusted;
        self.value=next;
        if !self.valid() {return Err("progress accumulator overflow".into());}
        Ok(())
    }
    fn valid(self)->bool {
        self.value.is_finite() && self.value>=0.0 && self.correction.is_finite()
            && self.correction.abs()<=64.0*f64::EPSILON*self.value.abs().max(1.0)
    }
}
#[derive(Clone,Copy,Debug,Default,Serialize,Deserialize)]
struct Counter { area:Sum, euros:Sum }
impl Counter {
    fn add(&mut self,a:Amounts)->Result<(),String> {
        self.area.add(a.area_m2)?;
        self.euros.add(a.earned_euros)
    }
    fn amounts(self)->Amounts { Amounts {area_m2:self.area.value,earned_euros:self.euros.value} }
    fn valid(self)->bool { self.area.valid() && self.euros.valid() }
}
type Counters=[Counter;4];
fn amounts(c:&Counters,scope:Scope)->Amounts {
    if let Some(i)=scope.index() {c[i].amounts()}
    else { Amounts {area_m2:c.iter().map(|a|a.area.value).sum(),
        earned_euros:c.iter().map(|a|a.euros.value).sum()} }
}
fn fold(target:&mut Counters,from:&Counters)->Result<(),String> {
    for (out,v) in target.iter_mut().zip(from) {out.add(v.amounts())?;}
    Ok(())
}

#[derive(Clone,Debug,Default)]
struct Bucket { duration_s:f64, counters:Counters }
#[derive(Clone,Debug,Default)]
struct MeasuredWindow { done:VecDeque<Bucket>, current:Bucket }
impl MeasuredWindow {
    fn finish_bucket(&mut self) {
        let mut b=std::mem::take(&mut self.current);
        b.duration_s=BIN_SECONDS;
        if self.done.len()==HISTORY_BINS {self.done.pop_front();}
        self.done.push_back(b);
    }
    /// Receipts happened at actual completed frame endpoints. If a frame
    /// crosses a bin boundary, credit them only to the bin containing that
    /// endpoint instead of interpolating invented earlier production.
    fn push(&mut self,dt:f64,frame:&Counters)->Result<(),String> {
        let remaining=(BIN_SECONDS-self.current.duration_s).max(0.0);
        if dt<remaining {
            self.current.duration_s+=dt;
            fold(&mut self.current.counters,frame)?;
        } else if dt==remaining {
            fold(&mut self.current.counters,frame)?;
            self.finish_bucket();
        } else {
            self.finish_bucket();
            self.current.duration_s=dt-remaining;
            fold(&mut self.current.counters,frame)?;
        }
        Ok(())
    }
    fn measure(&self,scope:Scope,money:bool)->MeasuredRate {
        let measured_seconds=self.done.len().min(ETA_BINS) as f64*BIN_SECONDS;
        if self.done.len()<ETA_BINS {
            return MeasuredRate {mean_per_second:None,stability:Rate::Learning { measured_seconds }};
        }
        let mut bins=[0.0;ETA_BINS];
        for (i,b) in self.done.iter().rev().take(ETA_BINS).rev().enumerate() {
            let a=amounts(&b.counters,scope);
            bins[i]=(if money {a.earned_euros} else {a.area_m2})/BIN_SECONDS;
        }
        let mean=bins.iter().sum::<f64>()/ETA_BINS as f64;
        if !mean.is_finite() || bins.iter().any(|v| !v.is_finite() || *v<0.0) {
            return MeasuredRate {mean_per_second:None,stability:Rate::Unstable};
        }
        let stable=stable_rate(bins);
        MeasuredRate {mean_per_second:Some(mean),stability:stable}
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub enum Rate { Learning { measured_seconds:f64 }, Idle, Unstable, Stable(f64) }
#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
pub struct MeasuredRate {
    pub mean_per_second:Option<f64>,
    pub stability:Rate,
}
/// Same confirmed six-bin trimming/dispersion gate as E124, now in m² or
/// actual credited euros. No extrapolation on one burst/idle/variable rate.
fn stable_rate(bins:[f64;ETA_BINS])->Rate {
    if bins[ETA_BINS-1]<=0.0 {return Rate::Idle;}
    let mut sorted=bins;
    sorted.sort_by(f64::total_cmp);
    let mid=(sorted[2]+sorted[3])*0.5;
    if sorted[0]<=0.0 || mid<=0.0 || sorted[5]>2.5*mid || sorted[0]<0.45*mid {
        return Rate::Unstable;
    }
    let trimmed=sorted[1..5].iter().sum::<f64>()/4.0;
    let dispersion=(bins.iter().map(|r|(r-trimmed).powi(2)).sum::<f64>()/6.0).sqrt()/trimmed;
    if !trimmed.is_finite() || !dispersion.is_finite() || dispersion>0.38 {Rate::Unstable}
    else {Rate::Stable(trimmed)}
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
pub enum Eta { UnknownRemaining, Waiting, Stopped, Unstable, Complete, Estimate { seconds:f64 } }
fn estimate(rate:Rate,remaining:Option<f64>)->Eta {
    let Some(remaining)=remaining.filter(|v|v.is_finite()&&*v>=0.0) else {return Eta::UnknownRemaining;};
    if remaining==0.0 {return Eta::Complete;}
    match rate {
        Rate::Learning{..}=>Eta::Waiting,Rate::Idle=>Eta::Stopped,Rate::Unstable=>Eta::Unstable,
        Rate::Stable(rate)=>{
            let seconds=remaining/rate;
            if rate>0.0&&seconds.is_finite(){Eta::Estimate{seconds}}else{Eta::Unstable}
        }
    }
}

/// Read-only published host report; guests may display only an authenticated
/// matching-world, non-stale report. No guest-side production estimator.
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct ProgressReport {
    pub world:WorldIdentity,
    pub source_sequence:u64,
    pub observed_tick:u64,
    pub scope:Scope,
    /// Total canonical paid surface, includes historical un-attributed area.
    pub team_paid_m2:f64,
    /// Existing area before observer activation, never guessed per player.
    pub pre_observer_area_m2:f64,
    pub observed:Amounts,
    pub area_rate_m2_s:MeasuredRate,
    pub income_rate_euros_s:MeasuredRate,
    /// Both target estimates use confirmed team rates (shared wallet/world).
    /// Conditional only: if the whole team's measured production were
    /// directed at this region. No per-region rate is inferred from totals.
    pub team_region_eta_if_focused:Eta,
    pub team_next_purchase_eta:Eta,
}

#[derive(Serialize,Deserialize)]
struct StatsSnapshot {
    schema:u16,
    world:WorldIdentity,
    forest:ForestWorldIdentity,
    role:HostRole,
    source_sequence:u64,
    paid_area_m2:f64,
    pre_observer_area_m2:f64,
    counters:Counters,
    last_tick:Option<u64>,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum ObserveResult { Observed, Replay }
pub struct GlobalProgressStats {
    world:WorldIdentity,
    forest:ForestWorldIdentity,
    role:HostRole,
    cursor:u64,
    paid_area_m2:f64,
    pre_observer_area_m2:f64,
    counters:Counters,
    last_tick:Option<u64>,
    measured:MeasuredWindow,
}
impl GlobalProgressStats {
    pub fn new(owner:&impl ProgressAuthority)->Result<Self,String> {
        let world=owner.world_identity();
        let forest=owner.forest_identity().clone();
        forest.validate()?;
        let role=role(owner.mode()).ok_or("progress observer requires normal host/solo authority")?;
        let area=owner.paid_area_m2();
        if world.epoch==0 || world.profile==0 || !area.is_finite() || area<0.0 {
            return Err("invalid progress observer world/frontier".into());
        }
        Ok(Self {
            world,forest,role,cursor:owner.confirmed_source_sequence(),
            paid_area_m2:area,pre_observer_area_m2:area,counters:Counters::default(),
            last_tick:None,measured:MeasuredWindow::default(),
        })
    }
    fn check(&self,owner:&impl ProgressAuthority)->Result<(),String> {
        if role(owner.mode())!=Some(self.role) || owner.world_identity()!=self.world
            || owner.forest_identity()!=&self.forest
        {return Err("foreign progress authority".into());}
        Ok(())
    }
    fn check_frontier(&self,owner:&impl ProgressAuthority)->Result<(),String> {
        self.check(owner)?;
        if self.cursor!=owner.confirmed_source_sequence()
            || !area_matches(self.paid_area_m2,owner.paid_area_m2())
        {return Err("unobserved canonical progress frontier".into());}
        Ok(())
    }
    pub fn cursor(&self)->u64 {self.cursor}
    pub fn last_tick(&self)->Option<u64> {self.last_tick}

    /// One actual authority frame, including frames with zero receipts.
    /// Replay-safe, no cumulative mutation on a gap/invalid proof. A skipped
    /// observation clock invalidates rolling history; a skipped receipt must
    /// be supplied by the canonical owner, never fabricated from the total.
    pub fn observe_frame(
        &mut self, owner:&impl ProgressAuthority, receipts:&[ReceiptRef<'_>],
    )->Result<ObserveResult,String> {
        self.check(owner)?;
        let clock=owner.frame_clock();
        if !clock.elapsed_s.is_finite() || !(0.0..=MAX_FRAME_SECONDS).contains(&clock.elapsed_s)
            || receipts.len()>MAX_RECEIPTS_PER_FRAME
        {return Err("invalid observed progress frame".into());}
        if self.last_tick.is_some_and(|last|clock.tick<=last) {
            if receipts.iter().all(|r|r.sequence<=self.cursor) {return Ok(ObserveResult::Replay);}
            return Err("old progress frame carries new receipt".into());
        }
        let mut cursor=self.cursor;
        let mut paid=self.paid_area_m2;
        let mut totals=self.counters;
        let mut frame=Counters::default();
        let mut catchup=false;
        let mut receipt_tick=None;
        for r in receipts {
            if r.sequence<=cursor {continue;} // accepted duplicate never credits stats
            if cursor.checked_add(1)!=Some(r.sequence) {return Err("missing canonical progress receipt".into());}
            let delta=r.delta;
            let newly=delta.newly_thawed_m2;
            if delta.version!=FINE_FROST_VERSION || delta.face_resolution!=owner.frost_face_resolution()
                || delta.radius_m.to_bits()!=self.forest.radius_m.to_bits() || !newly.is_finite() || newly<0.0
                || (delta.changed_cells==0)!=(newly==0.0) || delta.changed_tiles.is_empty()!=(newly==0.0)
            {return Err("invalid progress area receipt".into());}
            let info=owner.confirmed_receipt(r.sequence,delta).ok_or("receipt not confirmed by authority")?;
            let idx=info.actor.index().ok_or("invalid progress attribution")?;
            if info.confirmed_tick>clock.tick
                || receipt_tick.is_some_and(|last|info.confirmed_tick<last)
            {return Err("future or out-of-order confirmed receipt tick".into());}
            receipt_tick=Some(info.confirmed_tick);
            if self.role==HostRole::Solo && info.actor==StatsActor::Player(1)
                || !info.credited_euros.is_finite() || info.credited_euros<0.0
                || (newly==0.0 && info.credited_euros!=0.0)
                || info.paid_after_m2<paid || !area_matches(paid+newly,info.paid_after_m2)
                || (info.confirmed_tick==clock.tick && clock.elapsed_s==0.0 && newly>0.0)
            {return Err("invalid canonical progress attribution/frontier".into());}
            let a=Amounts {area_m2:newly,earned_euros:info.credited_euros};
            totals[idx].add(a)?;
            if info.confirmed_tick==clock.tick {
                frame[idx].add(a)?;
            } else {
                // Older receipts still prove lifetime production, but never
                // concentrate several past ticks into today's measured bin.
                catchup=true;
            }
            paid=info.paid_after_m2;
            cursor=r.sequence;
        }
        if cursor!=owner.confirmed_source_sequence() || !area_matches(paid,owner.paid_area_m2())
            || !amounts(&totals,Scope::Team).valid()
        {return Err("progress observations do not cover actual canonical frontier".into());}
        let contiguous=!catchup && self.last_tick.is_none_or(|last|last.checked_add(1)==Some(clock.tick));
        let mut measured=if contiguous {self.measured.clone()} else {MeasuredWindow::default()};
        if clock.elapsed_s>0.0 {measured.push(clock.elapsed_s,&frame)?;}
        self.cursor=cursor; self.paid_area_m2=paid; self.counters=totals;
        self.last_tick=Some(clock.tick); self.measured=measured;
        Ok(ObserveResult::Observed)
    }

    /// The region remaining m² and next price are real values from the
    /// canonical Story and Shop/Research quote. Unknown targets stay unknown.
    pub fn report(
        &self,owner:&impl ProgressAuthority,scope:Scope,
        remaining_region_m2:Option<f64>,next_price:Option<f64>,
    )->Result<ProgressReport,String> {
        self.check_frontier(owner)?;
        if self.role==HostRole::Solo && scope==Scope::GuestPlayer {return Err("no guest in solo".into());}
        let tick=self.last_tick.ok_or("no observed authority frame")?;
        if owner.frame_clock().tick!=tick {return Err("progress report not observed for current frame".into());}
        let balance=owner.available_team_balance();
        let price_gap=next_price.filter(|p|p.is_finite()&&*p>=0.0)
            .filter(|_|balance.is_finite()&&balance>=0.0).map(|p|(p-balance).max(0.0));
        Ok(ProgressReport {
            world:self.world,source_sequence:self.cursor,observed_tick:tick,scope,
            team_paid_m2:self.paid_area_m2,pre_observer_area_m2:self.pre_observer_area_m2,
            observed:amounts(&self.counters,scope),
            area_rate_m2_s:self.measured.measure(scope,false),income_rate_euros_s:self.measured.measure(scope,true),
            team_region_eta_if_focused:estimate(self.measured.measure(Scope::Team,false).stability,remaining_region_m2),
            team_next_purchase_eta:estimate(self.measured.measure(Scope::Team,true).stability,price_gap),
        })
    }
    /// Optional outer-checkpoint payload. Persist attribution and receipt
    /// cursor, not the ephemeral observed-rate window (no stale ETA on load).
    pub fn capture_chunk(&self,owner:&impl ProgressAuthority)->Result<Vec<u8>,String> {
        self.check_frontier(owner)?;
        if !area_matches(self.pre_observer_area_m2+amounts(&self.counters,Scope::Team).area_m2,self.paid_area_m2) {
            return Err("progress attribution does not cover tracked paid area".into());
        }
        let snap=StatsSnapshot {
            schema:PROGRESS_STATS_SCHEMA,world:self.world,forest:self.forest.clone(),role:self.role,
            source_sequence:self.cursor,paid_area_m2:self.paid_area_m2,
            pre_observer_area_m2:self.pre_observer_area_m2,counters:self.counters,last_tick:self.last_tick,
        };
        let bytes=postcard::to_stdvec(&snap).map_err(|e|e.to_string())?;
        if bytes.len()>MAX_STATS_BYTES {return Err("progress stats chunk too large".into());}
        Ok(bytes)
    }
    /// Both chunks have already passed the complete detached restore.
    /// A valid successor cannot reset the original attribution origin,
    /// rewrite an old actor's paid counters, or rewind an observed tick.
    pub(crate) fn validate_checkpoint_successor(old:&[u8],new:&[u8])->Result<(),String> {
        fn decode(bytes:&[u8])->Result<StatsSnapshot,String> {
            if bytes.is_empty()||bytes.len()>MAX_STATS_BYTES {return Err("invalid stats successor size".into());}
            let (s,rest)=postcard::take_from_bytes::<StatsSnapshot>(bytes).map_err(|e|e.to_string())?;
            if !rest.is_empty()||s.schema!=PROGRESS_STATS_SCHEMA {return Err("invalid stats successor schema".into());}
            Ok(s)
        }
        fn same(a:Sum,b:Sum)->bool {a.value.to_bits()==b.value.to_bits()&&a.correction.to_bits()==b.correction.to_bits()}
        // A compensated sum stores value minus its rounding correction.
        // With identical stored value, a larger correction would lower the
        // retained total even when the displayed amount does not change.
        fn monotone(a:Sum,b:Sum)->bool {
            a.valid()&&b.valid()&&(b.value>a.value||(b.value==a.value&&b.correction<=a.correction))
        }
        let a=decode(old)?; let b=decode(new)?;
        if a.world!=b.world||a.forest!=b.forest||a.role!=b.role
            ||a.pre_observer_area_m2.to_bits()!=b.pre_observer_area_m2.to_bits()
            ||a.source_sequence>b.source_sequence||a.paid_area_m2>b.paid_area_m2||a.last_tick>b.last_tick
        {return Err("progress checkpoint attribution origin/frontier rollback".into());}
        if a.source_sequence==b.source_sequence {
            if a.paid_area_m2.to_bits()!=b.paid_area_m2.to_bits()
                ||!a.counters.iter().zip(&b.counters).all(|(x,y)|same(x.area,y.area)&&same(x.euros,y.euros))
            {return Err("progress attribution rewritten without a new receipt".into());}
        } else if b.last_tick<=a.last_tick
            ||!a.counters.iter().zip(&b.counters).all(|(x,y)|monotone(x.area,y.area)&&monotone(x.euros,y.euros))
        {return Err("progress attribution or observed receipt time rollback".into());}
        Ok(())
    }
    pub fn restore_chunk(bytes:&[u8],owner:&impl ProgressAuthority)->Result<Self,String> {
        if bytes.is_empty()||bytes.len()>MAX_STATS_BYTES {return Err("invalid stats chunk size".into());}
        let (snap,rest)=postcard::take_from_bytes::<StatsSnapshot>(bytes).map_err(|e|e.to_string())?;
        let mut state=Self::new(owner)?;
        if !rest.is_empty()||snap.schema!=PROGRESS_STATS_SCHEMA||snap.world!=state.world
            || snap.forest!=state.forest||snap.role!=state.role
            || postcard::to_stdvec(&snap.forest).map_err(|e|e.to_string())?
                != postcard::to_stdvec(&state.forest).map_err(|e|e.to_string())?
            || snap.source_sequence!=state.cursor||!area_matches(snap.paid_area_m2,state.paid_area_m2)
            || !snap.pre_observer_area_m2.is_finite()||snap.pre_observer_area_m2<0.0
            || snap.counters.iter().any(|c|!c.valid()
                || (c.area.value==0.0 && c.euros.value!=0.0))
            || (snap.last_tick.is_none() && amounts(&snap.counters,Scope::Team)!=Amounts::default())
            || snap.last_tick.is_some_and(|tick|tick>owner.frame_clock().tick)
            || (state.role==HostRole::Solo && snap.counters[1].amounts()!=Amounts::default())
            || !amounts(&snap.counters,Scope::Team).valid()
            || !area_matches(snap.pre_observer_area_m2+amounts(&snap.counters,Scope::Team).area_m2,snap.paid_area_m2)
        {return Err("foreign or invalid progress stats checkpoint".into());}
        state.pre_observer_area_m2=snap.pre_observer_area_m2;
        state.counters=snap.counters;
        state.last_tick=snap.last_tick;
        // New measurements only. Retain the monotone cursor/tick across
        // resume, never show rates learned from an old running process.
        Ok(state)
    }
}
