//! E265 opt-in native fieldbook lifecycle. One typed intent reaches the same
//! real E249 authority, never a second scene/session/wallet. Source only until
//! the joint native acceptance; this is not the normal application entry.
use super::*;
#[path="forest_session_graphics_status.rs"]
mod graphics_status;
#[path="forest_session_tutorial.rs"]
pub(super) mod tutorial;
use bevy::{camera::visibility::RenderLayers, ecs::system::SystemState,
    input_focus::{InputFocus, tab_navigation::TabNavigationPlugin}};
use bevy_lunex::prelude::UiLunexPlugins;
use cozy_menu::{BookData, CatalogActionLabel, CatalogItem, FieldIntent, FieldState, ForestBookAccess, ForestBookIntent, ForestContinueRole, ForestFreshRole, ForestProductNetworkRead, ForestProductNetworkScope, Page};
use preview_coop::TransportScope;
use crate::locale::Language;
use global_session_audio::MenuCue;
use std::{net::Ipv4Addr,time::{Duration,Instant}};
use crate::global_extended_owner::StationActivationGuard;
use crate::global_extended_checkpoint::robot_contact_plane::{FrozenRobotTrackProfile,VerifiedRobotTrackSource};
use crate::global_supply::gas_generator::FrozenGasGeneratorTerms;
use transport::{GuestEquipment,EquipmentOrder,EquipmentOrderOutcome};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct GuestShopBinding{world:replica::WorldIdentity,session:u64}
impl GuestShopBinding{
    fn current(play:&NativeSessionPlay)->Option<Self>{
        if play.bridge.role()!=SessionRole::Guest||play.bridge.fault().is_some()||play.fatal_visual{return None;}
        Some(Self{world:play.bridge.extended_world_identity()?,session:play.bridge.guest_session()?})
    }
}
#[derive(Clone,Copy)]
struct GuestQueuedShop{binding:GuestShopBinding,equipped:GuestEquipment}
#[derive(Clone,Copy)]
struct GuestPendingShop{binding:GuestShopBinding,order:EquipmentOrder,from_book:bool}

// A clicked local offer is not an authority operation. Retain the exact
// immutable offer and a short monotonic admission lifetime until the single
// canonical dispatch, not a queued RuntimeInput that may be dropped by gates.
const LOCAL_PURCHASE_WAIT:Duration=Duration::from_secs(8);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum LocalPurchaseStop{Cancelled,TimedOut,AuthorityLost,OfferChanged}
impl LocalPurchaseStop{
    fn notice(self,lang:Language)->&'static str{match self{
        Self::Cancelled=>lang.text("Kauf vor Ausfuehrung abgebrochen.","Purchase cancelled before dispatch."),
        Self::TimedOut=>lang.text("Werkbank nicht bereit; Kauf nicht gesendet.","Workbench not ready; purchase not dispatched."),
        Self::AuthorityLost=>lang.text("Spielwelt nicht verfuegbar; Kauf nicht gesendet.","World unavailable; purchase not dispatched."),
        Self::OfferChanged=>lang.text("Angebot geaendert; bitte neu waehlen.","Offer changed; select again."),
    }}
}
struct LocalQueuedShop{role:SessionRole,world:Option<replica::WorldIdentity>,index:usize,id:String,price:f64,deadline:Instant}
impl LocalQueuedShop{
    fn current_owner(&self,play:&NativeSessionPlay)->bool{
        matches!(self.role,SessionRole::Solo|SessionRole::Host)&&play.bridge.role()==self.role
            &&play.bridge.scene_world_identity()==self.world&&!play.fatal_visual&&play.bridge.fault().is_none()
            &&play.bridge.economy().is_some()
    }
    fn current_offer(&self,play:&NativeSessionPlay)->bool{
        play.bridge.economy().is_some_and(|economy|economy.tools().get(self.index).is_some_and(|tool|
            tool.id==self.id&&tool.price.to_bits()==self.price.to_bits()&&tool.supported&&economy.catalog_heat_terms(self.index).is_some()
                &&(economy.is_owned(self.index)||economy.sandbox()||economy.balance()>=tool.price)))
    }
    fn stop_reason(&self,now:Instant,shop_visible:bool,owner_valid:bool,offer_valid:bool)->Option<LocalPurchaseStop>{
        local_unsent_stop(self.deadline,now,shop_visible,owner_valid,offer_valid)
    }
    // Do not touch the request on temporary dispatch gating; book_sync owns
    // the visible rejection. A consumed action has no unsent lifetime left.
    fn take_ready(slot:&mut Option<Self>,in_flight:&mut bool,now:Instant,scene_ready:bool,owner_valid:bool,offer_valid:bool)->Option<ShopAction>{
        if *in_flight||!scene_ready||slot.as_ref()?.stop_reason(now,true,owner_valid,offer_valid).is_some(){return None;}
        let pending=slot.take()?;
        *in_flight=true;
        Some(ShopAction::PurchaseAndSelect(pending.index))
    }
}

fn local_unsent_stop(deadline:Instant,now:Instant,shop_visible:bool,owner_valid:bool,offer_valid:bool)->Option<LocalPurchaseStop>{
    if !shop_visible{Some(LocalPurchaseStop::Cancelled)}
    else if !owner_valid{Some(LocalPurchaseStop::AuthorityLost)}
    else if !offer_valid{Some(LocalPurchaseStop::OfferChanged)}
    else if now>=deadline{Some(LocalPurchaseStop::TimedOut)}
    else{None}
}
struct QueuedJetpack{role:SessionRole,world:replica::WorldIdentity,price:f64,deadline:Instant}
impl QueuedJetpack{
    fn current_owner(&self,play:&NativeSessionPlay,actual:&global_extended_owner::ExtendedSessionOwner)->bool{
        matches!(self.role,SessionRole::Solo|SessionRole::Host)&&play.bridge.role()==self.role
            &&play.bridge.extended_world_identity()==Some(self.world)&&actual.world_identity()==self.world&&actual.jetpack_selected()
            &&(play.bridge.jetpack_solo_selected()||play.bridge.hd_combined_host_jetpack_selected())
            &&!play.fatal_visual&&play.bridge.fault().is_none()&&actual.fault().is_none()&&play.bridge.economy().is_some()
    }
    fn current_offer(&self,play:&NativeSessionPlay,actual:&global_extended_owner::ExtendedSessionOwner)->bool{
        !actual.jetpack_owned()&&actual.jetpack_profile().is_some_and(|p|p.price().to_bits()==self.price.to_bits())
            &&play.bridge.economy().is_some_and(|economy|global_extended_checkpoint::jetpack_prerequisite(economy).is_some()&&economy.balance()>=self.price)
    }
    fn take_ready(slot:&mut Option<Self>,in_flight:&mut Option<replica::WorldIdentity>,now:Instant,ready:bool)->bool{
        if in_flight.is_some()||!ready||slot.as_ref().is_none_or(|q|now>=q.deadline){return false;}
        *in_flight=slot.take().map(|q|q.world);true
    }
}

/// Shop admission is only the real current negotiated read/pose/pending
/// frontier. It never grants funds, ownership or a canonical operation.
pub(super) fn guest_shop_available(play:&NativeSessionPlay)->bool{
    play.bridge.role()==SessionRole::Guest&&!play.fatal_visual&&play.bridge.fault().is_none()
        &&play.bridge.guest_equipment_v9_status().0&&play.bridge.guest_equipment_pending().is_none()
        &&play.controls.guest_equipped_tool(&play.bridge).is_some()
        &&play.controls.hud(&play.bridge).ok().is_some_and(|h|h.shop_available)
}
fn workbench_available(play:&NativeSessionPlay)->bool{
    play.bridge.economy().is_some()||play.bridge.guest_equipment_v9_status().0
        &&play.controls.guest_equipped_tool(&play.bridge).is_some()
}

/// Actual same-frame camera and normal-HD stationary footprint publication.
/// Optical consumers may use its current stamp without repeating collision.
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub(super) struct NativeBookVisibilityReady;
struct OwnedSlot { path: PathBuf, already_owned: bool, lease:Option<native_product_roles::SlotLease> }
/// One private queued start, then exactly one actual quarantined owner.
/// Neither stage is a save slot or a second playable world.
const STATION_LOAD_LIMIT:Duration=Duration::from_secs(180);
enum StationStartWait{
    Sources{source:native_station_activation::PendingStationSource,slot:OwnedSlot,deadline:Instant},
    Quarantine{guard:StationActivationGuard,slot:OwnedSlot,deadline:Instant},
}
impl StationStartWait{fn deadline(&self)->Instant{match self{Self::Sources{deadline,..}|Self::Quarantine{deadline,..}=>*deadline}}}
/// Actual dormant selected HD network, private slot/ticket held only until
/// the real original scene and role proof can be released. Recovery is an
/// existing read-only Guest lifetime, never a new wallet or save.
struct HdNetworkWait{startup:Option<native_hd_combined_start::PendingStart>,slot:Option<OwnedSlot>,ticket_out:Option<PathBuf>,guest:bool,recovery:bool,deadline:Instant}

#[derive(Resource)]
pub(super) struct NativeBookController {
    root: PathBuf,
    product:Option<native_product_roles::ProductRoles>,
    // Exact one-use, pre-world typed choice; only taken after the real
    // art and native source are ready. No guessed Medium or slot migration.
    pending_product_launch:Option<forest_product_entry::NativeProductLaunch>,
    loading_epoch:Option<u64>,
    deferred_entry:Option<native_loading::DeferredEntry<(NativeSessionRequest,Option<OwnedSlot>,bool)>>,
    // One-use typed product Host continuation, never an inferred path or
    // automatically reused network selection. Only completed publication is
    // exposed to the UI (the token itself remains in the private file).
    product_host_resume:Option<(u64,PathBuf)>,
    product_host_generation:u64,
    product_invitation_path:Option<PathBuf>,
    extended:bool,
    industry:bool,
    configured_heat:bool,
    host_fleet:bool,
    storage_power:bool,
    robot_power:bool,
    jetpack:bool,
    robot_track_profile:Option<FrozenRobotTrackProfile>,
    generator_terms:Option<FrozenGasGeneratorTerms>,
    // Consumed once by the one native industry installation. Keep only the
    // immutable expected profile afterward, never a parallel scene owner.
    robot_track_source:Option<VerifiedRobotTrackSource>,
    equipment_v9:bool,
    equipment_v10:bool,remote_breath_v11:bool,remote_tools_v13:bool,industry_view_v14:bool,industry_topology_v15:bool,
    normal_plan:Option<preview_world_support::NormalHomebasePlan>,
    normal_station:bool,compact_station:bool,combined_industry:bool,station_wait:Option<StationStartWait>,
    compact_solo:bool,compact_network:bool,compact_extended_network:bool,hd_sandbox:bool,hd_network:bool,hd_combined_v17:bool,hd_combined_generator:bool,local_split:bool,hd_remote_movement:bool,paged_ground:bool,generation_v2:bool,hd_wait:Option<HdNetworkWait>,
    direction: DVec3,
    heading: DVec3,
    spawn_frame: LocalFrame,
    solo_slot: Option<PathBuf>,
    host_slot: Option<PathBuf>,
    continue_preference: Option<SessionRole>,
    continue_candidate: Option<(SessionRole,PathBuf)>,
    continue_choice_available:bool,continue_choice_generation:u64,continue_choice_open:Option<u64>,
    slot_checked_at:Option<Instant>,
    fresh_solo:ForestFreshRole,
    fresh_host:ForestFreshRole,
    host_ip: Ipv4Addr,
    host_port: u16,
    scope: TransportScope,
    ticket_out: Option<PathBuf>,
    issued_host_ticket: bool,
    active_slot: Option<OwnedSlot>,
    waiting_guest: bool,
    discard_confirm: Option<u64>,
    suppress_input: bool,
    purchase: Option<ShopAction>, // Guest request only; never the local unsent lifetime.
    local_purchase:Option<LocalQueuedShop>,
    purchase_in_flight: bool,
    jetpack_queued:Option<QueuedJetpack>,jetpack_in_flight:Option<replica::WorldIdentity>,
    guest_queued:Option<GuestQueuedShop>,guest_pending:Option<GuestPendingShop>,guest_queue_rejected:bool,
    // None means no menu override. Some(None) means original default layers.
    camera_layers: Option<Option<RenderLayers>>,
}
/// Pre-world owner for the existing Cozy Fieldbook selector. Its read
/// exposes only approved immutable planet dimensions and private-slot
/// presence. The selector may run before world generation; it owns no
/// Terrain, FrostSurface, wallet, network listener or gameplay App.
pub(super) struct ProductPreWorldMenu{
    bootstrap:Option<product_startup::ProductBootstrap>,
    selected:cozy_menu::ForestPlanetSize,
    choices:[product_startup::ProductSizeChoice;3],
    last_refresh:Instant,
    generation:u64,
    continue_choice:Option<u64>,
}
pub(super) enum ProductPreWorldAction{
    Stay,
    ShowContinueRoles,
    ShowHostAddress,
    Launch(forest_product_entry::ProductLaunchSelection),
}
impl ProductPreWorldMenu{
    pub(super) fn prepare()->Result<Self,String>{
        let bootstrap=product_startup::ProductBootstrap::prepare()?;
        let choices=bootstrap.choices()?;
        Ok(Self{bootstrap:Some(bootstrap),selected:cozy_menu::ForestPlanetSize::Medium,choices,last_refresh:Instant::now(),generation:1,continue_choice:None})
    }
    fn refresh(&mut self)->Result<(),String>{
        let next=self.bootstrap.as_ref().ok_or("Product selector already consumed")?.choices()?;
        self.last_refresh=Instant::now();
        if self.choices!=next{
            self.generation=self.generation.checked_add(1).ok_or("Product selector generation exhausted")?;
            self.continue_choice=None;
            self.choices=next;
        }
        Ok(())
    }
    fn active_choice(&self)->product_startup::ProductSizeChoice{self.choices[self.selected.index()]}
    fn slot_read(slot:product_startup::ProductSlotAvailability)->ForestFreshRole{
        use product_startup::ProductSlotAvailability::*;
        match slot{Fresh=>ForestFreshRole::Ready,Continue=>ForestFreshRole::Occupied,Unavailable=>ForestFreshRole::Unavailable}
    }
    pub(super) fn read(&mut self)->Result<(u64,ForestBookAccess,cozy_menu::ForestSizeRead,ForestProductNetworkRead),String>{
        use product_startup::ProductSlotAvailability::*;
        // Exact asset/source revalidation is bounded, never repeated every UI
        // frame. Actual accepted actions still force a fresh read below.
        if self.last_refresh.elapsed()>=Duration::from_secs(1){self.refresh()?;}
        let row=self.active_choice();
        let size=cozy_menu::ForestSizeRead{
            selected:self.selected,can_choose:true,
            dimensions:self.choices.map(|r|cozy_menu::ForestSizeDimensions{
                diameter_m:r.profile.diameter_m().round() as u32,area_m2:r.profile.area_m2().round() as u64,
            }),
        };
        if !size.valid(){return Err("Actual approved product size read invalid".into());}
        let access=ForestBookAccess{
            can_continue:row.solo==Continue||row.host==Continue,
            continue_choice:self.continue_choice,can_save:false,can_leave:false,
            fresh_solo:Self::slot_read(row.solo),fresh_host:Self::slot_read(row.host),can_join_file:true,busy:false,
        };
        let network=ForestProductNetworkRead{
            can_choose:true,resume_choice:(row.host==Continue).then_some(self.generation),invitation_path:None,
        };
        Ok((self.generation,access,size,network))
    }
    /// Only actual typed intents from the currently displayed page. Host
    /// address/scope and exact checkpoint presence are independently checked
    /// again by ProductBootstrap before creating the one selected world.
    pub(super) fn choose(&mut self,page:Page,displayed_generation:u64,intent:Intent)->Result<ProductPreWorldAction,String>{
        use product_startup::{ProductSlotAvailability as Slot,ProductStartChoice as Choice};
        use forest_product_entry::ProductLaunchSelection as Launch;
        self.refresh()?;
        if displayed_generation!=self.generation{return Err("Selected world menu changed; choose again".into());}
        let row=self.active_choice();let size=row.profile.size();
        let solo_continue=||ProductPreWorldAction::Launch(Launch::Solo{size,choice:Choice::Continue});
        match intent{
            Intent::Forest(ForestBookIntent::SelectPlanetSize(selected)) if matches!(page,Page::NewWorld|Page::Host)=>{
                if selected!=self.selected{
                    self.generation=self.generation.checked_add(1).ok_or("Product selector generation exhausted")?;
                    self.selected=selected;self.continue_choice=None;
                }
                Ok(ProductPreWorldAction::Stay)
            }
            Intent::Field(FieldIntent::StartSolo) if page==Page::NewWorld&&row.solo==Slot::Fresh=>
                Ok(ProductPreWorldAction::Launch(Launch::Solo{size,choice:Choice::Fresh})),
            Intent::Forest(ForestBookIntent::Continue) if page==Page::Home=>{
                match (row.solo==Slot::Continue,row.host==Slot::Continue){
                    (true,true)=>{self.generation=self.generation.checked_add(1).ok_or("Product selector generation exhausted")?;
                        self.continue_choice=Some(self.generation);Ok(ProductPreWorldAction::ShowContinueRoles)}
                    (true,false)=>Ok(solo_continue()),(false,true)=>Ok(ProductPreWorldAction::ShowHostAddress),
                    _=>Err("Selected planet has no existing local slot".into()),
                }
            }
            Intent::Forest(ForestBookIntent::ContinueRole{role,choice}) if page==Page::Continue&&self.continue_choice==Some(choice)=>{
                self.continue_choice=None;
                match role{
                    ForestContinueRole::Solo if row.solo==Slot::Continue=>Ok(solo_continue()),
                    ForestContinueRole::Host if row.host==Slot::Continue=>Ok(ProductPreWorldAction::ShowHostAddress),
                    _=>Err("Selected Continue slot changed; choose again".into()),
                }
            }
            Intent::Forest(ForestBookIntent::ProductHost{scope,bind_ipv4,port,resume_choice}) if page==Page::Host=>{
                let choice=match (row.host,resume_choice){
                    (Slot::Fresh,None)=>Choice::Fresh,
                    (Slot::Continue,Some(serial)) if serial==self.generation=>Choice::Continue,
                    _=>return Err("Selected Host slot or confirmation changed".into()),
                };
                let ip:Ipv4Addr=bind_ipv4.parse().map_err(|_|"Invalid explicit IPv4 bind address")?;
                let address=SocketAddrV4::new(ip,port);
                let scope=product_transport_scope(scope);scope.validate_bind(address)?;
                Ok(ProductPreWorldAction::Launch(Launch::Host{size,choice,address,scope}))
            }
            Intent::Forest(ForestBookIntent::ProductJoinPrivateFile{scope,path}) if page==Page::Invite=>{
                if path.is_empty(){return Err("Explicit private invitation required".into());}
                Ok(ProductPreWorldAction::Launch(Launch::Guest{path:PathBuf::from(path),scope:product_transport_scope(scope)}))
            }
            _=>Err("Intent not available in the pre-world product selector".into()),
        }
    }
    /// The caller consumes this only in response to Launch, before building
    /// the world. The native entry independently verifies the selected DTO.
    pub(super) fn take_bootstrap(&mut self)->Result<product_startup::ProductBootstrap,String>{
        self.bootstrap.take().ok_or_else(||"Product selector already consumed".into())
    }
}

