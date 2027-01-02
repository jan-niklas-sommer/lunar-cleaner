//! Shared fixed lifetime visibility-range palette for the existing native
//! E256 presenters. Pinned Bevy 0.20.1 permanently retains each distinct
//! range value in RenderVisibilityRanges::range_to_index; per-frame camera
//! dependent margins therefore exhaust its 64-entry uniform fallback and
//! grow even the storage path. This palette admits only 32 exact values.
//! No custom render pipeline, new material, world state or clock.
use bevy::{camera::visibility::VisibilityRange,prelude::{Entity,World}};
#[path="forest_session_fade_clock.rs"]
pub(crate) mod clock;

/// Only live, entity-specific leases may coexist. Sharing a numeric palette
/// entry does not grant ownership. Callers must never excuse their own
/// missing/changed marker or an unaccounted primitive of their active pair.
pub(crate) fn other_known_range(world:&World,e:Entity,r:&VisibilityRange)->bool{
    world.get::<VisibilityRange>(e)==Some(r)
        &&(crate::global_decor_render::ice_material::owns_ice_range(world,e,r)
        ||crate::native_robots::owns_robot_range(world,e,r)
        ||super::decor_fade::owns_range(world,e,r)
        ||super::terrain_fade::owns_range(world,e,r)
        ||crate::fleet::owns_fleet_range(world,e,r)
        ||super::structure_fade::owns_range(world,e,r))
}

// Pinned mesh_functions::get_visibility_range_dither_level uses
// round((dither_distance - low) / (high-low) * 16). For any admitted
// origin d in 0..16384m, low=8192−32768*k / width=524288 -> k±0.25.
// Therefore every original primitive rounds to the very same k,
// regardless of its pivot position or camera motion/rebase within bounds.
// All three curated worlds fit even when origins lie on opposite sides of
// the largest sphere. Fail closed for non-finite/out-of-domain transforms.
const MAX_DISTANCE:f32=16384.;
const REFERENCE:f32=MAX_DISTANCE/2.;
const WIDTH:f32=MAX_DISTANCE*32.;
const PHASE_STEP:f32=WIDTH/16.;
const OUT_START_LOW:f32=-(WIDTH+MAX_DISTANCE);
const OUT_START_HIGH:f32=OUT_START_LOW+1.;
const IN_END_LOW:f32=WIDTH+MAX_DISTANCE;
const IN_END_HIGH:f32=IN_END_LOW+1.;

fn phase_pair(k:u8)->Option<(VisibilityRange,VisibilityRange)>{
    if k>15{return None;}
    // Powers of two and integers are exactly representable f32: no hidden
    // per-instance distance-dependent range construction or quantization key.
    let low=REFERENCE-PHASE_STEP*f32::from(k);let high=low+WIDTH;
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
    // Equivalent to pinned bevy_pbr pbr_functions.wesl; this checks every
    // pixel position, not just that outgoing and incoming counts add to 16.
    fn covered(d:i32,x:usize,y:usize)->bool{
        const ROW:[u32;4]=[0x0a020800,0x060e040c,0x09010b03,0x050d070f];
        let t=((ROW[y%4]>>(8*(x%4)))&255) as i32;
        d==0 || (d.abs()<16 && if d>0 {d+t<16} else {1+d+t>0})
    }
    #[test]
    fn coverage_complements_even_when_origins_differ(){
        for k in 0..16{
            let (out,inc)=phase_pair(k).unwrap();
            // The two models can have different GLB mesh origins. No frag
            // may draw twice or be lost inside their overlapping silhouette.
            for (a,b) in [(0.,MAX_DISTANCE),(MAX_DISTANCE,0.),(65.,631.),(12500.,12512.)]{
                let (oa,ib)=(stock_level(&out,a),stock_level(&inc,b));
                let mut count=0;
                for y in 0..4{for x in 0..4{
                    let o=covered(oa,x,y);let i=covered(ib,x,y);
                    assert_ne!(o,i,"phase {k} at {x},{y}");
                    count+=u8::from(i);
                }}
                assert_eq!(count,k);
            }
        }
    }
    #[test]
    fn unrelated_entity_with_an_identical_range_is_not_a_lease(){
        let mut world=World::new();
        let range=phase_pair(5).unwrap().0;
        let entity=world.spawn(range.clone()).id();
        assert!(!other_known_range(&world,entity,&range));
    }
    #[test]
    fn exact_finite_lifetime_levels_and_cpu_visibility(){
        let mut unique=HashSet::new();
        for k in 0..16u8{
            let (out,inc)=phase_pair(k).unwrap();
            assert!(out.start_margin.end<=out.end_margin.start&&inc.start_margin.end<=inc.end_margin.start);
            assert!(out.end_margin==inc.start_margin);
            unique.insert(out.clone());unique.insert(inc.clone());
            for d in [0.,0.001,16.,42.,140.,330.,512.,1024.,2048.,8191.9,8192.,8192.1,12500.,MAX_DISTANCE]{
                let (a,b)=pair(d,(f32::from(k)+0.25)/16.).unwrap();
                assert!(a==out&&b==inc);
                assert_eq!(stock_level(&a,d),i32::from(k));
                assert_eq!(stock_level(&b,d),i32::from(k)-16);
                assert!(a.is_visible_at_all(d));
                assert_eq!(b.is_visible_at_all(d),k!=0||d>=REFERENCE);
            }
        }
        assert_eq!(unique.len(),32);
        assert!(pair(MAX_DISTANCE+1.,0.5).is_none());
        assert!(pair(f32::NAN,0.5).is_none());
    }
}
