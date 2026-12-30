//! Native glue for lakes: hands the accepted own and partner poses of either
//! entry to the shared swim presentation. The partner's figure is drawn here
//! on land as well, always from the confirmed session pose.
use super::*;
use global_player_avatar::{GUEST_BODY_ASSET, GlobalPlayerAvatar, HOST_BODY_ASSET};
use global_swim_view::{Body, EgoView, Figure, Owner, Ripples, floats};

/// Hides the coarser cadence of confirmed network poses.
const PARTNER_SMOOTH_S:f32=0.07;
/// Both start on the same spot: never look out of the partner's hood.
pub(super) const INSIDE_PARTNER_M:f64=0.75;
const HINT:&str="Der Schwimmring trägt dich. Werkzeuge ruhen im Wasser. Umschalt paddelt schneller.";

#[derive(Resource,Default)]
pub(super) struct SwimScene {
    own:Figure,
    ego:EgoView,
    partner:Figure,
    partner_avatar:Option<(SessionRole,GlobalPlayerAvatar)>,
    // Outside proof owns its own body; never borrow or clear a shared avatar.
    proof_avatar:Option<GlobalPlayerAvatar>,
    party_key:Option<PartyKey>,
    partner_owner:Option<Owner>,
    ripples:Ripples,
    hinted:bool,
    outside:bool,
}
/// Proof route only: watch the own body from outside.
pub(super) fn set_outside(world:&mut World,on:bool) {world.resource_mut::<SwimScene>().outside=on;}
#[derive(Clone, Copy, PartialEq, Eq)]
enum PartyKey { Preview, Native(SessionRole, Option<u64>) }
/// Optional cosmetic overlay after the swim pass, only for this exact foot party.
pub(super) fn land_grips(world:&mut World,role:SessionRole,session:u64,poses:[Option<Transform>;2])->Option<[Entity;2]>{
    if !world.contains_resource::<SwimScene>(){return None;}
    world.resource_scope(|world,mut scene:Mut<SwimScene>|{
        if scene.outside||scene.own.motion.wet>0.||scene.party_key!=Some(PartyKey::Native(role,Some(session))){return None;}
        scene.ego.land_grips(world,poses)
    })
}
struct Party { own:Option<(Body,f64)>,partner:Option<Body>,role:SessionRole,first_person:bool,key:PartyKey }