fn regular_slot(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m|m.file_type().is_file()&&!m.file_type().is_symlink())
}
fn absent_slot(path:&Path)->Result<(),String> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),
        Ok(_)=>Err("Der gewaehlte Speicherplatz existiert bereits; Fortsetzen oder neuen Pfad waehlen.".into()),
        Err(_)=>Err("Speicherplatz kann nicht sicher geprueft werden.".into()),
    }
}
fn same_private_path(a:&Path,b:&Path)->bool {
    #[cfg(windows)] {return a.to_string_lossy().to_lowercase()==b.to_string_lossy().to_lowercase();}
    #[cfg(not(windows))] {a==b}
}
fn unambiguous_private_path(path:&Path)->Result<PathBuf,String> {
    let path=private_join_path(path)?;
    let name=path.file_name().and_then(|n|n.to_str()).ok_or("invalid private filename")?;
    if name.ends_with('.')||name.ends_with(' ') {return Err("private filename must not end in a dot or space".into());}
    Ok(path)
}
fn checkpoint_extension(path:&Path)->bool {
    path.extension().and_then(|v|v.to_str()).is_some_and(|v|
        v.eq_ignore_ascii_case(global_checkpoint::GLOBAL_CHECKPOINT_EXTENSION)
        ||v.eq_ignore_ascii_case(global_checkpoint::COMPACT_CHECKPOINT_EXTENSION)
        ||v.eq_ignore_ascii_case(global_extended_checkpoint::COMPACT_EXTENDED_CHECKPOINT_EXTENSION)
        ||v.eq_ignore_ascii_case(global_extended_checkpoint::COMPACT_EXTENDED_HOST_CHECKPOINT_EXTENSION)
        ||v.eq_ignore_ascii_case(global_extended_checkpoint::COMPACT_EXTENDED_HOST_V15_CHECKPOINT_EXTENSION)
        ||v.eq_ignore_ascii_case(global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_V16_CHECKPOINT_EXTENSION)
        ||v.eq_ignore_ascii_case(global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_V17_CHECKPOINT_EXTENSION)
        ||v.eq_ignore_ascii_case(global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_GENERATOR_V19_CHECKPOINT_EXTENSION)
        ||v.eq_ignore_ascii_case(global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_LOCAL_SPLIT_CHECKPOINT_EXTENSION)
        ||v.eq_ignore_ascii_case(global_extended_checkpoint::PAGED_EXTENDED_SOLO_EXTENSION)
        ||v.eq_ignore_ascii_case(global_extended_checkpoint::PAGED_EXTENDED_HOST_EXTENSION)
        ||v.eq_ignore_ascii_case(global_extended_checkpoint::PAGED_EXTENDED_LOCAL_SPLIT_EXTENSION))
}
fn selected_slot_extension(compact_solo:bool,compact_station:bool)->&'static str{
    if compact_station{global_extended_checkpoint::COMPACT_EXTENDED_CHECKPOINT_EXTENSION}
    else if compact_solo{global_checkpoint::COMPACT_CHECKPOINT_EXTENSION}
    else{global_checkpoint::GLOBAL_CHECKPOINT_EXTENSION}
}
fn configured_slot(key:&str,compact_solo:bool,compact_station:bool)->Result<Option<PathBuf>,String> {
    configured_slot_with_extension(key,selected_slot_extension(compact_solo,compact_station))
}
fn configured_slot_with_extension(key:&str,extension:&str)->Result<Option<PathBuf>,String>{
    let Some(value)=std::env::var_os(key) else {return Ok(None)};
    let path=unambiguous_private_path(Path::new(&value))?;
    if path.extension().and_then(|v|v.to_str())!=Some(extension) {
        return Err(format!("{key} requires explicit .{extension} slot"));
    }
    if let Ok(meta)=std::fs::symlink_metadata(&path) {
        if !meta.file_type().is_file() || meta.file_type().is_symlink() {return Err("nonregular private fieldbook slot".into());}
    }
    Ok(Some(path))
}
/// Both slot keys use the one actual paged checkpoint encoding. The version
/// boundary is independently frozen in the actual GlobalSaveProfile/recipe,
/// not inferred from a filename or a matching Medium radius.
fn paged_solo_slot_key(generation_v2:bool)->&'static str{
    if generation_v2{"FOREST_BOOK_PAGED_V2_SOLO_SLOT"}else{"FOREST_BOOK_PAGED_SOLO_SLOT"}
}
fn generation_matches(generation_v2:bool,version:Option<u32>)->bool{
    if generation_v2{version==Some(global_save_adapter::planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION)}
    else{version.is_none()||version==Some(global_save_adapter::planet_size::PLANET_SIZE_PROFILE_VERSION)}
}
fn selected_extended_feature(key:&str,extended:bool,default_extended:bool)->Result<bool,String>{
    match std::env::var_os(key){
        None=>Ok(extended&&default_extended),Some(v) if v=="0"=>Ok(false),
        Some(v) if v=="1"&&extended=>Ok(true),Some(v) if v=="1"=>Err(format!("{key}=1 requires explicit FOREST_FIELDBOOK_EXTENDED=1")),
        _=>Err(format!("{key} must be 0 or 1")),
    }
}
impl NativeBookController {
    pub(super) fn configured(root:&Path,direction:DVec3,heading:DVec3,spawn_frame:LocalFrame,normal_plan:Option<preview_world_support::NormalHomebasePlan>,compact_solo:bool,compact_network:bool,compact_extended_network:bool,hd_sandbox:bool,hd_network:bool,hd_combined_v17:bool,hd_combined_generator:bool,local_split:bool,hd_remote_movement:bool,paged_ground:bool,generation_v2:bool)->Result<Self,String> {
        // Explicit packager contract; don't fall back to substitute menu art.
        const PROFILE:&[u8]=b"forest-fieldbook-v1\n";
        let marker=root.join("studio/cozy/menus/fieldbook-profile.txt");
        let f=std::fs::File::open(marker).map_err(|_|"missing fieldbook asset profile; stage --fieldbook")?;
        let mut contents=Vec::new();
        f.take(PROFILE.len() as u64+1).read_to_end(&mut contents).map_err(|_|"fieldbook asset profile unreadable")?;
        if contents.as_slice()!=PROFILE {
            return Err("fieldbook requires explicit original menu asset profile --fieldbook".into());
        }
        let extended=match std::env::var_os("FOREST_FIELDBOOK_EXTENDED") {
            None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
            _=>return Err("FOREST_FIELDBOOK_EXTENDED must be 0 or 1".into()),
        };
        let compact=compact_solo||compact_network;
        if u8::from(compact_solo)+u8::from(compact_network)+u8::from(compact_extended_network)>1
            ||compact&&(extended||normal_plan.is_some()||hd_sandbox)
            ||compact_extended_network&&(!extended||normal_plan.is_some()&&!hd_network||hd_sandbox)
            ||hd_network&&(!extended||!compact_extended_network||normal_plan.is_none()||hd_sandbox)
            ||hd_remote_movement&&!hd_network{
            return Err("compact candidate cannot select extended/normal HD/Sandbox authority or both compact profiles".into());
        }
        if compact_network&&["FOREST_BOOK_SOLO_SLOT","FOREST_BOOK_HOST_SLOT","FOREST_BOOK_EXTENDED_SOLO_SLOT","FOREST_BOOK_EXTENDED_HOST_SLOT"]
            .iter().any(|key|std::env::var_os(key).is_some()){
            return Err("V12 uses explicit private compact slots only; no historical slot selection".into());
        }
        if !compact_network&&std::env::var_os("FOREST_BOOK_COMPACT_HOST_SLOT").is_some(){
            return Err("private compact Host slot requires explicit V12 selection".into());
        }
        // No slot-key fallback even when two historical formats share an
        // extension. New Compact Extended Host is a distinct outer envelope;
        // the optional real compact Solo has its own explicit existing codec.
        if compact_extended_network&&["FOREST_BOOK_SOLO_SLOT","FOREST_BOOK_HOST_SLOT","FOREST_BOOK_EXTENDED_SOLO_SLOT","FOREST_BOOK_EXTENDED_HOST_SLOT",
            "FOREST_BOOK_COMPACT_SOLO_SLOT","FOREST_BOOK_COMPACT_HOST_SLOT","FOREST_BOOK_STORAGE_SOLO_SLOT","FOREST_BOOK_NORMAL_SOLO_SLOT",
            "FOREST_BOOK_NORMAL_STATION_SOLO_SLOT","FOREST_BOOK_COMPACT_STATION_SOLO_SLOT","FOREST_BOOK_COMBINED_STATION_SOLO_SLOT","FOREST_BOOK_COMPACT_COMBINED_STATION_SOLO_SLOT","FOREST_SESSION_RESUME"]
            .iter().any(|key|std::env::var_os(key).is_some()){
            return Err("Compact Extended uses only the explicitly selected new private Solo/Host slots".into());}
        if !compact_extended_network&&["FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT","FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT"]
            .iter().any(|key|std::env::var_os(key).is_some()){
            return Err("Private Compact Extended slots require explicit FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK=1".into());}

        if hd_network&&["FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT","FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT",
            "FOREST_BOOK_COMPACT_INDUSTRY_V15_HOST_SLOT","FOREST_BOOK_JETPACK_SOLO_SLOT","FOREST_BOOK_COMPACT_JETPACK_SOLO_SLOT"]
            .iter().any(|key|std::env::var_os(key).is_some()){
            return Err("selected HD network uses only its own new private Host slot; never import another slot".into());
        }
        if (!hd_network||hd_combined_v17)&&std::env::var_os("FOREST_BOOK_COMPACT_HD_V16_HOST_SLOT").is_some(){
            return Err("private HD network slot requires explicit HD V16 selection".into());
        }
        if (!hd_combined_v17||hd_combined_generator)&&std::env::var_os("FOREST_BOOK_COMPACT_HD_COMBINED_V17_HOST_SLOT").is_some(){
            return Err("private V17 Host slot requires explicit generator-free combined HD selection".into());}
        if !hd_combined_generator&&std::env::var_os("FOREST_BOOK_COMPACT_ROBOT_POWER_V19_HOST_SLOT").is_some(){
            return Err("private V19 Host slot requires explicit FOREST_FIELDBOOK_HD_COMBINED_GENERATOR=1".into());}
        if hd_sandbox{
            if extended||compact||normal_plan.is_none(){return Err("HD Sandbox requires fresh nonextended original-bank Solo".into());}
            // No career slot is even resolved/inspected. An explicit stale
            // slot/continue/invitation setting is a configuration error, not
            // permission to interpret it as a new Sandbox start or to write.
            if ["FOREST_BOOK_SOLO_SLOT","FOREST_BOOK_HOST_SLOT","FOREST_BOOK_EXTENDED_SOLO_SLOT","FOREST_BOOK_EXTENDED_HOST_SLOT",
                "FOREST_BOOK_STORAGE_SOLO_SLOT","FOREST_BOOK_NORMAL_SOLO_SLOT","FOREST_BOOK_NORMAL_STATION_SOLO_SLOT",
                "FOREST_BOOK_COMPACT_SOLO_SLOT","FOREST_BOOK_COMPACT_HOST_SLOT","FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT","FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT","FOREST_BOOK_COMPACT_STATION_SOLO_SLOT","FOREST_BOOK_COMBINED_STATION_SOLO_SLOT","FOREST_BOOK_COMPACT_COMBINED_STATION_SOLO_SLOT","FOREST_BOOK_CONTINUE_ROLE","FOREST_BOOK_TICKET_OUT","FOREST_SESSION_RESUME"]
                .iter().any(|key|std::env::var_os(key).is_some()){
                return Err("fresh HD Sandbox must not select a career slot, resume or invitation".into());}
        }
        // New explicit extended candidates use actual configured tools and
        // supply/research. A prior exact false capability profile remains
        // selectable with 0; never infer or migrate from a saved file.
        let configured_heat=selected_extended_feature("FOREST_FIELDBOOK_CONFIGURED_HEAT",extended,true)?;
        let industry=selected_extended_feature("FOREST_FIELDBOOK_INDUSTRY",extended,normal_plan.is_none())?;
        // Host/Guest V6 fleet remains explicit pending the two-machine proof;
        // old Host profile and non-extended routes retain exact defaults.
        let host_fleet=selected_extended_feature("FOREST_FIELDBOOK_HOST_FLEET",extended,false)?;
        // Explicit new schema-4 storage-power owner only; the established
        // extended schema-3 identity remains the exact default.
        let storage_power=selected_extended_feature("FOREST_FIELDBOOK_STORAGE_POWER",extended,false)?;
        let equipment_v9=selected_extended_feature("FOREST_FIELDBOOK_GUEST_EQUIPMENT_V9",extended,false)?;
        let equipment_v10=selected_extended_feature("FOREST_FIELDBOOK_GUEST_CONFIGURED_V10",extended,false)?;
        let action_v8=selected_extended_feature("FOREST_FIELDBOOK_GUEST_ACTION_V8",extended,false)?;
        let remote_breath_v11=selected_extended_feature("FOREST_FIELDBOOK_HOST_BREATH_V11",extended,false)?;
        let remote_tools_v13=selected_extended_feature("FOREST_FIELDBOOK_HOST_TOOLS_V13",extended,false)?;
        let industry_view_v14=selected_extended_feature("FOREST_FIELDBOOK_INDUSTRY_VIEW_V14",extended,false)?;
        let industry_topology_v15=selected_extended_feature("FOREST_FIELDBOOK_INDUSTRY_TOPOLOGY_V15",extended,false)?;
        if industry_topology_v15&&(!compact_extended_network||!industry||!configured_heat||storage_power||normal_plan.is_some()||hd_sandbox){
            return Err("V15 mandatory industry topology requires matching configured Compact Extended Host/Guest only".into());
        }
        // V15 changes actual mandatory network compatibility, not the
        // existing compact Solo/Host by silently reusing either old slot.
        if industry_topology_v15&&["FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT","FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT"]
            .iter().any(|key|std::env::var_os(key).is_some()){
            return Err("Mandatory V15 uses its own private Host slot and has no Solo checkpoint fallback".into());
        }
        if !industry_topology_v15&&std::env::var_os("FOREST_BOOK_COMPACT_INDUSTRY_V15_HOST_SLOT").is_some(){
            return Err("Private V15 Host slot requires explicit FOREST_FIELDBOOK_INDUSTRY_TOPOLOGY_V15=1".into());
        }
        if industry_view_v14&&(!compact_extended_network||!industry||!configured_heat||storage_power||normal_plan.is_some()||hd_sandbox){
            return Err("V14 read-only industry requires matching Compact Extended configured industry builds".into());
        }
        let normal_station=selected_extended_feature("FOREST_FIELDBOOK_NORMAL_STATION",extended,false)?;
        let compact_station=selected_extended_feature("FOREST_FIELDBOOK_NORMAL_STATION_COMPACT",extended,false)?;
        let combined_industry=selected_extended_feature("FOREST_FIELDBOOK_NORMAL_STATION_INDUSTRY",extended,false)?;
        let jetpack=selected_extended_feature("FOREST_FIELDBOOK_JETPACK",extended,false)?;
        let robot_tracks=selected_extended_feature("FOREST_FIELDBOOK_ROBOT_TRACKS",extended,false)?;
        let gas_generator=selected_extended_feature("FOREST_FIELDBOOK_GAS_GENERATOR",extended,false)?;
        let robot_power=selected_extended_feature("FOREST_FIELDBOOK_ROBOT_POWER",extended,false)?;
        let requested_generator_network=selected_extended_feature("FOREST_FIELDBOOK_HD_COMBINED_GENERATOR",extended,false)?;
        if hd_combined_generator!=requested_generator_network||hd_combined_generator&&(!hd_combined_v17||!robot_power||gas_generator){
            return Err("V19 needs explicit combined generator network, E288 robot-only source, and no Solo generator flag".into());
        }
        // A current E288 source root may start ONLY the dedicated independently
        // selected private Solo/Host role slots (Guest has no local slot).
        // Historical roots without the selected term keep their old route.
        let selects_fleet=extended&&(normal_plan.is_none()||normal_station||host_fleet);
        let source_robot_power=selects_fleet&&crate::fleet_profiles::FleetProfiles::load_for_global(root,active_world_face_resolution())?.energy_free_players();
        if source_robot_power!=robot_power||robot_power&&!(gas_generator||hd_combined_v17){
            return Err("E288 needs matching robot-power root and explicit combined private Solo Generator or V17 Host/Guest role".into());
        }
        if paged_ground&&(!robot_power||!(gas_generator||hd_combined_generator)||!extended||!normal_plan.is_some()){
            return Err("Paged ground requires explicit selected original generator and robot-power role".into());
        }
        // The curated layout is an explicit new private local role, not a
        // migration or an alias of the historical sized V1 checkpoint.
        if generation_v2&&(!paged_ground||!gas_generator||!normal_station||!compact_station
            ||normal_plan.is_none()||hd_network||hd_sandbox||local_split||compact||compact_extended_network){
            return Err("Curated V2 requires the explicit local Paged Originalstation/Generator Solo profile".into());
        }
        for (key,selected) in [("FOREST_BOOK_PAGED_SOLO_SLOT",paged_ground&&gas_generator&&!generation_v2),
            ("FOREST_BOOK_PAGED_V2_SOLO_SLOT",generation_v2),
            ("FOREST_BOOK_PAGED_HOST_SLOT",paged_ground&&hd_combined_generator&&!local_split),
            ("FOREST_BOOK_PAGED_LOCAL_SPLIT_SLOT",paged_ground&&hd_combined_generator&&local_split),
            ("FOREST_BOOK_COMPACT_LOCAL_SPLIT_SLOT",!paged_ground&&local_split),
            ("FOREST_BOOK_COMPACT_ROBOT_POWER_SOLO_SLOT",!paged_ground&&robot_power&&gas_generator),
            ("FOREST_BOOK_COMPACT_ROBOT_POWER_V17_HOST_SLOT",robot_power&&hd_combined_v17&&!hd_combined_generator),
            ("FOREST_BOOK_COMPACT_ROBOT_POWER_V19_HOST_SLOT",!paged_ground&&robot_power&&hd_combined_generator)]{
            if !selected&&std::env::var_os(key).is_some(){return Err(format!("{key} requires explicit matching E288 role"));}
        }
        if robot_power&&["FOREST_BOOK_COMPACT_HD_COMBINED_V17_HOST_SLOT","FOREST_BOOK_COMPACT_JETPACK_TRACKS_GENERATOR_SOLO_SLOT",
            "FOREST_BOOK_COMPACT_COMBINED_STATION_SOLO_SLOT","FOREST_BOOK_COMPACT_STATION_SOLO_SLOT","FOREST_BOOK_COMPACT_JETPACK_SOLO_SLOT",
            "FOREST_BOOK_COMPACT_JETPACK_TRACKS_SOLO_SLOT"].iter().any(|key|std::env::var_os(key).is_some()){
            return Err("E288 requires separate explicit private role slots; never reuse historical slot keys".into());
        }
        if gas_generator&&!robot_tracks{return Err("Gas generator requires the explicit Compact Combined original Tracks V7 Solo profile".into());}
        if robot_tracks&&(!jetpack||!normal_station||!compact_station||!combined_industry||!industry||!storage_power||!configured_heat
            ||normal_plan.is_none()||hd_sandbox||hd_network||compact||compact_extended_network||host_fleet||action_v8||equipment_v9||equipment_v10
            ||remote_breath_v11||remote_tools_v13||industry_view_v14||industry_topology_v15){
            return Err("Original robot tracks require explicit Compact Combined HD Station/Industry/Storage/Jetpack with configured tools, local Solo only".into());
        }
        if jetpack&&(compact||compact_extended_network||hd_sandbox||host_fleet||action_v8||equipment_v9||equipment_v10||remote_breath_v11||remote_tools_v13||industry_view_v14||industry_topology_v15){
            return Err("The selected V7 Jetpack is explicitly local Solo, never a network/Sandbox/legacy candidate".into());}
        if jetpack&&["FOREST_BOOK_SOLO_SLOT","FOREST_BOOK_HOST_SLOT","FOREST_BOOK_EXTENDED_SOLO_SLOT","FOREST_BOOK_EXTENDED_HOST_SLOT",
            "FOREST_BOOK_STORAGE_SOLO_SLOT","FOREST_BOOK_NORMAL_SOLO_SLOT","FOREST_BOOK_NORMAL_STATION_SOLO_SLOT","FOREST_BOOK_COMPACT_SOLO_SLOT",
            "FOREST_BOOK_COMPACT_HOST_SLOT","FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT","FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT",
            "FOREST_BOOK_COMPACT_STATION_SOLO_SLOT","FOREST_BOOK_COMBINED_STATION_SOLO_SLOT","FOREST_BOOK_COMPACT_COMBINED_STATION_SOLO_SLOT",
            "FOREST_SESSION_RESUME","FOREST_BOOK_TICKET_OUT"].iter().any(|key|std::env::var_os(key).is_some()){
            return Err("V7 Jetpack requires its own explicit private slot; no historical slot or invitation fallback".into());}
        for (key,selected) in [("FOREST_BOOK_JETPACK_SOLO_SLOT",jetpack&&!compact_station),
            ("FOREST_BOOK_COMPACT_JETPACK_SOLO_SLOT",jetpack&&compact_station&&!robot_tracks),
            ("FOREST_BOOK_COMPACT_JETPACK_TRACKS_SOLO_SLOT",robot_tracks&&!gas_generator),
            ("FOREST_BOOK_COMPACT_JETPACK_TRACKS_GENERATOR_SOLO_SLOT",gas_generator)]{
            if !selected&&std::env::var_os(key).is_some(){return Err(format!("{key} does not match the explicitly selected V7 Jetpack profile"));}}
        if jetpack{native_jetpack::validate_selected_root(root)?;}
        if hd_network&&!hd_combined_v17&&(!configured_heat||!equipment_v10||equipment_v9||action_v8||industry||host_fleet||storage_power
            ||normal_station||compact_station||combined_industry||jetpack||industry_view_v14||industry_topology_v15){
            return Err("selected HD network is configured V10 on-foot Host/Guest only; no other domain or local profile".into());}
        if hd_combined_v17&&(!hd_network||!configured_heat||!equipment_v10||equipment_v9||action_v8||!industry||!host_fleet
            ||storage_power||normal_station||compact_station||combined_industry||jetpack||robot_tracks||gas_generator
            ||industry_view_v14||industry_topology_v15||hd_remote_movement){
            return Err("V17 requires its distinct compact original HD Station/Industry/Fleet/Tracks/Jetpack Host/Guest profile; no V16/far or local Solo flags".into());}
        if compact_station&&(!normal_station||compact_solo){return Err("Compact Station requires the separately selected original station Solo profile".into());}
        if compact_extended_network&&(!configured_heat||storage_power||normal_station||compact_station||combined_industry){
            return Err("Compact Extended selects actual configured tools and network-compatible terms, not Normal/Station/Storage".into());}
        if combined_industry&&(!normal_station||normal_plan.is_none()||!industry||!storage_power){
            return Err("Combined Station requires explicit Normal+HD+Station, INDUSTRY=1 and STORAGE_POWER=1".into());}
        // Separate explicit private slot for either historical-format or
        // compact combined career. No old slot path is ever resolved as V6.
        for (key,selected) in [
            ("FOREST_BOOK_COMBINED_STATION_SOLO_SLOT",combined_industry&&!compact_station),
            ("FOREST_BOOK_COMPACT_COMBINED_STATION_SOLO_SLOT",combined_industry&&compact_station),
            ("FOREST_BOOK_COMPACT_STATION_SOLO_SLOT",compact_station&&!combined_industry),
        ]{if !selected&&std::env::var_os(key).is_some(){return Err(format!("{key} does not match the explicitly selected Station profile"));}}
        if combined_industry&&std::env::var_os("FOREST_BOOK_NORMAL_STATION_SOLO_SLOT").is_some(){
            return Err("Combined Station needs its own private slot, not the prior V5 source".into());}
        if (remote_breath_v11||remote_tools_v13)&&(storage_power||normal_plan.is_some()&&!hd_network||compact_solo){return Err("V11/V13 Host observation is an optional network capability, not a local-only selected world".into());}
        if normal_station&&(normal_plan.is_none()||industry!=combined_industry||host_fleet||storage_power!=combined_industry||compact_solo||action_v8||equipment_v9||equipment_v10||remote_breath_v11||remote_tools_v13){
            return Err("Original Normal+HD Station requires local Solo, matching explicit combined industry/storage selection and no network lanes".into());}

        if u8::from(equipment_v9)+u8::from(equipment_v10)+u8::from(action_v8)>1{
            return Err("V8, V9 and V10 Guest lanes are mutually exclusive; select one explicit compatible build on both peers".into());
        }
        if equipment_v10&&!configured_heat{return Err("V10 requires actual FOREST_FIELDBOOK_CONFIGURED_HEAT=1".into());}
        if (equipment_v9||equipment_v10)&&(storage_power||normal_plan.is_some()&&!hd_network){
            return Err("V9/V10 are network capabilities, not a local-only selected world".into());
        }
        if storage_power&&!industry{return Err("FOREST_FIELDBOOK_STORAGE_POWER=1 requires actual FOREST_FIELDBOOK_INDUSTRY=1 and local Solo Fleet".into());}
        if normal_plan.is_some()&&!hd_sandbox&&!hd_network&&(!extended||industry!=combined_industry||host_fleet||storage_power!=combined_industry){
            return Err("FOREST_FIELDBOOK_NORMAL_WORLD=1 is explicit Solo; Station/Fleet/Industry require their separately selected exact profile".into());
        }
        if industry&&["models/supply/speicher.glb","models/supply/solarzelle.glb","models/supply/gasfeld.glb",
            "models/supply/gasanschluss.glb","models/supply/pipeline.glb","models/supply/pipe.glb","models/supply/coupling.glb","models/supply/pipe_support.glb",
            "models/bots/kleiner_roboter.glb","models/bots/grosser_roboter.glb"].iter().any(|p|!root.join(p).is_file()) {
            return Err("Extended industry requires current --fieldbook original supply asset closure (or explicit FOREST_FIELDBOOK_INDUSTRY=0).".into());
        }
        // Explicit distinct slots, never silently interpret the old V1/V2
        // fieldbook checkpoint as a schema-3 owner or overwrite it.
        let solo_slot=if industry_topology_v15||hd_network{None}else if paged_ground{
            let key=paged_solo_slot_key(generation_v2);
            Some(configured_slot_with_extension(key,global_extended_checkpoint::PAGED_EXTENDED_SOLO_EXTENSION)?
                .ok_or_else(||format!("Paged Solo requires explicit private slot {key}"))?)
        }else if robot_power{
            Some(configured_slot_with_extension("FOREST_BOOK_COMPACT_ROBOT_POWER_SOLO_SLOT",global_extended_checkpoint::COMPACT_EXTENDED_CHECKPOINT_EXTENSION)?
                .ok_or("E288 Solo requires explicit private robot-power slot")?)
        }else if gas_generator{
            Some(configured_slot_with_extension("FOREST_BOOK_COMPACT_JETPACK_TRACKS_GENERATOR_SOLO_SLOT",global_extended_checkpoint::COMPACT_EXTENDED_CHECKPOINT_EXTENSION)?
                .ok_or("Selected original gas generator requires its own private Compact V7 Tracks Solo slot")?)
        }else if robot_tracks{
            Some(configured_slot_with_extension("FOREST_BOOK_COMPACT_JETPACK_TRACKS_SOLO_SLOT",global_extended_checkpoint::COMPACT_EXTENDED_CHECKPOINT_EXTENSION)?
                .ok_or("Selected original robot tracks require their own private Compact V7 Solo slot")?)
        }else if jetpack{
            configured_slot_with_extension(if compact_station{"FOREST_BOOK_COMPACT_JETPACK_SOLO_SLOT"}else{"FOREST_BOOK_JETPACK_SOLO_SLOT"},
                selected_slot_extension(false,compact_station))?
        }else if hd_sandbox{None}else if compact_extended_network{
            configured_slot_with_extension("FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT",global_extended_checkpoint::COMPACT_EXTENDED_CHECKPOINT_EXTENSION)?
        }else{configured_slot(if compact{"FOREST_BOOK_COMPACT_SOLO_SLOT"}else if combined_industry&&compact_station{"FOREST_BOOK_COMPACT_COMBINED_STATION_SOLO_SLOT"}else if combined_industry{"FOREST_BOOK_COMBINED_STATION_SOLO_SLOT"}else if compact_station{"FOREST_BOOK_COMPACT_STATION_SOLO_SLOT"}else if normal_station{"FOREST_BOOK_NORMAL_STATION_SOLO_SLOT"}else if normal_plan.is_some(){"FOREST_BOOK_NORMAL_SOLO_SLOT"}else if storage_power{"FOREST_BOOK_STORAGE_SOLO_SLOT"}else if extended{"FOREST_BOOK_EXTENDED_SOLO_SLOT"}else{"FOREST_BOOK_SOLO_SLOT"},compact,compact_station)?};
        let host_slot=if paged_ground&&local_split{
            configured_slot_with_extension("FOREST_BOOK_PAGED_LOCAL_SPLIT_SLOT",global_extended_checkpoint::PAGED_EXTENDED_LOCAL_SPLIT_EXTENSION)?
        }else if paged_ground&&hd_combined_generator{
            configured_slot_with_extension("FOREST_BOOK_PAGED_HOST_SLOT",global_extended_checkpoint::PAGED_EXTENDED_HOST_EXTENSION)?
        }else if local_split{
            if !hd_combined_generator||std::env::var_os("FOREST_BOOK_COMPACT_ROBOT_POWER_V19_HOST_SLOT").is_some(){
                return Err("local split requires original generator selection and exclusive local slot".into());
            }
            configured_slot_with_extension("FOREST_BOOK_COMPACT_LOCAL_SPLIT_SLOT",global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_LOCAL_SPLIT_CHECKPOINT_EXTENSION)?
        }else if hd_combined_generator{
            configured_slot_with_extension("FOREST_BOOK_COMPACT_ROBOT_POWER_V19_HOST_SLOT",
                global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_GENERATOR_V19_CHECKPOINT_EXTENSION)?
        }else if hd_combined_v17{
            configured_slot_with_extension(if robot_power{"FOREST_BOOK_COMPACT_ROBOT_POWER_V17_HOST_SLOT"}else{"FOREST_BOOK_COMPACT_HD_COMBINED_V17_HOST_SLOT"},
                global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_V17_CHECKPOINT_EXTENSION)?
        }else if hd_network{
            configured_slot_with_extension("FOREST_BOOK_COMPACT_HD_V16_HOST_SLOT",global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_V16_CHECKPOINT_EXTENSION)?
        }else if industry_topology_v15{
            configured_slot_with_extension("FOREST_BOOK_COMPACT_INDUSTRY_V15_HOST_SLOT",global_extended_checkpoint::COMPACT_EXTENDED_HOST_V15_CHECKPOINT_EXTENSION)?
        }else if jetpack||compact_solo||storage_power||normal_plan.is_some(){None}else if compact_extended_network{
            configured_slot_with_extension("FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT",global_extended_checkpoint::COMPACT_EXTENDED_HOST_CHECKPOINT_EXTENSION)?
        }else{
            configured_slot(if compact_network{"FOREST_BOOK_COMPACT_HOST_SLOT"}else if extended{"FOREST_BOOK_EXTENDED_HOST_SLOT"}
                else{"FOREST_BOOK_HOST_SLOT"},compact_network,false)?
        };
        if solo_slot.as_deref().zip(host_slot.as_deref()).is_some_and(|(a,b)|same_private_path(a,b)) {
            return Err("Solo and Host need separate explicit new-format slots".into());
        }
        let continue_preference=match std::env::var_os("FOREST_BOOK_CONTINUE_ROLE") {
            None=>None,
            Some(v)=>Some(match v.to_str(){Some("solo")=>SessionRole::Solo,Some("host")=>SessionRole::Host,
                _=>return Err("FOREST_BOOK_CONTINUE_ROLE must be solo or host".into())}),
        };
        if (jetpack||compact_solo||storage_power||normal_plan.is_some()&&!hd_network)&&continue_preference==Some(SessionRole::Host){return Err("The explicitly selected Solo profile only continues its own Solo slot".into());}
        if (industry_topology_v15||hd_network)&&continue_preference==Some(SessionRole::Solo){return Err("selected V15/HD network profile has only its explicit Host continue slot".into());}
        let scope=match std::env::var_os("FOREST_SESSION_NETWORK_SCOPE") {
            None=>TransportScope::LocalOnly,
            Some(value)=>TransportScope::from_label(value.to_str().ok_or("invalid network scope text")?)?,
        };
        if (jetpack||compact_solo||normal_station||hd_sandbox)&&scope!=TransportScope::LocalOnly{
            return Err("explicit Compact/Station Solo does not select a network scope".into());
        }
        let host_ip=match std::env::var_os("FOREST_BOOK_HOST_IP") {
            Some(v)=>v.to_str().ok_or("invalid private host IPv4")?.parse().map_err(|_|"invalid private host IPv4")?,
            // No implicit discovery or public bind for trusted LAN.
            None=>Ipv4Addr::LOCALHOST,
        };
        let host_port=std::env::var("FOREST_BOOK_HOST_PORT").unwrap_or_else(|_|"0".into()).parse().map_err(|_|"invalid fieldbook host port")?;
        let ticket_out=std::env::var_os("FOREST_BOOK_TICKET_OUT").map(|v|unambiguous_private_path(Path::new(&v))).transpose()?;
        if (jetpack||compact_solo||normal_station)&&ticket_out.is_some(){return Err("explicit Compact/Station Solo cannot publish a host invitation".into());}
        if let Some(path)=&ticket_out {
            if checkpoint_extension(path)||[solo_slot.as_deref(),host_slot.as_deref()].into_iter().flatten().any(|slot|same_private_path(slot,path)) {
                return Err("private host invitation output must not alias a checkpoint slot".into());
            }
        }
        let robot_track_source=(robot_tracks||hd_combined_v17).then(||VerifiedRobotTrackSource::verify(root)).transpose()?;
        let robot_track_profile=robot_track_source.as_ref().map(|s|s.profile().clone());
        let generator_terms=(gas_generator||hd_combined_generator).then(||global_extended_checkpoint::load_verified_generator_terms(root)).transpose()?;
        let mut owner=Self {root:root.to_owned(),product:None,pending_product_launch:None,loading_epoch:None,deferred_entry:None,product_host_resume:None,product_host_generation:0,product_invitation_path:None,extended,industry,configured_heat,host_fleet,storage_power,robot_power,jetpack,robot_track_profile,generator_terms,robot_track_source,equipment_v9,equipment_v10,remote_breath_v11,remote_tools_v13,industry_view_v14,industry_topology_v15,normal_plan,normal_station,compact_station,combined_industry,station_wait:None,compact_solo,compact_network,compact_extended_network,hd_sandbox,hd_network,hd_combined_v17,hd_combined_generator,local_split,hd_remote_movement,paged_ground,generation_v2,hd_wait:None,direction,heading,spawn_frame,solo_slot,host_slot,continue_preference,
            continue_candidate:None,continue_choice_available:false,continue_choice_generation:0,continue_choice_open:None,slot_checked_at:None,fresh_solo:ForestFreshRole::Unavailable,fresh_host:ForestFreshRole::Unavailable,host_ip,host_port,scope,ticket_out,issued_host_ticket:false,active_slot:None,waiting_guest:false,
            discard_confirm:None,suppress_input:true,purchase:None,local_purchase:None,purchase_in_flight:false,jetpack_queued:None,jetpack_in_flight:None,guest_queued:None,guest_pending:None,guest_queue_rejected:false,camera_layers:Some(None)};
        owner.refresh_candidate();
        Ok(owner)
    }
    /// The one dormant normal product owns typed approval/slots instead of
    /// environment keys. Both Home role buttons use their actual private
    /// fixed paths, then the existing role-specific constructors and wait.
    pub(super) fn configured_product(startup:product_startup::ProductStartup,direction:DVec3,heading:DVec3,spawn_frame:LocalFrame,
        normal_plan:preview_world_support::NormalHomebasePlan,tracks:VerifiedRobotTrackSource,generator:FrozenGasGeneratorTerms,
        launch:forest_product_entry::NativeProductLaunch)->Result<Self,String>{
        let root=startup.asset_root().to_owned();
        if !tracks.matches_root(&root)||!tracks.current(){return Err("actual product Tracks source differs".into());}
        let product=native_product_roles::ProductRoles::new(startup,generator)?;
        // Unrelated malformed local slot cannot block an independently
        // selected Guest or other valid role. Its read stays Unavailable;
        // the chosen exact slot is independently revalidated before start.
        let solo_slot=match product.slot(SessionRole::Solo){Ok(product_startup::ProductSlot::Fresh(p)|product_startup::ProductSlot::Continue(p))=>Some(p),_=>None};
        let host_slot=match product.slot(SessionRole::Host){Ok(product_startup::ProductSlot::Fresh(p)|product_startup::ProductSlot::Continue(p))=>Some(p),_=>None};
        let mut owner=Self{root,product:Some(product),pending_product_launch:Some(launch),loading_epoch:None,deferred_entry:None,product_host_resume:None,product_host_generation:0,product_invitation_path:None,extended:true,industry:true,configured_heat:true,host_fleet:true,storage_power:false,robot_power:true,jetpack:false,
            robot_track_profile:Some(tracks.profile().clone()),generator_terms:Some(generator),robot_track_source:Some(tracks),equipment_v9:false,equipment_v10:true,
            remote_breath_v11:true,remote_tools_v13:true,industry_view_v14:false,industry_topology_v15:false,normal_plan:Some(normal_plan),
            normal_station:false,compact_station:false,combined_industry:false,station_wait:None,compact_solo:false,compact_network:false,compact_extended_network:true,
            hd_sandbox:false,hd_network:true,hd_combined_v17:true,hd_combined_generator:true,local_split:false,hd_remote_movement:false,paged_ground:true,generation_v2:false,hd_wait:None,direction,heading,spawn_frame,solo_slot,host_slot,
            continue_preference:None,continue_candidate:None,continue_choice_available:false,continue_choice_generation:0,continue_choice_open:None,slot_checked_at:None,
            fresh_solo:ForestFreshRole::Unavailable,fresh_host:ForestFreshRole::Unavailable,host_ip:Ipv4Addr::LOCALHOST,host_port:0,scope:TransportScope::LocalOnly,
            ticket_out:None,issued_host_ticket:false,active_slot:None,waiting_guest:false,discard_confirm:None,suppress_input:true,purchase:None,local_purchase:None,
            purchase_in_flight:false,jetpack_queued:None,jetpack_in_flight:None,guest_queued:None,guest_pending:None,guest_queue_rejected:false,camera_layers:Some(None)};
        owner.refresh_candidate();Ok(owner)
    }
    pub(super) fn product_enabled(&self)->bool{self.product.is_some()}
    fn select_product_role(&mut self,role:SessionRole){
        let Some(p)=self.product.as_mut()else{return;};p.select(role);
        let solo=role==SessionRole::Solo;
        self.storage_power=solo;self.jetpack=solo;self.normal_station=solo;self.compact_station=solo;self.combined_industry=solo;
        self.generator_terms=Some(p.generator());self.robot_power=true;self.host_fleet=!solo;self.equipment_v10=!solo;
        self.remote_breath_v11=!solo;self.remote_tools_v13=!solo;self.compact_extended_network=!solo;self.hd_network=!solo;self.hd_combined_v17=!solo;self.hd_combined_generator=!solo;
    }
    fn reset_product_home(&mut self){
        if let Some(product)=self.product.as_mut(){
            product.clear();self.product_host_resume=None;self.product_invitation_path=None;
            self.scope=TransportScope::LocalOnly;self.host_ip=Ipv4Addr::LOCALHOST;self.host_port=0;
            self.storage_power=false;self.jetpack=false;self.normal_station=false;self.compact_station=false;self.combined_industry=false;
            self.generator_terms=Some(product.generator());self.robot_power=true;self.host_fleet=true;self.equipment_v10=true;self.remote_breath_v11=true;self.remote_tools_v13=true;
            self.compact_extended_network=true;self.hd_network=true;self.hd_combined_v17=true;self.hd_combined_generator=true;
        }
    }
    fn check_product_role(&self,world:&World,play:&NativeSessionPlay)->Result<(),String>{
        self.product.as_ref().map_or(Ok(()),|p|p.check_actual(world,play))
    }
    pub(super) fn extended_enabled(&self)->bool {self.extended}
    pub(super) fn hd_network_enabled(&self)->bool{self.hd_network}
    pub(super) fn hd_combined_v17_enabled(&self)->bool{self.hd_combined_v17}
    pub(super) fn hd_remote_movement_enabled(&self)->bool{self.hd_network&&self.hd_remote_movement}
    pub(super) fn industry_enabled(&self)->bool {self.industry}
    pub(super) fn normal_station_enabled(&self)->bool{self.normal_station||self.hd_combined_v17}
    pub(super) fn jetpack_enabled(&self)->bool{self.jetpack||self.hd_combined_v17}
    pub(super) fn generator_terms(&self)->Option<FrozenGasGeneratorTerms>{self.generator_terms}
    pub(super) fn take_robot_track_source(&mut self)->Result<Option<VerifiedRobotTrackSource>,String>{
        let source=self.robot_track_source.take();
        if source.as_ref().map(VerifiedRobotTrackSource::profile)!=self.robot_track_profile.as_ref(){
            return Err("actual selected original robot source missing or already consumed".into());
        }Ok(source)
    }

