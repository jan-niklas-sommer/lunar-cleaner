//! Native glue for lakes: hands the accepted own and partner poses of either
//! entry to the shared swim presentation. The partner's figure is drawn here
//! on land as well, always from the confirmed session pose.
use super::*;
use global_player_avatar::{GUEST_BODY_ASSET, GlobalPlayerAvatar, HOST_BODY_ASSET};
use global_swim_view::{Body, EgoView, Figure, Ripples, floats};

/// Hides the coarser cadence of confirmed network poses.
const PARTNER_SMOOTH_S:f32=0.07;
/// Both start on the same spot: never look out of the partner's hood.
const INSIDE_PARTNER_M:f64=0.75;
const HINT:&str="Der Schwimmring trägt dich. Werkzeuge ruhen im Wasser. Umschalt paddelt schneller.";

#[derive(Resource,Default)]
pub(super) struct SwimScene {
    own:Figure,
    ego:EgoView,
    partner:Figure,
    partner_avatar:Option<(SessionRole,GlobalPlayerAvatar)>,
    ripples:Ripples,
    hinted:bool,
    outside:bool,
}
/// Proof route only: watch the own body from outside.
pub(super) fn set_outside(world:&mut World,on:bool) {world.resource_mut::<SwimScene>().outside=on;}
struct Party { own:Option<(Body,f64)>,partner:Option<Body>,role:SessionRole,first_person:bool }

fn from_wire(pose:&transport::BodyPose)->Body {
    Body {foot:DVec3::from_array(pose.foot_body),heading:DVec3::from_array(pose.heading),
        grounded:pose.grounded,crouched:pose.crouched}
}
/// True while the confirmed local body paddles; its hands hold no tool then.
pub(super) fn occupied_hands(world:&World,pose:&transport::BodyPose)->bool {
    floats(&world.resource::<WorldView>().terrain,&swim_profile(),&from_wire(pose))
}
fn party(world:&World)->Option<Party> {
    if let Some(play)=world.get_resource::<GlobePlay>() {
        let (third,vehicle)=world.get_resource::<CompletePreview>().map_or((false,false),|p|(p.third_person,p.fleet_owns_input));
        let m=play.runtime.movement();
        let body=Body {foot:m.foot_body(),heading:m.heading(),grounded:m.grounded(),crouched:m.crouched()};
        return Some(Party {own:(!vehicle).then_some((body,m.pitch())),partner:None,role:SessionRole::Solo,first_person:!third});
    }
    let play=world.get_resource::<NativeSessionPlay>()?;
    let hud=play.controls.hud(&play.bridge).ok()?;
    let seated=world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated());
    let own=hud.confirmed_local_pose.as_ref().filter(|_|!seated).map(|p| {
        let camera=global_coop_adapter::body_pose_camera(p);
        (from_wire(p),camera.forward.dot(camera.up).clamp(-1.,1.).asin())
    });
    Some(Party {own,partner:hud.confirmed_remote_pose.as_ref().map(from_wire),role:hud.role,first_person:true})
}
pub(super) fn present(world:&mut World) {
    let Some(party)=party(world) else {return};
    let profile=swim_profile();
    let (frame,dt)=(world.resource::<Pilot>().frame,world.resource::<Time>().delta_secs());
    let terrain=Arc::clone(&world.resource::<WorldView>().terrain);
    world.resource_scope(|world,mut scene:Mut<SwimScene>| {
        let scene=&mut *scene;
        let mut own_root=None;
        let first_person=party.first_person&&!scene.outside;
        if first_person&&!world.contains_resource::<CompletePreview>()&&world.contains_resource::<GlobalPlayerAvatar>() {
            world.resource_scope(|world,mut avatar:Mut<GlobalPlayerAvatar>|avatar.clear(world));
        }
        if let Some((body,pitch))=party.own {
            let swims=floats(&terrain,&profile,&body);
            let before=scene.own.motion;
            scene.own.motion.advance(&profile,&body,swims,0.,dt);
            scene.ripples.follow(world,&profile,&body,&before,&scene.own.motion);
            hint(world,&mut scene.hinted,swims);
            scene.ego.present(world,&profile,frame,&body,&scene.own.motion,pitch as f32,
                party.role==SessionRole::Guest,first_person);
            if scene.outside&&!world.contains_resource::<CompletePreview>() {
                world.init_resource::<GlobalPlayerAvatar>();
                world.resource_scope(|world,mut avatar:Mut<GlobalPlayerAvatar>| {
                    if let Err(e)=avatar.sync(world,frame,body.foot,body.heading,true,false) {eprintln!("Eigene Figur: {e}");}
                });
            }
            if !first_person {
                own_root=world.get_resource::<GlobalPlayerAvatar>().and_then(|a|a.entity());
            }
            scene.own.present(world,&profile,frame,body.heading,own_root);
        } else {
            let body=Body {foot:DVec3::Y,heading:DVec3::X,grounded:true,crouched:false};
            scene.ego.present(world,&profile,frame,&body,&global_swim_view::Motion::default(),0.,false,false);
            scene.own.motion=default();
            scene.own.present(world,&profile,frame,DVec3::X,None);
        }
        // Host sees the guest's colours, a guest the host's.
        if party.partner.is_some()&&scene.partner_avatar.as_ref().is_none_or(|(role,_)|*role!=party.role) {
            if let Some((_,mut old))=scene.partner_avatar.take() {old.clear(world);}
            let asset=if party.role==SessionRole::Guest {HOST_BODY_ASSET}else{GUEST_BODY_ASSET};
            scene.partner_avatar=Some((party.role,GlobalPlayerAvatar::with_asset(asset)));
        }
        let Some((_,avatar))=scene.partner_avatar.as_mut() else {scene.ripples.present(world,frame,dt);return};
        if let Some(body)=party.partner {
            let before=scene.partner.motion;
            scene.partner.motion.advance(&profile,&body,floats(&terrain,&profile,&body),PARTNER_SMOOTH_S,dt);
            scene.ripples.follow(world,&profile,&body,&before,&scene.partner.motion);
            let inside=first_person&&party.own.is_some_and(|(own,_)|own.foot.distance(scene.partner.motion.shown_foot)<INSIDE_PARTNER_M);
            if let Err(e)=avatar.sync(world,frame,scene.partner.motion.shown_foot,body.heading,!inside,false) {
                eprintln!("Partnerfigur: {e}");
            }
            scene.partner.present(world,&profile,frame,body.heading,avatar.entity());
        } else {
            // Disconnected or seated: no figure may linger at a stale place.
            avatar.clear(world);
            scene.partner.motion=default();
            scene.partner.present(world,&profile,frame,DVec3::X,None);
        }
        scene.ripples.present(world,frame,dt);
    });
}
/// One quiet line on entering the water, withdrawn on the shore.
fn hint(world:&mut World,hinted:&mut bool,swims:bool) {
    if *hinted==swims {return;}
    *hinted=swims;
    let mut set=|status:&mut String| {
        if swims {*status=HINT.into();} else if status==HINT {status.clear();}
    };
    if let Some(mut play)=world.get_resource_mut::<GlobePlay>() {set(&mut play.status);}
    if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>() {set(&mut play.status);}
}
