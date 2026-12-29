//! E268 explicitly selected Forest gas-to-electric prototype terms and
//! representable actual transfer planning. No asset/scene, purchase, owner,
//! tick, save format, second wallet, area conversion or activation here.
use serde::Deserialize;
use std::{fs,io::Read,path::Path};

const TERM_FILE:&str="forest-gas-generator.toml";
const MAX_TERMS_BYTES:u64=4096;
const RECIPE:u16=1;
// Same existing Forest canonical owner tick limit (actual supply integration
// must forward its confirmed simulated dt, never wall-clock catch-up).
const MAX_TICK_S:f64=1.;
const MAX_ROUNDING_RETRIES:usize=8;

#[derive(Clone,Copy,Debug,PartialEq,Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FrozenGasGeneratorTerms{
    recipe_version:u16,purchase_euros:f64,max_output_kw:f64,max_gas_l_per_s:f64,litres_per_kwh:f64,
}
impl FrozenGasGeneratorTerms{
    pub(crate) fn load(asset_root:&Path)->Result<Self,String>{
        let root=asset_root.canonicalize().map_err(|e|format!("actual generator asset root: {e}"))?;
        let path=root.join(TERM_FILE).canonicalize().map_err(|e|format!("selected generator terms: {e}"))?;
        if !path.starts_with(&root)||!path.is_file(){return Err("selected generator terms outside actual root".into());}
        let file=fs::File::open(path).map_err(|e|e.to_string())?;
        if file.metadata().map_err(|e|e.to_string())?.len()>MAX_TERMS_BYTES{return Err("selected generator terms too large".into());}
        let mut source=String::new();file.take(MAX_TERMS_BYTES+1).read_to_string(&mut source).map_err(|e|e.to_string())?;
        if source.len()as u64>MAX_TERMS_BYTES{return Err("selected generator terms changed or too large".into());}
        Self::from_toml(&source)
    }
    pub(crate) fn from_toml(source:&str)->Result<Self,String>{
        #[derive(Deserialize)]#[serde(deny_unknown_fields)]struct Root{gas_generator:FrozenGasGeneratorTerms}
        let terms=toml::from_str::<Root>(source).map_err(|e|format!("selected generator terms: {e}"))?.gas_generator;
        terms.validate()?;Ok(terms)
    }
    fn validate(self)->Result<(),String>{
        if self.recipe_version!=RECIPE||![self.purchase_euros,self.max_output_kw,self.max_gas_l_per_s,self.litres_per_kwh].iter().all(|v|v.is_finite()&&*v>0.)
            ||self.purchase_euros>1e9||self.max_output_kw>100_000.||self.max_gas_l_per_s>1000.||self.litres_per_kwh>1_000_000.{
            return Err("invalid frozen generator resource/price terms".into());
        }
        let expected=self.max_output_kw*self.litres_per_kwh/3600.;
        if !expected.is_finite()||(expected-self.max_gas_l_per_s).abs()>16.*f64::EPSILON*expected.max(self.max_gas_l_per_s){
            return Err("generator output and input caps disagree with the frozen litres/kWh ratio".into());
        }Ok(())
    }
    pub(crate) fn purchase_euros(self)->f64{self.purchase_euros}
    pub(crate) fn output_kw(self)->f64{self.max_output_kw}
    pub(crate) fn gas_l_per_s(self)->f64{self.max_gas_l_per_s}
    pub(crate) fn litres_per_kwh(self)->f64{self.litres_per_kwh}
    /// Existing accepted actual pipe metre price, not a second generator
    /// price or distance rule. The real source/geometry owner must validate
    /// the actual pipe length, endpoint, physical path and paid order.
    pub(crate) fn quote(self,gas_tie_in_m:f64,pipe_euros_per_m:f64)->Result<f64,String>{
        self.validate()?;
        if !gas_tie_in_m.is_finite()||gas_tie_in_m<1.||!pipe_euros_per_m.is_finite()||pipe_euros_per_m<=0.{return Err("invalid actual generator gas tie-in price".into());}
        let price=self.purchase_euros+gas_tie_in_m*pipe_euros_per_m;
        if !price.is_finite()||price<self.purchase_euros{return Err("generator quote overflow".into());}Ok(price)
    }
    /// Explicit new immutable capability only. Older profile serializers
    /// must keep their exact absent bytes; no implicit selection by filename.
    pub(crate) fn frozen_identity_bytes(self)->Result<Vec<u8>,String>{
        self.validate()?;
        postcard::to_stdvec(&("forest-stationary-gas-electric-v1",self.recipe_version,
            self.purchase_euros.to_bits(),self.max_output_kw.to_bits(),self.max_gas_l_per_s.to_bits(),self.litres_per_kwh.to_bits()))
            .map_err(|e|e.to_string())
    }
    /// Actual selected root's already-used and capped litres in THIS owner
    /// frame, and the actual target storage's before/capacity in kWh. At most
    /// one non-Clone transfer per caller's accepted generator operation;
    /// cannot grant the same proposal against changed source or storage.
    /// Real shared fairness, topology and proof recording remain the owner.
    pub(crate) fn plan(self,dt_s:f64,root_used_l:f64,root_cap_l:f64,stored_kwh:f64,capacity_kwh:f64)->Result<Option<GeneratorTransfer>,String>{
        self.validate()?;
        if !dt_s.is_finite()||!(0.0..=MAX_TICK_S).contains(&dt_s)
            ||![root_used_l,root_cap_l,stored_kwh,capacity_kwh].iter().all(|v|v.is_finite()&&*v>=0.)
            ||root_used_l>root_cap_l||stored_kwh>capacity_kwh||capacity_kwh<=0.{return Err("invalid actual generator frame/stock budgets".into());}
        if dt_s==0.||root_used_l==root_cap_l||stored_kwh==capacity_kwh{return Ok(None);}
        let gas_limit=(self.max_gas_l_per_s*dt_s).min(root_cap_l-root_used_l);
        let Some(gas_max_after)=floor_add(root_used_l,gas_limit,root_cap_l)else{return Ok(None);};
        let gas_max=gas_max_after-root_used_l;
        let output_cap=self.max_output_kw*dt_s/3600.;
        let offer=output_cap.min(gas_max/self.litres_per_kwh).min(capacity_kwh-stored_kwh);
        let Some(mut stock_after)=floor_add(stored_kwh,offer,capacity_kwh)else{return Ok(None);};
        // Float addition can round the actual stored kWh upward or the gas
        // debit downward. Use representable actual deltas, not nominal
        // offers. Round gas up by at most one source step when needed for
        // conservation, never over the real generator/root cap. If an edge
        // cannot be represented, reduce the energy (bounded) or do nothing.
        for _ in 0..MAX_ROUNDING_RETRIES{
            let energy=stock_after-stored_kwh;
            if energy<=0.||energy>offer||energy>output_cap{return Ok(None);}
            let required=energy*self.litres_per_kwh;
            if required.is_finite()&&required>0.{
                let mut gas_after=root_used_l+required;
                if gas_after-root_used_l<required||energy>(gas_after-root_used_l)/self.litres_per_kwh{
                    gas_after=next_up(gas_after).unwrap_or(f64::INFINITY);
                }
                let gas=gas_after-root_used_l;
                let rounding=4.*f64::EPSILON*gas_after.abs().max(required);
                if gas_after.is_finite()&&gas_after<=gas_max_after&&gas_after<=root_cap_l
                    &&gas>0.&&gas<=gas_limit&&gas>=required&&energy<=gas/self.litres_per_kwh
                    &&gas-required<=rounding{
                    return Ok(Some(GeneratorTransfer{root_before_l:root_used_l,root_after_l:gas_after,storage_before_kwh:stored_kwh,storage_after_kwh:stock_after}));
                }
            }
            stock_after=next_down(stock_after).unwrap_or(stored_kwh);
        }Ok(None)
    }
}
fn next_down(v:f64)->Option<f64>{(v.is_finite()&&v>0.).then(||f64::from_bits(v.to_bits()-1))}
fn next_up(v:f64)->Option<f64>{(v.is_finite()&&v>=0.).then(||f64::from_bits(v.to_bits()+1)).filter(|n|n.is_finite())}
/// Largest representable actual accepted positive addition at or below both
/// limits, not a nominal transfer whose subtraction could exceed the cap.
fn floor_add(before:f64,limit:f64,ceiling:f64)->Option<f64>{
    if !limit.is_finite()||limit<=0.{return None;}
    let mut after=(before+limit).min(ceiling);
    if after-before>limit{after=next_down(after)?;}
    (after.is_finite()&&after>before&&after<=ceiling&&after-before<=limit).then_some(after)
}
/// Private real before/after candidate. Consuming it requires the exact
/// unchanged authoritative values, preventing stale grant reuse (the actual
/// owner also binds world/scene/BuildingId/frame and closes one ledger).
pub(crate) struct GeneratorTransfer{root_before_l:f64,root_after_l:f64,storage_before_kwh:f64,storage_after_kwh:f64}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct GeneratorTransferRead{
    pub root_before_l:f64,pub root_after_l:f64,pub storage_before_kwh:f64,pub storage_after_kwh:f64,
}
impl GeneratorTransferRead{
    pub(crate) fn consumed_l(self)->f64{self.root_after_l-self.root_before_l}
    pub(crate) fn installed_kwh(self)->f64{self.storage_after_kwh-self.storage_before_kwh}
}
impl GeneratorTransfer{
    pub(crate) fn consume(self,actual_root_used_l:f64,actual_storage_kwh:f64)->Result<GeneratorTransferRead,String>{
        if actual_root_used_l.to_bits()!=self.root_before_l.to_bits()||actual_storage_kwh.to_bits()!=self.storage_before_kwh.to_bits(){return Err("stale actual generator source or storage".into());}
        Ok(GeneratorTransferRead{root_before_l:self.root_before_l,root_after_l:self.root_after_l,
            storage_before_kwh:self.storage_before_kwh,storage_after_kwh:self.storage_after_kwh})
    }
}

