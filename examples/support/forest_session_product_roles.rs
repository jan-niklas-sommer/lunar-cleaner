//! Dormant normal-product role selector. Only the compiled approved startup
//! can create this selector, and only the existing typed native owner routes
//! may consume its selected requests. No env, candidate slot or migration.
use super::*;
use crate::product_startup::{ProductStartup,ProductRole,ProductSlot,ProductInviteTarget,ProductRoleProfiles,ActualProductIdentity,ProductCapabilities};
use crate::global_supply::gas_generator::FrozenGasGeneratorTerms;
use crate::forest_product_entry::NativeProductLaunch;
use crate::product_startup::ProductStartChoice;
use crate::global_extended_owner::ExtendedSessionOwner;
use crate::global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank;

/// Nonshipping selected-candidate evidence. Called only after the actual
/// native role release. Emits the six owned-role cohort inputs during the
/// already planned tests, plus a real Guest match, never a secret token or
/// private path. This is a readback for review, NOT product approval.
pub(super) fn report_paged_candidate_cohort(world:&World,play:&NativeSessionPlay)->Result<(),String>{
    if !play.bridge.paged_ground_selected()||play.bridge.local_split_selected()||play.bridge.hd_network_quarantined()
        ||play.bridge.station_solo_pending()||play.fatal_visual||play.bridge.fault().is_some(){
        return Err("Not a released selected paged candidate role".into());
    }
    let identity=play.bridge.extended_world_identity().ok_or("actual candidate identity missing")?;
    let actual=play.bridge.profile();let size=actual.selected_size().ok_or("actual candidate selected size missing")?;
    let tree=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("actual candidate tree bank missing")?;
    let fleet=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual candidate fleet bank missing")?;
    let tree_tag=tree.profile_tag().filter(|v|Some(*v)==play.normal_tree_tag&&tree.matches_root(&play.root)).ok_or("actual candidate tree binding differs")?;
    let fleet_tag=fleet.profile_tag().filter(|_|fleet.matches_root(&play.root)).ok_or("actual candidate fleet binding differs")?;
    let (track_terms,generator_terms,station,industry,storage_power,jetpack,research,progress_stats,world_time,codec)=match play.bridge.role(){
        SessionRole::Solo|SessionRole::Host=>{
            let owner=world.get_resource::<ExtendedSessionOwner>().filter(|o|o.world_identity()==identity&&o.fault().is_none()&&o.paged_ground_enabled())
                .ok_or("actual paged owned role source missing")?;
            if !owner.robot_power_enabled()||owner.station_fleet_model_tag()!=Some(fleet_tag)||owner.station_fleet_model_terms()!=fleet.frozen_bytes(){
                return Err("actual paged owner robot/fleet source differs".into());
            }
            if play.bridge.role()==SessionRole::Host&&!native_hd_combined_activation::current_static_ready(world,play){return Err("actual Host topology release missing".into());}
            let tracks=owner.robot_track_profile().ok_or("actual selected robot tracks missing")?.frozen_bytes()?;
            let generator=owner.generator_terms().ok_or("actual selected generator terms missing")?;
            let (r,p,t)=owner.product_profile_switches();
            (tracks,generator,owner.station_selection().is_some(),owner.industry().is_some(),owner.storage_power_enabled(),owner.jetpack_selected(),
                r&&owner.research().is_some(),p&&owner.progress_report(&play.bridge,global_progress_stats::Scope::Team,None,None).is_ok(),
                t&&play.bridge.confirmed_world_time().is_some(),
                if play.bridge.role()==SessionRole::Solo{global_extended_checkpoint::PAGED_EXTENDED_SOLO_EXTENSION}else{global_extended_checkpoint::PAGED_EXTENDED_HOST_EXTENSION})
        },
        SessionRole::Guest=>{
            if world.contains_resource::<ExtendedSessionOwner>()||world.contains_resource::<fleet::Fleet>()||play.bridge.economy().is_some()
                ||!native_hd_combined_activation::current_static_ready(world,play)||!play.bridge.guest_industry_topology_control_ready(){
                return Err("actual selected paged Guest has not proved its read-only role".into());
            }
            let terms=&world.get_resource::<native_hd_combined_activation::CombinedGuestTerms>().ok_or("actual Guest terms missing")?.0;
            if terms.world()!=identity||!terms.station_selection().matches_verified_fleet_bank(&play.root,fleet){return Err("actual Guest original source differs".into());}
            let (_,station_bytes,pack_bytes)=play.bridge.hd_combined_network_terms().ok_or("actual Guest combined terms missing")?;
            let (r,p,t,storage)=terms.product_profile_switches();
            (terms.robot_track_profile().frozen_bytes()?,terms.generator_terms().ok_or("actual Guest generator terms missing")?,
                station_bytes==terms.station_selection().frozen_bytes(),true,storage,pack_bytes==terms.jetpack_profile().frozen_bytes().as_slice(),
                r,p,t&&play.bridge.confirmed_world_time().is_some(),global_extended_checkpoint::PAGED_EXTENDED_HOST_EXTENSION)
        }
    };
    if !native_industry_scene::generator_profile_matches(world,actual.identity(),Some(generator_terms))
        ||!native_industry_scene::generator_source_ready(world,&play.root,generator_terms){return Err("actual original candidate generator source missing".into());}
    let generator_bytes=generator_terms.frozen_identity_bytes()?;
    let caps=ProductCapabilities{tree_tag,fleet_tag:Some(fleet_tag),robot_track_terms:Some(&track_terms),generator_terms:Some(&generator_bytes),
        configured_heat:play.bridge.configured_heat_capability(),station,industry,storage_power,jetpack,research,progress_stats,world_time};
    if !caps.configured_heat||!station||!industry||!storage_power||!jetpack||!research||!progress_stats||!world_time{
        return Err("actual candidate required capabilities incomplete".into());
    }
    let hex=|bytes:&[u8]|bytes.iter().map(|b|format!("{b:02x}")).collect::<String>();
    println!("E271_CANDIDATE_COHORT role={:?} size={} seed={} profile={:016x} codec={} tree={:016x} fleet={:016x} tracks={} generator={} capabilities=all_readback",
        play.bridge.role(),size.size().key(),actual.identity().seed,identity.profile,codec,tree_tag,fleet_tag,hex(&track_terms),hex(&generator_bytes));
    Ok(())
}
pub(super) fn role(value:SessionRole)->ProductRole{match value{SessionRole::Solo=>ProductRole::Solo,SessionRole::Host=>ProductRole::Host,SessionRole::Guest=>ProductRole::Guest}}
/// Native fieldbook keeps this real OS lease from before checkpoint load
/// through staged source/owner installation and the actual owner lifetime.
pub(super) use crate::global_checkpoint::CheckpointSlotLease as SlotLease;

