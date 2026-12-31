//! E351 shared motion samples. Only presentation changes; hitboxes,
//! navigation, input focus, receipts, and real sound events retain their owners.
use super::brand::{interaction_glow,State};

pub use super::brand::VisualState;

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub enum MotionPolicy { #[default] Full, Reduced }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum MotionKind { Hover, Focus, Press, Select, Tab, Dialog, Purchase, Reject, Page }
impl MotionKind{
    pub const fn seconds(self)->f32{
        match self {
            Self::Hover=>0.110, Self::Focus=>0.130, Self::Press=>0.070,
            Self::Select=>0.150, Self::Tab=>0.150, Self::Dialog=>0.180,
            Self::Purchase=>0.210, Self::Reject=>0.130, Self::Page=>0.180,
        }
    }
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Pose {pub scale:f32,pub lift_px:f32,pub accent:f32}
impl Default for Pose {fn default()->Self{Self{scale:1.,lift_px:0.,accent:0.}}}
impl Pose{
    pub fn for_state(state:State)->Self{
        match state{
            State::Hover=>Self{scale:1.,lift_px:2.,accent:0.20},
            State::Focus=>Self{scale:1.,lift_px:1.,accent:0.35},
            State::Pressed=>Self{scale:0.98,lift_px:-1.,accent:0.25},
            State::Selected=>Self{scale:1.,lift_px:0.,accent:0.35},
            State::Success=>Self{scale:1.,lift_px:0.,accent:0.45},
            State::Error=>Self{scale:1.,lift_px:0.,accent:0.45},
            _=>Self::default()
        }
    }
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Transition{
    from:Pose,to:Pose,elapsed:f32,duration:f32,
}
/// Animate only a changed visual child. Keep hit-test and geometry fixed.
/// Re-target from current sampled pose when input changes mid-transition;
/// caller removes completed transitions rather than polling every UI widget.
pub fn transition(from:Pose,state:State,kind:MotionKind,policy:MotionPolicy)->Transition{
    let to=Pose::for_state(state);
    // Disabling a live control is a semantic change, not a hover exit.
    // Remove any residual lift/press immediately; the independent focus ring
    // and disabled explanation remain the caller's responsibility.
    if state==State::Disabled{
        return Transition{from:to,to,elapsed:0.,duration:0.};
    }
    transition_to(from,to,kind,policy)
}
/// Dialog, page and receipt animations use explicit poses rather than
/// inventing input states. The semantic text/result appears immediately.
pub fn transition_to(from:Pose,to:Pose,kind:MotionKind,policy:MotionPolicy)->Transition{
    if policy==MotionPolicy::Reduced{
        let pose=Pose{scale:1.,lift_px:0.,accent:to.accent};
        return Transition{from:pose,to:pose,elapsed:0.,duration:0.};
    }
    Transition{from,to,elapsed:0.,duration:if from==to{0.}else{kind.seconds()}}
}
impl Transition{
    pub fn done(&self)->bool{self.elapsed>=self.duration}
    pub fn sample(&self)->Pose{
        if self.done(){return self.to;}
        let t=self.elapsed/self.duration;
        let e=1.-(1.-t).powi(3);
        Pose{
            scale:self.from.scale+(self.to.scale-self.from.scale)*e,
            lift_px:self.from.lift_px+(self.to.lift_px-self.from.lift_px)*e,
            accent:self.from.accent+(self.to.accent-self.from.accent)*e,
        }
    }
    pub fn advance(&mut self,delta:f32,policy:MotionPolicy)->Pose{
        if policy==MotionPolicy::Reduced{
            self.to.scale=1.;self.to.lift_px=0.;self.elapsed=self.duration;
        }else if delta.is_finite()&&delta>0.{
            self.elapsed=(self.elapsed+delta).min(self.duration);
        }
        self.sample()
    }
}
/// A finite paint-only entrance for either independent halo. No layout,
/// looping or audio. A deselected/invalid/disabled selection disappears
/// immediately so an old item can never appear actively selected. The actual
/// focus ring is independent; Reduced mode settles the halo at target alpha.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum GlowRole{Selected,Focus}
pub fn glow_transition(from_alpha:f32,role:GlowRole,visual:VisualState,policy:MotionPolicy)->Transition{
    let glow=interaction_glow(visual);
    let (spec,kind)=match role{
        GlowRole::Selected=>(glow.selected,MotionKind::Select),
        GlowRole::Focus=>(glow.focus,MotionKind::Focus),
    };
    let Some(spec)=spec else{return transition_to(Pose::default(),Pose::default(),kind,MotionPolicy::Reduced);};
    let from_alpha=if from_alpha.is_finite(){from_alpha.clamp(0.,spec.alpha)}else{0.};
    transition_to(Pose{accent:from_alpha,..Pose::default()},Pose{accent:spec.alpha,..Pose::default()},kind,policy)
}
/// Declarative mapping only. Emit through the existing canonical audio owner
/// (UiSignals or SessionMenuAudio in Forest); a skin does not emit a cue.
/// Always invoke confirmed receipts only after existing sequence validation.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum FeedbackOrigin{
    VisualOnly, LogicalFocusChanged, ActivateAccepted, BackAccepted,
    PurchaseConfirmed, Rejected, ConnectionFailed, RemoteReplay,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum FeedbackCue{Focus,Activate,Back,Purchase,Reject,ConnectionError}
pub const fn cue(origin:FeedbackOrigin)->Option<FeedbackCue>{
    match origin{
        FeedbackOrigin::VisualOnly|FeedbackOrigin::RemoteReplay=>None,
        FeedbackOrigin::LogicalFocusChanged=>Some(FeedbackCue::Focus),
        FeedbackOrigin::ActivateAccepted=>Some(FeedbackCue::Activate),
        FeedbackOrigin::BackAccepted=>Some(FeedbackCue::Back),
        FeedbackOrigin::PurchaseConfirmed=>Some(FeedbackCue::Purchase),
        FeedbackOrigin::Rejected=>Some(FeedbackCue::Reject),
        FeedbackOrigin::ConnectionFailed=>Some(FeedbackCue::ConnectionError),
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn hover_press_retarget_and_reduced_end_at_once(){
        let mut hover=transition(Pose::default(),State::Hover,MotionKind::Hover,MotionPolicy::Full);
        let sample=hover.advance(0.055,MotionPolicy::Full);
        assert!(sample.lift_px>0.&&sample.lift_px<2.);
        let mut press=transition(sample,State::Pressed,MotionKind::Press,MotionPolicy::Full);
        assert_eq!(press.sample(),sample);
        assert_eq!(press.advance(0.070,MotionPolicy::Full),Pose::for_state(State::Pressed));assert!(press.done());
        let mut active=transition(Pose::default(),State::Hover,MotionKind::Hover,MotionPolicy::Full);
        let reduced=active.advance(0.010,MotionPolicy::Reduced);
        assert!(active.done());assert_eq!(reduced.scale,1.);assert_eq!(reduced.lift_px,0.);
        let zero=transition(sample,State::Selected,MotionKind::Select,MotionPolicy::Reduced);
        assert!(zero.done());assert_eq!(zero.sample().lift_px,0.);
    }
    #[test]fn disabling_an_inflight_control_immediately_settles_without_masking_focus(){
        let mut hover=transition(Pose::default(),State::Hover,MotionKind::Hover,MotionPolicy::Full);
        let moving=hover.advance(0.055,MotionPolicy::Full);
        assert_ne!(moving,Pose::default());
        let visual=VisualState{hovered:true,pressed:true,focused:true,selected:true,disabled:true,..Default::default()};
        for policy in [MotionPolicy::Full,MotionPolicy::Reduced]{
            let disabled=transition(moving,visual.state(),MotionKind::Press,policy);
            assert!(disabled.done());
            assert_eq!(disabled.sample(),Pose::default());
            assert!(visual.focus_ring());
        }
    }
    #[test]fn monotonic_finite_finish_at_supported_frame_rates(){
        for fps in [30.,60.,144.]{
            let dt=1./fps;
            let target=Pose::for_state(State::Hover);
            let mut t=transition(Pose::default(),State::Hover,MotionKind::Hover,MotionPolicy::Full);
            let mut last=t.sample();
            let frames=(MotionKind::Hover.seconds()/dt).ceil() as usize;
            for _ in 0..=frames{
                let next=t.advance(dt,MotionPolicy::Full);
                assert!(next.lift_px>=last.lift_px&&next.lift_px<=target.lift_px);
                last=next;
            }
            assert!(t.done());assert_eq!(last,target);
        }
    }
    #[test]fn switching_reduced_motion_mid_transition_preserves_semantics_without_replay(){
        let mut t=transition(Pose::default(),State::Pressed,MotionKind::Press,MotionPolicy::Full);
        t.advance(0.025,MotionPolicy::Full);
        let settled=t.advance(0.,MotionPolicy::Reduced);
        assert!(t.done());assert_eq!(settled.scale,1.);assert_eq!(settled.lift_px,0.);
        assert_eq!(settled.accent,Pose::for_state(State::Pressed).accent);
        assert_eq!(t.advance(0.5,MotionPolicy::Full),settled);
    }
    #[test]fn independent_glows_settle_once_without_moving_layout_or_replaying(){
        let visual=VisualState{selected:true,focused:true,..Default::default()};
        let glow=interaction_glow(visual);
        let selected_alpha=glow.selected.unwrap().alpha;let focus_alpha=glow.focus.unwrap().alpha;
        let mut selected=glow_transition(0.,GlowRole::Selected,visual,MotionPolicy::Full);
        let mid=selected.advance(0.07,MotionPolicy::Full);
        assert!(mid.accent>0.&&mid.accent<selected_alpha);assert_eq!((mid.scale,mid.lift_px),(1.,0.));
        let focus=glow_transition(0.,GlowRole::Focus,visual,MotionPolicy::Reduced);
        assert!(focus.done());assert_eq!(focus.sample().accent,focus_alpha);
        let settled=selected.advance(0.,MotionPolicy::Reduced);
        assert_eq!(settled.accent,selected_alpha);assert!(selected.done());
        assert_eq!(selected.advance(1.,MotionPolicy::Full),settled);
        let blocked=VisualState{disabled:true,..visual};
        let gone=glow_transition(selected_alpha,GlowRole::Selected,blocked,MotionPolicy::Full);
        assert!(gone.done());assert_eq!(gone.sample(),Pose::default());
        assert_eq!(glow_transition(f32::NAN,GlowRole::Focus,blocked,MotionPolicy::Reduced).sample().accent,focus_alpha);
    }
    #[test]fn visual_samples_and_remote_replays_never_play_sfx(){
        assert_eq!(cue(FeedbackOrigin::VisualOnly),None);
        assert_eq!(cue(FeedbackOrigin::RemoteReplay),None);
        assert_eq!(cue(FeedbackOrigin::PurchaseConfirmed),Some(FeedbackCue::Purchase));
        assert_eq!(cue(FeedbackOrigin::ConnectionFailed),Some(FeedbackCue::ConnectionError));
    }
    #[test]fn no_bad_clock_motion_or_permanent_transition(){
        let mut t=transition(Pose::default(),State::Hover,MotionKind::Hover,MotionPolicy::Full);
        assert_eq!(t.advance(f32::NAN,MotionPolicy::Full),Pose::default());
        assert_eq!(t.advance(-1.,MotionPolicy::Full),Pose::default());
        assert_eq!(t.advance(100.,MotionPolicy::Full),Pose::for_state(State::Hover));assert!(t.done());
    }
}
