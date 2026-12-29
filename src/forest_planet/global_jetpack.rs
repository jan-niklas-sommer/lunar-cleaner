//! E267 original fictional short relocation pack, optional actual Forest
//! movement substep. This module owns only finite configuration/reserve and
//! transient accepted held-state arithmetic. It creates no team purchase,
//! wallet, new player, world clock, heat action, network command or UI.
//! A future selected paid owner must validate its typed ledger and binding
//! BEFORE supplying the checked reserve; current native mode never does.
use super::MovementSettings;
use serde::{Deserialize,Serialize};
use std::{fs,path::Path};

/// The exact existing legacy `[jetpack]` immutable selected TOML terms, not
/// a second tuning table, reinterpreted in the real Forest movement units.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct FrozenJetpackProfile{
    preis:f64,reserve_s:f64,regeneration_s_pro_s:f64,zuendverzoegerung_s:f64,
    schub_m_pro_s2:f64,max_steigrate_m_pro_s:f64,lufttempo_m_pro_s:f64,luft_beschleunigung_m_pro_s2:f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawJetpackTerms{
    preis:f64,reserve_s:f64,regeneration_s_pro_s:f64,zuendverzoegerung_s:f64,
    schub_m_pro_s2:f64,max_steigrate_m_pro_s:f64,lufttempo_m_pro_s:f64,luft_beschleunigung_m_pro_s2:f64,
}
impl FrozenJetpackProfile{
    pub(crate) fn load(asset_root:&Path,movement:&MovementSettings)->Result<Self,String>{
        let path=asset_root.join("balancing.toml");
        let source=fs::read_to_string(&path).map_err(|e|format!("{}: {e}",path.display()))?;
        Self::from_toml(&source,movement).map_err(|e|format!("{}: {e}",path.display()))
    }
    pub(crate) fn from_toml(source:&str,movement:&MovementSettings)->Result<Self,String>{
        #[derive(Deserialize)]struct Config{jetpack:RawJetpackTerms}
        let cfg:Config=toml::from_str(source).map_err(|e|e.to_string())?;
        let r=cfg.jetpack;
        let selected=Self{preis:r.preis,reserve_s:r.reserve_s,regeneration_s_pro_s:r.regeneration_s_pro_s,
            zuendverzoegerung_s:r.zuendverzoegerung_s,schub_m_pro_s2:r.schub_m_pro_s2,max_steigrate_m_pro_s:r.max_steigrate_m_pro_s,
            lufttempo_m_pro_s:r.lufttempo_m_pro_s,luft_beschleunigung_m_pro_s2:r.luft_beschleunigung_m_pro_s2};
        selected.validate(movement).map_err(str::to_string)?;Ok(selected)
    }
    fn terms(self)->[f64;8]{[self.preis,self.reserve_s,self.regeneration_s_pro_s,self.zuendverzoegerung_s,
        self.schub_m_pro_s2,self.max_steigrate_m_pro_s,self.lufttempo_m_pro_s,self.luft_beschleunigung_m_pro_s2]}
    pub(crate) fn validate(self,movement:&MovementSettings)->Result<(),&'static str>{
        movement.validate()?;
        if self.terms().into_iter().any(|v|!v.is_finite()||v<=0.)
            ||self.schub_m_pro_s2<=movement.gravity_m_s2
            // The currently shared HD body sweep proves a curvature allowance
            // for |radial acceleration| <= g. The actual tracked pack satisfies
            // this; stronger future custom terms need a newly proved envelope.
            ||self.schub_m_pro_s2-movement.gravity_m_s2>movement.gravity_m_s2
            ||self.zuendverzoegerung_s>=2.*movement.jump_speed_m_s/movement.gravity_m_s2
            ||self.lufttempo_m_pro_s<movement.walk_speed_m_s
            ||!(self.regeneration_s_pro_s*movement.max_dt_s).is_finite()
            ||!(self.luft_beschleunigung_m_pro_s2*movement.max_dt_s).is_finite(){
            return Err("invalid configured Forest jetpack terms or existing sweep envelope");
        }Ok(())
    }
    /// Typed future Extended identity must bind THESE exact immutable bits;
    /// never derive entitlement or price from the current reserve.
    pub(crate) fn frozen_bits(self)->[u64;8]{self.terms().map(f64::to_bits)}
    pub(crate) fn frozen_bytes(self)->Vec<u8>{
        let mut bytes=b"ForestJetpackOriginalV1\0".to_vec();
        for term in self.frozen_bits(){bytes.extend(term.to_le_bytes());}bytes
    }
    pub(crate) fn price(self)->f64{self.preis}
    pub(crate) fn reserve_capacity_s(self)->f64{self.reserve_s}
    pub(super) fn air_speed(self)->f64{self.lufttempo_m_pro_s}
    pub(super) fn max_climb(self)->f64{self.max_steigrate_m_pro_s}
}

