//! E292 bounded two-local-view presentation of ONE actual world. This is
//! intentionally the existing near-only HD authority scope. It grants no
//! second movement, heat, collision, economy, camera or world owner. A far
//! peer remains at their accepted body, without fictitious teleport/readiness.
use crate::{
    global_decor_bridge::GlobalDecorBridge,
    global_decor_stream::SPLIT_NEAR_OBSERVER_M,
    global_streaming_render::GlobalStreamRender,
    preview_streaming_mesh::LocalFrame,
};
use bevy::{math::DVec3,prelude::World};

fn unit(q:DVec3)->Option<DVec3>{
    let scale=q.abs().max_element();
    if !q.is_finite()||!scale.is_finite()||scale<=0.{return None;}
    (q/scale).try_normalize().filter(|v|v.is_finite())
}
fn arc(a:DVec3,b:DVec3,radius:f64)->f64{a.cross(b).length().atan2(a.dot(b))*radius}
fn admitted_pair(primary:DVec3,peer:Option<DVec3>,radius:f64)->Result<(DVec3,Option<DVec3>),&'static str>{
    let a=unit(primary).ok_or("invalid primary split observer")?;
    if !radius.is_finite()||radius<=0.{return Err("invalid split planet radius");}
    let b=peer.and_then(unit).filter(|b|arc(a,*b,radius)<=SPLIT_NEAR_OBSERVER_M);
    Ok((a,b))
}
/// Call once from the native canonical actual accepted bodies, before the
/// existing stage/publish. Returning false with a supplied second body means
/// it was outside this still-certified envelope (or invalid). Preserve P1;
/// independently withhold P2 input. No camera guess is authority.
/// Even identical physical directions retain two logical observer slots,
/// while terrain and decor naturally deduplicate stable world IDs.
pub(crate) fn set_pair(stream:&mut GlobalStreamRender,primary:DVec3,peer:Option<DVec3>)
    ->Result<bool,&'static str>{
    let (a,b)=admitted_pair(primary,peer,stream.terrain().radius_m())?;
    if let Some(b)=b.filter(|_|stream.state().settings().max_observers>=2){
        stream.set_observers(&[a,b])?;
        Ok(true)
    }else{
        stream.set_observers(&[a])?;
        Ok(false)
    }
}
fn same_direction(a:DVec3,b:DVec3)->bool{
    unit(a).zip(unit(b)).is_some_and(|(a,b)|a.distance_squared(b)<=1e-20)
}
/// Actual selected and published terrain for both exact current directions,
/// acknowledged shared road/habitat chart and visible complete decor prefix
/// around P2 (bounded actual existing primary chart, or published near union).
/// `reach_m` is the actual equipped original tool reach. Expand it by the
/// same 16m source/authoring margin and 24m minimum as native primary decor.
/// Never substitute this visual readiness for real authoritative
/// movement/tree/heat contact, gameplay reach, source leases or frost masks.
pub(crate) fn peer_ready(world:&World,primary:DVec3,peer:DVec3,frame:LocalFrame,reach_m:f64)->bool{
    if !reach_m.is_finite()||reach_m<0.{return false;}
    let source_radius=24_f64.max(reach_m+16.);
    let Some(stream)=world.get_resource::<GlobalStreamRender>()else{return false;};
    let Ok((a,Some(b)))=admitted_pair(primary,Some(peer),stream.terrain().radius_m())else{return false;};
    let Some([selected_a,selected_b])=stream.published_observers()else{return false;};
    if stream.frame()!=frame||!same_direction(a,*selected_a)||!same_direction(b,*selected_b)
        ||!stream.visible_earth_at(world,a)||!stream.visible_earth_at(world,b){return false;}
    let Some(bridge)=world.get_resource::<GlobalDecorBridge>()else{return false;};
    let status=bridge.status();
    status.error.is_none()&&status.terrain_ready
        &&status.view.is_some_and(|view|view.frame==frame&&view.stream_tick==stream.stats().ticks&&same_direction(view.observer,a))
        &&bridge.applied_presentation().is_some()&&bridge.applied_presentation()==bridge.decor().presentation_key()
        &&bridge.decor().ready_within_split(world,a,b,source_radius)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_current_near_envelope_and_invalid_peer_preserve_primary(){
        for r in [1000.,2000.,6250.]{
            let a=DVec3::Y;
            let around=|m:f64|DVec3::new((m/r).sin(),(m/r).cos(),0.);
            let (primary,near)=admitted_pair(a,Some(around(9.9)),r).unwrap();
            assert_eq!(primary,a);assert!(near.is_some());
            assert_eq!(admitted_pair(a,Some(around(10.1)),r).unwrap(),(a,None));
            assert_eq!(admitted_pair(a,Some(-a),r).unwrap(),(a,None));
            assert_eq!(admitted_pair(a,Some(DVec3::ZERO),r).unwrap(),(a,None));
            assert_eq!(admitted_pair(a,Some(a),r).unwrap(),(a,Some(a)));
            assert!(admitted_pair(DVec3::ZERO,Some(a),r).is_err());
        }
    }
}
