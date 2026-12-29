//! Shared fixed lifetime visibility-range palette for the existing native
//! E256 presenters. Pinned Bevy 0.20.1 permanently retains each distinct
//! range value in RenderVisibilityRanges::range_to_index; per-frame camera
//! dependent margins therefore exhaust its 64-entry uniform fallback and
//! grow even the storage path. This palette admits only 32 exact values.
//! No custom render pipeline, new material, world state or clock.
use bevy::camera::visibility::VisibilityRange;

// Pinned mesh_functions::get_visibility_range_dither_level uses
// round((dither_distance - low) / (high-low) * 16). For any admitted
// origin d in 0..1024m, low=512−2048*k / width=32768 -> k±0.25.
// Therefore every original primitive rounds to the very same k,
// regardless of its pivot position or camera motion/rebase within bounds.
const WIDTH:f32=32768.;
const REFERENCE:f32=512.;
const MAX_DISTANCE:f32=1024.;
const OUT_START_LOW:f32=-33792.;
const OUT_START_HIGH:f32=-33791.;
const IN_END_LOW:f32=33792.;
const IN_END_HIGH:f32=33793.;

fn phase_pair(k:u8)->Option<(VisibilityRange,VisibilityRange)>{
    if k>15{return None;}
    // Powers of two and integers are exactly representable f32: no hidden
    // per-instance distance-dependent range construction or quantization key.
    let low=REFERENCE-2048.*f32::from(k);let high=low+WIDTH;
    Some((VisibilityRange{start_margin:OUT_START_LOW..OUT_START_HIGH,end_margin:low..high,use_aabb:false},
        VisibilityRange{start_margin:low..high,end_margin:IN_END_LOW..IN_END_HIGH,use_aabb:false}))
}
/// Actual caller checks its current mesh origin (not AABB or logical anchor)
/// against the actual one active camera. Progress can advance continuously,
/// but the existing stock 4x4 Bayer mask has exactly sixteen discrete levels.
/// At elapsed >= duration the owner restores the canonical new full draw.
pub(crate) fn pair(distance:f32,eased:f32)->Option<(VisibilityRange,VisibilityRange)>{
    if !distance.is_finite()||!(0. ..=MAX_DISTANCE).contains(&distance)
        ||!eased.is_finite()||!(0. ..=1.).contains(&eased){return None;}
    phase_pair(((16.*eased).floor() as u8).min(15))
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::collections::HashSet;
    // Source-only regression matching the pinned stock shader and camera
    // CPU visibility check. Native E250 confirms the real render extraction.
    fn stock_level(r:&VisibilityRange,d:f32)->i32{
        let (offset,bounds)=if d>=r.end_margin.start{(0,&r.end_margin)}else{(-16,&r.start_margin)};
        offset+(((d-bounds.start)/(bounds.end-bounds.start)*16.).round() as i32).clamp(0,16)
    }
    #[test]
    fn exact_finite_lifetime_levels_and_cpu_visibility(){
        let mut unique=HashSet::new();
        for k in 0..16u8{
            let (out,inc)=phase_pair(k).unwrap();
            assert!(out.start_margin.end<=out.end_margin.start&&inc.start_margin.end<=inc.end_margin.start);
            assert!(out.end_margin==inc.start_margin);
            unique.insert(out.clone());unique.insert(inc.clone());
            for d in [0.,0.001,16.,42.,140.,330.,511.99,512.,512.01,1024.]{
                let (a,b)=pair(d,(f32::from(k)+0.25)/16.).unwrap();
                assert!(a==out&&b==inc);
                assert_eq!(stock_level(&a,d),i32::from(k));
                assert_eq!(stock_level(&b,d),i32::from(k)-16);
                assert!(a.is_visible_at_all(d));
                assert_eq!(b.is_visible_at_all(d),k!=0||d>=REFERENCE);
            }
        }
        assert_eq!(unique.len(),32);
        assert!(pair(1024.01,0.5).is_none());
        assert!(pair(f32::NAN,0.5).is_none());
    }
}