    fn solo_only(&self)->bool{if self.product.as_ref().is_some_and(|p|p.selected().is_none()){return false;}self.jetpack||self.hd_sandbox||self.compact_solo||self.storage_power||self.normal_plan.is_some()&&!self.hd_network}
    fn selected_jetpack_slot(&self,slot:&OwnedSlot,role:SessionRole)->bool{
        self.jetpack&&role==SessionRole::Solo&&slot.path.extension().and_then(|v|v.to_str())==Some(if self.paged_ground{global_extended_checkpoint::PAGED_EXTENDED_SOLO_EXTENSION}else{selected_slot_extension(false,self.compact_station)})
            &&self.solo_slot.as_deref().is_some_and(|p|same_private_path(p,&slot.path))
    }
    fn compact_enabled(&self)->bool{self.compact_solo||self.compact_network}
    fn selected_compact_slot(&self,slot:&OwnedSlot,role:SessionRole)->bool{
        self.compact_enabled()&&slot.path.extension().and_then(|v|v.to_str())==Some(selected_slot_extension(true,false))
            &&(match role{
                SessionRole::Solo=>self.solo_slot.as_deref(),
                SessionRole::Host if self.compact_network=>self.host_slot.as_deref(),
                _=>None,
            }).is_some_and(|p|same_private_path(p,&slot.path))
    }
    fn compact_extended_enabled(&self)->bool{self.compact_station||self.compact_extended_network}
    fn selected_compact_extended_network_slot(&self,slot:&OwnedSlot,role:SessionRole)->bool{
        if !self.compact_extended_network{return false;}
        let (path,extension)=match role{
            SessionRole::Host if self.paged_ground&&self.local_split=>(self.host_slot.as_deref(),global_extended_checkpoint::PAGED_EXTENDED_LOCAL_SPLIT_EXTENSION),
            SessionRole::Host if self.paged_ground=>(self.host_slot.as_deref(),global_extended_checkpoint::PAGED_EXTENDED_HOST_EXTENSION),
            SessionRole::Host if self.local_split=>(self.host_slot.as_deref(),global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_LOCAL_SPLIT_CHECKPOINT_EXTENSION),
            SessionRole::Host if self.hd_combined_generator=>(self.host_slot.as_deref(),global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_GENERATOR_V19_CHECKPOINT_EXTENSION),
            SessionRole::Host if self.hd_combined_v17=>(self.host_slot.as_deref(),global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_COMBINED_V17_CHECKPOINT_EXTENSION),
            SessionRole::Host if self.hd_network=>(self.host_slot.as_deref(),global_extended_checkpoint::COMPACT_EXTENDED_HOST_HD_V16_CHECKPOINT_EXTENSION),
            SessionRole::Host if self.industry_topology_v15=>(self.host_slot.as_deref(),global_extended_checkpoint::COMPACT_EXTENDED_HOST_V15_CHECKPOINT_EXTENSION),
            SessionRole::Solo if !self.industry_topology_v15&&!self.hd_network=>(self.solo_slot.as_deref(),global_extended_checkpoint::COMPACT_EXTENDED_CHECKPOINT_EXTENSION),
            SessionRole::Host=>(self.host_slot.as_deref(),global_extended_checkpoint::COMPACT_EXTENDED_HOST_CHECKPOINT_EXTENSION),
            _=>return false,
        };
        slot.path.extension().and_then(|v|v.to_str())==Some(extension)&&path.is_some_and(|p|same_private_path(p,&slot.path))
    }
    fn selected_generation_matches(&self,profile:&global_save_adapter::GlobalSaveProfile)->bool{
        self.product.is_some()||generation_matches(self.generation_v2,profile.selected_size().map(|size|size.version()))
    }
    fn matching_compact_selection(&self,play:&NativeSessionPlay)->bool{
        self.selected_generation_matches(play.bridge.profile())&&play.bridge.local_split_selected()==self.local_split&&play.bridge.paged_ground_selected()==self.paged_ground&&play.bridge.compact_tool_only_profile().is_some()==self.compact_enabled()
            &&play.bridge.compact_network_selected()==(self.compact_network&&play.bridge.role()!=SessionRole::Solo)
            &&play.bridge.jetpack_solo_selected()==self.jetpack
            &&play.bridge.compact_extended_selected()==self.compact_extended_enabled()
            &&play.bridge.compact_extended_network_selected()==(self.compact_extended_network&&play.bridge.role()!=SessionRole::Solo)
            &&play.bridge.hd_network_scene_selection().is_some()==self.hd_network
            &&(!self.hd_network||play.bridge.role()!=SessionRole::Solo)
            &&play.bridge.hd_combined_network_terms().is_some()==self.hd_combined_v17
            &&(if self.hd_combined_generator{self.generator_terms.and_then(|t|t.frozen_identity_bytes().ok()).as_deref()
                .is_some_and(|terms|play.bridge.hd_combined_generator_terms()==Some(terms))}
                else{play.bridge.hd_combined_generator_terms().is_none()})
            &&play.bridge.industry_topology_selected()==(self.industry_topology_v15||self.hd_combined_v17)
            &&(!self.industry_topology_v15||play.bridge.role()!=SessionRole::Solo)
            &&(!self.compact_solo||play.bridge.role()==SessionRole::Solo)
    }
    fn selected_station_slot(&self,slot:&OwnedSlot)->bool{
        self.normal_station&&slot.path.extension().and_then(|v|v.to_str())==Some(if self.paged_ground{global_extended_checkpoint::PAGED_EXTENDED_SOLO_EXTENSION}else{selected_slot_extension(false,self.compact_station)})
            &&self.solo_slot.as_deref().is_some_and(|p|same_private_path(p,&slot.path))
    }
    fn matching_extended_selection(&self,actual:&global_extended_owner::ExtendedSessionOwner)->bool{
        actual.paged_ground_enabled()==self.paged_ground&&actual.compact_storage_enabled()==self.compact_extended_enabled()&&actual.combined_station_industry_enabled()==(self.combined_industry||self.hd_combined_v17)
            &&actual.jetpack_selected()==(self.jetpack||self.hd_combined_v17)
            &&actual.robot_track_profile()==self.robot_track_profile.as_ref()
            &&actual.generator_terms()==self.generator_terms
            &&actual.robot_power_enabled()==self.robot_power
            &&actual.fleet_profile().is_none_or(|p|p.energy_free_players()==self.robot_power)
            &&actual.hd_network_scene_selection().is_some()==self.hd_network
            &&(!self.hd_combined_v17||actual.station_selection().is_some()&&actual.storage_power_enabled()
                &&actual.fleet_profile().is_some()&&actual.industry().is_some())
            &&(!self.normal_station||actual.station_selection().is_some()&&actual.storage_power_enabled()==self.combined_industry
                &&actual.industry().is_some()==self.combined_industry)
    }
    /// Exactly the selected private role path's metadata, no file content or
    /// directory inventory. A valid absent slot permits Fresh; a nonempty
    /// regular exact slot permits only offered Continue and still needs the
    /// actual typed checkpoint loader. Never infer a different role/profile.
    fn read_role_slot(&self,role:SessionRole)->(ForestFreshRole,Option<PathBuf>){
        use ForestFreshRole as R;
        if let Some(product)=&self.product{return match product.slot(role){
            Ok(product_startup::ProductSlot::Fresh(_))=>(R::Ready,None),Ok(product_startup::ProductSlot::Continue(path))=>(R::Occupied,Some(path)),
            Ok(product_startup::ProductSlot::GuestOnly)=>(R::Unsupported,None),Err(_)=>(R::Unavailable,None),
        };}
        let selected=match role{
            SessionRole::Solo if self.industry_topology_v15||self.hd_network=>return (R::Unsupported,None),
            SessionRole::Solo if self.hd_sandbox=>return (R::Ready,None),
            SessionRole::Solo=>self.solo_slot.as_ref(),
            SessionRole::Host if !self.solo_only()=>self.host_slot.as_ref(),
            _=>return (R::Unsupported,None),
        };
        let Some(selected)=selected else{return (R::Unconfigured,None);};
        // Missing explicit invitation configuration means Host cannot start
        // OR resume. Its private invitation contents are never polled/read.
        if role==SessionRole::Host&&!self.local_split&&self.ticket_out.is_none(){return (R::InvitationMissing,None);}
        let Ok(path)=unambiguous_private_path(selected)else{return (R::Unavailable,None);};
        if !same_private_path(selected,&path){return (R::Unavailable,None);}
        let slot=OwnedSlot{path,already_owned:false,lease:None};
        if self.compact_enabled()&&!self.selected_compact_slot(&slot,role)
            ||self.compact_extended_network&&!self.selected_compact_extended_network_slot(&slot,role)
            ||self.normal_station&&!self.selected_station_slot(&slot)
            ||self.jetpack&&!self.selected_jetpack_slot(&slot,role){return (R::Unavailable,None);}
        match std::fs::symlink_metadata(&slot.path){
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(R::Ready,None),
            Ok(m) if m.file_type().is_file()&&!m.file_type().is_symlink()&&m.len()>0=>{
                #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if m.file_attributes()&0x400!=0{return (R::Unavailable,None);}}
                if !std::fs::canonicalize(&slot.path).is_ok_and(|p|same_private_path(&p,&slot.path)){return (R::Unavailable,None);}
                (R::Occupied,Some(slot.path))
            }
            _=>(R::Unavailable,None),
        }
    }
    fn available_continue_slot(&self,role:SessionRole)->Option<PathBuf>{self.read_role_slot(role).1}
    fn can_continue(&self)->bool{self.continue_candidate.is_some()||self.continue_choice_available}
    fn refresh_candidate(&mut self) {
        let (fresh_solo,solo)=self.read_role_slot(SessionRole::Solo);
        let (fresh_host,host)=self.read_role_slot(SessionRole::Host);
        self.fresh_solo=fresh_solo;self.fresh_host=fresh_host;self.slot_checked_at=Some(Instant::now());
        self.continue_choice_available=solo.is_some()&&host.is_some()&&self.continue_preference.is_none();
        if !self.continue_choice_available{self.continue_choice_open=None;}
        self.continue_candidate=match (solo,host) {
            (Some(p),None)=>Some((SessionRole::Solo,p)),
            (None,Some(p))=>Some((SessionRole::Host,p)),
            (Some(s),Some(h))=>match self.continue_preference {Some(SessionRole::Solo)=>Some((SessionRole::Solo,s)),
                Some(SessionRole::Host)=>Some((SessionRole::Host,h)),_=>None},
            _=>None,
        };
    }
    pub(super) fn consume_input_barrier(&mut self)->bool {std::mem::take(&mut self.suppress_input)}
    pub(super) fn take_purchase(&mut self,play:&NativeSessionPlay)->Option<ShopAction> {
        if play.bridge.role()!=SessionRole::Guest{return None;}
        let action=self.purchase.take();
        if play.bridge.role()==SessionRole::Guest&&action.is_some(){
            // Revalidate the exact clicked generation/binding immediately
            // before the one actual dispatched UI order. Never let a queued
            // click become a different selection after rejoin or refresh.
            let current=GuestShopBinding::current(play).zip(play.controls.guest_equipped_tool(&play.bridge).map(|(eq,_,_)|eq));
            let queued=self.guest_queued.take().map(|q|(q.binding,q.equipped));
            if !guest_shop_available(play)||queued.is_none()||queued!=current||self.guest_pending.is_some(){
                self.purchase_in_flight=false;self.guest_queue_rejected=true;return None;
            }
        }
        self.purchase_in_flight=action.is_some();
        action
    }
    pub(super) fn local_purchase_pending(&self)->bool{self.local_purchase.is_some()}
    pub(super) fn jetpack_purchase_pending(&self)->bool{self.jetpack_queued.is_some()}
    pub(super) fn any_local_purchase_pending(&self)->bool{self.local_purchase_pending()||self.jetpack_purchase_pending()}
    pub(super) fn local_purchase_owner_ready(&self,actual:Option<&global_extended_owner::ExtendedSessionOwner>)->bool{
        !self.extended||actual.is_some_and(|o|o.fault().is_none()&&self.matching_extended_selection(o))
    }
    pub(super) fn take_local_purchase(&mut self,play:&NativeSessionPlay,extended_ok:bool)->Option<ShopAction>{
        let queued=self.local_purchase.as_ref()?;
        let owner_valid=extended_ok&&queued.current_owner(play);
        let offer_valid=queued.current_offer(play);
        LocalQueuedShop::take_ready(&mut self.local_purchase,&mut self.purchase_in_flight,Instant::now(),true,owner_valid,offer_valid)
    }
    fn local_purchase_stop(&self,world:&World,now:Instant)->Option<LocalPurchaseStop>{
        if !self.any_local_purchase_pending(){return None;}
        let visible=world.get_resource::<FieldState>().is_some_and(|s|!s.is_hidden()&&s.page==Page::Shop);
        let play=world.get_resource::<NativeSessionPlay>();
        let actual=world.get_resource::<global_extended_owner::ExtendedSessionOwner>();
        if let Some(queued)=self.local_purchase.as_ref(){
            return queued.stop_reason(now,visible,self.local_purchase_owner_ready(actual)&&play.is_some_and(|p|queued.current_owner(p)),play.is_some_and(|p|queued.current_offer(p)));
        }
        let queued=self.jetpack_queued.as_ref()?;
        local_unsent_stop(queued.deadline,now,visible,self.local_purchase_owner_ready(actual)&&play.zip(actual).is_some_and(|(p,a)|queued.current_owner(p,a)),
            play.zip(actual).is_some_and(|(p,a)|queued.current_offer(p,a)))
    }
    // Calculate while the real owner is still immutably available, before
    // its optional borrowed JetpackStep is produced by the canonical tick.
    pub(super) fn jetpack_purchase_preflight(&self,play:&NativeSessionPlay,actual:Option<&global_extended_owner::ExtendedSessionOwner>)->bool{
        (self.jetpack||self.hd_combined_v17)&&self.local_purchase_owner_ready(actual)&&self.jetpack_queued.as_ref().zip(actual).is_some_and(|(q,a)|q.current_owner(play,a)&&q.current_offer(play,a))
    }
    pub(super) fn take_jetpack_purchase(&mut self,ready:bool)->bool{
        if self.purchase_in_flight||self.local_purchase.is_some(){return false;}
        QueuedJetpack::take_ready(&mut self.jetpack_queued,&mut self.jetpack_in_flight,Instant::now(),ready)
    }
    pub(super) fn cancel_unsent_guest_purchase(&mut self){
        if self.guest_queued.take().is_some(){self.purchase=None;}
    }
    fn host_request(&mut self, port:u16, resume:Option<(PathBuf,u64)>)->Result<NativeSessionRequest,String> {
        if self.local_split{return Err("local split never opens a LAN listener or issues an invitation".into());}
        if let Some(product)=self.product.as_mut(){return product.host_request(SocketAddrV4::new(self.host_ip,port),self.scope,resume);}
        if self.jetpack{return Err("Selected V7 Jetpack: local Solo only".into());}
        if self.compact_solo{return Err("Compact-Solo-Kandidat: kein Host/Koop-Profil.".into());}
        if self.normal_plan.is_some()&&!self.hd_network{return Err("Original-Homebase/HD-Welt: aktuell nur lokales Solo zu Fuss; Host erst mit eigener bestaetigter HD-Kollision.".into());}
        if self.storage_power{return Err("Speicherstrom-Profil: nur lokales Solo; Host mit explizitem STORAGE_POWER=0 neu starten.".into());}
        let address=SocketAddrV4::new(self.host_ip,port);
        self.scope.validate_bind(address)?;
        let original=self.ticket_out.as_ref().ok_or("FOREST_BOOK_TICKET_OUT muss auf eine neue private Einladungsdatei zeigen.")?;
        let ticket_out=if !self.issued_host_ticket {absent_slot(original)?;original.clone()}
            else {
                // The user explicitly chose this private directory. After a successful
                // host lifetime use a new bounded sibling, never rewrite its capability.
                let name=original.file_name().and_then(|v|v.to_str()).ok_or("invalid configured invitation name")?;
                let mut fresh=None;
                for number in 1..=64 {
                    let candidate=unambiguous_private_path(&original.with_file_name(format!("{name}.join-{number:02}")))?;
                    if checkpoint_extension(&candidate)||[self.solo_slot.as_deref(),self.host_slot.as_deref()].into_iter().flatten().any(|slot|same_private_path(slot,&candidate)) {continue;}
                    match std::fs::symlink_metadata(&candidate) {
                        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{fresh=Some(candidate);break;}
                        Ok(_)=>continue,
                        Err(_)=>return Err("Private Einladungsdatei kann nicht sicher geprueft werden.".into()),
                    }
                }
                fresh.ok_or("Keine freie private Einladungsdatei; neuen expliziten Namen waehlen.")?
            };
        // open_typed still publishes with create_new: a concurrent claimant
        // cannot turn the check above into overwrite authority.
        Ok(NativeSessionRequest::Host {address,scope:self.scope,resume,ticket_out:Some(ticket_out)})
    }
}