#[cfg(test)]
mod source_regressions{
    use super::*;
    fn terms()->FrozenGasGeneratorTerms{FrozenGasGeneratorTerms::from_toml(include_str!("../../assets/forest-gas-generator.toml")).unwrap()}
    #[test]
    fn no_uninstalled_gas_and_no_energy_without_real_source(){
        let t=terms();assert_eq!(t.quote(10.,2.).unwrap(),7520.);
        assert!(t.plan(0.,0.,2.,0.,300.).unwrap().is_none());
        assert!(t.plan(1.,0.,2.,300.,300.).unwrap().is_none());
        assert!(t.plan(1.,2.,2.,0.,300.).unwrap().is_none());
        for (used,stock) in [(0.,0.),(1.6,100.),(1.999999999,299.99999999)]{
            if let Some(p)=t.plan(1.,used,2.,stock,300.).unwrap(){let r=p.consume(used,stock).unwrap();
                assert!(r.consumed_l()>0.&&r.consumed_l()<=t.gas_l_per_s()&&r.root_after_l<=2.);
                assert!(r.installed_kwh()>0.&&r.installed_kwh()<=t.output_kw()/3600.&&r.installed_kwh()<=r.consumed_l()/t.litres_per_kwh()&&r.storage_after_kwh<=300.);
            }else if used<1.7{panic!("ordinary transfer not representable");}
        }
        let p=t.plan(1.,0.,2.,0.,300.).unwrap().unwrap();assert!(p.consume(0.1,0.).is_err());
    }
    #[test]
    fn rejects_inconsistent_terms(){
        let s=include_str!("../../assets/forest-gas-generator.toml").replace("18.0","17.0");
        assert!(FrozenGasGeneratorTerms::from_toml(&s).is_err());
    }
}
