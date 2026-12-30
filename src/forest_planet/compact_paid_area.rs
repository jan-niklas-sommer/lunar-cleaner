//! One compensated paid-area frontier for the explicit compact authority.
//! Arithmetic is shared source for future wallet attachment and replica
//! application. It has no heat, currency, command or receipt authority.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompactPaidArea {
    value: f64,
    correction: f64,
}
impl CompactPaidArea {
    pub fn zero() -> Self {
        Self { value:0., correction:0. }
    }
    /// Detached persisted frontier only. The actual compact physical mask
    /// and selected outer wallet/replica metadata must separately agree.
    pub fn from_parts(value:f64, correction:f64)->Result<Self,&'static str>{
        if !value.is_finite()||value<0.||!correction.is_finite()
            ||value==0.&&(value.to_bits()!=0||correction!=0.)
            ||correction.abs()>value.abs()*f64::EPSILON*4.
        {
            return Err("invalid compensated paid-area frontier");
        }
        Ok(Self{value,correction:if correction==0.{0.}else{correction}})
    }
    pub fn value(self)->f64{self.value}
    pub fn correction(self)->f64{self.correction}
    /// Exact canonical primitive bridge shared by standalone economy and
    /// replica modules; neither accepts a rounded amount or opaque float cast.
    pub fn bits(self)->(u64,u64){(self.value.to_bits(),self.correction.to_bits())}
    pub fn from_bits(bits:(u64,u64))->Result<Self,&'static str>{
        let state=Self::from_parts(f64::from_bits(bits.0),f64::from_bits(bits.1))?;
        if state.bits()!=bits{return Err("noncanonical compact paid-area bits");}
        Ok(state)
    }
    pub fn same_bits(self,next:Self)->bool{self.bits()==next.bits()}
    /// Only actual accepted positive receipt area may advance. A true
    /// zero-area command must not absorb a stored correction or pay anything.
    pub fn after_receipt(self,area:f64)->Result<Self,&'static str>{
        if !area.is_finite()||area<0.{return Err("invalid compact area receipt");}
        if area==0.{return Ok(self);}
        let y=area-self.correction;
        let next=self.value+y;
        let correction=(next-self.value)-y;
        if next<self.value{
            // A tiny positive receipt may first repay a previously upward
            // rounded correction, especially after checked restore. Never
            // decrease the displayed paid value or discard that receipt;
            // retain the value and reduce only the positive correction.
            // This preserves the represented exact sum (value-correction).
            if y>=0.||self.correction<=area{return Err("compact paid-area frontier regressed");}
            return Self::from_parts(self.value,self.correction-area);
        }
        Self::from_parts(next,correction)
    }
    /// Same existing narrow physical paid-area reconciliation, not a new
    /// percentage-based allowance. The caller must measure actual frost.
    pub fn matches_physical(self,measured:f64)->bool{
        measured.is_finite()&&measured>=0.
            &&(self.value-measured).abs()<=(self.value.abs().max(measured.abs())*2e-12).clamp(1e-10,1e-4)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn tiny_positive_receipt_repays_upward_rounding_without_rollback(){
        // A persisted frontier may use a bounded upward correction. This
        // synthetic small receipt must never round the paid value backwards.
        let a=CompactPaidArea::from_parts(1.,f64::EPSILON*2.).unwrap();
        let b=a.after_receipt(f64::EPSILON/16.).unwrap();
        assert_eq!(a.value().to_bits(),b.value().to_bits());
        assert!(b.correction()>0.&&b.correction()<a.correction());
        assert!(CompactPaidArea::from_bits(b.bits()).unwrap().same_bits(b));
        assert!(CompactPaidArea::from_bits((1f64.to_bits(),(-0f64).to_bits())).is_err());
        assert!(CompactPaidArea::from_parts(1e-20,1e-16).is_err());
        let tiny=CompactPaidArea::from_parts(1e-20,0.).unwrap();
        assert!(tiny.after_receipt(1e-35).unwrap().value()>=tiny.value());
    }
    #[test]
    fn large_planet_frontier_preserves_centimetre_receipts_and_zero_is_noop(){
        let start=480_000_000.0;
        let mut p=CompactPaidArea::from_parts(start,0.).unwrap();
        for _ in 0..1000 {
            p=p.after_receipt(0.01).unwrap();
            assert!(p.same_bits(p.after_receipt(0.).unwrap()));
        }
        assert!(p.matches_physical(start+10.));
        assert!(p.same_bits(CompactPaidArea::from_bits(p.bits()).unwrap()));
        assert!(!p.matches_physical(start+10.01));
    }
    #[test]
    fn exact_zero_and_persisted_correction_without_legacy_rounding_change(){
        let a=CompactPaidArea::from_parts(50_000_000.,0.).unwrap();
        let b=a.after_receipt(0.00000001).unwrap();
        assert_ne!(b.correction(),0.);
        assert!(b.same_bits(b.after_receipt(0.).unwrap()));
        let loaded=CompactPaidArea::from_parts(b.value(),b.correction()).unwrap();
        let mut a=b;let mut c=loaded;
        let mut legacy=b.value();
        for _ in 0..1000{
            a=a.after_receipt(0.00000001).unwrap();
            c=c.after_receipt(0.00000001).unwrap();legacy+=0.00000001;
        }
        assert!(a.same_bits(c));
        assert_ne!(a.value().to_bits(),legacy.to_bits());
        assert!((a.value()-(b.value()+0.00001)).abs()<1e-8);
        assert!(CompactPaidArea::from_parts(1.,1.).is_err());
        assert!(CompactPaidArea::from_parts(-0.,0.).is_err());
        assert!(a.after_receipt(f64::NAN).is_err());
    }
}