pub(super) fn install(app:&mut App) {
    native_language::install(app).expect("invalid explicit private Forest language preference");
    register(app);
    if native_station::autoproof::requested(){
        let (root,slot,size)={
            let owner=app.world().resource::<NativeBookController>();
            let selected=app.world().resource::<NativePlanetSelection>();
            assert!(owner.product.is_none()&&owner.generation_v2&&owner.normal_station&&owner.compact_station&&owner.combined_industry
                &&owner.paged_ground&&owner.robot_power&&owner.generator_terms.is_some()&&owner.solo_only()
                &&owner.scope==TransportScope::LocalOnly&&!owner.hd_sandbox&&!owner.hd_network&&!owner.hd_combined_v17&&!owner.local_split
                &&!selected.guest_bootstrap_only&&selected.bootstrap_join.is_none()&&selected.selected.version()==2,
                "native startup proof requires exact actual private V2 Solo controller");
            (owner.root.clone(),owner.solo_slot.clone().expect("native startup proof private V2 slot"),selected.selected.size().key())
        };
        native_station::autoproof::install(app,&root,&slot,size).expect("invalid actual native startup proof selection");
    }
}
/// Read-only phase snapshot for the opt-in proof driver. No extra asset
/// requests or repeated physical scans; these flags are the actual owner.
pub(crate) fn autoproof_phase(world:&World)->(&'static str,bool,bool){
    let Some(owner)=world.get_resource::<NativeBookController>()else{return ("no_controller",false,false);};
    let phase=if owner.deferred_entry.is_some(){"deferred_cover"}
        else{match owner.station_wait.as_ref(){
            Some(StationStartWait::Sources{..})=>"detached_station_sources",
            Some(StationStartWait::Quarantine{..})=>"station_quarantine",
            None if owner.active_slot.is_some()=>"released_slot",
            None=>"no_station_owner",
        }};
    (phase,owner.loading_epoch.is_some(),owner.active_slot.is_some())
}
/// Diagnostic read only. Reuses all actual current native save-read gates
/// without saving or granting a second authority.
pub(crate) fn autoproof_current(world:&World,slot:&Path,size:&str)->bool{
    autoproof_current_owned(world,slot,size,false)
}
/// Diagnostic-only: same exact current authority checks for the proof
/// after real Save or actual cold Continue, never grants write authority.
pub(crate) fn autoproof_current_owned(world:&World,slot:&Path,size:&str,already_owned:bool)->bool{
    let (Some(owner),Some(play),Some(actual),Some(fleet))=(world.get_resource::<NativeBookController>(),world.get_resource::<NativeSessionPlay>(),
        world.get_resource::<global_extended_owner::ExtendedSessionOwner>(),world.get_resource::<fleet::Fleet>())else{return false;};
    if !owner.generation_v2||!owner.normal_station||!owner.active_slot.as_ref().is_some_and(|s|s.already_owned==already_owned&&s.path==slot)
        ||owner.station_wait.is_some()||owner.loading_epoch.is_some()||play.bridge.role()!=SessionRole::Solo||!owner.selected_generation_matches(play.bridge.profile())
        ||!play.bridge.profile().selected_size().is_some_and(|p|p.version()==2&&p.size().key()==size)
        ||fleet.seated()||fleet.garage_open()||!play.bridge.economy().is_some_and(|e|!e.sandbox()&&e.persistence_terms().0.to_bits()==500_000f64.to_bits())
        ||!actual.station_read(&play.bridge).is_ok_and(|r|global_extended_checkpoint::station::StationAuthorityRead::paid_stage(&r)==global_extended_checkpoint::station::StationStage::Base)
        ||!fleet.garage_ledger().is_ok_and(|g|g.owned().iter().all(|v|!*v)){return false;}
    normal_save_ready(world,owner,play)
}
/// Same actual Fieldbook and selected local language owner. This is a typed
/// future product install prerequisite, not a new role selector or launch.
pub(super) fn install_product(app:&mut App,file:product_startup::ProductPreferenceFile)->Result<(),String>{
    native_language::install_product(app,file)?;
    register(app);
    Ok(())
}
fn register(app:&mut App) {
    let owner=app.world().resource::<NativeBookController>();
    let selected=app.world().get_resource::<NativePlanetSelection>();
    let guest_only=selected.is_some_and(|p|p.guest_bootstrap_only);
    let initial=ForestBookAccess {can_continue:!owner.local_split&&!guest_only&&owner.can_continue(),
        fresh_solo:if guest_only{ForestFreshRole::Unsupported}else{owner.fresh_solo},
        fresh_host:if guest_only{ForestFreshRole::Unsupported}else{owner.fresh_host},can_join_file:!owner.local_split&&!owner.solo_only(),..default()};
    let size_read=selected.map(|p|p.ui_read(true));
    let data=BookData {port_suggestion:owner.host_port.to_string(),..default()};
    if let Some(size)=size_read{app.insert_resource(size);}
    app.insert_resource(initial).insert_resource(data)
        .init_resource::<cozy_menu::ForestPadTransitionLock>()
        .init_resource::<graphics_status::GraphicsReadCache>()
        .init_resource::<tutorial::StarterTutorial>()
        .add_plugins((UiLunexPlugins,TabNavigationPlugin,cozy_menu::FieldbookPlugin))
        // Process actual typed messages from the prior UI pass before gameplay
        // input. Escape also releases local capture on its own frame.
        .add_systems(PreUpdate,book_intents.after(bevy::input::InputSystems))
        .add_systems(Update,open_book_key.run_if(|s:Option<Res<cozy_menu::loading::LoadingScreen>>|s.is_none_or(|s|!s.blocks_input())).before(native_session_input))
        .add_systems(Update,book_sync.after(native_session_dispatch).after(finish_native_extended_frame).before(GlobalStreamingRenderSet))
        .add_systems(PostUpdate,book_visibility.in_set(NativeBookVisibilityReady).after(native_object_scene).after(native_owner_trees::NativeOwnerTreeReadReady)
            .after(native_fleet::NativeFleetWoodReady).before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    // The existing visual profile was installed before this caller. Keep the
    // real reduced-motion toggle identical to its actual initial water/UI flag.
    let quiet=app.world().get_resource::<GlobalWaterSettings>().is_some_and(|settings|settings.reduced_motion);
    app.world_mut().resource_mut::<FieldState>().quiet=quiet;
    if let Some(settings)=native_visuals::settings_read(app.world()) {app.insert_resource(settings);}
    native_audio::sync_book_settings(app.world_mut());
    native_interface::install(app);
    native_loading::install(app);
}
fn open_book_key(keys:Res<ButtonInput<KeyCode>>,mut state:ResMut<FieldState>,mut owner:ResMut<NativeBookController>,play:Option<Res<NativeSessionPlay>>,map:Res<native_interface::NativeMapFrame>,settings:Option<Res<control_settings::ControlSettings>>,mut cues:ResMut<native_audio::MenuQueue>,mut pad_lock:ResMut<cozy_menu::ForestPadTransitionLock>,fleet:Option<Res<fleet::Fleet>>,language:Res<cozy_menu::ForestBookLanguage>) {
    // The configured native central map/input owner consumes semantic actions.
    if settings.is_some(){return;}
    if play.as_ref().is_some_and(|p|p.bridge.local_split_selected()) {
        // Escape/Start belong to individual players; F10 opens the explicit
        // shared save/leave/settings sheet. This does not grant P2 a shop or car.
        if state.is_hidden()&&keys.just_pressed(KeyCode::F10){
            state.present(Page::Pause,language.0.text("Gemeinsame Runde: speichern, fortsetzen oder verlassen.","Shared round: save, resume or leave."));
            owner.suppress_input=true;pad_lock.0=true;cues.offer(MenuCue::Activate);
        }
        return;
    }
    if !map.blocks_input() && state.is_hidden() && keys.just_pressed(KeyCode::KeyB)
        && fleet.as_ref().is_none_or(|f|!f.seated()&&!f.garage_open())
        && play.as_ref().is_some_and(|p|workbench_available(p)) {
        if play.as_ref().is_some_and(|p|p.bridge.role()==SessionRole::Guest){state.present_workbench(language.0.text("Gast-Werkbank: bestaetigter Host-Katalog.","Guest workbench: confirmed host catalog."));}
        else{state.present(Page::Pause,language.0.text("Werkbank im Feldbuch oeffnen.","Open the workbench in the fieldbook."));}
        owner.suppress_input=true;
        pad_lock.0=true;
        cues.offer(MenuCue::Activate);
    }
}
/// Accepted central pad modal edge, not synthetic keyboard/button input.
pub(super) fn pad_modal(world:&mut World,pause:bool,shop:bool)->bool {
    if !(pause||shop)||!world.resource::<FieldState>().is_hidden() {
        return false;
    }
    let Some(play)=world.get_resource::<NativeSessionPlay>() else{return false;};
    if !pause&&(!workbench_available(play)||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())){return false;}
    world.resource_scope(|world,mut owner:Mut<NativeBookController>| {
        owner.purchase=None;owner.local_purchase=None;owner.guest_queued=None;owner.jetpack_queued=None;
        owner.suppress_input=true;
        world.resource_mut::<cozy_menu::ForestPadTransitionLock>().0=true;
        release_capture(world);
        let lang=native_language::selected(world);
        if pause {world.resource_mut::<FieldState>().present(Page::Pause,lang.text("Runde pausiert.","Game paused."));}
        else {world.resource_mut::<FieldState>().present_workbench(lang.text("Werkbank.","Workbench."));}
        native_audio::menu_cue(world,MenuCue::Activate);
    });
    true
}
fn release_capture(world:&mut World) {
    if let Some(mut pilot)=world.get_resource_mut::<Pilot>() {pilot.captured=false;}
    let mut cursor=world.query_filtered::<&mut CursorOptions,With<PrimaryWindow>>();
    if let Ok(mut cursor)=cursor.single_mut(world) {cursor.visible=true;cursor.grab_mode=CursorGrabMode::None;}
    if let Some(mut focus)=world.get_resource_mut::<InputFocus>() {focus.clear();}
    if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>() {
        play.queued=None;
        play.revoke_jetpack_input();
        play.shop=false;
    }
}
fn present(world:&mut World,page:Page,notice:impl Into<String>) {
    release_capture(world);
    world.resource_mut::<FieldState>().present(page,notice);
}
// Only the UNSENT local slot reaches this function. Do not clear the
// dispatch/in-flight marker, Guest order IDs, wallet, or confirmed result.
fn finish_local_unsent(world:&mut World,owner:&mut NativeBookController,reason:LocalPurchaseStop){
    let local=owner.local_purchase.take().is_some();let jetpack=owner.jetpack_queued.take().is_some();
    if !local&&!jetpack{return;}
    let notice=reason.notice(native_language::selected(world));
    let visible=world.get_resource::<FieldState>().filter(|s|!s.is_hidden()).map(|s|s.page);
    // Visible results belong to the book, not the persistent core/scene
    // status (which may already explain the actual authority fault).
    if visible.is_none(){
        if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){
            if !play.fatal_visual&&play.bridge.fault().is_none()&&play.status.is_empty(){play.status=notice.to_owned();}
        }
    }
    if visible==Some(Page::Shop){
        release_capture(world);world.resource_mut::<FieldState>().present_workbench(notice);
    }else if visible==Some(Page::Pause){present(world,Page::Pause,notice);}
    native_audio::menu_cue(world,if reason==LocalPurchaseStop::Cancelled{MenuCue::Back}else{MenuCue::Reject});
}
fn hide_book(world:&mut World,owner:&mut NativeBookController) {
    release_capture(world);
    owner.suppress_input=true;
    owner.purchase=None;owner.local_purchase=None;owner.guest_queued=None;owner.jetpack_queued=None;
    // A real local Jetpack result is owned by its actual tick/acceptance lane.
    owner.purchase_in_flight=false;
    // A genuinely sent network order is still owned by the core even after
    // closing the book; do not silently cancel it or its later result cue.
    world.resource_mut::<FieldState>().hide_for_gameplay();
}
fn start(world:&mut World,owner:&mut NativeBookController,request:NativeSessionRequest,slot:Option<OwnedSlot>,guest:bool) -> Result<(),String> {
    crate::global_session_bridge::start_trace(3,"start entered; before deferred cover enqueue");
    if native_loading::input_blocked(world)||world.contains_resource::<NativeSessionPlay>()||owner.hd_wait.is_some()||owner.station_wait.is_some(){
        return Err("A world is already running or loading".into());
    }
    let entry=native_loading::DeferredEntry::enqueue(world,native_loading::route(&request),(request,slot,guest))?;
    crate::global_session_bridge::start_trace(4,"deferred cover entry enqueued");
    owner.loading_epoch=Some(entry.epoch());
    owner.deferred_entry=Some(entry);
    owner.suppress_input=true;
    release_capture(world);
    crate::global_session_bridge::start_trace(5,"start capture released; waiting for cover");
    Ok(())
}
fn start_after_cover(world:&mut World,owner:&mut NativeBookController,request:NativeSessionRequest,mut slot:Option<OwnedSlot>,guest:bool) -> Result<(),String> {
    crate::global_session_bridge::start_trace(8,"inside start_after_cover");
    let lang=native_language::selected(world);
    if world.contains_resource::<NativeSessionPlay>()||world.contains_resource::<global_extended_owner::ExtendedSessionOwner>()
        ||world.contains_resource::<global_extended_owner::GuestIndustryTopologyRead>()||owner.station_wait.is_some()||owner.hd_wait.is_some(){
        return Err("Eine Runde laeuft oder laedt bereits.".into());}
    if owner.local_split!=matches!(&request,NativeSessionRequest::LocalSplit{..}){
        return Err("selected local split request/profile differs".into());
    }
    if let Some(product)=&owner.product{
        let role=match &request{NativeSessionRequest::Solo{..}=>SessionRole::Solo,NativeSessionRequest::Host{..}=>SessionRole::Host,NativeSessionRequest::Guest{..}=>SessionRole::Guest,
            NativeSessionRequest::LocalSplit{..}=>return Err("local split product startup is not approved".into())};
        if product.selected()!=Some(role)||guest!=(role==SessionRole::Guest){return Err("actual product role selection differs".into());}
        let resume=match &request{NativeSessionRequest::Solo{resume}|NativeSessionRequest::Host{resume,..}=>resume.is_some(),_=>false};
        product.check_slot(role,slot.as_ref().map(|s|s.path.as_path()),resume)?;
    }
    if (owner.industry_topology_v15||owner.hd_network)&&matches!(&request,NativeSessionRequest::Solo{..}){
        return Err(lang.text("V15-Industrieprofil: Host oder Gast waehlen; kein Solo-Ersatz.","V15 industry profile: select Host or Guest; no Solo fallback.").into());
    }
    if owner.jetpack{
        let NativeSessionRequest::Solo{resume}=&request else{return Err("V7 Jetpack requires local Solo".into());};
        let selected=slot.as_ref().filter(|s|owner.selected_jetpack_slot(s,SessionRole::Solo)).ok_or("Exact private V7 Jetpack slot required")?;
        if guest{return Err("V7 Jetpack has no Guest role".into());}
        match resume{None if !selected.already_owned=>absent_slot(&selected.path)?,Some((path,_)) if selected.already_owned&&same_private_path(path,&selected.path)&&regular_slot(path)=>{},
            _=>return Err("V7 Jetpack slot/start intent mismatch".into())}
    }
    if owner.compact_enabled(){
        if owner.extended||owner.normal_plan.is_some()||owner.hd_sandbox{
            return Err("Compact-Auswahl stimmt nicht mit der Sitzung ueberein.".into());}
        let (role,resume)=match &request{
            NativeSessionRequest::Solo{resume}=>(SessionRole::Solo,resume.as_ref()),
            NativeSessionRequest::Host{resume,..} if owner.compact_network=>(SessionRole::Host,resume.as_ref()),
            NativeSessionRequest::Guest{..} if owner.compact_network=>(SessionRole::Guest,None),
            _=>return Err("Compact-Solo erlaubt keine Netzwerkrolle.".into()),
        };
        if guest!=(role==SessionRole::Guest){return Err("Compact-Rollenwahl stimmt nicht ueberein.".into());}
        if guest{
            if slot.is_some(){return Err("V12-Gast besitzt keinen Speicherplatz.".into());}
        }else{
            let Some(slot)=slot.as_ref().filter(|s|owner.selected_compact_slot(s,role))else{
                return Err("Nur den exakt ausgewaehlten privaten Compact-Rollenslot verwenden.".into());};
            match resume{
                None if !slot.already_owned=>absent_slot(&slot.path)?,
                Some((path,_)) if slot.already_owned&&same_private_path(path,&slot.path)&&regular_slot(path)=>{},
                _=>return Err("Compact-Speicherplatz oder Rolle stimmt nicht ueberein.".into()),
            }
        }
    }
    if owner.compact_extended_network{
        if !owner.extended||owner.normal_station||owner.normal_plan.is_some()&&!owner.hd_network||owner.hd_sandbox||owner.storage_power||!owner.configured_heat{
            return Err("Compact Extended selection does not match the actual network-compatible owner".into());}
        let (role,resume)=match &request{
            NativeSessionRequest::Solo{resume}=>(SessionRole::Solo,resume.as_ref()),
            NativeSessionRequest::Host{resume,..}|NativeSessionRequest::LocalSplit{resume}=>(SessionRole::Host,resume.as_ref()),
            NativeSessionRequest::Guest{..}=>(SessionRole::Guest,None),
        };
        if guest!=(role==SessionRole::Guest){return Err("Compact Extended role mismatch".into());}
        if guest{
            if slot.is_some(){return Err("Compact Extended Guest has no local checkpoint slot".into());}
        }else{
            let Some(slot)=slot.as_ref().filter(|s|owner.selected_compact_extended_network_slot(s,role))else{
                return Err("Only the exact selected private Compact Extended role slot is allowed".into());};
            match resume{
                None if !slot.already_owned=>absent_slot(&slot.path)?,
                Some((path,_)) if slot.already_owned&&same_private_path(path,&slot.path)&&regular_slot(path)=>{},
                _=>return Err("Compact Extended checkpoint or role mismatch".into()),
            }
        }
    }
    if owner.normal_plan.is_some()&&!owner.hd_sandbox&&!owner.hd_network&&(!owner.extended||owner.industry!=owner.combined_industry||owner.host_fleet
        ||owner.storage_power!=owner.combined_industry||!matches!(&request,NativeSessionRequest::Solo{..})){
        return Err("Original-Homebase/HD-Welt braucht ihr eigenes ausgewaehltes lokales Solo-Profil.".into());
    }
    if owner.storage_power&&(!owner.extended||!owner.industry||!matches!(&request,NativeSessionRequest::Solo{..})){
        return Err("Speicherstrom braucht ein explizites erweitertes Solo-Profil mit echter Industrie und Fleet.".into());
    }
    // Hold the canonical private slot lease before any actual checkpoint load.
    if let Some(slot)=slot.as_mut(){
        if slot.lease.is_some(){return Err("selected slot already reserved".into());}
        slot.lease=Some(native_product_roles::SlotLease::acquire(&slot.path,slot.already_owned)?);
    }
    let Some(art)=world.get_resource::<cozy_menu::Art>() else {return Err("Feldbuch laedt noch.".into())};
    if !art.loaded(world.resource::<AssetServer>()) {return Err("Original-Feldbuchgrafiken laden noch.".into());}
    let fresh_tutorial=!owner.hd_sandbox&&!owner.local_split&&!guest&&matches!(&request,NativeSessionRequest::Solo{resume:None}|NativeSessionRequest::Host{resume:None,..});
    if let Some(mut guide)=world.get_resource_mut::<tutorial::StarterTutorial>(){guide.begin(fresh_tutorial);}
    if owner.hd_combined_v17{
        if crate::fleet_profiles::FleetProfiles::load_for_global(&owner.root,active_world_face_resolution())?.energy_free_players()!=owner.robot_power {
            return Err("selected E288 V17 source changed after startup".into());
        }
        let plan=owner.normal_plan.as_ref().ok_or("actual V17 original normal plan missing")?;
        let expected=owner.robot_track_profile.as_ref().ok_or("actual V17 original Tracks selection missing")?;
        let generator=match (owner.hd_combined_generator,owner.generator_terms){
            (true,Some(terms))=>Some(terms),(false,None)=>None,_=>return Err("actual selected V17/V19 generator role differs".into()),
        };
        let target=owner.product.as_ref().and_then(native_product_roles::ProductRoles::pending_invite_target);
        let startup=native_hd_combined_start::PendingStart::prepare_selected_paged(world,&owner.root,plan,owner.direction,owner.heading,
            expected,request,generator,target,owner.paged_ground)?;
        owner.hd_wait=Some(HdNetworkWait{startup:Some(startup),slot,ticket_out:None,guest,recovery:false,deadline:Instant::now()+STATION_LOAD_LIMIT});
        owner.waiting_guest=guest;owner.suppress_input=true;
        present(world,if guest{Page::Invite}else{Page::Host},lang.text(
            "Originalstation, Industrie und HD-Welt laden. Esc bricht ab (kein Speichern).",
            "Loading original station, industry and HD world. Esc cancels (no save)."));
        return Ok(());
    }
    if owner.hd_network{
        let plan=owner.normal_plan.as_ref().ok_or("actual original selected HD network plan missing")?;
        let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("actual original HD network bank missing")?;
        let prepared=native_hd_network_activation::prepare_homebase(world,&owner.root,plan)?;
        let view=world.resource::<WorldView>();
        let (mut play,extended,ticket_out)=NativeSessionPlay::open_hd_network(request,&owner.root,&view.terrain,&view.layout,
            &view.support,owner.direction,owner.heading,plan,bank,owner.remote_breath_v11,owner.remote_tools_v13)?;
        if !owner.matching_compact_selection(&play)||!play.bridge.hd_network_quarantined()
            ||guest!=(play.bridge.role()==SessionRole::Guest)||guest!=extended.is_none()
            ||guest!=slot.is_none()||guest!=ticket_out.is_none()
            ||extended.as_ref().is_some_and(|o|!owner.matching_extended_selection(o)){
            return Err("actual selected HD network role/owner/slot mismatch".into());
        }
        // Real same canonical Host initial history; Guest refresh follows
        // actual authenticated Welcome/bootstrap, never a guessed mask.
        world.resource_mut::<GlobalStreamRender>().request_snow_pair_reset();
        play.refresh_resident_frost(world.resource::<GlobalStreamRender>())?;
        world.insert_resource(play);
        if let Some(extended)=extended{world.insert_resource(extended);}
        if let Err(e)=native_hd_network_activation::bind_prepared_scene(world,prepared){clear_owner(world,owner);return Err(e);}
        owner.hd_wait=Some(HdNetworkWait{startup:None,slot,ticket_out,guest,recovery:false,deadline:Instant::now()+STATION_LOAD_LIMIT});
        owner.waiting_guest=guest;owner.suppress_input=true;
        present(world,if guest{Page::Invite}else{Page::Host},lang.text(
            "Original-HD-Welt und echter Nahkontakt laden. Esc bricht ab (kein Speichern).",
            "Loading original HD world and verified near contact. Esc cancels (no save)."));
        return Ok(());
    }
    if owner.hd_sandbox{
        if guest||slot.is_some()||owner.extended||owner.solo_slot.is_some()||owner.host_slot.is_some()
            ||!matches!(&request,NativeSessionRequest::Solo{resume:None}){return Err("HD Sandbox ist nur frisch und ohne Speicherplatz startbar.".into());}
        let plan=owner.normal_plan.as_ref().ok_or("Echte Original-HD-Sandbox-Basis fehlt")?;
        let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("Verifizierte HD-Baumbank fehlt")?;
        let view=world.resource::<WorldView>();
        let prepared=native_homebase::PreparedNormalHomebase::prepare(&owner.root,world.resource::<AssetServer>(),plan.clone())?;
        let mut play=NativeSessionPlay::open_hd_sandbox(&owner.root,&view.terrain,&view.layout,&view.support,owner.direction,owner.heading,plan,bank)?;
        let identity=play.bridge.hd_sandbox_world().ok_or("Echte HD-Sandbox-Szenenidentitaet fehlt")?;
        let tag=play.bridge.hd_sandbox_tree_profile_tag().ok_or("Echtes HD-Sandbox-Bankprofil fehlt")?;
        let bytes=play.bridge.hd_sandbox_homebase_selection().ok_or("Echte HD-Sandbox-Basisidentitaet fehlt")?;
        let selected=prepared.bind_selected(identity,bytes)?;
        // Same real resident Frost, before a first owner tick, never a
        // previous career mesh/dirty history as the newly fresh Sandbox.
        world.resource_mut::<GlobalStreamRender>().request_snow_pair_reset();
        play.refresh_resident_frost(world.resource::<GlobalStreamRender>())?;
        world.insert_resource(play);
        if let Err(e)=native_homebase::install_selected(world,selected).and_then(|_|native_owner_trees::bind_verified_solo(world,identity,tag)){
            clear_owner(world,owner);return Err(e);}
        return finish_started(world,owner,None,false);
    }
    if owner.normal_station{
        let plan=owner.normal_plan.as_ref().ok_or("Ausgewaehlter Originalstationsplan fehlt")?;
        let NativeSessionRequest::Solo{resume}=request else{return Err("Originalstation nur als lokales Solo".into());};
        let slot=slot.ok_or("Expliziter privater Originalstations-Solo-Speicherplatz fehlt")?;
        if guest||!owner.selected_station_slot(&slot){
            return Err("Fremder Originalstations-Speicherplatz".into());}
        match &resume{None if !slot.already_owned=>absent_slot(&slot.path)?,Some((path,_)) if slot.already_owned&&same_private_path(path,&slot.path)&&regular_slot(path)=>{},
            _=>return Err("Originalstations-Speicherplatz und Startabsicht stimmen nicht ueberein.".into())}
        let source=native_station_activation::PendingStationSource::prepare_selected_profile_paged(world,&owner.root,plan,owner.direction,owner.heading,
            owner.configured_heat,owner.compact_station,owner.combined_industry,owner.jetpack,owner.robot_track_profile.as_ref(),owner.generator_terms,resume,owner.paged_ground)?;
        if source.robot_power_enabled()!=owner.robot_power||!owner.selected_generation_matches(source.save_profile()){
            return Err("selected E288 station generation/profile changed".into());}
        owner.station_wait=Some(StationStartWait::Sources{source,slot,deadline:Instant::now()+STATION_LOAD_LIMIT});
        owner.suppress_input=true;present(world,Page::Home,if owner.combined_industry{lang.text("Originalstation, Fahrzeug- und Industrie-Modelle laden ... Esc bricht ab (kein Speichern).","Loading original station, vehicle and industry models ... Esc to cancel (no save).")}
            else{lang.text("Originalstation und 15 Fahrzeugmodelle laden ... Esc bricht ab (kein Speichern).","Loading original station and 15 vehicle models ... Esc to cancel (no save).") });
        return Ok(());
    }
    let view=world.resource::<WorldView>();
    if owner.extended {
        if owner.industry&&!native_industry_runtime::originals_ready(world){return Err("Originale Industrie-Assets und echter Gas-Katalog laden noch.".into());}
        let allow_robots=matches!(&request,NativeSessionRequest::Solo {..});
        let witness=native_industry_scene::IndustryRestore {world,home:native_industry_runtime::home_direction(world)?,allow_robots};
        // The detached actual original asset proof and real verified bank are
        // prepared BEFORE a fresh/restored authority is exposed. Neither can
        // self-mint a selected identity; bind only the immutable owner readback.
        let normal=owner.normal_plan.as_ref().map(|plan|->Result<_,String>{
            let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("verifizierte Original-HD-Baumbank fehlt")?;
            if !bank.matches_root(&owner.root)||bank.profile_tag().is_none(){return Err("verifizierte Original-HD-Baumbank ungueltig".into());}
            Ok((plan,bank))
        }).transpose()?;
        let prepared_home=normal.map(|(plan,_)|native_homebase::PreparedNormalHomebase::prepare(&owner.root,world.resource::<AssetServer>(),plan.clone())).transpose()?;
        let NativeExtendedPrepared {play,owner:extended,fleet,guest_fleet,guest_industry,guest_industry_topology,ticket_out}=NativeSessionPlay::open_extended(request,&owner.root,&view.terrain,&view.layout,&view.support,
            owner.direction,owner.heading,owner.industry,owner.configured_heat,owner.host_fleet,owner.storage_power,normal,owner.equipment_v9,owner.equipment_v10,owner.remote_breath_v11,owner.remote_tools_v13,owner.compact_extended_network,owner.industry_view_v14,owner.industry_topology_v15,owner.jetpack,&witness)?;
        if !owner.matching_compact_selection(&play)||guest!=(play.bridge.role()==SessionRole::Guest)
            ||(!guest&&!extended.as_ref().is_some_and(|actual|owner.matching_extended_selection(actual)))
            ||(guest&&extended.is_some())||guest_industry.is_some()!=(guest&&owner.industry_view_v14)
            ||guest_industry_topology.is_some()!=(guest&&owner.industry_topology_v15){
            return Err("Actual extended profile/role/owner differs from selected fieldbook".into());}
        let identity=extended.as_ref().map(global_extended_owner::ExtendedSessionOwner::world_identity);
        let selected_home=prepared_home.map(|prepared|->Result<_,String>{
            let actual=extended.as_ref().ok_or("normaler echter Sitzungsbesitzer fehlt")?;
            let world=actual.world_identity();
            let bytes=actual.normal_homebase_selection().ok_or("normaler Original-Homebase-Profilnachweis fehlt")?;
            let tag=actual.normal_tree_profile_tag().ok_or("normaler HD-Baum-Profilnachweis fehlt")?;
            if play.bridge.extended_world_identity()!=Some(world)||play.normal_tree_tag!=Some(tag){return Err("abweichende normale Szenenidentitaet".into());}
            Ok((prepared.bind_selected(world,bytes)?,world,tag))
        }).transpose()?;
        let is_host=play.bridge.role()==SessionRole::Host;
        world.insert_resource(play);
        if let Some(extended)=extended {world.insert_resource(extended);}
        if let Some(read)=guest_industry{world.insert_resource(read);}
        if let Some(read)=guest_industry_topology{world.insert_resource(read);}
        if let Some((selected,identity,tag))=selected_home{
            let installed=native_homebase::install_selected(world,selected)
                .and_then(|_|native_owner_trees::bind_verified_solo(world,identity,tag));
            if let Err(e)=installed{clear_owner(world,owner);return Err(e);}
        }
        if let Some(fleet)=fleet {
            let attached=identity.ok_or_else(||"actual local fleet requires extended authority".to_owned()).and_then(|id|native_fleet::attach_prepared(world,fleet,id));
            if let Err(e)=attached {
                // No previously active state was replaced, and no new ledger
                // may survive a failed prepared-fleet installation.
                clear_owner(world,owner);
                return Err(e);
            }
        }
        if let Some(profile)=guest_fleet{
            let identity=world.resource::<NativeSessionPlay>().bridge.extended_world_identity();
            let attached=identity.ok_or_else(||"actual authenticated Guest identity missing".to_owned()).and_then(|id|native_fleet::attach_guest_profile(world,profile,id));
            if let Err(e)=attached{clear_owner(world,owner);return Err(e);}
        }
        if let Err(e)=native_industry_runtime::sync_presentations(world){clear_owner(world,owner);return Err(e);}
        if let Some(path)=ticket_out{
            let publish={let play=world.resource::<NativeSessionPlay>();play.controls.private_join_ticket(&play.bridge)
                .and_then(|ticket|write_fieldbook_invitation(&path,ticket,play))};
            if let Err(e)=publish{clear_owner(world,owner);return Err(e);}
        }
        if is_host {owner.issued_host_ticket=true;}
    } else {
        crate::global_session_bridge::start_trace(9,"calling NativeSessionPlay::open_typed");
        let play=NativeSessionPlay::open_typed(request,&owner.root,&view.terrain,&view.layout,&view.support,
            owner.direction,owner.heading,false,true,owner.compact_solo,owner.compact_network)?;
        crate::global_session_bridge::start_trace(10,"NativeSessionPlay::open_typed returned");
        if !owner.matching_compact_selection(&play){
            return Err("Actual compact profile/role differs from selected fieldbook owner".into());
        }
        if play.bridge.role()==SessionRole::Host {owner.issued_host_ticket=true;}
        world.insert_resource(play);
        crate::global_session_bridge::start_trace(11,"direct session inserted into ECS");
    }
    finish_started(world,owner,slot,guest)
}
/// Report only the already released actual selected native owner. The normal
/// original station quarantine owns its independent release path below; it
/// does not pass through finish_started.
fn report_station_qa_release(world:&World,owner:&NativeBookController,slot:Option<&OwnedSlot>){
    if owner.generation_v2&&crate::native_station::qa::enabled(){
        let play=world.resource::<NativeSessionPlay>();
        if let (Some(slot),Some(actual),Some(fleet))=(slot,world.get_resource::<global_extended_owner::ExtendedSessionOwner>(),world.get_resource::<fleet::Fleet>()){
            if play.bridge.role()==SessionRole::Solo&&!play.bridge.station_solo_pending()&&!actual.station_activation_pending(){
                if let (Ok(read),Ok(ledger))=(actual.station_read(&play.bridge),fleet.garage_ledger()){
                    let stage=match global_extended_checkpoint::station::StationAuthorityRead::paid_stage(&read){
                        global_extended_checkpoint::station::StationStage::Base=>0,global_extended_checkpoint::station::StationStage::Workshop=>1,global_extended_checkpoint::station::StationStage::Hangar=>2};
                    crate::native_station::qa::release(actual.world_identity().profile,stage,slot.already_owned,
                        global_extended_checkpoint::station::StationAuthorityRead::balance(&read),ledger.owned(),fleet.seated(),&slot.path);
                }
            }
        }
    }
}
fn finish_started(world:&mut World,owner:&mut NativeBookController,slot:Option<OwnedSlot>,guest:bool)->Result<(),String>{
    crate::global_session_bridge::start_trace(12,"finish_started entered");
    owner.check_product_role(world,world.resource::<NativeSessionPlay>())?;
    // Candidate evidence only; never grant a role or approve a product.
    // The existing role-release source has already been checked above.
    if owner.product.is_none()&&owner.paged_ground&&!owner.local_split{
        if native_product_roles::report_paged_candidate_cohort(world,world.resource::<NativeSessionPlay>()).is_err(){
            eprintln!("E271_CANDIDATE_COHORT unavailable; capture actual released role readback during bundled QA");
        }
    }
    native_audio::begin_session(world);
    crate::global_session_bridge::start_trace(13,"audio started; calling native visuals");
    native_visuals::begin_session(world);
    crate::global_session_bridge::start_trace(14,"native visuals returned");
    native_configured_fx::begin_session(world);
    native_story::begin_session(world);
    crate::global_session_bridge::start_trace(15,"configured effects and story started");
    native_audio::menu_cue(world,MenuCue::Activate);
    report_station_qa_release(world,owner,slot.as_ref());
    owner.active_slot=slot;
    owner.waiting_guest=guest;
    owner.discard_confirm=None;
    owner.suppress_input=true;
    if let Some(mut wet)=world.get_resource_mut::<MeltWetness>() {wet.clear();}
    if guest {let lang=native_language::selected(world);present(world,Page::Invite,if owner.industry_topology_v15{
        lang.text("Bestaetigte Koop-Welt und Original-Industrie-Kollision werden geladen. Esc bricht ab.","Confirming the co-op world and original industry collision. Esc cancels.")
    }else if owner.compact_extended_network&&owner.equipment_v10{
        lang.text("Compact-Extended-Welt und V10-Host-Katalog werden bestaetigt. Bitte warten.","Confirming Compact Extended world and V10 host catalog. Please wait.")
    }else if owner.compact_extended_network{
        lang.text("Compact-Extended-Verbindung wird bestaetigt. Bitte warten.","Confirming Compact Extended connection. Please wait.")
    }else if owner.equipment_v10{
        lang.text("Verbindung und V10-Host-Katalog werden bestaetigt. Bitte warten.","Confirming connection and V10 host catalog. Please wait.")
    }else{lang.text("Verbindung wird bestaetigt. Bitte warten.","Confirming connection. Please wait.")});}
    else {hide_book(world,owner);}
    crate::global_session_bridge::start_trace(16,"finish_started complete");
    Ok(())
}
fn normal_save_ready(world:&World,owner:&NativeBookController,play:&NativeSessionPlay)->bool{
    if owner.hd_combined_v17{
        return !play.bridge.hd_network_quarantined()&&play.bridge.role()==SessionRole::Host&&owner.matching_compact_selection(play)
            &&world.get_resource::<global_extended_owner::ExtendedSessionOwner>().is_some_and(|o|owner.matching_extended_selection(o)
                &&play.bridge.extended_world_identity()==Some(o.world_identity())
                &&native_hd_combined_activation::LiveCheckpointWitness::new(world,play,o).is_ok())
            &&world.get_resource::<Pilot>().zip(world.get_resource::<GlobalStreamRender>()).is_some_and(|(pilot,stream)|
                normal_body_current(play,pilot,stream,world.get_resource::<GlobalDecorBridge>(),world.get_resource::<VerifiedOwnerTreeBank>(),
                    world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),world.get_resource::<native_fleet::NativeFleetFrame>(),world.get_resource::<fleet::Fleet>(),
                    world.get_resource::<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>(),world.get_resource::<native_fleet::NativeFleetOriginals>()));
    }
    if owner.hd_network{
        return !play.bridge.hd_network_quarantined()&&play.bridge.role()==SessionRole::Host
            &&owner.matching_compact_selection(play)
            &&world.get_resource::<global_extended_owner::ExtendedSessionOwner>().is_some_and(|o|owner.matching_extended_selection(o)&&play.bridge.extended_world_identity()==Some(o.world_identity()))
            &&native_hd_network_activation::current_local_foot(world,play).is_some();
    }
    let Some(plan)=owner.normal_plan.as_ref()else{return play.normal_tree_tag.is_none();};
    let Some((actual,pilot,stream))=world.get_resource::<global_extended_owner::ExtendedSessionOwner>()
        .zip(world.get_resource::<Pilot>()).zip(world.get_resource::<GlobalStreamRender>()).map(|((a,p),s)|(a,p,s))else{return false;};
    if play.fatal_visual||play.bridge.fault().is_some()||actual.fault().is_some()||!play.history_ready||!play.snow_ready
        ||!stream.observers_ready()||play.object_scene_frame!=Some(pilot.frame)||play.object_stamp.is_none()
        ||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=play.object_stamp
        ||play.bridge.guest_session()!=play.object_guest_session
        ||actual.normal_tree_profile_tag()!=play.normal_tree_tag||play.normal_tree_tag.is_none()
        ||actual.normal_homebase_selection().is_none()
        ||!world.get_resource::<WorldView>().is_some_and(|v|v.center.is_some())
        ||native_homebase::ready_plan(world,&play.bridge)!=Some(plan){return false;}
    if owner.normal_station&&(!owner.matching_extended_selection(actual)||!native_robots::RobotModels::matches_support_profile(world,actual.robot_track_profile())
        ||!native_industry_scene::generator_profile_matches(world,play.bridge.profile().identity(),actual.generator_terms())||play.bridge.station_solo_pending()||actual.station_activation_pending()||play.bridge.station_solo_world()!=Some(actual.world_identity())
        ||!world.get_resource::<WorldView>().is_some_and(|v|actual.station_read(&play.bridge).is_ok_and(|r|
            v.support.normal_vehicle_support_ready(plan,global_extended_checkpoint::station::StationAuthorityRead::paid_stage(&r).paid_wings().len()))
            &&(!owner.combined_industry||native_station::combined_live_ready(world,v,play,actual)))) {return false;}
    normal_body_current(play,pilot,stream,world.get_resource::<GlobalDecorBridge>(),world.get_resource::<VerifiedOwnerTreeBank>(),
        world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),world.get_resource::<native_fleet::NativeFleetFrame>(),world.get_resource::<fleet::Fleet>(),
        world.get_resource::<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>(),world.get_resource::<native_fleet::NativeFleetOriginals>())
}
fn save_active(world:&World,owner:&mut NativeBookController)->Result<(),String> {
    let play=world.get_resource::<NativeSessionPlay>().ok_or("Keine aktive Runde.")?;
    if play.bridge.role()==SessionRole::Guest {return Err("Nur der Host darf speichern.".into());}
    owner.check_product_role(world,play)?;
    if let Some(product)=&owner.product{
        let slot=owner.active_slot.as_ref().ok_or("actual private product slot missing")?;
        product.check_slot(play.bridge.role(),Some(&slot.path),slot.already_owned)?;
    }
    if owner.hd_sandbox||play.bridge.hd_sandbox_world().is_some(){return Err("Die isolierte HD Sandbox wird nie gespeichert.".into());}
    if owner.station_wait.is_some()||owner.hd_wait.is_some()||play.bridge.station_solo_pending()||play.bridge.hd_network_quarantined(){return Err("Originalstation/HD-Netzwerk noch im Laden, Speichern gesperrt.".into());}
    if !normal_save_ready(world,owner,play){return Err("Original-Homebase/HD-Baumbank noch nicht aktuell bestaetigt; kein normaler Speicherstand geschrieben.".into());}
    if !owner.matching_compact_selection(play){
        return Err("Tatsaechliche Compact-Autoritaet/Rolle passt nicht zum Feldbuch.".into());
    }
    if owner.compact_extended_network&&!owner.active_slot.as_ref().is_some_and(|s|owner.selected_compact_extended_network_slot(s,play.bridge.role())){
        return Err("Falscher privater Compact-Extended-Rollenspeicherplatz.".into());}
    if owner.compact_enabled()&&!owner.active_slot.as_ref().is_some_and(|s|owner.selected_compact_slot(s,play.bridge.role())){
        return Err("Falscher privater Compact-Rollenspeicherplatz.".into());
    }
    if owner.normal_station&&!owner.active_slot.as_ref().is_some_and(|s|owner.selected_station_slot(s)){return Err("Falscher privater Originalstationsspeicherplatz.".into());}
    if owner.jetpack&&!owner.active_slot.as_ref().is_some_and(|s|owner.selected_jetpack_slot(s,play.bridge.role())){return Err("Foreign private V7 Jetpack slot".into());}
    if owner.extended&&!world.get_resource::<global_extended_owner::ExtendedSessionOwner>().is_some_and(|actual|owner.matching_extended_selection(actual)){
        return Err("Erweiterter Speicherbesitzer hat ein anderes exaktes Format oder Profil.".into());}
    let compact_extended=owner.compact_extended_enabled();
    let slot=owner.active_slot.as_mut().ok_or("Kein expliziter Speicherplatz fuer diese Runde.")?;
    slot.lease.as_ref().ok_or("actual checkpoint slot lease missing")?.check(&slot.path,slot.already_owned)?;
    let layout=&world.resource::<WorldView>().layout;
    if owner.extended {
        let actual=world.get_resource::<global_extended_owner::ExtendedSessionOwner>().ok_or("Kein echter erweiterter Speicherbesitzer.")?;
        if actual.compact_storage_enabled()!=compact_extended{return Err("Erweiterter Speicherbesitzer hat ein anderes exaktes Format.".into());}
        let fleet=if actual.fleet_profile().is_some(){Some(world.get_resource::<fleet::Fleet>().ok_or("Tatsaechliche Flotte nicht verfuegbar.")?)}else{None};
        if owner.normal_station{
            let inspection=world.get_resource::<native_station::NativeStationInspection>().ok_or("Aktueller Originalstationsnachweis fehlt")?;
            let view=world.resource::<WorldView>();
            if owner.combined_industry{
                let witness=native_station::CombinedLiveStationCheckpointWitness::new(inspection,world,view,play,actual)?;
                if slot.already_owned{actual.save(&play.bridge,layout,fleet,&slot.path,&witness)?;}
                else{actual.save_new(&play.bridge,layout,fleet,&slot.path,&witness)?;slot.already_owned=true;}
            }else{
                let witness=native_station::LiveStationCheckpointWitness{inspection,world,view,play,owner:actual};
                if slot.already_owned{actual.save(&play.bridge,layout,fleet,&slot.path,&witness)?;}
                else{actual.save_new(&play.bridge,layout,fleet,&slot.path,&witness)?;slot.already_owned=true;}
            }
        }else if owner.hd_combined_v17{
            let witness=native_hd_combined_activation::LiveCheckpointWitness::new(world,play,actual)?;
            if slot.already_owned{actual.save(&play.bridge,layout,fleet,&slot.path,&witness)?;}
            else{actual.save_new(&play.bridge,layout,fleet,&slot.path,&witness)?;slot.already_owned=true;}
        }else if owner.hd_network{
            let witness=native_hd_network_activation::HdNetworkCheckpointWitness;
            if slot.already_owned{actual.save(&play.bridge,layout,None,&slot.path,&witness)?;}
            else{actual.save_new(&play.bridge,layout,None,&slot.path,&witness)?;slot.already_owned=true;}
        }else{
            let witness=native_industry_scene::IndustryRestore {world,home:native_industry_runtime::home_direction(world)?,allow_robots:play.bridge.role()==SessionRole::Solo};
            if slot.already_owned {actual.save(&play.bridge,layout,fleet,&slot.path,&witness)?;}
            else {actual.save_new(&play.bridge,layout,fleet,&slot.path,&witness)?;slot.already_owned=true;}
        }
    } else if slot.already_owned {
        play.controls.save_checkpoint(&play.bridge,&slot.path,layout)?;
    } else {
        play.controls.save_new_checkpoint(&play.bridge,&slot.path,layout)?;
        slot.already_owned=true;
    }
    if owner.generation_v2&&crate::native_station::qa::enabled()&&play.bridge.role()==SessionRole::Solo{
        if let (Some(actual),Some(fleet))=(world.get_resource::<global_extended_owner::ExtendedSessionOwner>(),world.get_resource::<fleet::Fleet>()){
            if let (Ok(read),Ok(ledger))=(actual.station_read(&play.bridge),fleet.garage_ledger()){
                let stage=match global_extended_checkpoint::station::StationAuthorityRead::paid_stage(&read){
                    global_extended_checkpoint::station::StationStage::Base=>0,global_extended_checkpoint::station::StationStage::Workshop=>1,global_extended_checkpoint::station::StationStage::Hangar=>2};
                crate::native_station::qa::save(actual.world_identity().profile,stage,
                    global_extended_checkpoint::station::StationAuthorityRead::balance(&read),ledger.owned(),&slot.path);
            }
        }
    }
    owner.refresh_candidate();
    Ok(())
}
fn clear_owner(world:&mut World,owner:&mut NativeBookController) {
    if let Some(mut guide)=world.get_resource_mut::<tutorial::StarterTutorial>(){guide.begin(false);}
    let station_wait=owner.station_wait.take();let hd_wait=owner.hd_wait.take();
    native_split::clear(world);
    native_split_input::clear(world);
    native_hd_combined_activation::clear(world);
    native_station_activation::clear(world);
    native_audio::end_session(world);
    native_jetpack::clear(world);
    native_visuals::end_session(world);
    native_configured_fx::end_session(world);
    native_story::end_session(world);
    native_industry_runtime::clear(world);
    if owner.normal_plan.is_some(){
        native_owner_trees::clear_binding(world);
        if world.contains_resource::<WorldView>(){world.resource_scope(|world,mut view:Mut<WorldView>|{
            if let Err(e)=native_homebase::clear(world,&mut view){
                // No invisible stale support may survive an explicit teardown.
                view.support=WorldSupport::default();view.villages.clear();
                warn!("normal Homebase support teardown: {e}");
            }
        });}
    }
    if owner.extended {
        if !owner.hd_network||owner.hd_combined_v17{if let Err(e)=native_fleet::detach(world) {warn!("native fleet teardown unavailable: {e}");}}
        world.remove_resource::<global_extended_owner::ExtendedSessionOwner>();
    }
    native_interface::clear(world);
    if let Some(mut play)=world.remove_resource::<NativeSessionPlay>() {
        if play.bridge.role()==SessionRole::Guest {let _=play.controls.disconnect_guest(&mut play.bridge);}
        // Drop the sole bridge; old transport workers stop with its link.
    }
    // Release waiting checkpoint leases only after the actual source/bridge
    // teardown (active_slot is kept until the owner is removed below).
    drop(station_wait);drop(hd_wait);
    if owner.hd_combined_v17{if let Err(e)=native_fleet::restore_dormant_catalog(world){warn!("V17 dormant catalogue restoration: {e}");}}
    owner.reset_product_home();
    owner.active_slot=None;
    owner.waiting_guest=false;
    owner.purchase=None;owner.local_purchase=None;
    owner.purchase_in_flight=false;
    owner.jetpack_queued=None;owner.jetpack_in_flight=None;
    owner.guest_queued=None;owner.guest_pending=None;owner.guest_queue_rejected=false;
    owner.discard_confirm=None;
    owner.suppress_input=true;
    if world.contains_resource::<NativeObjectVisuals>() {
        world.resource_scope(|world,mut v:Mut<NativeObjectVisuals>| {
            v.caps.clear(world);v.buildings.clear(world);v.icicles.clear(world);
            v.last_counts=(0,0,0,0);v.last_error=None;
            global_object_frost::revoke_building_frost_contacts(world);
        });
    }
    if world.contains_resource::<GlobeSnow>() {
        world.resource_scope(|world,mut snow:Mut<GlobeSnow>| {
            let old_active=std::mem::take(&mut snow.resident);let old_staged=std::mem::take(&mut snow.staged);snow.staged_dirty.clear();snow.frost_owner=None;
            for (_,old) in old_active.into_iter().chain(old_staged) {
                if let Some((entity,mesh))=old.part {
                    if world.get_entity(entity).is_ok() {world.despawn(entity);}
                    if let Some(mut meshes)=world.get_resource_mut::<Assets<Mesh>>() {meshes.remove(mesh.id());}
                }
            }
        });
    }
    if let Some(mut wet)=world.get_resource_mut::<MeltWetness>() {wet.clear();}
    if let Some(mut view)=world.get_resource_mut::<WorldView>() {view.center=None;}
    if let Some(mut pilot)=world.get_resource_mut::<Pilot>() {
        pilot.dir=owner.direction;pilot.heading=owner.heading;pilot.pitch=-0.07;pilot.frame=owner.spawn_frame;pilot.distance=0.;pilot.captured=false;
    }
    if let Some(mut stream)=world.get_resource_mut::<GlobalStreamRender>() {
        stream.request_snow_pair_reset();stream.set_frame(owner.spawn_frame);let _=stream.set_observers(&[owner.direction]);
    }
    owner.refresh_candidate();
}