/// Exact one-use native request for the already installed fieldbook owner;
/// slot presence is rechecked and actual checkpoint decode remains in the
/// same existing normal route. Guest never receives a local owner slot.
pub(super) struct ProductNativeBootRequest{
    pub(super) request:NativeSessionRequest,pub(super) slot:Option<PathBuf>,pub(super) already_owned:bool,pub(super) guest:bool,
}
pub(super) struct ProductRoles{
    startup:ProductStartup,roles:ProductRoleProfiles,generator:FrozenGasGeneratorTerms,
    selected:Option<SessionRole>,invite:Option<ProductInviteTarget>,
}
impl ProductRoles{
    pub(super) fn new(startup:ProductStartup,generator:FrozenGasGeneratorTerms)->Result<Self,String>{
        let roles=startup.role_profiles();roles.check_generator_terms(&generator.frozen_identity_bytes()?)?;
        roles.check_owner_codec(ProductRole::Solo,global_extended_checkpoint::PAGED_EXTENDED_SOLO_EXTENSION)?;
        roles.check_owner_codec(ProductRole::Host,global_extended_checkpoint::PAGED_EXTENDED_HOST_EXTENSION)?;
        Ok(Self{startup,roles,generator,selected:None,invite:None})
    }
    pub(super) fn slot(&self,which:SessionRole)->Result<ProductSlot,String>{self.startup.slot(role(which))}
    pub(super) fn generator(&self)->FrozenGasGeneratorTerms{self.generator}
    pub(super) fn select(&mut self,which:SessionRole){self.invite=None;self.selected=Some(which);}
    pub(super) fn clear(&mut self){self.invite=None;self.selected=None;}
    pub(super) fn selected(&self)->Option<SessionRole>{self.selected}
    pub(super) fn pending_invite_target(&self)->Option<&ProductInviteTarget>{
        (self.selected==Some(SessionRole::Host)).then_some(self.invite.as_ref()).flatten()
    }
    pub(super) fn check_slot(&self,which:SessionRole,path:Option<&Path>,resume:bool)->Result<(),String>{
        let slot=self.slot(which)?;
        match (slot,path,resume){
            (ProductSlot::GuestOnly,None,false)=>Ok(()),
            (ProductSlot::Fresh(expected),Some(path),false)|(ProductSlot::Continue(expected),Some(path),true) if expected==path=>Ok(()),
            _=>Err("actual selected private product slot or role differs".into()),
        }
    }
    /// Consumes the actual pre-world choice after the real menu/source is
    /// ready. Caller sets the same native fieldbook role switches by
    /// `launch.role()` first. No second authority, checkpoint decode or
    /// network connection is created by this request adapter.
    pub(super) fn prepare_boot_request(&mut self,launch:NativeProductLaunch,actual:&global_save_adapter::GlobalSaveProfile)->Result<ProductNativeBootRequest,String>{
        let role=launch.role();if self.selected!=Some(role){return Err("selected product boot role changed".into());}
        launch.verify_world(&self.startup,actual)?;
        match launch{
            NativeProductLaunch::Solo(slot)=>{
                let path=slot.revalidate(&self.startup)?.to_path_buf();
                let already_owned=slot.choice()==ProductStartChoice::Continue;
                self.check_slot(SessionRole::Solo,Some(&path),already_owned)?;
                let resume=already_owned.then(||(path.clone(),0));
                Ok(ProductNativeBootRequest{request:NativeSessionRequest::Solo{resume},slot:Some(path),already_owned,guest:false})
            },NativeProductLaunch::Host{slot,address,scope}=>{
                let path=slot.revalidate(&self.startup)?.to_path_buf();
                let already_owned=slot.choice()==ProductStartChoice::Continue;
                self.check_slot(SessionRole::Host,Some(&path),already_owned)?;
                let resume=already_owned.then(||(path.clone(),0));
                let request=self.host_request(address,scope,resume)?;
                Ok(ProductNativeBootRequest{request,slot:Some(path),already_owned,guest:false})
            },NativeProductLaunch::Guest{hint,scope}=>{
                self.check_slot(SessionRole::Guest,None,false)?;
                let expected=replica::WorldIdentity{epoch:hint.claimed_world().epoch,profile:self.roles.expected_profile(ProductRole::Host)};
                let ticket=hint.verify_world(actual,expected)?;
                if ticket.scope()!=scope{return Err("selected product Guest scope changed".into());}
                scope.validate_join(ticket.address)?;
                Ok(ProductNativeBootRequest{request:NativeSessionRequest::Guest{ticket},slot:None,already_owned:false,guest:true})
            },
        }
    }
    pub(super) fn host_request(&mut self,address:SocketAddrV4,scope:preview_coop::TransportScope,resume:Option<(PathBuf,u64)>)->Result<NativeSessionRequest,String>{
        if self.selected!=Some(SessionRole::Host)||self.invite.is_some(){return Err("actual selected product Host request unavailable".into());}
        scope.validate_bind(address)?;
        let target=self.startup.private_root().new_invite_target()?;
        let path=target.revalidate()?.to_path_buf();
        self.invite=Some(target);
        Ok(NativeSessionRequest::Host{address,scope,resume,ticket_out:Some(path)})
    }
    pub(super) fn join_request(&self,path:&Path,scope:preview_coop::TransportScope,
        actual:&global_save_adapter::GlobalSaveProfile)->Result<NativeSessionRequest,String>{
        if self.selected!=Some(SessionRole::Guest){return Err("actual selected product Guest request unavailable".into());}
        let size=actual.selected_size().ok_or("actual selected product Guest size missing")?;
        self.roles.check_world_selection(size,actual.identity().seed)?;
        let source=self.startup.private_root().selected_join_source(path)?;
        let hint=native_size_invite::read_product_selected_join_ticket(&source,scope,self.startup.size_profiles())?;
        let claimed=hint.claimed_world();
        source.check_selected_world(hint.size(),hint.seed(),claimed.profile)?;
        // Epoch is claimed by the actual invitation. The compiled product
        // Host profile, frozen size/seed and reconstructed layout are local
        // expectations, not accepted from that untrusted file. The actual
        // V19 constructor independently checks the full profile + handshake.
        let expected=replica::WorldIdentity{epoch:claimed.epoch,profile:source.profile()};
        let ticket=hint.verify_world(actual,expected)?;
        Ok(NativeSessionRequest::Guest{ticket})
    }
    pub(super) fn publish_invitation(&mut self,path:&Path,ticket:preview_coop::JoinTicket,
        actual:&global_save_adapter::GlobalSaveProfile,expected:replica::WorldIdentity)->Result<PathBuf,String>{
        if self.selected!=Some(SessionRole::Host){return Err("actual selected product Host invitation unavailable".into());}
        let target=self.invite.take().ok_or("actual one-use product invitation target missing")?;
        if target.revalidate()?!=path{return Err("private product invitation target changed".into());}
        let size=actual.selected_size().ok_or("actual selected product Host size missing")?;
        self.roles.check_world_selection(size,actual.identity().seed)?;
        target.check_selected_world(size,actual.identity().seed,expected.profile)?;
        if expected!=ticket.world{return Err("actual selected Host invitation world differs".into());}
        native_size_invite::write_product_selected_join_ticket(target,ticket,actual,expected)
    }
    /// Exact actual role identity after the existing native release. A
    /// read-only Guest cannot use a local owner as capability proof. If any
    /// expected selected domain is absent, actual cohort check rejects it.
    pub(super) fn check_actual(&self,world:&World,play:&NativeSessionPlay)->Result<(),String>{
        if !play.bridge.paged_ground_selected()||self.selected!=Some(play.bridge.role())||play.root.as_path()!=self.startup.asset_root()||play.bridge.fault().is_some()||play.fatal_visual||play.bridge.station_solo_pending()||play.bridge.hd_network_quarantined(){
            return Err("actual product role/world/root differs".into());}
        let identity=play.bridge.extended_world_identity().ok_or("actual product role identity missing")?;
        let actual_profile=play.bridge.profile();
        let size=actual_profile.selected_size().ok_or("actual selected product size missing")?;
        self.roles.check_world_selection(size,actual_profile.identity().seed)?;
        // A declared common pin is not a loaded model proof. Require the
        // same current original GLB and terms on every actual product role.
        if !native_industry_scene::generator_profile_matches(world,play.bridge.profile().identity(),Some(self.generator))
            ||!native_industry_scene::generator_source_ready(world,&play.root,self.generator){
            return Err("actual product generator source/terms unavailable".into());}
        if play.bridge.role()!=SessionRole::Solo&&!native_hd_combined_activation::current_static_ready(world,play){
            return Err("actual product combined native topology unavailable".into());}
        let tree=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("actual product tree bank missing")?;
        let fleet=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual product Fleet bank missing")?;
        let tag=tree.profile_tag().filter(|v|Some(*v)==play.normal_tree_tag&&tree.matches_root(&play.root)).ok_or("actual product tree bank changed")?;
        let fleet_tag=fleet.profile_tag().filter(|_|fleet.matches_root(&play.root)).ok_or("actual product Fleet bank changed")?;
        let (track_terms,generator_terms,station,industry,storage_power,jetpack,research,progress_stats,world_time)=match play.bridge.role(){
            SessionRole::Solo|SessionRole::Host=>{
                let a=world.get_resource::<ExtendedSessionOwner>().filter(|o|o.world_identity()==identity&&o.fault().is_none())
                    .ok_or("actual product local authority missing")?;
                if a.station_fleet_model_tag()!=Some(fleet_tag)||a.station_fleet_model_terms()!=fleet.frozen_bytes(){return Err("actual product owner Fleet source differs".into());}
                let tracks=a.robot_track_profile().ok_or("actual product robot terms missing")?.frozen_bytes()?;
                if a.generator_terms()!=Some(self.generator)||!a.robot_power_enabled()
                    ||a.industry().is_none_or(|i|!i.generator_enabled()){
                    return Err("actual product owner generator/robot power differs".into());}
                let generator=a.generator_terms().map(FrozenGasGeneratorTerms::frozen_identity_bytes).transpose()?;
                let (research,progress,clock)=a.product_profile_switches();
                // Same actual frozen owner selection and confirmed clock;
                // an absent installed local research/stats read is not proof.
                (tracks,generator,a.station_selection().is_some(),a.industry().is_some(),a.storage_power_enabled(),a.jetpack_selected(),
                    research&&a.research().is_some(),progress&&a.progress_report(&play.bridge,global_progress_stats::Scope::Team,None,None).is_ok(),
                    clock&&play.bridge.confirmed_world_time().is_some())
            },SessionRole::Guest=>{
                if world.contains_resource::<ExtendedSessionOwner>()||world.contains_resource::<fleet::Fleet>()||play.bridge.economy().is_some(){
                    return Err("actual product Guest has local authority".into());}
                let t=&world.get_resource::<native_hd_combined_activation::CombinedGuestTerms>().ok_or("actual product Guest terms missing")?.0;
                if t.world()!=identity||!t.station_selection().matches_verified_fleet_bank(&play.root,fleet){return Err("actual product Guest source differs".into());}
                let (_,station_bytes,pack_bytes)=play.bridge.hd_combined_network_terms().ok_or("actual product Guest combined source missing")?;
                let station=station_bytes==t.station_selection().frozen_bytes();
                let jetpack=pack_bytes==t.jetpack_profile().frozen_bytes().as_slice();
                let (research,progress,clock,storage)=t.product_profile_switches();
                if t.generator_terms()!=Some(self.generator){return Err("actual product Guest generator terms differ".into());}
                let generator=t.generator_terms().map(FrozenGasGeneratorTerms::frozen_identity_bytes).transpose()?;
                // Industry is the real mandatory authenticated topology
                // selection plus actual current Grant, not a local State.
                let industry=play.bridge.industry_topology_selected()&&play.bridge.guest_industry_topology_control_ready();
                (t.robot_track_profile().frozen_bytes()?,generator,station,industry,storage,jetpack,research,progress,clock&&play.bridge.confirmed_world_time().is_some())
            }
        };
        let actual=ActualProductIdentity{profile:identity.profile,capabilities:ProductCapabilities{tree_tag:tag,fleet_tag:Some(fleet_tag),
            robot_track_terms:Some(&track_terms),generator_terms:generator_terms.as_deref(),configured_heat:play.bridge.configured_heat_capability(),
            station,industry,storage_power,jetpack,research,progress_stats,world_time}};
        self.roles.check_actual_role(role(play.bridge.role()),actual)
    }
}