impl SwimScene {
    fn clear_partner(&mut self, world:&mut World) {
        if let Some((_,mut avatar))=self.partner_avatar.take() {avatar.clear(world);}
        self.partner.clear(world);
        self.partner_owner=None;
    }
    fn clear_proof_avatar(&mut self, world:&mut World) {
        if let Some(mut avatar)=self.proof_avatar.take() {avatar.clear(world);}
    }
    fn select_party(&mut self, world:&mut World, key:Option<PartyKey>) {
        if self.party_key==key {return;}
        hint(world,&mut self.hinted,false);
        self.own.clear(world);
        self.ego.clear(world);
        self.clear_proof_avatar(world);
        self.clear_partner(world);
        self.ripples.clear(world);
        self.party_key=key;
        // The separate proof camera setting deliberately survives the session.
    }
    fn select_partner_owner(&mut self, world:&mut World, owner:Owner) {
        if self.partner_owner!=Some(owner) {
            self.clear_partner(world);
            self.partner_owner=Some(owner);
        }
    }
}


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
        return Some(Party {own:(!vehicle).then_some((body,m.pitch())),partner:None,role:SessionRole::Solo,first_person:!third,key:PartyKey::Preview});
    }
    let play=world.get_resource::<NativeSessionPlay>()?;
    let hud=play.controls.hud(&play.bridge).ok()?;
    let seated=world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated());
    let own=hud.confirmed_local_pose.as_ref().filter(|_|!seated).map(|p| {
        let camera=global_coop_adapter::body_pose_camera(p);
        (from_wire(p),camera.forward.dot(camera.up).clamp(-1.,1.).asin())
    });
    Some(Party {own,partner:hud.confirmed_remote_pose.as_ref().map(from_wire),role:hud.role,first_person:true,key:PartyKey::Native(hud.role,hud.guest_session)})
}
pub(super) fn present(world:&mut World) {
    let Some(party)=party(world) else {
        world.resource_scope(|world,mut scene:Mut<SwimScene>|scene.select_party(world,None));
        return;
    };
    let profile=swim_profile();
    let (frame,dt)=(world.resource::<Pilot>().frame,world.resource::<Time>().delta_secs());
    let terrain=Arc::clone(&world.resource::<WorldView>().terrain);
    world.resource_scope(|world,mut scene:Mut<SwimScene>| {
        let scene=&mut *scene;
        scene.select_party(world,Some(party.key));
        let mut own_root=None;
        let first_person=party.first_person&&!scene.outside;
        let complete=world.contains_resource::<CompletePreview>();
        if !scene.outside||complete||party.own.is_none() {scene.clear_proof_avatar(world);}
        if let Some((body,pitch))=party.own {
            let swims=floats(&terrain,&profile,&body);
            let before=scene.own.motion;
            scene.own.motion.advance(&profile,&body,swims,0.,dt);
            scene.ripples.follow(world,&profile,&body,&before,&scene.own.motion);
            hint(world,&mut scene.hinted,swims);
            scene.ego.present(world,&profile,frame,&body,&scene.own.motion,pitch as f32,
                party.role==SessionRole::Guest,first_person);
            if scene.outside&&!complete {
                let asset=if party.role==SessionRole::Guest {GUEST_BODY_ASSET}else{HOST_BODY_ASSET};
                let avatar=scene.proof_avatar.get_or_insert_with(||GlobalPlayerAvatar::with_asset(asset));
                if let Err(e)=avatar.sync(world,frame,body.foot,body.heading,true,false) {eprintln!("Eigene Figur: {e}");}
                own_root=avatar.entity();
            } else if !first_person&&complete {
                own_root=world.get_resource::<GlobalPlayerAvatar>().and_then(|a|a.entity());
            }
            scene.own.present(world,&profile,frame,body.heading,own_root,Owner::Here);
        } else {
            let body=Body {foot:DVec3::Y,heading:DVec3::X,grounded:true,crouched:false};
            scene.ego.present(world,&profile,frame,&body,&global_swim_view::Motion::default(),0.,party.role==SessionRole::Guest,false);
            scene.own.clear(world);
            hint(world,&mut scene.hinted,false);
        }
        scene.ripples.present(world,frame,dt);
    });
}
/// Runs after a possible other owner of the partner's body. Where one exists
/// it keeps placement, gait, levels of detail and seats; only the lake pose
/// and the ring are added. Otherwise the figure is drawn here.
pub(super) fn present_partner(world:&mut World) {
    let Some(party)=party(world) else {
        world.resource_scope(|world,mut scene:Mut<SwimScene>|scene.select_party(world,None));
        return;
    };
    let profile=swim_profile();
    let (frame,dt)=(world.resource::<Pilot>().frame,world.resource::<Time>().delta_secs());
    let terrain=Arc::clone(&world.resource::<WorldView>().terrain);
    let other=native_visuals::remote_player::foot_body(world);
    world.resource_scope(|world,mut scene:Mut<SwimScene>| {
        let scene=&mut *scene;
        scene.select_party(world,Some(party.key));
        let owner=if other.is_some() {Owner::Elsewhere}else{Owner::Here};
        let Some(body)=party.partner.filter(|_|other!=Some(None)) else {
            // Disconnected, not loaded, or seated: no owned figure may linger.
            scene.clear_partner(world);
            return;
        };
        scene.select_partner_owner(world,owner);
        let before=scene.partner.motion;
        scene.partner.motion.advance(&profile,&body,floats(&terrain,&profile,&body),PARTNER_SMOOTH_S,dt);
        scene.ripples.follow(world,&profile,&body,&before,&scene.partner.motion);
        let inside=party.first_person&&!scene.outside
            &&party.own.is_some_and(|(own,_)|own.foot.distance(scene.partner.motion.shown_foot)<INSIDE_PARTNER_M);
        let root=match other {
            Some(root)=>{
                if let Some(mut v)=root.filter(|_|inside).and_then(|e|world.get_mut::<Visibility>(e)) {*v=Visibility::Hidden;}
                root
            }
            None=>{
                // Host sees the guest's colours, a guest the host's.
                if scene.partner_avatar.as_ref().is_none_or(|(role,_)|*role!=party.role) {
                    if let Some((_,mut old))=scene.partner_avatar.take() {old.clear(world);}
                    let asset=if party.role==SessionRole::Guest {HOST_BODY_ASSET}else{GUEST_BODY_ASSET};
                    scene.partner_avatar=Some((party.role,GlobalPlayerAvatar::with_asset(asset)));
                }
                let (_,avatar)=scene.partner_avatar.as_mut().expect("partner figure of this role");
                if let Err(e)=avatar.sync(world,frame,scene.partner.motion.shown_foot,body.heading,!inside,false) {
                    eprintln!("Partnerfigur: {e}");
                }
                avatar.entity()
            }
        };
        scene.partner.present(world,&profile,frame,body.heading,root,owner);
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

#[cfg(test)]
mod lifecycle_tests {
    use super::*;

    #[test]
    fn no_party_and_role_switch_reset_swim_state_without_touching_shared_avatar() {
        let mut world=World::new();
        world.init_resource::<GlobalPlayerAvatar>();
        let mut scene=SwimScene {outside:true,..default()};
        let host=PartyKey::Native(SessionRole::Host,None);
        scene.select_party(&mut world,Some(host));
        scene.own.motion.wet=1.;
        scene.partner.motion.wet=1.;
        scene.hinted=true;
        scene.partner_avatar=Some((SessionRole::Host,GlobalPlayerAvatar::with_asset(GUEST_BODY_ASSET)));
        scene.proof_avatar=Some(GlobalPlayerAvatar::with_asset(HOST_BODY_ASSET));
        scene.select_party(&mut world,Some(host));
        assert_eq!(scene.own.motion.wet,1.);
        world.insert_resource(scene);
        // Actual native system entry points on a frame after clear_owner.
        present(&mut world);
        present_partner(&mut world);
        let mut scene=world.remove_resource::<SwimScene>().unwrap();
        assert_eq!((scene.own.motion.wet,scene.partner.motion.wet),(0.,0.));
        assert!(scene.outside&&!scene.hinted&&scene.partner_avatar.is_none()&&scene.proof_avatar.is_none());
        assert!(world.contains_resource::<GlobalPlayerAvatar>());
        // The same role starts clean after the no-party frame.
        scene.select_party(&mut world,Some(host));
        assert_eq!(scene.own.motion.wet,0.);
        scene.own.motion.wet=1.;
        scene.select_party(&mut world,Some(PartyKey::Native(SessionRole::Guest,Some(1))));
        assert_eq!(scene.own.motion.wet,0.);
        scene.own.motion.wet=1.;
        scene.select_party(&mut world,Some(PartyKey::Native(SessionRole::Guest,Some(2))));
        assert_eq!(scene.own.motion.wet,0.);
    }

    #[test]
    fn partner_owner_handover_drops_only_fallback_and_cached_motion() {
        let mut world=World::new();
        let foreign=world.spawn_empty().id();
        let mut scene=SwimScene::default();
        scene.select_partner_owner(&mut world,Owner::Here);
        scene.partner_avatar=Some((SessionRole::Host,GlobalPlayerAvatar::with_asset(GUEST_BODY_ASSET)));
        scene.partner.motion.wet=1.;
        scene.select_partner_owner(&mut world,Owner::Here);
        assert!(scene.partner_avatar.is_some());
        assert_eq!(scene.partner.motion.wet,1.);
        scene.select_partner_owner(&mut world,Owner::Elsewhere);
        assert!(scene.partner_avatar.is_none());
        assert_eq!(scene.partner.motion.wet,0.);
        assert!(world.get_entity(foreign).is_ok());
    }
}
