//! E269 heat-only effective terms for the actual ForestEconomy pulse owner.
//! No catalog/price/reach/cadence/hash mutation; no wallet, new timer, target
//! selection or receipt. The actual owner feeds its validated paid research
//! ranks and uses the resulting consumed pulse exactly once.
use super::HeatPulse;
use std::f64::consts::PI;

#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct ResearchHeatFactors {ordinary:f64,plasma:f64}
impl Default for ResearchHeatFactors {fn default()->Self{Self{ordinary:1.0,plasma:1.0}}}
impl ResearchHeatFactors {
    pub(crate) fn new(ordinary:f64,plasma:f64)->Result<Self,String>{
        if [ordinary,plasma].iter().any(|v|!v.is_finite()||*v<1.0){return Err("invalid research heat factor".into());}
        Ok(Self{ordinary,plasma})
    }
    pub(crate) fn ordinary(self)->f64{self.ordinary}
    pub(crate) fn plasma(self)->f64{self.plasma}
    fn factor(self,tool_id:&str)->f64{
        match tool_id {"plasmapistole"|"plasmagewehr"|"plasmawerfer"=>self.plasma,_=>self.ordinary}
    }
    /// Rank zero returns the original actual consumed pulse bit-identical.
    /// Larger budget may increase the equivalent disc radius but NEVER
    /// increases reach; a wider actual tool retains its original footprint.
    /// The caller validates representability before installing these terms.
    pub(super) fn effective(self,tool_id:&str,base:HeatPulse)->Option<HeatPulse>{
        let factor=self.factor(tool_id);
        if factor==1.0{return Some(base);}
        if !base.budget_m2.is_finite()||base.budget_m2<=0.0||!base.radius_m.is_finite()||base.radius_m<=0.0
            ||!base.reach_m.is_finite()||base.reach_m<=0.0{return None;}
        let budget_m2=base.budget_m2*factor;
        let equivalent=(budget_m2/PI).sqrt() as f32;
        if !budget_m2.is_finite()||!equivalent.is_finite()||equivalent<=0.0{return None;}
        Some(HeatPulse{budget_m2,reach_m:base.reach_m,radius_m:base.radius_m.max(equivalent)})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn zero_rank_is_exact_and_plasma_never_double_multiplied(){
        let base=HeatPulse{budget_m2:3.0,reach_m:2.5,radius_m:1.0};
        let zero=ResearchHeatFactors::default().effective("atem",base).unwrap();
        assert_eq!(zero.budget_m2.to_bits(),base.budget_m2.to_bits());
        assert_eq!(zero.reach_m.to_bits(),base.reach_m.to_bits());
        assert_eq!(zero.radius_m.to_bits(),base.radius_m.to_bits());
        let upgraded=ResearchHeatFactors::new(1.5,2.0).unwrap();
        assert_eq!(upgraded.effective("lavawerfer",base).unwrap().budget_m2,4.5);
        assert_eq!(upgraded.effective("plasmapistole",base).unwrap().budget_m2,6.0);
        assert_eq!(upgraded.effective("plasmagewehr",base).unwrap().reach_m.to_bits(),base.reach_m.to_bits());
        assert_eq!(upgraded.effective("plasmawerfer",base).unwrap().budget_m2,6.0);
    }
}