pub(super) enum Intent { Field(FieldIntent), Forest(ForestBookIntent) }
fn product_transport_scope(scope:ForestProductNetworkScope)->TransportScope{match scope{
    ForestProductNetworkScope::LocalOnly=>TransportScope::LocalOnly,ForestProductNetworkScope::TrustedLan=>TransportScope::TrustedLan,
}}
fn product_host_address(scope:TransportScope,bind_ipv4:&str,port:u16)->Result<SocketAddrV4,String>{
    let ip:Ipv4Addr=bind_ipv4.parse().map_err(|_|"Enter an explicit valid IPv4 address")?;
    if ip.to_string()!=bind_ipv4{return Err("Use the exact decimal IPv4 address".into());}
    let address=SocketAddrV4::new(ip,port);scope.validate_bind(address)?;Ok(address)
}
fn resume_selected_slot(world:&mut World,owner:&mut NativeBookController,role:SessionRole,path:PathBuf)->Result<(),String>{
    // Revalidate the exact configured private role slot at command admission;
    // never fall back to another role or an unrelated save on load failure.
    let lang=native_language::selected(world);
    if !owner.available_continue_slot(role).is_some_and(|p|same_private_path(&p,&path)){
        return Err(lang.text("Der gewählte private Spielstand ist nicht mehr verfügbar.","The selected private save is no longer available.").into());}
    owner.continue_choice_open=None;
    if role==SessionRole::Host&&owner.product.is_some(){
        owner.product_host_generation=owner.product_host_generation.checked_add(1).ok_or("product Host continuation exhausted")?;
        owner.product_host_resume=Some((owner.product_host_generation,path));
        owner.select_product_role(role);
        // Continuing a Host is not permission to reuse a previous network
        // setting. Require the exact same freshly confirmed UI as new host.
        present(world,Page::Host,lang.text("Host fortsetzen: Netzwerk zuerst wählen.","Continue as host: choose the network first."));
        return Ok(());
    }
    owner.select_product_role(role);
    let request=match role{
        SessionRole::Solo=>NativeSessionRequest::Solo{resume:Some((path.clone(),0))},
        SessionRole::Host=>owner.host_request(owner.host_port,Some((path.clone(),0)))?,
        SessionRole::Guest=>return Err("Gast kann keinen lokalen Speicherplatz fortsetzen.".into()),
    };
    start(world,owner,request,Some(OwnedSlot{path,already_owned:true,lease:None}),false)
}
/// Keep the same Audio page, stable focus and truthful old/new numeric state.
/// A preference I/O rejection is local, not a session failure or a world edit.
fn audio_setting_feedback(world:&mut World,result:Result<bool,String>){
    native_audio::sync_book_settings(world);
    match result{
        Ok(changed)=>{
            world.resource_mut::<FieldState>().present_audio_notice("");
            if changed{native_audio::menu_cue(world,MenuCue::Activate);}
        }
        Err(error)=>{
            let lang=native_language::selected(world);
            // Fixed audio-owner diagnostics contain no selected private path;
            // keep the paper caption short enough for the actual six rows.
            warn!("local audio preference not confirmed: {error}");
            world.resource_mut::<FieldState>().present_audio_notice(lang.text("Audioänderung nicht bestätigt.","Audio change not confirmed."));
            native_audio::menu_cue(world,MenuCue::Reject);
        }
    }
}
/// Actual size metadata is not a permission to connect. Reconstruct the
/// already configured V17 world/scene/economy terms and compare its full
/// immutable network hash before the existing canonical typed Guest start.
fn validate_selected_join(world:&World,owner:&NativeBookController,hint:&native_size_invite::SelectedJoinTicket)->Result<preview_coop::JoinTicket,String>{
    if !owner.hd_combined_v17{return Err("selected size invitation needs actual V17 Guest role".into());}
    let view=world.resource::<WorldView>();
    let plan=owner.normal_plan.as_ref().ok_or("selected size original normal plan missing")?;
    let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("selected size original tree bank missing")?;
    let fleet_bank=world.get_resource::<crate::global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>()
        .ok_or("selected size original Fleet bank missing")?;
    let tracks=world.get_resource::<native_robots::RobotModels>().and_then(native_robots::RobotModels::selected_source)
        .filter(|s|Some(s.profile())==owner.robot_track_profile.as_ref()&&s.matches_root(&owner.root)&&s.current())
        .ok_or("selected size original tracks source missing")?;
    let profile=global_save_adapter::global_save_profile(&view.terrain,&view.layout,SNOW_M)?;
    let story=global_story_settings::load(&owner.root)?;
    let start=SessionStart{profile:&profile,terrain:&view.terrain,layout:&view.layout,support:&view.support,
        spawn:SessionSpawn{direction:owner.direction,heading:owner.heading,pitch:-0.07,movement_settings:movement_settings()},
        story_settings:&story,asset_root:&owner.root,sandbox:false};
    let expected=match (owner.hd_combined_generator,owner.generator_terms){
        (true,Some(terms)) if owner.paged_ground=>global_extended_owner::ExtendedSessionOwner::validate_selected_paged_hd_combined_guest_world(
            &start,hint.claimed_world(),plan,bank,fleet_bank,tracks,terms)?,
        (true,Some(terms))=>global_extended_owner::ExtendedSessionOwner::validate_selected_hd_combined_generator_guest_world(
            &start,hint.claimed_world(),plan,bank,fleet_bank,tracks,terms)?,
        (false,None)=>global_extended_owner::ExtendedSessionOwner::validate_selected_hd_combined_guest_world(
            &start,hint.claimed_world(),plan,bank,fleet_bank,tracks)?,
        _=>return Err("foreign selected generator invitation role".into()),
    };
    hint.verify_world(&profile,expected)
}
fn write_fieldbook_invitation(path:&Path,ticket:preview_coop::JoinTicket,play:&NativeSessionPlay)->Result<(),String>{
    if play.bridge.profile().selected_size().is_some(){
        native_size_invite::write_selected_join_ticket(path,ticket,play.bridge.profile(),play.bridge.network_world().ok_or("actual selected Host world missing")?)
    }else{write_private_join_ticket(path,ticket)}
}
fn handle(world:&mut World,owner:&mut NativeBookController,intent:Intent)->Result<(),String> {
    // Actual original-source/scene quarantine accepts no gameplay intent.
    // Esc cancels the exact pending start in book_sync, without a write.
    if owner.station_wait.is_some()||owner.hd_wait.is_some()||owner.pending_product_launch.is_some(){return Ok(());}
    let lang=native_language::selected(world);
    let hidden=world.resource::<FieldState>().is_hidden();
    let page=world.resource::<FieldState>().page;
    let active=world.contains_resource::<NativeSessionPlay>();
    let book_busy=world.get_resource::<ForestBookAccess>().is_some_and(|access|access.busy);
    // Back navigation is deliberately enabled while waiting for the UNSENT
    // local action. Settle that cancellation before any Save/Leave/Resume.
    if hidden||page!=Page::Shop{finish_local_unsent(world,owner,LocalPurchaseStop::Cancelled);}
    if (owner.purchase_in_flight||owner.jetpack_in_flight.is_some())
        &&world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.role()!=SessionRole::Guest)
        &&matches!(&intent,Intent::Field(FieldIntent::Resume)|Intent::Forest(ForestBookIntent::Save|ForestBookIntent::Leave|ForestBookIntent::DiscardUnsaved{..})){
        return Err(lang.text("Kauf wird noch bestaetigt.","Purchase confirmation is still in progress.").into());
    }
    if !matches!(&intent,Intent::Forest(ForestBookIntent::DiscardUnsaved{..})) {
        owner.discard_confirm=None;
        world.resource_mut::<FieldState>().revoke_discard_confirmation();
    }
    let guest_only=world.get_resource::<NativePlanetSelection>().is_some_and(|p|p.guest_bootstrap_only);
    if guest_only&&matches!(&intent,Intent::Field(FieldIntent::StartSolo|FieldIntent::Host{..})|Intent::Forest(ForestBookIntent::Continue|ForestBookIntent::ContinueRole{..}|ForestBookIntent::ProductHost{..}|ForestBookIntent::StartLocalSplit{..})){
        return Err("supervised Guest bootstrap carries no local career slot".into());
    }
    match intent {
        Intent::Forest(ForestBookIntent::SelectPlanetSize(size)) if !active&&!hidden&&!book_busy&&matches!(page,Page::NewWorld|Page::Host)=>{
            let selected=world.get_resource::<NativePlanetSelection>().ok_or("selected world-size source missing")?;
            let actual=selected.ui_read(true);
            if !actual.can_choose||!actual.valid()
                ||world.get_resource::<cozy_menu::ForestSizeRead>()!=Some(&actual)
                ||selected.bootstrap_join.is_some(){
                return Err("current private fresh-size choice unavailable".into());
            }
            if size==actual.selected{return Ok(());}
            let code=selected_size_restart_exit(size);
            owner.suppress_input=true;
            world.write_message(AppExit::from_code(code));
            Ok(())
        }
        Intent::Forest(ForestBookIntent::ReassignLocalSplit{partner_pad}) if owner.local_split&&active&&!hidden&&!book_busy&&page==Page::SplitReassign=>{
            native_split_input::reassign_partner(world,partner_pad)?;
            native_split::cancel_initial_join(world);
            owner.suppress_input=true;
            present(world,Page::Pause,lang.text("Partner-Controller zugewiesen. Nach Fortsetzen: Select zum Beitreten.",
                "Partner controller assigned. After resume: press Select to join."));
            native_audio::menu_cue(world,MenuCue::Activate);Ok(())
        }
        Intent::Forest(ForestBookIntent::StartLocalSplit{primary,partner_pad,resume_choice}) if owner.local_split&&!active&&!hidden&&!book_busy&&page==Page::Host=>{
            let read=world.get_resource::<cozy_menu::ForestLocalSplitRead>().ok_or("actual local split device selection unavailable")?;
            if !read.can_choose||read.resume_choice!=resume_choice{return Err("stale local split save/device selection".into());}
            let (fresh,selected)=owner.read_role_slot(SessionRole::Host);
            let (path,already_owned)=match (fresh,selected,resume_choice){
                (ForestFreshRole::Ready,None,None)=>(owner.host_slot.clone().ok_or("explicit private local split slot required")?,false),
                (ForestFreshRole::Occupied,Some(path),Some(1))=>(path,true),
                _=>return Err("local split checkpoint changed; choose again".into()),
            };
            native_split_input::assign(world,primary,partner_pad)?;
            let resume=already_owned.then(||(path.clone(),0));
            let result=start(world,owner,NativeSessionRequest::LocalSplit{resume},Some(OwnedSlot{path,already_owned,lease:None}),false);
            if result.is_err(){native_split_input::clear(world);native_split::clear(world);}
            result
        }
        Intent::Field(FieldIntent::StartSolo) if !owner.local_split&&!active&&!hidden&&(page==Page::Home||page==Page::NewWorld&&world.contains_resource::<NativePlanetSelection>())=>{
            crate::global_session_bridge::start_trace(2,"StartSolo dispatch entered");
            let fresh=owner.read_role_slot(SessionRole::Solo).0;
            if let Some(reason)=fresh.reason(lang){return Err(reason.into());}
            owner.select_product_role(SessionRole::Solo);
            if owner.hd_network{return Err(lang.text("HD-Netzwerk: Host oder Gast waehlen; kein Solo-Ersatz.","HD network: select Host or Guest; no Solo fallback.").into());}
            if owner.industry_topology_v15{return Err(lang.text("V15-Industrieprofil: Host oder Gast waehlen; kein Solo-Ersatz.","V15 industry profile: select Host or Guest; no Solo fallback.").into());}
            if owner.hd_sandbox{return start(world,owner,NativeSessionRequest::Solo{resume:None},None,false);}
            let path=owner.solo_slot.clone().ok_or(if owner.generation_v2{"FOREST_BOOK_PAGED_V2_SOLO_SLOT: private curated V2 Solo slot required."}else if owner.paged_ground{"FOREST_BOOK_PAGED_SOLO_SLOT: private paged Solo slot required."}else if owner.robot_power{"FOREST_BOOK_COMPACT_ROBOT_POWER_SOLO_SLOT: private robot-power Solo slot required."}else if owner.generator_terms.is_some(){"FOREST_BOOK_COMPACT_JETPACK_TRACKS_GENERATOR_SOLO_SLOT: private original generator Compact V7 Tracks Solo slot required."}else if owner.robot_track_profile.is_some(){"FOREST_BOOK_COMPACT_JETPACK_TRACKS_SOLO_SLOT: private original tracks Compact V7 Solo slot required."}else if owner.jetpack&&owner.compact_station{"FOREST_BOOK_COMPACT_JETPACK_SOLO_SLOT: private V7 Compact Solo slot required."}else if owner.jetpack{"FOREST_BOOK_JETPACK_SOLO_SLOT: private V7 Solo slot required."}else if owner.compact_extended_network{"FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT: eigenen privaten Compact-Extended-Solo-Speicherplatz waehlen."}else if owner.compact_enabled(){"FOREST_BOOK_COMPACT_SOLO_SLOT: expliziten privaten Compact-Solo-Speicherplatz waehlen."}else if owner.combined_industry&&owner.compact_station{"FOREST_BOOK_COMPACT_COMBINED_STATION_SOLO_SLOT: eigenen privaten Compact-V6-Solo-Speicherplatz waehlen."}else if owner.combined_industry{"FOREST_BOOK_COMBINED_STATION_SOLO_SLOT: eigenen privaten V6-Solo-Speicherplatz waehlen."}else if owner.compact_station{"FOREST_BOOK_COMPACT_STATION_SOLO_SLOT: separaten privaten Compact-V5-Originalstations-Solo-Speicherplatz waehlen."}else if owner.normal_station{"FOREST_BOOK_NORMAL_STATION_SOLO_SLOT: separaten privaten V5-Originalstations-Solo-Speicherplatz waehlen."}else if owner.normal_plan.is_some(){"FOREST_BOOK_NORMAL_SOLO_SLOT: separaten privaten Original-Homebase/HD-Solo-Speicherplatz waehlen."}else if owner.storage_power{"FOREST_BOOK_STORAGE_SOLO_SLOT: eigenen privaten Schema-4-Speicherplatz waehlen."}else if owner.extended{"FOREST_BOOK_EXTENDED_SOLO_SLOT: expliziten privaten neuen Speicherplatz waehlen."}else{"FOREST_BOOK_SOLO_SLOT: expliziten privaten neuen Speicherplatz waehlen."})?;
            absent_slot(&path)?;
            start(world,owner,NativeSessionRequest::Solo {resume:None},Some(OwnedSlot {path,already_owned:false,lease:None}),false)
        }
        Intent::Forest(ForestBookIntent::ProductHost{scope,bind_ipv4,port,resume_choice}) if !active&&!hidden&&!book_busy&&page==Page::Host&&owner.product.is_some()=>{
            let read=world.get_resource::<ForestProductNetworkRead>().ok_or("actual product network choice unavailable")?;
            if !read.can_choose||read.resume_choice!=resume_choice{return Err("stale product Host network choice".into());}
            let scope=product_transport_scope(scope);
            let address=product_host_address(scope,&bind_ipv4,port)?;
            let (path,already_owned)=match (owner.product_host_resume.take(),resume_choice){
                (Some((generation,path)),Some(selected)) if generation==selected&&owner.available_continue_slot(SessionRole::Host)
                    .is_some_and(|p|same_private_path(&p,&path))=>(path,true),
                (None,None)=>{
                    let fresh=owner.read_role_slot(SessionRole::Host).0;
                    if let Some(reason)=fresh.reason(lang){return Err(reason.into());}
                    (owner.host_slot.clone().ok_or("actual private product Host slot unavailable")?,false)
                },
                _=>return Err("stale or changed private product Host continuation".into()),
            };
            owner.select_product_role(SessionRole::Host);
            owner.scope=scope;owner.host_ip=*address.ip();owner.host_port=port;
            let resume=already_owned.then(||(path.clone(),0));
            let request=owner.host_request(port,resume)?;
            start(world,owner,request,Some(OwnedSlot{path,already_owned,lease:None}),false)
        }
        Intent::Field(FieldIntent::Host{port}) if !owner.local_split&&!active&&!hidden&&page==Page::Host&&owner.product.is_none()=>{
            let fresh=owner.read_role_slot(SessionRole::Host).0;
            if let Some(reason)=fresh.reason(lang){return Err(reason.into());}
            owner.select_product_role(SessionRole::Host);
            if owner.compact_solo{return Err("Compact-Solo-Kandidat: Host nicht verfuegbar.".into());}
            if owner.normal_plan.is_some()&&!owner.hd_network{return Err("Original-Homebase/HD-Welt: Host erst nach echter Koop-HD-Kollision; aktuell nur lokales Solo.".into());}
            if owner.storage_power{return Err("Speicherstrom-Profil: nur lokales Solo; Host mit STORAGE_POWER=0 neu starten.".into());}
            let path=owner.host_slot.clone().ok_or(if owner.hd_combined_generator{"FOREST_BOOK_COMPACT_ROBOT_POWER_V19_HOST_SLOT: private selected generator Host slot required."}else if owner.robot_power{"FOREST_BOOK_COMPACT_ROBOT_POWER_V17_HOST_SLOT: private robot-power Host slot required."}else if owner.hd_combined_v17{"FOREST_BOOK_COMPACT_HD_COMBINED_V17_HOST_SLOT: eigenen privaten V17-Host-Speicherplatz waehlen."}else if owner.hd_network{"FOREST_BOOK_COMPACT_HD_V16_HOST_SLOT: eigenen privaten HD-Host-Speicherplatz waehlen."}else if owner.industry_topology_v15{"FOREST_BOOK_COMPACT_INDUSTRY_V15_HOST_SLOT: eigenen privaten V15-Host-Speicherplatz waehlen."}else if owner.compact_extended_network{"FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT: eigenen privaten Compact-Extended-Host-Speicherplatz waehlen."}else if owner.compact_network{"FOREST_BOOK_COMPACT_HOST_SLOT: expliziten privaten Compact-V12-Host-Speicherplatz waehlen."}else if owner.extended{"FOREST_BOOK_EXTENDED_HOST_SLOT: expliziten privaten neuen Speicherplatz waehlen."}else{"FOREST_BOOK_HOST_SLOT: expliziten privaten neuen Speicherplatz waehlen."})?;
            absent_slot(&path)?;
            let request=owner.host_request(port,None)?;
            owner.host_port=port;
            start(world,owner,request,Some(OwnedSlot {path,already_owned:false,lease:None}),false)
        }
        Intent::Forest(ForestBookIntent::Continue) if !owner.local_split&&!active&&!hidden&&page==Page::Home=>{
            if owner.hd_sandbox{return Err("Die HD Sandbox ist ausschliesslich frisch startbar.".into());}
            owner.refresh_candidate();
            if owner.continue_choice_available{
                owner.continue_choice_generation=owner.continue_choice_generation.checked_add(1).ok_or("Continue choice generation exhausted")?;
                owner.continue_choice_open=Some(owner.continue_choice_generation);
                world.resource_mut::<FieldState>().present_continue_choice();
                native_audio::menu_cue(world,MenuCue::Activate);return Ok(());
            }
            // Exactly one actual slot, or the user's explicit existing
            // -ContinueRole preference when both exist: retain direct flow.
            let (role,path)=owner.continue_candidate.clone().ok_or(lang.text("Kein privater Wald-Spielstand verfügbar.","No private forest save is available."))?;
            resume_selected_slot(world,owner,role,path)
        }
        Intent::Forest(ForestBookIntent::ContinueRole{role,choice}) if !owner.local_split&&!active&&!hidden&&page==Page::Continue=>{
            // Consume only the exact current UI lifetime. A delayed or
            // repeated old click can neither pick another slot nor start it.
            if owner.continue_choice_open!=Some(choice){return Ok(());}
            owner.continue_choice_open=None;
            owner.refresh_candidate();
            if !owner.continue_choice_available{
                return Err(lang.text("Die Speicherplatzauswahl hat sich geändert. Bitte erneut Fortsetzen wählen.","The save slot choices changed. Please select Continue again.").into());}
            let role=match role{ForestContinueRole::Solo=>SessionRole::Solo,ForestContinueRole::Host=>SessionRole::Host};
            let path=owner.available_continue_slot(role).ok_or(lang.text("Der gewählte Spielstand ist nicht mehr verfügbar.","The selected save is no longer available."))?;
            resume_selected_slot(world,owner,role,path)
        }
        Intent::Forest(ForestBookIntent::ProductJoinPrivateFile{scope,path}) if !active&&!hidden&&!book_busy&&page==Page::Invite&&owner.product.is_some()=>{
            if !world.get_resource::<ForestProductNetworkRead>().is_some_and(|r|r.can_choose){return Err("actual product Guest network choice unavailable".into());}
            let scope=product_transport_scope(scope);
            owner.select_product_role(SessionRole::Guest);
            owner.scope=scope;
            let view=world.resource::<WorldView>();
            let actual=global_save_adapter::global_save_profile(&view.terrain,&view.layout,SNOW_M)?;
            let request=owner.product.as_ref().ok_or("actual selected product role disappeared")?.join_request(Path::new(&path),scope,&actual)?;
            start(world,owner,request,None,true)
        }
        Intent::Forest(ForestBookIntent::JoinPrivateFile{path}) if !owner.local_split&&!active&&!hidden&&page==Page::Invite&&owner.product.is_none()=>{
            owner.select_product_role(SessionRole::Guest);
            if owner.jetpack{return Err("V7 Jetpack has no Guest role".into());}
            if owner.compact_solo{return Err("Compact-Solo-Kandidat: Beitreten nicht verfuegbar.".into());}
            if owner.normal_plan.is_some()&&!owner.hd_network{return Err("Original-Homebase/HD-Welt: Beitreten erst nach echter Koop-HD-Kollision; aktuell nur lokales Solo.".into());}
            if owner.storage_power{return Err("Speicherstrom-Profil: nur lokales Solo; Beitreten mit STORAGE_POWER=0 neu starten.".into());}
            let request=if let Some(selected)=world.get_resource::<NativePlanetSelection>(){
                    let hint=native_size_invite::read_selected_join_ticket(Path::new(&path),owner.scope,&selected.profiles)?
                        .ok_or("selected size Guest requires V2 invitation")?;
                    if hint.size()!=selected.selected||hint.seed()!=selected.seed{
                        if !selected.can_restart{return Err("Host selected another planet; use the supervised size launcher".into());}
                        request_selected_guest_restart(Path::new(&path),&hint)?;
                        owner.suppress_input=true;
                        world.write_message(AppExit::from_code(44));
                        return Ok(());
                    }
                    NativeSessionRequest::Guest{ticket:validate_selected_join(world,owner,&hint)?}
                }else{NativeSessionRequest::Guest{ticket:read_private_join_ticket(Path::new(&path),owner.scope)?}};
            start(world,owner,request,None,true)
        }
        Intent::Forest(ForestBookIntent::Pause) if active&&hidden=>{
            owner.purchase=None;owner.local_purchase=None;owner.guest_queued=None;owner.jetpack_queued=None;
            present(world,Page::Pause,if owner.hd_sandbox{lang.text("HD Sandbox: Werkzeuge kostenlos ausprobieren; Verlassen verwirft diese Runde.","HD sandbox: try tools free; leaving discards this session.")}else{lang.text("Runde verlassen speichert bei Host/Solo zunaechst den eigenen Speicherplatz.","Leaving first saves the host/Solo owner’s current slot.")});
            native_audio::menu_cue(world,MenuCue::Activate);Ok(())
        }
        Intent::Field(FieldIntent::Resume) if active&&!hidden&&page==Page::Pause&&!owner.waiting_guest=>{
            if world.get_resource::<NativeControlGate>().is_some_and(|g|g.blocked()){
                present(world,Page::Pause,lang.text("Eingabegerät neutralisieren oder in Einstellungen wechseln.","Release inputs or change device in Settings."));
                native_audio::menu_cue(world,MenuCue::Reject);return Ok(());
            }
            hide_book(world,owner);native_audio::menu_cue(world,MenuCue::Back);Ok(())
        }
        Intent::Forest(ForestBookIntent::Save) if active&&!hidden&&page==Page::Pause=>{
            save_active(world,owner)?;
            present(world,Page::Pause,lang.text("Bestaetigter Wald-Speicherstand gesichert.","Confirmed forest checkpoint saved."));
            native_audio::menu_cue(world,MenuCue::Activate);Ok(())
        }
        Intent::Forest(ForestBookIntent::Leave) if active&&!hidden&&page==Page::Pause=>{
            let play=world.resource::<NativeSessionPlay>();
            let guest=play.bridge.role()==SessionRole::Guest;let sandbox=play.bridge.hd_sandbox_world().is_some();
            if owner.hd_sandbox!=sandbox{return Err("Tatsaechliche isolierte Sandbox-Auswahl stimmt nicht ueberein.".into());}
            // Ordinary Leave always attempts a real save. Even two queued
            // old Leave intents cannot be interpreted as discard consent.
            if !guest&&!sandbox {
                if let Err(e)=save_active(world,owner) {
                    release_capture(world);
                    owner.discard_confirm=world.resource_mut::<FieldState>().present_discard_warning(format!("{}: {e}. {}",
                        lang.text("Speichern fehlgeschlagen","Save failed"),
                        lang.text("Ungesichert verlassen nur ausdrücklich bestätigen.","Explicitly confirm discard to leave without saving.")));
                    native_audio::menu_cue(world,MenuCue::Reject);return Ok(());
                }
            }
            clear_owner(world,owner);
            present(world,Page::Home,if sandbox{lang.text("HD Sandbox beendet; kein Spielstand gelesen oder geschrieben.","HD sandbox ended; no save read or written.")}else{lang.text("Runde beendet.","Session ended.")});native_audio::menu_cue(world,MenuCue::Back);Ok(())
        }
        Intent::Forest(ForestBookIntent::DiscardUnsaved{token}) if active&&!hidden&&page==Page::Pause=>{
            let actual=world.resource::<FieldState>().discard_confirmation();
            let owns=world.get_resource::<NativeSessionPlay>().is_some_and(|p|
                p.bridge.role()!=SessionRole::Guest&&p.bridge.hd_sandbox_world().is_none())&&!owner.hd_sandbox;
            // Deliberate activation of the visible discard control in this
            // same warning presentation. Leaving/reopening the page revokes
            // the consent independently of localization or warning text.
            if !owns||owner.discard_confirm!=Some(token)||actual!=Some(token){
                owner.discard_confirm=None;world.resource_mut::<FieldState>().revoke_discard_confirmation();
                return Err(lang.text("Verwerfen nicht mehr bestätigt; bitte erneut speichern.","Discard no longer confirmed; please try saving again.").into());
            }
            owner.discard_confirm=None;
            clear_owner(world,owner);present(world,Page::Home,lang.text("Ungesicherte Runde verworfen.","Unsaved session discarded."));
            native_audio::menu_cue(world,MenuCue::Back);Ok(())
        }
        Intent::Field(FieldIntent::Purchase{id}) if active&&!hidden&&page==Page::Shop=>{
            // Duplicate/stale order activations cannot replace the original
            // local offer, nor dismiss its visible wait/cancel state.
            if owner.any_local_purchase_pending(){return Ok(());}
            if owner.purchase.is_some()||owner.purchase_in_flight||owner.jetpack_queued.is_some()||owner.jetpack_in_flight.is_some(){return Err("Kauf bereits in Arbeit.".into());}
            if world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()){return Err("Fahrzeug zuerst verlassen.".into());}
            let play=world.resource::<NativeSessionPlay>();
            if !play.snow_ready||play.fatal_visual||play.bridge.fault().is_some() {return Err("Wald laedt oder nicht verfuegbar; Werkbank noch nicht bereit.".into());}
            if id=="jetpack"{
                let actual=world.get_resource::<global_extended_owner::ExtendedSessionOwner>().ok_or("actual paid Jetpack owner unavailable")?;
                if !(owner.jetpack||owner.hd_combined_v17)||!jetpack_shop_ready(world,owner,play,actual)||actual.jetpack_owned(){return Err(lang.text("Jetpack: Werkbank oder Freischaltung nicht bestaetigt.","Jetpack: workbench or entitlement not confirmed.").into());}
                let economy=play.bridge.economy().ok_or("actual Jetpack wallet unavailable")?;
                let price=actual.jetpack_profile().ok_or("actual Jetpack terms unavailable")?.price();
                if global_extended_checkpoint::jetpack_prerequisite(economy).is_none()||economy.balance()<price{
                    return Err(lang.text("Zuerst ein Werkzeug kaufen und Jetpack-Preis erreichen.","Buy a tool first and reach the Jetpack price.").into());}
                let identity=play.bridge.extended_world_identity().ok_or("actual Jetpack owner identity unavailable")?;
                owner.jetpack_queued=Some(QueuedJetpack{role:play.bridge.role(),world:identity,price,deadline:Instant::now()+LOCAL_PURCHASE_WAIT});
                world.resource_mut::<FieldState>().present_workbench(lang.text("Kauf wartet auf Werkbank. Zurueck bricht ab.","Waiting for workbench. Back cancels."));
                return Ok(());
            }
            if play.bridge.role()==SessionRole::Guest{
                if !guest_shop_available(play)||owner.guest_pending.is_some(){return Err("Gast-Werkbank: aktueller Host-Katalog oder Bestätigung noch nicht verfügbar.".into());}
                let binding=GuestShopBinding::current(play).ok_or("aktueller Gastbesitzer fehlt")?;
                let read=play.controls.guest_equipment_read(&play.bridge).ok_or("bestaetigter Host-Katalog fehlt")?;
                let (index,_)=read.tools.iter().enumerate().find(|(_,t)|t.id==id).ok_or("Unbekanntes Gast-Werkzeug.")?;
                let offer=read.snapshot.offer(index).ok_or(if play.bridge.guest_equipment_v10_status().1{
                    "Werkzeug im aktuellen V10-Host-Katalog nicht freigegeben."
                }else{"Werkzeug im aktuellen V9-Direktkatalog nicht freigegeben."})?;
                let owned=read.snapshot.owned(index);
                if usize::from(read.snapshot.equipped.index)==index||!owned&&read.snapshot.balance<offer.price{
                    return Err("Werkzeug aktuell nicht kaufbar/ausruestbar.".into());
                }
                owner.guest_queued=Some(GuestQueuedShop{binding,equipped:read.snapshot.equipped});
                owner.purchase=Some(if owned{ShopAction::Select(index)}else{ShopAction::PurchaseAndSelect(index)});
            }else{
                let economy=play.bridge.economy().ok_or("Werkzeugbesitzer fehlt.")?;
                let (index,tool)=economy.tools().iter().enumerate().find(|(_,t)|t.id==id).ok_or("Unbekanntes Werkzeug.")?;
                if !tool.supported || economy.catalog_heat_terms(index).is_none() || (!economy.is_owned(index)&&!economy.sandbox()&&economy.balance()<tool.price) {
                    return Err("Werkzeug aktuell nicht kaufbar.".into());
                }
                owner.local_purchase=Some(LocalQueuedShop{role:play.bridge.role(),world:play.bridge.scene_world_identity(),index,id:tool.id.clone(),price:tool.price,
                    deadline:Instant::now()+LOCAL_PURCHASE_WAIT});
                // Keep the actual Back control available while disabling new
                // orders in the catalog; no optimistic receipt or debit.
                world.resource_mut::<FieldState>().present_workbench(lang.text("Kauf wartet auf Werkbank. Zurueck bricht ab.","Waiting for workbench. Back cancels."));
            }
            Ok(())
        }
        Intent::Forest(ForestBookIntent::Industry{world_epoch,world_profile,command}) if active&&!hidden&&page==Page::Industry&&!owner.waiting_guest=>{
            if let Err(e)=native_industry_runtime::queue(world,world_epoch,world_profile,command){
                world.resource_mut::<FieldState>().present_industry(e);native_audio::menu_cue(world,MenuCue::Reject);
            }
            Ok(())
        }
        Intent::Forest(ForestBookIntent::Display(command)) if !hidden&&page==Page::Display&&!owner.waiting_guest&&!book_busy=>{
            native_display::command(world,command)?;owner.suppress_input=true;release_capture(world);
            native_audio::menu_cue(world,MenuCue::Activate);Ok(())
        }
        Intent::Forest(ForestBookIntent::Controls(command)) if !hidden&&matches!(page,Page::Controls|Page::ControlMouse|Page::ControlPad|Page::Bindings)&&!owner.waiting_guest&&!book_busy=>{
            use control_settings::ControlCommand as C;
            let allowed=match &command{
                C::BeginCapture{..}|C::CancelCapture=>page==Page::Bindings,
                C::Reset=>matches!(page,Page::Controls|Page::Bindings),C::SetInputMethod(_)=>page==Page::Controls,
                C::SetMouseSensitivity(_)|C::SetInvertY(_)=>page==Page::ControlMouse,
                C::SetPadDeadzone(_)|C::SetPadLookSensitivity(_)|C::SetSwapSticks(_)=>page==Page::ControlPad,
            };
            if !allowed{return Err("Steuerungsaktion passt nicht zur aktuell sichtbaren Seite.".into());}
            native_apply_control_command(world,command)?;owner.suppress_input=true;release_capture(world);
            native_audio::menu_cue(world,MenuCue::Activate);Ok(())
        }
        Intent::Forest(ForestBookIntent::SetGraphicsDetail{detail,enabled}) if !hidden&&page==Page::GraphicsDetails&&!owner.waiting_guest&&!book_busy=>{
            native_visuals::apply_graphics_detail(world,detail,enabled)?;native_graphics_preference_changed(world);
            native_audio::menu_cue(world,MenuCue::Activate);Ok(())
        }
        Intent::Forest(ForestBookIntent::SetGraphics(level)) if !hidden&&matches!(page,Page::Settings|Page::Graphics)&&!owner.waiting_guest&&!book_busy=>{
            native_visuals::apply_graphics(world,level)?;native_graphics_preference_changed(world);
            native_audio::menu_cue(world,MenuCue::Activate);Ok(())
        }
        Intent::Forest(ForestBookIntent::SetMasterVolume(percent)) if !hidden&&page==Page::Audio&&!owner.waiting_guest&&!book_busy=>{
            let result=native_audio::apply_book_master(world,percent);
            audio_setting_feedback(world,result);Ok(())
        }
        Intent::Forest(ForestBookIntent::SetAudioGroup{group,percent}) if !hidden&&page==Page::Audio&&!owner.waiting_guest&&!book_busy=>{
            let result=native_audio::apply_book_group(world,group,percent);
            audio_setting_feedback(world,result);Ok(())
        }
        Intent::Forest(ForestBookIntent::SetMasterVolume(percent)) if !hidden&&page==Page::Settings&&!owner.waiting_guest
            && !world.contains_resource::<native_audio::NativeAudioGroups>()=>{
            native_visuals::apply_master(world,percent)?;
            native_audio::menu_cue(world,MenuCue::Activate);Ok(())
        }
        Intent::Forest(ForestBookIntent::SetVisorFrost(enabled)) if !hidden&&matches!(page,Page::Settings|Page::Accessibility)&&!owner.waiting_guest=>{
            native_visuals::apply_visor_frost(world,enabled)?;
            world.resource_mut::<FieldState>().notice.clear();
            native_audio::menu_cue(world,MenuCue::Activate);Ok(())
        }
        Intent::Forest(ForestBookIntent::SetLanguage(language)) if !hidden&&matches!(page,Page::Settings|Page::Accessibility)&&!owner.waiting_guest=>{
            // Actual persisted/read-back selection (if explicitly configured)
            // drives the existing Resource. Leave the prior choice untouched
            // on error; the existing settings/error path then reports it.
            native_language::apply(world,language)?;
            world.resource_mut::<FieldState>().notice.clear();
            native_audio::menu_cue(world,MenuCue::Activate);Ok(())
        }
        Intent::Field(FieldIntent::ReducedMotion(value))=>{
            if let Some(mut water)=world.get_resource_mut::<GlobalWaterSettings>() {water.reduced_motion=value;}
            native_audio::menu_cue(world,MenuCue::Activate);Ok(())
        }
        // Never accept the isolated studio demo's visible 8-character invite.
        Intent::Field(FieldIntent::Join{..})=>Err("Nur die private E249-Einladungsdatei ist gueltig.".into()),
        _=>Ok(()), // stale/duplicate/inapplicable action cannot mutate authority
    }
}
pub(super) fn book_intents(world:&mut World, readers:&mut SystemState<(MessageReader<FieldIntent>,MessageReader<ForestBookIntent>)>) {
    let intents:Vec<_>={let Ok((mut ordinary,mut forest))=readers.get_mut(world) else {return;};ordinary.read().cloned().map(Intent::Field)
        .chain(forest.read().cloned().map(Intent::Forest)).collect()};
    if intents.is_empty() {return;}
    if crate::global_session_bridge::start_trace(0,"book intents received; before controller scope") {
        use std::io::Write;
        let mut out=std::io::stderr().lock();
        let _=writeln!(out,"E339_START_TRACE SIZE controller={} play={} bridge={} view={} decor={} visuals={}",
            std::mem::size_of::<NativeBookController>(),std::mem::size_of::<NativeSessionPlay>(),
            std::mem::size_of::<GlobalSessionBridge>(),std::mem::size_of::<WorldView>(),
            std::mem::size_of::<GlobalDecorBridge>(),std::mem::size_of::<native_visuals::NativeVisualSession>());
        let _=out.flush();
    }
    world.resource_scope(|world,mut owner:Mut<NativeBookController>| {
        crate::global_session_bridge::start_trace(1,"inside book controller scope; before handle");
        for intent in intents {
            if native_loading::input_blocked(world){break;} // these messages were drained; never replay
            let connection=matches!(&intent,Intent::Forest(ForestBookIntent::JoinPrivateFile{..}|ForestBookIntent::ProductHost{..}|ForestBookIntent::ProductJoinPrivateFile{..})|Intent::Field(FieldIntent::Host{..}));
            if let Err(e)=handle(world,&mut owner,intent) {
                native_station::autoproof::note_failure(world,"book_intent",&e);
                native_audio::menu_cue(world,if connection {MenuCue::ConnectionError}else{MenuCue::Reject});
                let active=world.contains_resource::<NativeSessionPlay>();
                if !active&&owner.station_wait.is_none()&&owner.hd_wait.is_none(){owner.reset_product_home();}
                owner.refresh_candidate();
                present(world,if active {Page::Pause}else{Page::Home},e);
            }
        }
    });
}
/// Actual asynchronous V9/V10 UI acknowledgement. Never synthesize a receipt
/// from sending, changing a shared read, timeout or unrelated host operation.
fn guest_shop_feedback(world:&mut World,play:&mut NativeSessionPlay,notice:String,cue:Option<MenuCue>,from_book:bool){
    if !play.fatal_visual&&play.bridge.fault().is_none(){play.status=notice.clone();}
    if let Some(cue)=cue{native_audio::menu_cue(world,cue);}
    if from_book&&world.get_resource::<FieldState>().is_some_and(|s|!s.is_hidden()&&s.page==Page::Shop){
        world.resource_mut::<FieldState>().present_workbench(notice);
    }
}
fn observe_guest_shop(world:&mut World,play:&mut NativeSessionPlay,tick:Option<&ControlsTick>){
    if !world.contains_resource::<NativeBookController>(){return;}
    let lang=native_language::selected(world);let t=|de:&'static str,en:&'static str|lang.text(de,en);
    let binding=GuestShopBinding::current(play);
    let core_pending=play.bridge.guest_equipment_pending();
    world.resource_scope(|world,mut owner:Mut<NativeBookController>|{
        let from_book=std::mem::take(&mut owner.purchase_in_flight);
        if std::mem::take(&mut owner.guest_queue_rejected){
            guest_shop_feedback(world,play,t("Ausruestung oder Bindung geaendert; Anfrage nicht gesendet.","Equipment or session changed; request not sent.").into(),Some(MenuCue::Reject),true);
        }
        // Clear only the local presentation tracker if the actual binding was
        // lost. A transaction might already be committed on the host: unknown
        // is not a denied purchase and must never cause a local compensating debit.
        if owner.guest_pending.is_some_and(|p|Some(p.binding)!=binding){
            let old=owner.guest_pending.take().expect("actual pending read");
            guest_shop_feedback(world,play,t("Gast-Verbindung geaendert; Host-Ergebnis nicht bestaetigt.","Guest connection changed; host result not confirmed.").into(),None,old.from_book);
        }
        if let Some(tick)=tick{
            if let Some(sent)=tick.sent_guest_equipment_order(){
                match sent{
                    Ok(serial)=>{
                        if let Some((binding,order))=binding.zip(core_pending).filter(|(_,o)|o.sequence==*serial){
                            owner.guest_pending=Some(GuestPendingShop{binding,order,from_book});
                            guest_shop_feedback(world,play,t("Anfrage an Host gesendet; Bestaetigung steht aus.","Request sent to host; awaiting confirmation.").into(),None,from_book);
                        }else{guest_shop_feedback(world,play,t("Host-Auftrag gesendet; Ergebnis noch nicht bestaetigt.","Host order sent; result not yet confirmed.").into(),None,from_book);}
                    }
                    Err(e)=>guest_shop_feedback(world,play,format!("{}: {e}",t("Anfrage nicht gesendet","Request not sent")),Some(MenuCue::Reject),from_book),
                }
            }else if from_book{
                if let Some((binding,order))=binding.zip(core_pending){owner.guest_pending=Some(GuestPendingShop{binding,order,from_book});}
                else{guest_shop_feedback(world,play,t("Anfrage nicht bestaetigt; erneut waehlen.","Request not confirmed; select again.").into(),None,from_book);}
            }
            for (bound,result) in tick.received_guest_equipment_orders(){
                let incoming=GuestShopBinding{world:bound.world,session:bound.session};
                if Some(incoming)!=binding||!owner.guest_pending.is_some_and(|p|p.binding==incoming&&p.order==result.order){continue;}
                let pending=owner.guest_pending.take().expect("matching actual equipment order");
                let (notice,cue)=match result.outcome{
                    EquipmentOrderOutcome::Granted{purchased:true,..}=>(t("Kauf und Ausruestung vom Host bestaetigt.","Purchase and equipment confirmed by host.").into(),MenuCue::Purchase),
                    EquipmentOrderOutcome::Granted{..}=>(t("Ausruestung vom Host bestaetigt.","Equipment confirmed by host.").into(),MenuCue::Activate),
                    EquipmentOrderOutcome::Denied(reason)=>{
                        use transport::EquipmentDenial as D;
                        let why=match reason{D::Access=>t("aktueller Standort nicht freigegeben","current location not approved"),D::StaleEquipment=>t("Ausruestung nicht mehr aktuell","equipment no longer current"),
                            D::Unavailable=>t("Werkzeug nicht verfuegbar","tool unavailable"),D::NotOwned=>t("Werkzeug nicht im Besitz","tool not owned"),
                            D::EconomyRejected=>t("Host-Wirtschaft hat Kauf abgelehnt","host economy rejected purchase"),D::Exhausted=>t("Auftragsgrenze erreicht","order limit reached")};
                        (format!("Host: {why}."),MenuCue::Reject)
                    },
                };
                guest_shop_feedback(world,play,notice,Some(cue),pending.from_book);
            }
        }else if from_book{
            // An error in the actual frame is not proof the reliable command
            // never entered the core. Preserve its exact pending ID if known.
            if let Some((binding,order))=binding.zip(core_pending){owner.guest_pending=Some(GuestPendingShop{binding,order,from_book});}
            guest_shop_feedback(world,play,t("Host-Ergebnis noch nicht bestaetigt.","Host result not yet confirmed.").into(),None,from_book);
        }
        if owner.guest_pending.is_some_and(|p|Some(p.order)!=core_pending){
            let old=owner.guest_pending.take().expect("no longer tracked actual order");
            guest_shop_feedback(world,play,t("Host-Ergebnis nicht bestaetigt; nur den aktuellen Host-Katalog verwenden.","Host result not confirmed; use the current host catalog only.").into(),None,old.from_book);
        }
        // Core retry ownership persists after book Back/Resume. Do not block
        // the whole menu (including Leave) merely because it awaits a result.
    });
}
/// One actual local shop/scene confirmation in the already accepted owner
/// frame. The private DTO cannot be cloned from an arbitrary catalogue price,
/// remote request or merely a displayed/held tool.
struct JetpackShopWitness{world:replica::WorldIdentity,source:u64,frame:global_world_time::ConfirmedWorldFrame}
impl global_extended_owner::NativeJetpackAccess for JetpackShopWitness{
    fn local_jetpack_access(&self,bridge:&GlobalSessionBridge)->bool{
        (bridge.jetpack_solo_selected()||bridge.hd_combined_host_jetpack_selected())&&!bridge.hd_network_quarantined()&&bridge.extended_world_identity()==Some(self.world)
            &&bridge.source_sequence()==Some(self.source)&&bridge.extended_active_frame()==Some(self.frame)
            &&bridge.confirmed_world_time().is_some_and(|t|t.confirmed_frame==self.frame.frame)
            &&self.frame.simulated_dt_s>0.&&bridge.fault().is_none()&&!bridge.station_solo_pending()&&!bridge.station_solo_seated()
            &&bridge.runtime().movement().grounded()&&!bridge.runtime().movement().swimming()
    }
}
/// Consume once after the actual native scene tick and before its existing
/// shared finalizer. No independent wallet, unconfirmed frame, free equipment
/// or new ShopAction/tool index is introduced.
pub(super) fn accept_jetpack_shop_result(world:&mut World,play:&mut NativeSessionPlay,tick:&ControlsTick,current_shop_scene:bool){
    let in_flight=world.get_resource_mut::<NativeBookController>().and_then(|mut book|book.jetpack_in_flight.take());
    let Some(identity)=in_flight else{return;};
    let result=(||->Result<(),String>{
        if !current_shop_scene||!(play.bridge.jetpack_solo_selected()||play.bridge.hd_combined_host_jetpack_selected())
            ||play.bridge.hd_network_quarantined()||play.fatal_visual||tick.session.authority_fault.is_some()
            ||!native_jetpack::ready_for_purchase(world,&play.root)
            ||!world.get_resource::<FieldState>().is_some_and(|s|!s.is_hidden()&&s.page==Page::Shop)
            ||!world.contains_resource::<global_extended_owner::ExtendedSessionOwner>(){
            return Err("Actual Jetpack shop scene no longer available".into());}
        let frame=tick.session.confirmed_world_frame.ok_or("actual Jetpack shop frame unavailable")?;
        let witness=JetpackShopWitness{world:identity,source:play.bridge.source_sequence().ok_or("actual Jetpack source unavailable")?,frame};
        world.resource_scope(|_,mut owner:Mut<global_extended_owner::ExtendedSessionOwner>|owner.purchase_local_jetpack(&mut play.bridge,&witness))
    })();
    play.revoke_jetpack_input();
    let lang=native_language::selected(world);
    let notice=match result{Ok(())=>{
        native_audio::menu_cue(world,MenuCue::Purchase);
        lang.text("Jetpack gekauft. Zum Fliegen Sprung halten.","Jetpack purchased. Hold jump to fly.").to_owned()
    },Err(e)=>{native_audio::menu_cue(world,MenuCue::Reject);e}};
    present(world,Page::Pause,notice);
}
pub(super) fn accept_shop_result(world:&mut World,play:&mut NativeSessionPlay,tick:&ControlsTick) {
    if play.bridge.role()==SessionRole::Guest&&play.bridge.guest_equipment_v9_status().0{
        observe_guest_shop(world,play,Some(tick));return;
    }
    let in_flight=world.get_resource_mut::<NativeBookController>().is_some_and(|mut owner|std::mem::take(&mut owner.purchase_in_flight));
    if !in_flight {return;}
    let result=match &tick.session.authority {
        SessionFrameAuthority::Solo(r)=>r.shop.as_ref(),SessionFrameAuthority::Host {shop,..}=>shop.as_ref(),_=>None,
    };
    let cue=match result {Some(Ok(outcome)) if outcome.purchased=>MenuCue::Purchase,Some(Ok(_))=>MenuCue::Activate,_=>MenuCue::Reject};
    native_audio::menu_cue(world,cue);
    if result.is_some_and(|r|r.is_ok()){
        if let Some(mut guide)=world.get_resource_mut::<tutorial::StarterTutorial>(){guide.confirmed_shop();}
    }
    let lang=native_language::selected(world);
    let notice=match result {
        Some(Ok(outcome)) if play.bridge.hd_sandbox_world().is_some()&&outcome.purchased=>{
            // Report only a genuine accepted ShopOutcome and actual current
            // ledger/source for the later E247 native acceptance. No fake
            // empty wallet or synthetic paid amount: frozen starter funds
            // stay real, the existing Sandbox purchase debits exactly zero.
            if let Some(e)=play.bridge.economy(){if let Some(tool)=e.tools().get(outcome.selected_index){
                println!("E247_HD_SANDBOX_PURCHASE tool={} owned={} selected={} spent={:.9} balance={:.9} area={:.9} source={:?}",
                    tool.id,e.is_owned(outcome.selected_index),e.selected_index(),e.persistence_terms().2,e.balance(),e.area(),play.bridge.source_sequence());}}
            lang.text("Sandbox: Werkzeug kostenlos freigeschaltet und ausgeruestet.","Sandbox: tool unlocked and equipped for free.").into()
        },
        Some(Ok(_))=>lang.text("Werkzeug bestaetigt und ausgeruestet.","Tool confirmed and equipped.").into(),
        Some(Err(e))=>e.clone(),None=>lang.text("Kauf nicht ausgefuehrt; bitte erneut anfragen.","Purchase not completed; please request again.").into(),
    };
    present(world,Page::Pause,notice);
}
pub(super) fn reject_shop_result(world:&mut World,play:&mut NativeSessionPlay) {
    if world.get_resource_mut::<NativeBookController>().is_some_and(|mut book|book.jetpack_in_flight.take().is_some()){
        let lang=native_language::selected(world);native_audio::menu_cue(world,MenuCue::Reject);
        present(world,Page::Pause,lang.text("Jetpack-Kauf nicht bestaetigt.","Jetpack purchase not confirmed."));
    }
    if play.bridge.role()==SessionRole::Guest&&play.bridge.guest_equipment_v9_status().0{observe_guest_shop(world,play,None);return;}
    let in_flight=world.get_resource_mut::<NativeBookController>().is_some_and(|mut owner|std::mem::take(&mut owner.purchase_in_flight));
    if in_flight {let lang=native_language::selected(world);native_audio::menu_cue(world,MenuCue::Reject);present(world,Page::Pause,lang.text("Kauf nicht bestaetigt.","Purchase not confirmed."));}
}
/// Next financial goal among actual supported tools and sequential vehicle
/// purchases. Does not authorize a purchase or assume a ready service pad,
/// workshop, research station or an unavailable guest economy.
fn next_equipment_goal(world:&World,play:&NativeSessionPlay)->Option<(String,f64)>{
    let lang=native_language::selected(world);
    if play.bridge.role()==SessionRole::Guest{
        let read=play.controls.guest_equipment_read(&play.bridge)?;
        return read.tools.iter().enumerate().filter(|(index,_)|!read.snapshot.owned(*index))
            .filter_map(|(i,t)|Some((lang.equipment_name(&t.id,&t.name),read.snapshot.offer(i)?.price)))
            .min_by(|a,b|a.1.total_cmp(&b.1));
    }
    let economy=play.bridge.economy()?;
    let tool=economy.tools().iter().enumerate()
        .filter(|(i,t)|!economy.is_owned(*i)&&economy.catalog_heat_terms(*i).is_some()&&t.price.is_finite()&&t.price>=0.)
        .min_by(|(_,a),(_,b)|a.price.total_cmp(&b.price))
        .map(|(_,t)|(lang.equipment_name(&t.id,&t.name),t.price));
    let vehicle=(||{
        let owner=world.get_resource::<global_extended_owner::ExtendedSessionOwner>()?;
        let actual=world.get_resource::<fleet::Fleet>()?;
        if play.bridge.extended_world_identity()!=Some(owner.world_identity())||owner.fault().is_some(){return None;}
        let profile=owner.fleet_profile()?;
        let research=owner.paid_fleet_machine_factors().ok()?;
        let proof=actual.garage_ledger().ok()?;
        if !proof.matches_researched_profile(profile,research){return None;}
        let i=proof.owned().iter().position(|&owned|!owned)?;
        // Actual Fleet requires the previous paid tier, even if a later
        // vehicle's price is lower. The garage proof also checks the chain.
        if i>0&&!proof.owned()[i-1]{return None;}
        let t=profile.tiers.get(i)?;
        Some((format!("{} ({})",t.name,lang.text("Basis","Base")),t.price))
    })();
    match (tool,vehicle){
        (Some(t),Some(v))=>Some(if v.1<t.1{v}else{t}),
        (Some(t),None)=>Some(t),(None,Some(v))=>Some(v),(None,None)=>None,
    }
}
/// Current native read only: actual confirmed area/wallet/story and the real
/// bounded statistics owner. A guest without authenticated data is not zero.
fn journal_read(world:&World)->Option<cozy_menu::ForestBookJournal> {
    use global_progress_stats::{Rate,Eta,Scope};
    let lang=native_language::selected(world);let t=|de:&'static str,en:&'static str|lang.text(de,en);
    let play=world.get_resource::<NativeSessionPlay>()?;
    if play.fatal_visual||play.bridge.fault().is_some(){return None;}
    let h=play.controls.hud(&play.bridge).ok()?;
    let area=h.confirmed_area_m2.filter(|v|v.is_finite()&&*v>=0.)?;
    let wallet=h.confirmed_balance.filter(|v|v.is_finite()&&*v>=0.);
    let story=h.confirmed_local_pose.and_then(|p|DVec3::from_array(p.foot_body).try_normalize()).and_then(|d|
        play.bridge.story_hud(d).or_else(||play.bridge.guest_story_view().map(|s|s.hud(d))));
    let next=next_equipment_goal(world,play);
    let region=story.and_then(|s|s.nearby).map(|p|(p.progress.total_area.as_m2()-p.progress.thawed_area.as_m2()).max(0.));
    let owner=world.get_resource::<global_extended_owner::ExtendedSessionOwner>();
    let report=owner.and_then(|o|o.progress_report(&play.bridge,Scope::Team,region,next.as_ref().map(|t|t.1)).ok());
    // Personal observation is not the full historical team area. Actual
    // canonical HostPlayer includes accepted local foot and fleet receipts,
    // but neither another player nor autonomous robot work.
    let unknown=||t("Nicht bestätigt","Not confirmed").to_owned();
    let personal=owner.and_then(|o|o.progress_report(&play.bridge,Scope::HostPlayer,None,None).ok())
        .map(|r|format!("{} m²",lang.plain_decimal(r.observed.area_m2,3))).unwrap_or_else(unknown);
    let eta=|v:Eta|match v {
        Eta::Estimate{seconds} if seconds.is_finite()&&seconds>=0.=>if seconds<60.{format!("~{} s",lang.plain_decimal(seconds,0))}else{format!("~{} min",lang.plain_decimal(seconds/60.,1))},
        Eta::Complete=>t("Erreicht","Reached").into(),Eta::Waiting=>t("Messung läuft","Measuring").into(),Eta::Stopped=>t("Keine aktuelle Rate","No current rate").into(),
        Eta::Unstable=>t("Rate schwankt","Unstable rate").into(),_=>t("Nicht verfügbar","Unavailable").into(),
    };
    let rate=report.as_ref().map(|r|{
        let area=r.area_rate_m2_s.stability;let income=r.income_rate_euros_s.stability;
        match (area,income){
            (Rate::Stable(a),Rate::Stable(e))=>format!("{} m²/s | {} €/s",lang.plain_decimal(a,3),lang.plain_decimal(e,2)),
            (Rate::Learning{measured_seconds},Rate::Learning{..})=>format!("{} {}/30 s",t("Messung","Measuring"),lang.plain_decimal(f64::from(measured_seconds),0)),
            (Rate::Idle,Rate::Idle)=>t("Keine aktuelle Rate","No current rate").into(),
            (Rate::Unstable,Rate::Unstable)=>t("Rate schwankt","Unstable rate").into(),
            (a,e)=>{
                let text=|r:Rate,unit:&str|match r{
                    Rate::Stable(v)=>format!("{} {unit}",lang.plain_decimal(v,2)),Rate::Learning{..}=>t("Messung","Measuring").into(),
                    Rate::Idle=>t("Stillstand","Idle").into(),Rate::Unstable=>t("Schwankt","Unstable").into(),
                };
                format!("{} | {}",text(a,"m²/s"),text(e,"€/s"))
            }
        }
    }).unwrap_or_else(||t("Noch nicht bestätigt","Not yet confirmed").into());
    let next_label=next.map(|(name,price)|format!("{name} · {} €",lang.plain_decimal(price,2))).unwrap_or_else(||t("Keine bestätigte Auswahl","No confirmed selection").into());
    let region_label=report.as_ref().map(|r|eta(r.team_region_eta_if_focused)).unwrap_or_else(unknown);
    let next_eta=report.as_ref().map(|r|eta(r.team_next_purchase_eta)).unwrap_or_else(unknown);
    Some(cozy_menu::ForestBookJournal{rows:vec![
        (t("Teamfläche","Team area").into(),format!("{} m²",lang.plain_decimal(area,3))),
        (t("Du (seit Messbeginn)","You (since measurement)").into(),personal),
        (t("Teamguthaben","Team balance").into(),wallet.map(|v|format!("{} €",lang.plain_decimal(v,2))).unwrap_or_else(unknown)),
        (t("Erwachte Dörfer","Restored villages").into(),story.map(|s|format!("{} / {} {}",s.villages_restored,s.villages_total,t("wiederhergestellt","restored"))).unwrap_or_else(unknown)),
        (t("Teamrate / Einkommen","Team rate / income").into(),rate),
        (t("Kaufziel (Tool/Fzg.)","Purchase goal (tool/vehicle)").into(),next_label),
        (t("Kauf-ETA (Teamtempo)","Purchase ETA (team rate)").into(),next_eta),
        (t("Dorf-ETA (Team dort)","Village ETA (team there)").into(),region_label),
    ]})
}
fn jetpack_shop_ready(world:&World,book:&NativeBookController,play:&NativeSessionPlay,actual:&global_extended_owner::ExtendedSessionOwner)->bool{
    // Current selected owner, actual published scene, no seat, no stale shop.
    let current=play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp());
    (book.jetpack||book.hd_combined_v17)&&actual.jetpack_selected()&&actual.fault().is_none()
        &&(play.bridge.jetpack_solo_selected()||play.bridge.hd_combined_host_jetpack_selected())&&!play.bridge.hd_network_quarantined()
        &&native_jetpack::ready_for_purchase(world,&play.root)
        &&play.bridge.extended_world_identity()==Some(actual.world_identity())&&play.bridge.fault().is_none()&&!play.fatal_visual
        &&play.history_ready&&play.snow_ready&&current.is_some()&&current==play.object_stamp
        &&world.get_resource::<Pilot>().is_some_and(|p|play.object_scene_frame==Some(p.frame))
        &&world.get_resource::<WorldView>().is_some_and(|v|v.center.is_some())
        &&world.get_resource::<GlobalStreamRender>().is_some_and(|s|s.observers_ready())
        &&!play.bridge.station_solo_pending()&&!play.bridge.station_solo_seated()
        &&play.bridge.runtime().movement().grounded()&&!play.bridge.runtime().movement().swimming()
        &&world.get_resource::<fleet::Fleet>().is_none_or(|f|!f.seated()&&!f.garage_open())
        &&normal_save_ready(world,book,play)
}
fn catalog(play:Option<&NativeSessionPlay>,guest_ui_pending:bool,local_ui_pending:bool,actual:Option<&global_extended_owner::ExtendedSessionOwner>,jetpack_ready:bool,jetpack_pending:bool,lang:Language)->(Vec<CatalogItem>,Option<cozy_menu::ForestBookShopWallet>) {
    use cozy_menu::{CatalogHeat,CatalogLive,CatalogViewRole,ForestBookShopWallet};
    let confirmed_wallet=|value:f64| (value.is_finite()&&value>=0.).then_some(ForestBookShopWallet{balance:value});
    let Some(play)=play else{return (Vec::new(),None);};
    let t=|de:&'static str,en:&'static str|lang.text(de,en);
    let price=|p:f64|format!("{} {} €",t("Preis","Price"),lang.plain_decimal(p,2));
    let direct=|budget:f64,step:f64,reach:f64|format!("Max. {} m²/s | {} m",lang.plain_decimal(budget/step,3),lang.plain_decimal(reach,2));
    let configured=|budget:f64,step:f64|format!("Max. {} {} | {} s",lang.plain_decimal(budget,3),t("m²/Impuls","m²/pulse"),lang.plain_decimal(step,2));
    if play.bridge.role()==SessionRole::Guest{
        let Some(read)=play.controls.guest_equipment_read(&play.bridge)else{return (Vec::new(),None);};
        let pending=guest_ui_pending||play.bridge.guest_equipment_pending().is_some();let ready=guest_shop_available(play);
        let configured_v10=play.bridge.guest_equipment_v10_status().1;
        let items=read.tools.iter().enumerate().filter_map(|(i,tool)|{
            let illustration=global_cozy_hud::equipment_icon(&tool.id)?;
            let owned=read.snapshot.owned(i);let equipped=usize::from(read.snapshot.equipped.index)==i;
            let offer=read.snapshot.offer(i);let affordable=offer.is_some_and(|o|read.snapshot.balance>=o.price);
            Some(CatalogItem{id:tool.id.clone(),name:tool.name.clone(),illustration,
                // Canonical identity/name unchanged. Existing menu translates
                // the stable name using E170, never the ID or price terms.
                caption:offer.map_or_else(||t("Gast: noch nicht freigegeben","Guest: not yet available").into(),|o|{
                    if configured_v10&&i>=transport::DIRECT_COUNT{configured(o.budget_m2,f64::from(o.step_s))}
                    else{direct(o.budget_m2,f64::from(o.step_s),f64::from(o.reach_m))}
                }),
                price_label:if equipped{t("Ausgeruestet","Equipped").into()}else if owned{t("Gemeinsamer Besitz","Shared ownership").into()}else if let Some(o)=offer{price(o.price)}else{t("Nicht freigegeben","Unavailable").into()},
                action_label:if offer.is_none(){CatalogActionLabel::Unavailable}else if equipped{CatalogActionLabel::Equipped}
                    else if owned{CatalogActionLabel::Equip}else{CatalogActionLabel::PurchaseRequest},
                live:Some(CatalogLive{owned,equipped,price_euros:offer.filter(|_|!owned).map(|o|o.price),
                    heat:offer.and_then(|o|CatalogHeat::from_offer(o.budget_m2,f64::from(o.step_s),f64::from(o.reach_m),configured_v10&&i>=transport::DIRECT_COUNT)),
                    role:CatalogViewRole::Guest}),
                available:ready&&!pending&&!equipped&&offer.is_some()&&(owned||affordable),
                availability_label:if offer.is_none(){if configured_v10{t("Gast-Werkzeug nicht verfuegbar","Guest tool unavailable").into()}else{t("Gast-Direktwerkzeug nicht verfuegbar","Guest direct tool unavailable").into()}}
                    else if pending{t("Host-Bestaetigung steht aus","Awaiting host confirmation").into()}
                    else if equipped{t("Aktuell ausgeruestet","Currently equipped").into()}else if !ready{t("Aktueller Host-Katalog/Standort nicht bestaetigt","Current host catalog/location not confirmed").into()}
                    else if owned{t("Ausruesten (kein Kauf)","Equip (no purchase)").into()}else if affordable{t("Kauf beim Host anfragen","Request purchase from host").into()}else{t("Bestaetigtes Guthaben reicht nicht","Insufficient confirmed balance").into()},
            })
        }).collect();
        return (items,confirmed_wallet(read.snapshot.balance));
    }
    let Some(economy)=play.bridge.economy() else {return (Vec::new(),None)};
    let hd_sandbox=play.bridge.hd_sandbox_world().is_some()&&economy.sandbox();
    let local_ready=play.snow_ready&&!play.fatal_visual&&play.bridge.fault().is_none();
    let mut items:Vec<_>=economy.tools().iter().enumerate().filter_map(|(i,tool)|{
        let illustration=global_cozy_hud::equipment_icon(&tool.id)?;
        let owned=economy.is_owned(i);
        let terms=economy.catalog_heat_terms(i);
        let supported=terms.is_some();
        let caption=match terms{
            Some((offer,step,false))=>direct(offer.budget_m2,f64::from(step),f64::from(offer.reach_m)),
            Some((offer,step,true))=>configured(offer.budget_m2,f64::from(step)),
            None=>t("Noch nicht freigegeben","Not yet available").into(),
        };
        Some(CatalogItem {id:tool.id.clone(),name:tool.name.clone(),illustration,
            caption,
            price_label:if owned {t("Im Besitz","Owned").into()}else if hd_sandbox&&supported{t("Sandbox: kostenlos","Sandbox: free").into()}else{price(tool.price)},
            action_label:if hd_sandbox&&!supported{CatalogActionLabel::Unavailable}else if hd_sandbox&&owned{CatalogActionLabel::Equip}else{CatalogActionLabel::PurchaseRequest},
            live:Some(CatalogLive{owned,equipped:economy.selected_index()==i,price_euros:(!owned&&supported&&!economy.sandbox()).then_some(tool.price),
                heat:terms.and_then(|(offer,step,configured)|CatalogHeat::from_offer(offer.budget_m2,f64::from(step),f64::from(offer.reach_m),configured)),
                role:if economy.sandbox(){CatalogViewRole::Sandbox}else{CatalogViewRole::Local}}),
            available:local_ready&&!local_ui_pending&&supported&&(owned||economy.sandbox()||economy.balance()>=tool.price),
            availability_label:if local_ui_pending{t("Kauf wartet. Zurueck bricht ab.","Purchase waiting. Back cancels.").into()}
                else if !local_ready{t("Werkbank nicht verfuegbar","Workbench unavailable").into()}
                else if !supported {t("Nicht verfuegbar","Unavailable").into()}else if economy.selected_index()==i{t("Aktuell ausgeruestet","Currently equipped").into()}else if owned {t("Ausruestbar","Can equip").into()}
                else if hd_sandbox{t("Kostenlos freischalten (kein Spielstand)","Unlock free (no save)").into()}
                else if economy.sandbox()||economy.balance()>=tool.price {t("Kauf moeglich","Purchase available").into()}else{t("Guthaben reicht nicht","Insufficient funds").into()},
        })
    }).collect();
    if let Some(owner)=actual.filter(|o|o.jetpack_selected()&&(play.bridge.jetpack_solo_selected()||play.bridge.hd_combined_host_jetpack_selected())&&!play.bridge.hd_network_quarantined()&&play.bridge.extended_world_identity()==Some(o.world_identity())){
        if let Some(profile)=owner.jetpack_profile(){
            let owned=owner.jetpack_owned();let prerequisite=global_extended_checkpoint::jetpack_prerequisite(economy).is_some();
            let affordable=economy.balance()>=profile.price();
            items.push(CatalogItem{id:"jetpack".into(),name:"Jetpack".into(),illustration:"ui/catalog/jetpack.png".into(),
                caption:format!("{} s | {}",lang.plain_decimal(profile.reserve_capacity_s(),1),t("Sprung halten","Hold jump")),
                price_label:if owned{t("Im Besitz","Owned").into()}else{price(profile.price())},
                action_label:if owned{CatalogActionLabel::Equipped}else{CatalogActionLabel::PurchaseRequest},
                live:Some(CatalogLive{owned,equipped:owned,price_euros:(!owned).then_some(profile.price()),heat:None,role:CatalogViewRole::Local}),
                available:jetpack_ready&&!jetpack_pending&&!local_ui_pending&&!owned&&prerequisite&&affordable,
                availability_label:if owned{t("Automatisch getragen","Always equipped").into()}
                    else if local_ui_pending{t("Kauf wartet. Zurueck bricht ab.","Purchase waiting. Back cancels.").into()}
                    else if jetpack_pending{t("Kauf wird bestaetigt","Confirming purchase").into()}
                    else if !jetpack_ready{t("Werkbank noch nicht bestaetigt","Workbench not confirmed").into()}
                    else if !prerequisite{t("Zuerst ein Werkzeug kaufen","Buy a tool first").into()}
                    else if !affordable{t("Guthaben reicht nicht","Insufficient funds").into()}else{t("Kauf moeglich","Purchase available").into()},
            });
        }
    }
    (items,(!economy.sandbox()).then(||confirmed_wallet(economy.balance())).flatten())
}
fn catalog_same(a:&[CatalogItem],b:&[CatalogItem])->bool {
    a.len()==b.len()&&a.iter().zip(b).all(|(a,b)|a.id==b.id&&a.name==b.name&&a.caption==b.caption
        &&a.illustration==b.illustration&&a.price_label==b.price_label&&a.action_label==b.action_label&&a.available==b.available&&a.availability_label==b.availability_label&&a.live==b.live)
}
fn advance_station_wait(world:&mut World,owner:&mut NativeBookController)->Result<(),String>{
    let lang=native_language::selected(world);
    let Some(wait)=owner.station_wait.take()else{return Ok(());};
    if Instant::now()>=wait.deadline()||world.resource::<ButtonInput<KeyCode>>().just_pressed(KeyCode::Escape){
        return Err(lang.text("Originalstation laden beendet oder Zeitgrenze erreicht; kein Spielstand wurde geschrieben.","Original station loading cancelled or timed out; no save written.").into());}
    match wait{
        StationStartWait::Sources{mut source,slot,deadline}=>{
            if source.robot_track_profile()!=owner.robot_track_profile.as_ref()||source.generator_terms()!=owner.generator_terms
                ||!owner.selected_generation_matches(source.save_profile())||!owner.selected_station_slot(&slot){return Err("selected original station/robot tracks/generator generation or private slot changed".into());}
            if !source.refresh(world,&owner.root)?{owner.station_wait=Some(StationStartWait::Sources{source,slot,deadline});return Ok(());}
            // Revalidate the exact originally selected private slot at the
            // sole actual construction, not a second later UI choice.
            if slot.already_owned{if !regular_slot(&slot.path){return Err("Ausgewaehlter V5-Speicherplatz geaendert.".into());}}else{absent_slot(&slot.path)?;}
            let plan=owner.normal_plan.as_ref().ok_or("Ausgewaehlter Originalstationsplan fehlt")?;
            if owner.generation_v2&&slot.already_owned&&crate::native_station::qa::enabled(){
                crate::native_station::qa::before_resume(&slot.path);
            }
            let prepared=source.finish(world,&owner.root,plan,owner.direction,owner.heading)?;
            let guard=prepared.install(world)?;
            if world.resource::<NativeSessionPlay>().bridge.compact_extended_selected()!=owner.compact_station
                ||!owner.selected_generation_matches(world.resource::<NativeSessionPlay>().bridge.profile())
                ||!owner.matching_extended_selection(world.resource::<global_extended_owner::ExtendedSessionOwner>())
                ||guard.combined_station_industry_enabled()!=owner.combined_industry{
                return Err("Tatsaechlicher Stationsbesitzer weicht von der expliziten Auswahl ab.".into());}
            owner.station_wait=Some(StationStartWait::Quarantine{guard,slot,deadline:Instant::now()+STATION_LOAD_LIMIT});
            present(world,Page::Home,lang.text("Originalstation, echte Schneeschicht und HD-Kollision werden bestaetigt ... Esc bricht ab.","Confirming original station, actual snow and HD collision ... Esc to cancel."));
        },
        StationStartWait::Quarantine{guard,slot,deadline}=>{
            if !owner.selected_station_slot(&slot)||!world.get_resource::<global_extended_owner::ExtendedSessionOwner>().is_some_and(|actual|
                owner.matching_extended_selection(actual)&&native_robots::RobotModels::matches_support_profile(world,actual.robot_track_profile())
                    &&world.get_resource::<NativeSessionPlay>().is_some_and(|p|owner.selected_generation_matches(p.bridge.profile())
                        &&native_industry_scene::generator_profile_matches(world,p.bridge.profile().identity(),actual.generator_terms()))){
                return Err("actual selected station/robot tracks quarantine profile differs".into());
            }
            let Some(read)=native_station_activation::current_activation_read(world,&guard)? else{
                owner.station_wait=Some(StationStartWait::Quarantine{guard,slot,deadline});return Ok(());};
            native_station_activation::release(world,guard,read)?;
            owner.check_product_role(world,world.resource::<NativeSessionPlay>())?;
            // Same actual pair, now released. Existing real lifecycle owners
            // begin only after successful native geometry/model/HD proof.
            native_audio::begin_session(world);native_visuals::begin_session(world);native_configured_fx::begin_session(world);native_story::begin_session(world);
            if let Some(mut wet)=world.get_resource_mut::<MeltWetness>(){wet.clear();}
            report_station_qa_release(world,owner,Some(&slot));
            owner.active_slot=Some(slot);owner.suppress_input=true;owner.discard_confirm=None;
            hide_book(world,owner);native_audio::menu_cue(world,MenuCue::Activate);
        },
    }Ok(())
}
fn advance_hd_network_wait(world:&mut World,owner:&mut NativeBookController)->Result<(),String>{
    let Some(wait)=owner.hd_wait.as_ref()else{return Ok(());};
    if world.get_resource::<ButtonInput<KeyCode>>().is_some_and(|keys|keys.just_pressed(KeyCode::Escape)){
        return Err("Original-HD-Netzwerk-Aufbau abgebrochen; kein Spielstand veraendert.".into());
    }
    if Instant::now()>=wait.deadline{return Err("Original-HD-Netzwerk: aktuelle Geometrie/Verbindung nicht bestaetigt (Zeitlimit).".into());}
    if wait.startup.is_some(){
        let source={let wait=owner.hd_wait.as_mut().expect("actual pending V17 source");
            let source=wait.startup.as_mut().expect("actual pending V17 source");
            if !source.refresh(world,&owner.root)?{return Ok(());}
            wait.startup.take().ok_or("actual V17 source disappeared")?};
        let target=owner.product.as_ref().and_then(native_product_roles::ProductRoles::pending_invite_target);
        let ticket_out=source.finish_with_invite(world,&owner.root,owner.remote_breath_v11,owner.remote_tools_v13,target)?;
        owner.hd_wait.as_mut().expect("actual pending V17 source").ticket_out=ticket_out;
        let wait=owner.hd_wait.as_ref().expect("actual pending V17 source");
        let play=world.resource::<NativeSessionPlay>();
        if !owner.matching_compact_selection(play)||!play.bridge.hd_network_quarantined()
            ||wait.guest!=(play.bridge.role()==SessionRole::Guest)||wait.guest!=wait.slot.is_none()
            ||(!owner.local_split&&wait.guest!=wait.ticket_out.is_none())||owner.local_split&&wait.ticket_out.is_some()
            ||(wait.guest==world.contains_resource::<global_extended_owner::ExtendedSessionOwner>())
            ||world.get_resource::<global_extended_owner::ExtendedSessionOwner>().is_some_and(|o|!owner.matching_extended_selection(o)){
            return Err("actual selected V17 role/owner/slot mismatch".into());}
        return Ok(());
    }
    let play=world.get_resource::<NativeSessionPlay>().ok_or("actual pending HD network session missing")?;
    if play.fatal_visual||play.bridge.fault().is_some()||play.controls.hud(&play.bridge).ok().is_some_and(|h|
        matches!(h.phase,global_session_controls::SessionPhase::GuestDisconnected|global_session_controls::SessionPhase::Faulted)){
        return Err("actual original HD network source/connection failed".into());}
    if wait.guest{
        let (opted,ready,unsupported)=play.bridge.guest_equipment_v10_status();
        if !opted||unsupported{return Err("HD network requires same actual configured V10 Guest catalogue".into());}
        if !ready||play.controls.guest_equipped_tool(&play.bridge).is_none(){return Ok(());}
    }
    if owner.hd_combined_v17{
        if !native_hd_combined_activation::advance_pending(world)?{return Ok(());}
    }else{
        let Some(proof)=native_hd_network_activation::current(world)?else{return Ok(());};
        native_hd_network_activation::release(world,proof)?;
    }
    let wait=owner.hd_wait.take().ok_or("actual pending HD native transaction disappeared")?;
    if owner.local_split&&!wait.recovery{native_split::begin(world)?;}
    owner.check_product_role(world,world.resource::<NativeSessionPlay>())?;
    if let Some(path)=wait.ticket_out{
        let play=world.resource::<NativeSessionPlay>();
        let ticket=play.controls.private_join_ticket(&play.bridge)?;
        if let Some(product)=owner.product.as_mut(){
            let published=product.publish_invitation(&path,ticket,play.bridge.profile(),
                play.bridge.network_world().ok_or("actual selected product Host world missing")?)?;
            // Exactly the successfully created path; no secret contents are
            // passed into the HUD, log, clipboard, or another user channel.
            owner.product_invitation_path=Some(published);
        }
        else{write_fieldbook_invitation(&path,ticket,play)?;}
        owner.issued_host_ticket=true;
    }
    if wait.recovery{
        owner.waiting_guest=false;owner.suppress_input=true;
        hide_book(world,owner);native_audio::menu_cue(world,MenuCue::Activate);
        Ok(())
    }else{finish_started(world,owner,wait.slot,wait.guest)}
}
pub(super) fn book_sync(world:&mut World) {
    let lang=native_language::selected(world);
    world.resource_scope(|world,mut owner:Mut<NativeBookController>|{
        if book_sync_start_phase(world,&mut owner){
            book_sync_active(world,owner,lang);
        }
    });
}
// Cold deferred construction must not run beneath the large regular fieldbook
// synchronization frame. Retain the same exclusive Update system, one resource
// scope, owner and ordering; each former early return still skips active sync.
#[inline(never)]
fn book_sync_start_phase(world:&mut World,owner:&mut Mut<NativeBookController>)->bool {
        // Runs after the real dispatch even when native_session_input or
        // dispatch returned early on scene, focus or authority quarantine.
        if let Some(reason)=owner.local_purchase_stop(world,Instant::now()){finish_local_unsent(world,owner,reason);}
        if let Some(epoch)=owner.loading_epoch{
            if !native_loading::input_blocked(world){owner.loading_epoch=None;owner.suppress_input=true;}
            else if native_loading::take_back(world)||native_loading::back_pressed(world){
                owner.deferred_entry=None;
                clear_owner(world,owner);present(world,Page::Home,"");
                native_loading::cancel(world,epoch);owner.loading_epoch=None;
                native_audio::menu_cue(world,MenuCue::Back);return false;
            }else if !world.resource::<cozy_menu::loading::LoadingScreen>().pending(){
                // Render/readiness/watchdog/device failure: discard and tear down the actual
                // owner once. Keep the opaque typed error screen with its Back action.
                // No save, purchase, or input replay.
                let had_deferred=owner.deferred_entry.take().is_some();
                if had_deferred||owner.hd_wait.is_some()||owner.station_wait.is_some()||world.contains_resource::<NativeSessionPlay>(){
                    clear_owner(world,owner);present(world,Page::Home,"");
                    native_audio::menu_cue(world,MenuCue::Reject);
                }
                return false;
            }else if owner.deferred_entry.is_some(){
                crate::global_session_bridge::start_trace(6,"book_sync deferred entry present; coverage poll");
                let Some((request,slot,guest))=owner.deferred_entry.as_mut().and_then(|e|e.take_when_covered(world))else{return false;};
                owner.deferred_entry=None;
                crate::global_session_bridge::start_trace(7,"covered entry consumed; calling start_after_cover");
                if let Err(error)=start_after_cover(world,owner,request,slot,guest){
                    native_station::autoproof::note_failure(world,"start_after_cover",&error);
                    clear_owner(world,owner);present(world,Page::Home,"");
                    native_loading::fail(world,epoch);native_audio::menu_cue(world,MenuCue::Reject);return false;
                }
            }
        }
    true
}
#[inline(never)]
fn book_sync_active(world:&mut World,mut owner:Mut<NativeBookController>,lang:Language) {
        // The approved pre-world selector supplies one choice. Consume it
        // through the existing canonical start/quarantine, never by creating
        // another role or guessing a default file/seed after world generation.
        if owner.pending_product_launch.is_some()
            &&!world.contains_resource::<NativeSessionPlay>()&&owner.hd_wait.is_none()&&owner.station_wait.is_none()
            &&world.get_resource::<cozy_menu::Art>().is_some_and(|a|a.loaded(world.resource::<AssetServer>())){
            if let Some(launch)=owner.pending_product_launch.take(){
                let result=(||->Result<(),String>{
                    owner.select_product_role(launch.role());
                    let actual={
                        let view=world.resource::<WorldView>();
                        global_save_adapter::global_save_profile(&view.terrain,&view.layout,SNOW_M)?
                    };
                    let selected=owner.product.as_mut().ok_or("actual pre-world product controller missing")?
                        .prepare_boot_request(launch,&actual)?;
                    match &selected.request{
                        NativeSessionRequest::Host{address,scope,..}=>{
                            owner.scope=*scope;owner.host_ip=*address.ip();owner.host_port=address.port();
                        }
                        NativeSessionRequest::Guest{ticket}=>owner.scope=ticket.scope(),
                        _=>{},
                    }
                    let slot=selected.slot.map(|path|OwnedSlot{path,already_owned:selected.already_owned,lease:None});
                    start(world,&mut owner,selected.request,slot,selected.guest)
                })();
                if let Err(e)=result {clear_owner(world,&mut owner);present(world,Page::Home,e);native_audio::menu_cue(world,MenuCue::Reject);}
            }
        }
        // A supervisor passed one private V2 invite before the world was
        // generated. Start only after the actual initial fieldbook art loads;
        // the ordinary existing V17 quarantine still owns all readiness.
        if !world.contains_resource::<NativeSessionPlay>()&&owner.hd_wait.is_none()&&owner.station_wait.is_none()
            &&world.get_resource::<cozy_menu::Art>().is_some_and(|a|a.loaded(world.resource::<AssetServer>())){
            let hint=world.get_resource_mut::<NativePlanetSelection>().and_then(|mut p|p.bootstrap_join.take());
            if let Some(hint)=hint{
                let result=validate_selected_join(world,&owner,&hint)
                    .and_then(|ticket|start(world,&mut owner,NativeSessionRequest::Guest{ticket},None,true));
                if let Err(e)=result{clear_owner(world,&mut owner);present(world,Page::Home,e);native_audio::menu_cue(world,MenuCue::Reject);}
            }
        }
        // Same-binding resync expires the actual Guest physical lease.
        // Re-enter the private read-only native wait and hide old world
        // presentation until a new current original source proof exists.
        if owner.hd_network&&owner.hd_wait.is_none()&&world.get_resource::<NativeSessionPlay>()
            .is_some_and(|p|p.bridge.role()==SessionRole::Guest&&p.bridge.hd_network_quarantined()){
            if !native_loading::input_blocked(world){
                match native_loading::begin(world,cozy_menu::loading::Route::Guest){
                    Ok(epoch)=>owner.loading_epoch=Some(epoch),
                    Err(_)=>{clear_owner(world,&mut owner);present(world,Page::Home,lang.text("Welt konnte nicht geladen werden.","Could not load world."));return;}
                }
            }
            owner.hd_wait=Some(HdNetworkWait{startup:None,slot:None,ticket_out:None,guest:true,recovery:true,deadline:Instant::now()+STATION_LOAD_LIMIT});
            owner.waiting_guest=true;owner.suppress_input=true;
            present(world,Page::Invite,lang.text("Original-HD-Welt nach Recovery erneut bestaetigen. Esc bricht ab.",
                "Reconfirming original HD world after recovery. Esc cancels."));
        }
        if owner.hd_wait.is_some(){if let Err(e)=advance_hd_network_wait(world,&mut owner){
            clear_owner(world,&mut owner);present(world,Page::Home,e);native_audio::menu_cue(world,MenuCue::Reject);}}
        if owner.station_wait.is_some(){if let Err(e)=advance_station_wait(world,&mut owner){
            native_station::autoproof::note_failure(world,"advance_station_wait",&e);
            clear_owner(world,&mut owner);present(world,Page::Home,e);native_audio::menu_cue(world,MenuCue::Reject);}}
        if let Some(epoch)=owner.loading_epoch
            &&owner.deferred_entry.is_none()&&owner.hd_wait.is_none()&&owner.station_wait.is_none()
            &&!world.contains_resource::<NativeSessionPlay>(){
            native_loading::fail(world,epoch);return;
        }
        if let Some(play)=world.get_resource::<NativeSessionPlay>().filter(|p|!p.bridge.station_solo_pending()&&!p.bridge.hd_network_quarantined()) {
            let read=play.controls.hud(&play.bridge).ok();
            let guest=play.bridge.role()==SessionRole::Guest;
            let failed=guest && read.as_ref().is_some_and(|h|
                matches!(h.phase,global_session_controls::SessionPhase::GuestDisconnected|global_session_controls::SessionPhase::Faulted));
            let selected_v10=guest&&owner.equipment_v10;
            let(v10_opted,v10_ready,v10_unsupported)=play.bridge.guest_equipment_v10_status();
            let incompatible=selected_v10&&(!v10_opted||v10_unsupported);
            let selected_v15=guest&&owner.industry_topology_v15;
            let incompatible_v15=selected_v15&&(!play.bridge.industry_topology_selected()
                ||!world.contains_resource::<global_extended_owner::GuestIndustryTopologyRead>());
            let topology_ready=!selected_v15||!incompatible_v15&&!play.fatal_visual&&play.bridge.guest_industry_topology_control_ready();
            let ready=owner.waiting_guest && !play.bridge.hd_network_quarantined() && topology_ready && read.as_ref().is_some_and(|h|h.confirmed_local_pose.is_some())
                && play.bridge.confirmed_object_read().is_some() && play.snow_ready && play.object_scene_frame==Some(world.resource::<Pilot>().frame)
                && (!selected_v10||v10_ready&&!play.fatal_visual&&play.controls.guest_equipped_tool(&play.bridge).is_some());
            // Busy Invite suppresses ordinary menu Back/Escape, but a
            // genuinely pending mandatory V15 proof can remain unresolved.
            // Explicit Escape cancels the real Guest before a same-frame
            // Grant can hide the book. Never save a Guest or fall back.
            let cancel_v15=selected_v15&&owner.waiting_guest
                &&world.get_resource::<ButtonInput<KeyCode>>().is_some_and(|keys|keys.just_pressed(KeyCode::Escape));
            if cancel_v15 {clear_owner(world,&mut owner);native_audio::menu_cue(world,MenuCue::Back);
                present(world,Page::Home,lang.text("V15-Verbindung abgebrochen. Kein Spielstand veraendert.","V15 connection cancelled. No checkpoint changed."));}
            else if incompatible_v15 {clear_owner(world,&mut owner);native_audio::menu_cue(world,MenuCue::ConnectionError);
                present(world,Page::Home,lang.text("V15-Industrieprofil fehlt oder passt nicht; beide Spieler brauchen dieselbe explizite V15-Auswahl.","V15 industry profile missing or incompatible; both players need the same explicit V15 selection."));}
            else if incompatible {clear_owner(world,&mut owner);native_audio::menu_cue(world,MenuCue::ConnectionError);
                present(world,Page::Home,lang.text("V10-Host-Katalog nicht kompatibel. Beide Spieler brauchen dasselbe konfigurierte V10-Profil; kein V9-Ersatz.","Incompatible V10 host catalog. Both players need the same configured V10 profile; no V9 fallback."));}
            else if failed {clear_owner(world,&mut owner);native_audio::menu_cue(world,MenuCue::ConnectionError);present(world,Page::Home,lang.text("Gastverbindung getrennt; private Einladung erneut waehlen.","Guest connection closed; select the private invitation again."));}
            else if ready {owner.waiting_guest=false;hide_book(world,&mut owner);}
            else if selected_v15&&owner.waiting_guest{
                // Truthful waiting status, never a successful visual merely
                // because the compact Frost/pose arrived before our Grant.
                let pending=lang.text("Koop-Welt und Original-Industrie werden bestaetigt. Esc bricht ab.","Confirming co-op world and original industry. Esc cancels.");
                let message=play.bridge.industry_topology_wire_error().map_or_else(||pending.to_owned(),|e|format!("{pending} {e}"));
                let mut state=world.resource_mut::<FieldState>();
                if state.page==Page::Invite&&!state.is_hidden()&&state.notice!=message{state.notice=message;}
            }
        }
        if world.contains_resource::<NativeSessionPlay>() && !owner.waiting_guest && owner.station_wait.is_none()&&owner.hd_wait.is_none()
            && !world.resource::<FieldState>().is_hidden() && world.resource::<FieldState>().page==Page::Home {
            present(world,Page::Pause,lang.text("Runde laeuft bereits.","Session already running."));
        }
        // Read at most the two already configured role slots' metadata once
        // per second only on the visible startup/host/continue pages. No
        // directory scan, save contents, migration or per-frame file I/O.
        let slot_page={let state=world.resource::<FieldState>();(!state.is_hidden()).then_some(state.page)};
        if owner.product_host_resume.is_some()&&slot_page!=Some(Page::Host)&&!world.contains_resource::<NativeSessionPlay>()
            &&owner.station_wait.is_none()&&owner.hd_wait.is_none(){
            owner.reset_product_home();owner.refresh_candidate();
        }
        if !world.contains_resource::<NativeSessionPlay>()&&owner.station_wait.is_none()&&owner.hd_wait.is_none()
            &&slot_page.is_some_and(|p|matches!(p,Page::Home|Page::NewWorld|Page::Host|Page::Continue))
            &&owner.slot_checked_at.is_none_or(|t|t.elapsed()>=Duration::from_secs(1)){
            let choosing=slot_page==Some(Page::Continue)&&owner.continue_choice_open.is_some();
            owner.refresh_candidate();
            if owner.product_host_resume.as_ref().is_some_and(|(_,path)|!owner.available_continue_slot(SessionRole::Host).is_some_and(|p|same_private_path(&p,path))){
                owner.reset_product_home();present(world,Page::Home,lang.text("Der Host-Spielstand hat sich geändert. Bitte erneut Fortsetzen wählen.","The host save slot changed. Select Continue again."));
            }
            if choosing&&!owner.continue_choice_available{present(world,Page::Home,lang.text("Die Speicherplatzauswahl hat sich geändert. Bitte erneut Fortsetzen wählen.","The save slot choices changed. Please select Continue again."));}
        }
        let play=world.get_resource::<NativeSessionPlay>();
        let active=play.is_some();
        let fleet_owns=world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open());
        let extended_ok=!owner.extended||world.get_resource::<global_extended_owner::ExtendedSessionOwner>().is_some_and(|o|o.fault().is_none()&&owner.matching_extended_selection(o));
        let can_save=owner.active_slot.is_some()&&!fleet_owns&&extended_ok && play.is_some_and(|p|
            (owner.normal_plan.is_none()||!world.resource::<FieldState>().is_hidden()&&normal_save_ready(world,&owner,p))
            &&owner.matching_compact_selection(p)
            &&(!owner.compact_extended_network||owner.active_slot.as_ref().is_some_and(|s|owner.selected_compact_extended_network_slot(s,p.bridge.role())))
            &&(!owner.compact_enabled()||owner.active_slot.as_ref().is_some_and(|s|owner.selected_compact_slot(s,p.bridge.role())))
            &&(!owner.normal_station||owner.active_slot.as_ref().is_some_and(|s|owner.selected_station_slot(s)))
            &&(!owner.jetpack||owner.active_slot.as_ref().is_some_and(|s|owner.selected_jetpack_slot(s,p.bridge.role())))
            &&p.controls.hud(&p.bridge).ok().is_some_and(|h|h.checkpoint_available));
        let guest=play.is_some_and(|p|p.bridge.role()==SessionRole::Guest);
        let guest_ui_pending=owner.guest_queued.is_some()||owner.guest_pending.is_some()||owner.purchase_in_flight;
        let station_loading=owner.station_wait.is_some()||owner.hd_wait.is_some();
        let choosing=!active&&!station_loading&&owner.continue_choice_available&&{
            let state=world.resource::<FieldState>();!state.is_hidden()&&state.page==Page::Continue
        };
        if !choosing{owner.continue_choice_open=None;}
        let selected=world.get_resource::<NativePlanetSelection>();
        let guest_only=selected.is_some_and(|p|p.guest_bootstrap_only);
        let size_read=selected.map(|p|p.ui_read(!active&&!station_loading&&!owner.waiting_guest));
        let access=ForestBookAccess {can_continue:!owner.local_split&&!guest_only&&!active&&!station_loading&&owner.can_continue(),continue_choice:if guest_only{None}else{owner.continue_choice_open},can_save:can_save&&!station_loading,
            can_leave:active&&!station_loading,fresh_solo:if guest_only{ForestFreshRole::Unsupported}else if active||station_loading{ForestFreshRole::Unavailable}else{owner.fresh_solo},
            fresh_host:if guest_only{ForestFreshRole::Unsupported}else if active||station_loading{ForestFreshRole::Unavailable}else{owner.fresh_host},can_join_file:!owner.local_split&&!active&&!owner.solo_only(),busy:station_loading||owner.waiting_guest||!guest&&(owner.purchase.is_some()||owner.purchase_in_flight||owner.jetpack_in_flight.is_some())};
        let actual=world.get_resource::<global_extended_owner::ExtendedSessionOwner>();
        let shop_visible=!fleet_owns&&!world.resource::<FieldState>().is_hidden() && world.resource::<FieldState>().page==Page::Shop;
        let jetpack_ready=shop_visible&&play.zip(actual).is_some_and(|(p,a)|jetpack_shop_ready(world,&owner,p,a));
        let (current_catalog,current_wallet)=if shop_visible {
            catalog(play,guest_ui_pending,owner.any_local_purchase_pending(),actual,jetpack_ready,owner.jetpack_queued.is_some()||owner.jetpack_in_flight.is_some(),native_language::selected(world))
        }else{(Vec::new(),None)};
        let network=owner.product.is_some().then(||ForestProductNetworkRead{can_choose:!active&&!station_loading&&!owner.waiting_guest,
            resume_choice:owner.product_host_resume.as_ref().map(|(generation,_)|*generation),
            invitation_path:play.filter(|p|p.bridge.role()==SessionRole::Host&&!p.bridge.hd_network_quarantined()&&p.bridge.fault().is_none())
                .and_then(|_|owner.product_invitation_path.as_ref()).map(|p|p.to_string_lossy().into_owned())});
        if *world.resource::<ForestBookAccess>()!=access { *world.resource_mut::<ForestBookAccess>()=access; }
        if owner.local_split{
            if active||station_loading||guest_only {
                native_split_input::set_offer(world,false,None);
            } else {
                let (state,path)=owner.read_role_slot(SessionRole::Host);
                let can_choose=state==ForestFreshRole::Ready||state==ForestFreshRole::Occupied&&path.is_some();
                native_split_input::set_offer(world,can_choose,(state==ForestFreshRole::Occupied&&path.is_some()).then_some(1));
            }
        }
        match network{
            Some(network)=>if let Some(mut old)=world.get_resource_mut::<ForestProductNetworkRead>(){old.set_if_neq(network);}
                else{world.insert_resource(network);},
            None=>{world.remove_resource::<ForestProductNetworkRead>();}
        }
        if let Some(read)=size_read{
            if let Some(mut previous)=world.get_resource_mut::<cozy_menu::ForestSizeRead>(){previous.set_if_neq(read);}
            else{world.insert_resource(read);}
        }
        if !catalog_same(&world.resource::<BookData>().catalog,&current_catalog) {world.resource_mut::<BookData>().catalog=current_catalog;}
        // A live robot receipt may change wallet cents without changing the
        // actual available catalog. Keep the two reads independent so the
        // fieldbook never destroys its focused button on every wallet update.
        match current_wallet{
            Some(value)=>if let Some(mut old)=world.get_resource_mut::<cozy_menu::ForestBookShopWallet>(){old.set_if_neq(value);}
                else{world.insert_resource(value);},
            None=>{world.remove_resource::<cozy_menu::ForestBookShopWallet>();}
        }
        let journal=(!world.resource::<FieldState>().is_hidden()&&world.resource::<FieldState>().page==Page::Journal)
            .then(||journal_read(world)).flatten();
        match journal {
            Some(value)=>if let Some(mut old)=world.get_resource_mut::<cozy_menu::ForestBookJournal>() {old.set_if_neq(value);}else{world.insert_resource(value);},
            None=>{world.remove_resource::<cozy_menu::ForestBookJournal>();}
        }
        // Publish only the actual applied native owner readback. Missing/mismatched
        // audio or visual resources do not leave a fake enabled setting behind.
        match native_visuals::settings_read(world) {
            Some(settings)=>{
                if let Some(mut old)=world.get_resource_mut::<cozy_menu::ForestBookSettings>() {old.set_if_neq(settings);}
                else {world.insert_resource(settings);}
            }
            None=>{world.remove_resource::<cozy_menu::ForestBookSettings>();}
        }
        match native_visuals::graphics_details_read(world){
            Some(value)=>if let Some(mut old)=world.get_resource_mut::<cozy_menu::ForestGraphicsDetails>(){old.set_if_neq(value);}else{world.insert_resource(value);},
            None=>{world.remove_resource::<cozy_menu::ForestGraphicsDetails>();}
        }
        graphics_status::sync_book_status(world);
        native_audio::sync_book_settings(world);
        tutorial::sync(world,&owner);
        tutorial::book_hint(world);
}
fn book_visibility(
    mut commands:Commands, state:Res<FieldState>,mut owner:ResMut<NativeBookController>,
    mut camera:Single<(Entity,&mut Camera,Option<&RenderLayers>,&Transform),With<GlobalCamera>>,
    mut play:Option<ResMut<NativeSessionPlay>>,
    (pilot,view,stream,decor,bank,hd):(Res<Pilot>,Res<WorldView>,Res<GlobalStreamRender>,Option<Res<GlobalDecorBridge>>,
        Option<Res<VerifiedOwnerTreeBank>>,Option<Res<native_owner_trees::NativeOwnerTreeCollision>>),
    (gate,fleet,model_bank,models):(Option<Res<native_fleet::NativeFleetFrame>>,Option<Res<fleet::Fleet>>,
        Option<Res<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>>,Option<Res<native_fleet::NativeFleetOriginals>>),
    combined_static:Option<Res<native_hd_combined_activation::CombinedStaticRead>>,
    (snow,loading,meshes,rows,mut snow_optical):(Option<Res<GlobeSnow>>,Option<Res<cozy_menu::loading::LoadingScreen>>,
        Res<Assets<Mesh>>,Query<(&Visibility,&Mesh3d,Option<&ChildOf>,Option<&GlobalStreamChunkPart>),(Without<GlobalHudPanel>,Without<GlobeCrosshair>)>,
        Local<native_loading::SnowOpticalLease>),
    mut hud:Query<&mut Visibility,Or<(With<GlobalHudPanel>,With<GlobeCrosshair>)>>,
) {
    let menu=!state.is_hidden()||play.is_none()||play.as_ref().is_some_and(|p|p.bridge.station_solo_pending()||p.bridge.hd_network_quarantined());
    let selected=play.as_ref().is_some_and(|p|p.normal_tree_tag.is_some());
    let mut normal_ready=false;let mut motion_ready=false;
    if let Some(play)=play.as_deref_mut().filter(|p|p.normal_tree_tag.is_some()){
        // Latest actual scene + snow and complete HD prefix, after world
        // propagation. A current prefix can still contain an unavailable
        // individual near tree; admit the actual stationary capsule only on
        // positively Clear. Compute once, consume next dispatch/save.
        play.normal_foot_ready=None;play.normal_station_parked=None;play.snow_motion_stamp=None;
        // The owner-tree reader independently checked the actual pending
        // current pair before constructing any alternative collision prefix.
        // Its stamp below remains separate from all normal/action readers.
        let motion_candidate=!play.snow_ready&&play.snow_motion_prior.is_some()&&!menu
            &&play.bridge.role()==SessionRole::Solo&&play.bridge.station_solo_world().is_some()
            &&!play.bridge.local_split_selected()&&!play.bridge.station_solo_pending();
        let source_ready=native_split::primary_scene_ready(&play.bridge,&stream)&&view.center.is_some()&&play.history_ready&&(play.snow_ready||motion_candidate)
            && !play.fatal_visual&&play.bridge.fault().is_none()&&play.object_scene_frame==Some(pilot.frame)&&play.object_stamp.is_some()
            && play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())==play.object_stamp
            && play.bridge.guest_session()==play.object_guest_session;
        if source_ready{
            let station=selected_station_body_world(&play.bridge).is_some();
            let seated=station&&gate.as_deref().zip(fleet.as_deref()).is_some_and(|(g,f)|g.owns_seat(play,f));
            if seated&&play.snow_ready{
                // No on-foot stamp while current actual selected seat drives.
                normal_ready=normal_body_current(play,&pilot,&stream,decor.as_deref(),bank.as_deref(),hd.as_deref(),gate.as_deref(),fleet.as_deref(),model_bank.as_deref(),models.as_deref());
            }else if !seated&&let Some(stamp)=normal_foot_stamp(play,&pilot,&stream,decor.as_deref(),bank.as_deref(),hd.as_deref()){
                let margin=native_owner_trees::curve_margin(stamp.foot,stamp.foot,stamp.height_m,play.bridge.runtime().settings());
                if let Some((collision,margin))=hd.as_deref().zip(margin){
                    let inside=collision.sweep_foot(stamp.world,stamp.view,stamp.foot,stamp.foot,stamp.height_m,0.30,margin);
                    let parked=if station{gate.as_deref().zip(fleet.as_deref()).and_then(|(g,f)|{
                        if f.seated(){return None;}
                        let body=native_fleet::NativeFleetBodyRead::from_parts(play,g,f,&view,model_bank.as_deref()).ok()?;
                        (body.matches(&play.bridge)&&!body.blocks_hd_foot_sweep(stamp.foot,stamp.foot,stamp.height_m,0.30,margin))
                            .then_some(NativeStationParkedStamp{world:stamp.world,source:stamp.source,pose:f.wood_pose_key()})
                    })}else{None};
                    let support_clear=if station||play.bridge.hd_combined_network_terms().is_some(){!view.support.movement_blocked(stamp.foot,stamp.foot,stamp.height_m,0.)}else{!view.support.blocked(stamp.foot)};
                    if !inside.blocked()&&support_clear&&(!station||parked.is_some()){
                        if play.snow_ready {play.normal_foot_ready=Some(stamp);play.normal_station_parked=parked;normal_ready=true;}
                        else if motion_candidate&&let Some(parked)=parked{play.snow_motion_stamp=Some((stamp,parked));motion_ready=true;}
                    }
                }
            }
        }
    }
    let combined_current=play.as_ref().is_none_or(|p|p.bridge.hd_combined_network_terms().is_none()
        ||combined_static.as_ref().is_some_and(|s|s.matches(p,pilot.frame)));
    normal_ready&=combined_current;motion_ready&=combined_current;
    let (entity,camera,layers,transform)=&mut *camera;
    // Do not blank an already admitted stationary local scene merely because
    // its actual same-owner snow shell awaits the next exact mesh. Physics,
    // input, heat and progression still consume only normal_ready above.
    let optical_snow=snow_optical.observe(play.as_deref(),&pilot,&view,&stream,snow.as_deref(),loading.as_deref(),
        &rows,&meshes,fleet.as_deref(),transform,menu,normal_ready,motion_ready,
        owner.camera_layers.is_none()&&layers.is_none_or(|l|l.intersects(&RenderLayers::layer(0))));
    if let Some(play)=play.as_deref_mut(){
        play.snow_motion_prior=snow_optical.motion_prior();
        // No physical-only step if its actual visible witness was revoked;
        // the next input/dispatch cannot use an isolated stale prefix.
        if !optical_snow||!motion_ready{play.snow_motion_stamp=None;}
    }
    if menu||(selected&&!normal_ready&&!optical_snow) {
        if owner.camera_layers.is_none() {owner.camera_layers=Some((*layers).cloned());}
        commands.entity(*entity).insert(RenderLayers::none());
        camera.is_active=true; // same UI-target camera, no stale 3D view
    } else if let Some(previous)=owner.camera_layers.take() {
        if let Some(previous)=previous {commands.entity(*entity).insert(previous);}
        else {commands.entity(*entity).remove::<RenderLayers>();}
        // Actual native dispatcher/object scene exclusively enable a guest.
    }
    // Same camera, real current stationary proof after publication. While
    // loading keep RenderLayers::none but run scene staging and UI as usual.
    if selected&&!menu&&(normal_ready||optical_snow){camera.is_active=true;}
    // The real fieldbook installs the approved Cozy HUD and reticle. Never
    // show its old standalone text panel or raw crosshair as duplicates.
    for mut visibility in &mut hud { visibility.set_if_neq(Visibility::Hidden); }
}

