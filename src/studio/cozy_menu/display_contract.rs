//! E293 display settings contract: requested, actual OS/render read and
//! confirmed values are distinct. Neither UI nor persistence invents a mode.
use bevy::prelude::Resource;
use serde::{Deserialize,Serialize};

#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum DisplayMode{Windowed,Borderless,Exclusive}
#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum SyncMode{Vsync,AutoNoVsync}
#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum FrameCap{Unlimited,Fps30,Fps60,Fps120,Fps144,Custom(u16)}
impl FrameCap{
    // Keep historical private preference names; custom integers extend them.
    pub const MIN:u16=30;
    pub const MAX:u16=360;
    pub const ALL:[Self;8]=[Self::Fps30,Self::Fps60,Self::Custom(90),Self::Fps120,Self::Fps144,Self::Custom(165),Self::Custom(240),Self::Unlimited];
    pub fn from_fps(v:u16)->Option<Self>{Some(match v{
        30=>Self::Fps30,60=>Self::Fps60,120=>Self::Fps120,144=>Self::Fps144,
        Self::MIN..=Self::MAX=>Self::Custom(v),_=>return None,
    })}
    pub fn valid(self)->bool{match self{Self::Custom(v)=>Self::from_fps(v)==Some(self),_=>true}}
    pub fn fps(self)->Option<u32>{match self{Self::Unlimited=>None,Self::Fps30=>Some(30),Self::Fps60=>Some(60),Self::Fps120=>Some(120),Self::Fps144=>Some(144),Self::Custom(v)=>Some(v.into())}}
}
impl SyncMode{
    pub const ALL:[Self;2]=[Self::Vsync,Self::AutoNoVsync];
}
#[derive(Debug,Clone,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplaySettings{
    pub mode:DisplayMode,
    pub width:u32,pub height:u32,
    pub refresh_millihertz:Option<u32>,pub bit_depth:Option<u16>,
    pub monitor_index:u16,pub monitor_key:String,
    pub sync:SyncMode,pub frame_cap:FrameCap,
}
impl DisplaySettings{
    /// Structural private persistence check; actual hardware support must be
    /// checked again against the current catalog at every apply/restore.
    pub fn validate(&self)->bool{
        let resolution=DisplayResolution{width:self.width,height:self.height,refresh_millihertz:self.refresh_millihertz,bit_depth:self.bit_depth};
        self.monitor_index<64&&!self.monitor_key.is_empty()&&self.monitor_key.len()<=256
            &&self.monitor_key.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'-'|b':'|b'_'))
            &&self.frame_cap.valid()&&resolution.valid(self.mode)
    }
    pub fn resolution(&self)->DisplayResolution{
        DisplayResolution{width:self.width,height:self.height,refresh_millihertz:self.refresh_millihertz,bit_depth:self.bit_depth}
    }
}
#[derive(Debug,Clone,Copy,PartialEq,Eq,PartialOrd,Ord)]
pub struct DisplayResolution{
    pub width:u32,pub height:u32,
    pub refresh_millihertz:Option<u32>,pub bit_depth:Option<u16>,
}
impl DisplayResolution{
    pub fn windowed(width:u32,height:u32)->Self{Self{width,height,refresh_millihertz:None,bit_depth:None}}
    pub fn valid(self,mode:DisplayMode)->bool{
        (640..=16384).contains(&self.width)&&(480..=16384).contains(&self.height)
            &&match mode{
                DisplayMode::Exclusive=>self.refresh_millihertz.is_some_and(|v|(1000..=2_000_000).contains(&v))
                    &&self.bit_depth.is_some_and(|v|(8..=128).contains(&v)),
                _=>self.refresh_millihertz.is_none()&&self.bit_depth.is_none(),
            }
    }
}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct DisplayMonitor{
    pub index:u16,pub key:String,pub name:String,
    /// Real desktop resolution before any current exclusive-mode switch.
    pub width:u32,pub height:u32,pub refresh_millihertz:Option<u32>,
    pub borderless_available:bool,
    pub windowed_modes:Vec<DisplayResolution>,pub exclusive_modes:Vec<DisplayResolution>,
}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct DisplayPending{
    pub requested:DisplaySettings,pub seconds_remaining:u32,pub can_confirm:bool,
}
#[derive(Resource,Debug,Clone,Default,PartialEq)]
pub struct DisplayReadback{
    pub current:Option<DisplaySettings>,pub monitors:Vec<DisplayMonitor>,
    pub pending:Option<DisplayPending>,pub confirmed:Option<DisplaySettings>,
    pub status:Option<String>,pub supported_sync_modes:Vec<SyncMode>,pub frame_caps:Vec<FrameCap>,
    /// None means effective backend present mode is not exposed (especially
    /// safe AutoNoVsync can fall back to FIFO). Never report a guessed off.
    pub effective_vsync:Option<bool>,
    /// Whether this software pacer accepts *all* canonical integers 30..=360.
    pub adjustable_frame_cap:bool,
    /// Measured application frame cadence, not a claim about display refresh.
    pub measured_fps:Option<f64>,
}
impl DisplayReadback{
    pub fn supports(&self,s:&DisplaySettings)->bool{
        if !s.validate()||!self.supported_sync_modes.contains(&s.sync)||!(self.frame_caps.contains(&s.frame_cap)||(self.adjustable_frame_cap&&s.frame_cap.fps().is_some())){return false;}
        let Some(m)=self.monitors.iter().find(|m|m.index==s.monitor_index&&m.key==s.monitor_key)else{return false;};
        let r=s.resolution();
        match s.mode{
            DisplayMode::Windowed=>m.windowed_modes.contains(&r),
            DisplayMode::Borderless=>m.borderless_available&&r==DisplayResolution::windowed(m.width,m.height),
            DisplayMode::Exclusive=>m.exclusive_modes.contains(&r),
        }
    }
    /// Persisted index is only an ordering hint; identity is revalidated by
    /// the stable exact monitor key. Ambiguous/missing monitors fail closed.
    pub fn remap_preference(&self,mut s:DisplaySettings)->Option<DisplaySettings>{
        if !s.validate(){return None;}
        let mut matched=self.monitors.iter().filter(|m|m.key==s.monitor_key);
        s.monitor_index=matched.next()?.index;
        if matched.next().is_some(){return None;}
        self.supports(&s).then_some(s)
    }
}
#[derive(Debug,Clone,PartialEq,Eq)]
pub enum DisplayCommand{Apply(DisplaySettings),Confirm,Cancel}
#[cfg(test)]
mod tests{
    use super::*;
    fn settings()->DisplaySettings{DisplaySettings{mode:DisplayMode::Exclusive,width:1920,height:1080,
        refresh_millihertz:Some(60000),bit_depth:Some(32),monitor_index:0,monitor_key:"monitor:0:0:4162".into(),
        sync:SyncMode::Vsync,frame_cap:FrameCap::Fps60}}
    #[test]
    fn exclusive_selection_must_match_real_size_refresh_depth_and_monitor(){
        let s=settings();let m=DisplayMonitor{index:0,key:s.monitor_key.clone(),name:"Monitor".into(),width:1920,height:1080,
            refresh_millihertz:Some(60000),borderless_available:true,windowed_modes:vec![DisplayResolution::windowed(1280,720)],exclusive_modes:vec![s.resolution()]};
        let read=DisplayReadback{monitors:vec![m],supported_sync_modes:SyncMode::ALL.to_vec(),frame_caps:FrameCap::ALL.to_vec(),..Default::default()};
        assert!(read.supports(&s));
        let mut wrong=s.clone();wrong.refresh_millihertz=Some(59999);assert!(!read.supports(&wrong));
        wrong=s.clone();wrong.monitor_key="another-device".into();assert!(!read.supports(&wrong));
        wrong=s.clone();wrong.monitor_index=2;assert!(!read.supports(&wrong));assert_eq!(read.remap_preference(wrong),Some(s.clone()));
        wrong=s;wrong.mode=DisplayMode::Borderless;assert!(!read.supports(&wrong));
    }
}