/// Durable subset only. Real ownership/payment and per-player identity are
/// separate typed ledger requirements. No serde/default that could silently
/// turn absent purchase or malformed old data into a full reserve.
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) struct JetpackReserveRecord{pub reserve_bits:u64,pub ignition_sequence:u64}
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct ConfirmedJetpackReserve{
    reserve_s:f64,ignition_sequence:u64,
    // Not saved/replayed across a session or lease loss.
    held_airborne_s:f64,thrust:f32,boost_speed_m_s:Option<f64>,
}
impl ConfirmedJetpackReserve{
    /// Only a physical-device record. The selected future actual owner must
    /// first prove original team purchase/actor entitlement and exact profile;
    /// this constructor itself cannot grant one or write a wallet. Fresh
    /// purchase may supply full reserve exactly once; rejoin uses that actor's
    /// actual persisted bits and never a fresh default. No native callers yet.
    pub(crate) fn from_confirmed_record(profile:&FrozenJetpackProfile,record:JetpackReserveRecord)->Result<Self,&'static str>{
        let reserve_s=f64::from_bits(record.reserve_bits);
        if !profile.reserve_s.is_finite()||profile.reserve_s<=0.||!reserve_s.is_finite()||reserve_s<0.
            ||reserve_s>profile.reserve_s||(reserve_s==0.&&record.reserve_bits!=0)||record.ignition_sequence==u64::MAX{
            return Err("invalid confirmed Forest jetpack reserve");
        }
        Ok(Self{reserve_s,ignition_sequence:record.ignition_sequence,held_airborne_s:0.,thrust:0.,boost_speed_m_s:None})
    }
    pub(crate) fn record(&self)->JetpackReserveRecord{JetpackReserveRecord{reserve_bits:self.reserve_s.to_bits(),ignition_sequence:self.ignition_sequence}}
    pub(crate) fn reserve_fraction(&self,profile:&FrozenJetpackProfile)->f64{(self.reserve_s/profile.reserve_s).clamp(0.,1.)}
    /// Actual last consumed substep only, not a held-wish or reconstructed
    /// ignition event. Later original sound/FX must use this selected read.
    pub(crate) fn thrust(&self)->f32{self.thrust}
    pub(crate) fn stop(&mut self){self.held_airborne_s=0.;self.thrust=0.;self.boost_speed_m_s=None;}
    fn validate(&self,profile:&FrozenJetpackProfile)->Result<(),&'static str>{
        let record=self.record();
        if !self.reserve_s.is_finite()||self.reserve_s<0.||self.reserve_s>profile.reserve_s
            ||(self.reserve_s==0.&&record.reserve_bits!=0)||self.ignition_sequence==u64::MAX
            ||!self.held_airborne_s.is_finite()||!(0.0..=profile.zuendverzoegerung_s).contains(&self.held_airborne_s)
            ||!self.thrust.is_finite()||!(0.0..=1.0).contains(&self.thrust)
            ||self.boost_speed_m_s.is_some_and(|s|!s.is_finite()||s<=0.){
            return Err("invalid actual Forest jetpack reserve state");
        }Ok(())
    }
}