#[cfg(test)]
mod product_network_source_tests{
    use super::*;
    fn queued_local(now:Instant)->LocalQueuedShop{LocalQueuedShop{role:SessionRole::Solo,world:None,index:3,id:"fixture".into(),price:25.,deadline:now+LOCAL_PURCHASE_WAIT}}
    #[test]
    fn unsent_local_purchase_has_bounded_lifetime_and_dispatches_at_most_once(){
        let now=Instant::now();let mut slot=Some(queued_local(now));let mut in_flight=false;
        assert_eq!(LocalQueuedShop::take_ready(&mut slot,&mut in_flight,now,false,true,true),None);
        assert!(slot.is_some()&&!in_flight);
        assert_eq!(slot.as_ref().unwrap().stop_reason(now,false,true,true),Some(LocalPurchaseStop::Cancelled));
        assert_eq!(slot.as_ref().unwrap().stop_reason(now,true,false,true),Some(LocalPurchaseStop::AuthorityLost));
        assert_eq!(slot.as_ref().unwrap().stop_reason(now,true,true,false),Some(LocalPurchaseStop::OfferChanged));
        let deadline=now+LOCAL_PURCHASE_WAIT;
        assert_eq!(slot.as_ref().unwrap().stop_reason(deadline,true,true,true),Some(LocalPurchaseStop::TimedOut));
        assert_eq!(LocalQueuedShop::take_ready(&mut slot,&mut in_flight,deadline,true,true,true),None);
        assert!(slot.is_some()&&!in_flight);
        // The rejected unsent slot is cancelled without touching dispatch
        // ownership. A fresh, explicit request can later be dispatched.
        assert!(slot.take().is_some()&&!in_flight);
        let next=deadline+Duration::from_secs(1);slot=Some(queued_local(next));
        assert_eq!(LocalQueuedShop::take_ready(&mut slot,&mut in_flight,next,true,true,true),Some(ShopAction::PurchaseAndSelect(3)));
        assert!(slot.is_none()&&in_flight);
        assert_eq!(LocalQueuedShop::take_ready(&mut slot,&mut in_flight,next+LOCAL_PURCHASE_WAIT,true,true,true),None);
        assert!(in_flight); // timeout/cancel owns no dispatched receipt/debit
    }
    #[test]
    fn unsent_jetpack_cancel_and_deadline_do_not_clear_actual_inflight(){
        let now=Instant::now();let world=replica::WorldIdentity{epoch:1,profile:2};
        let make=|start:Instant|QueuedJetpack{role:SessionRole::Solo,world,price:25.,deadline:start+LOCAL_PURCHASE_WAIT};
        let mut slot=Some(make(now));let mut in_flight=None;
        assert!(!QueuedJetpack::take_ready(&mut slot,&mut in_flight,now,false));
        assert!(slot.is_some()&&in_flight.is_none());
        let deadline=now+LOCAL_PURCHASE_WAIT;
        assert_eq!(local_unsent_stop(deadline,now,false,true,true),Some(LocalPurchaseStop::Cancelled));
        assert_eq!(local_unsent_stop(deadline,now,true,false,true),Some(LocalPurchaseStop::AuthorityLost));
        assert_eq!(local_unsent_stop(deadline,now,true,true,false),Some(LocalPurchaseStop::OfferChanged));
        assert_eq!(local_unsent_stop(deadline,deadline,true,true,true),Some(LocalPurchaseStop::TimedOut));
        assert!(!QueuedJetpack::take_ready(&mut slot,&mut in_flight,deadline,true));
        assert!(slot.take().is_some()&&in_flight.is_none());
        let next=deadline+Duration::from_secs(1);slot=Some(make(next));
        assert!(QueuedJetpack::take_ready(&mut slot,&mut in_flight,next,true));
        assert!(slot.is_none());assert_eq!(in_flight,Some(world));
        assert!(!QueuedJetpack::take_ready(&mut slot,&mut in_flight,next+LOCAL_PURCHASE_WAIT,true));
        assert_eq!(in_flight,Some(world));
    }
    #[test]
    fn actual_product_bind_policy_rejects_nonmatching_scopes_and_nonprivate_ipv4(){
        assert!(product_host_address(TransportScope::LocalOnly,"127.0.0.1",0).is_ok());
        assert!(product_host_address(TransportScope::LocalOnly,"192.168.1.5",0).is_err());
        for ip in ["10.1.2.3","172.16.0.1","172.31.255.254","192.168.1.5"]{
            assert!(product_host_address(TransportScope::TrustedLan,ip,0).is_ok());
        }
        for ip in ["127.0.0.1","0.0.0.0","8.8.8.8","172.15.0.1","172.32.0.1","169.254.1.1","::1","localhost","192.168.1.5 "]{
            assert!(product_host_address(TransportScope::TrustedLan,ip,0).is_err());
        }
    }
}

#[cfg(test)]
mod curated_solo_slot_tests{
    use super::*;
    #[test]
    fn curated_slot_key_and_generation_never_alias_v1(){
        assert_eq!(paged_solo_slot_key(false),"FOREST_BOOK_PAGED_SOLO_SLOT");
        assert_eq!(paged_solo_slot_key(true),"FOREST_BOOK_PAGED_V2_SOLO_SLOT");
        assert!(generation_matches(false,None));
        assert!(generation_matches(false,Some(1)));
        assert!(!generation_matches(false,Some(2)));
        assert!(!generation_matches(true,None));
        assert!(!generation_matches(true,Some(1)));
        assert!(generation_matches(true,Some(2)));
        assert!(!generation_matches(false,Some(99)));assert!(!generation_matches(true,Some(99)));
    }
}