/// The future actual session owner supplies this short-lived *trusted*
/// capability for its checked paid actor and accepted held input only. It
/// never lives in MovementInput or wire data. Do not construct it from
/// raw client requests, a filename, sandbox or an inferred jump press.
pub(crate) struct JetpackStep<'a>{
    profile:&'a FrozenJetpackProfile,reserve:&'a mut ConfirmedJetpackReserve,held:bool,
    // Raw epoch/profile/prior serial avoid imposing replica dependencies on
    // the historical standalone pure movement fixtures. Only the actual
    // selected paid Solo owner binds this local capability.
    owner_frame:Option<(u64,u64,u64)>,
}
#[derive(Clone,Copy)]
pub(super) struct JetpackSubstep{pub boost_m_s2:f64,pub horizontal_m_s:f64}
impl<'a> JetpackStep<'a>{
    pub(crate) fn from_confirmed_owner(profile:&'a FrozenJetpackProfile,reserve:&'a mut ConfirmedJetpackReserve,held:bool)->Self{
        Self{profile,reserve,held,owner_frame:None}
    }
    pub(crate) fn bind_authority(mut self,epoch:u64,profile:u64,prior_frame:u64)->Self{
        self.owner_frame=Some((epoch,profile,prior_frame));self
    }
    pub(crate) fn matches_authority(&self,epoch:u64,profile:u64,prior_frame:u64)->bool{
        epoch!=0&&profile!=0&&self.owner_frame==Some((epoch,profile,prior_frame))
    }
    /// A runtime slice borrows the same paid reserve, not a copied/refilled
    /// pack. A suppressed control lease cannot ignite even if the original
    /// caller had supplied a true hold before focus/menu was revoked.
    pub(crate) fn reborrow(&mut self,controls_enabled:bool)->JetpackStep<'_>{
        if !controls_enabled{self.suppress_input();}
        JetpackStep{profile:self.profile,reserve:&mut *self.reserve,held:self.held&&controls_enabled,owner_frame:self.owner_frame}
    }
    pub(crate) fn suppress_input(&mut self){self.held=false;self.reserve.stop();}
    pub(super) fn validate(&self,movement:&MovementSettings)->Result<(),&'static str>{self.profile.validate(movement)?;self.reserve.validate(self.profile)}
    pub(super) fn horizontal_bound(&self,base:f64)->f64{base.max(self.profile.air_speed()).max(self.reserve.boost_speed_m_s.unwrap_or(0.))}
    pub(super) fn vertical_bound(&self)->f64{self.profile.max_climb()}
    pub(super) fn stop(&mut self){self.reserve.stop();}
    /// One actual movement substep after current support/swim validation.
    /// The original refill/ignition/reserve/capped boost rule is retained.
    /// The Forest base has scalar speed, not the legacy global velocity;
    /// while boosting only, approach the original air speed by its actual
    /// configured air acceleration. The existing radial advance owns all
    /// horizontal/vertical position and obstacle checks.
    pub(super) fn substep(&mut self,grounded:bool,dry:bool,can_thrust:bool,vertical:f64,gravity:f64,base_speed:f64,h:f64)->Result<JetpackSubstep,&'static str>{
        if !vertical.is_finite()||!gravity.is_finite()||gravity<=0.||!base_speed.is_finite()||base_speed<=0.
            ||!h.is_finite()||h<=0.{return Err("invalid actual Forest jetpack movement substep");}
        let idle=JetpackSubstep{boost_m_s2:0.,horizontal_m_s:base_speed};
        let p=self.profile;let s=&mut *self.reserve;
        if !dry{s.stop();return Ok(idle);}
        if grounded{
            s.stop();s.reserve_s=(s.reserve_s+h*p.regeneration_s_pro_s).min(p.reserve_s);return Ok(idle);
        }
        if !can_thrust||!self.held||h<=0.{s.stop();return Ok(idle);}
        s.held_airborne_s=(s.held_airborne_s+h).min(p.zuendverzoegerung_s);
        let previously_firing=s.thrust>0.;s.thrust=0.;
        if s.held_airborne_s<p.zuendverzoegerung_s||s.reserve_s<=0.{s.boost_speed_m_s=None;return Ok(idle);}
        let burn_s=h.min(s.reserve_s);
        let available=p.schub_m_pro_s2*burn_s/h;
        let boost=available.min(((p.max_steigrate_m_pro_s-vertical)/h+gravity).max(0.));
        if !boost.is_finite(){return Err("invalid actual Forest jetpack substep");}
        if boost<=0.{s.boost_speed_m_s=None;return Ok(idle);}
        if !previously_firing{s.ignition_sequence=s.ignition_sequence.checked_add(1).ok_or("Forest jetpack ignition sequence exhausted")?;}
        s.reserve_s=(s.reserve_s-burn_s).max(0.);
        s.thrust=(boost/p.schub_m_pro_s2).clamp(0.,1.) as f32;
        let old=s.boost_speed_m_s.unwrap_or(base_speed);
        let next=old+(p.lufttempo_m_pro_s-old).clamp(-p.luft_beschleunigung_m_pro_s2*h,p.luft_beschleunigung_m_pro_s2*h);
        s.boost_speed_m_s=Some(next);
        Ok(JetpackSubstep{boost_m_s2:boost,horizontal_m_s:(old+next)*0.5})
    }
}
