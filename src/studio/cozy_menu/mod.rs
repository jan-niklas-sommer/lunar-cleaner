//! Native input and layout for the isolated fieldbook. No game/host/network API.

use bevy::{
    input_focus::{
        FocusCause, InputFocus,
        tab_navigation::{TabGroup, TabIndex},
    },
    picking::{hover::Hovered,events::{PointerPress,PointerRelease,PointerClick,PointerDragEnd,PointerCancel},pointer::PointerButton},
    prelude::*,
    text::{EditableText, TextCursorStyle},
    sprite::{BorderRect,TextureSlicer},
    ui::{InteractionDisabled, Pressed, widget::TextShadow},
    ui_widgets::{Activate, Button, TextInput},
    window::PrimaryWindow,
};
use bevy_lunex::prelude::{Ab, Dimension, UiLayout, UiLayoutRoot, UiSystems};
use std::collections::BTreeMap;
use crate::locale::Language;
use crate::control_settings::ControlSettings;
pub mod loading;
pub mod display_contract;
#[path="../../menu/brand.rs"] pub(crate) mod brand;
#[path="../../menu/brand_motion.rs"] pub(crate) mod brand_motion;
mod cabin;
mod shop_pages;
pub use shop_pages::{CatalogLive,CatalogHeat,CatalogViewRole,ForestBookShopWallet};
mod settings_pages;
pub use settings_pages::SettingsAction;
use display_contract::{DisplayReadback,DisplayCommand};
use crate::control_settings::ControlCommand;
const INK: Color = brand::INK;
const SECONDARY: Color = Color::srgb_u8(54, 85, 81);
const RUST: Color = Color::srgb_u8(131, 57, 38);
const ROOT: &str = "studio/cozy/menus";
const ART: [&str; 17] = [
    "fieldbook",
    "button-primary",
    "button-rest",
    "button-hot",
    "button-down",
    "button-disabled",
    "focus-ring",
    "error-ring",
    "icon-solo",
    "icon-duo",
    "icon-settings",
    "icon-back",
    "glutchen-sticker",
    "postcard-radio",
    "postcard-camp",
    "postcard-thaw",
    "postcard-field",
];
#[derive(Resource)]
pub struct Art {
    imgs: BTreeMap<&'static str, Handle<Image>>,
    brand_buttons: std::collections::HashMap<(brand::Tone,brand::State),Handle<Image>>,
    bold: Handle<Font>,
    regular: Handle<Font>,
    display: Handle<Font>,
    action: Handle<Font>,
}
impl Art {
    pub fn loaded(&self, s: &AssetServer) -> bool {
        self.imgs
            .values()
            .all(|h| s.is_loaded_with_dependencies(h.id()))
            && self.brand_buttons.values().all(|h|s.is_loaded_with_dependencies(h.id()))
            && s.is_loaded_with_dependencies(self.bold.id())
            && s.is_loaded_with_dependencies(self.regular.id())
            && s.is_loaded_with_dependencies(self.display.id())
            && s.is_loaded_with_dependencies(self.action.id())
    }
    fn img(&self, k: &str) -> ImageNode {
        if k=="alw-sheet"{
            return brand::material(brand::SurfaceKind::Dialog,brand::Tone::Secondary,brand::State::Normal).image(self.imgs[k].clone());
        }
        if k=="alw-focus"{
            return brand::material(brand::SurfaceKind::Button,brand::Tone::Secondary,brand::State::Focus).image(self.imgs[k].clone());
        }
        ImageNode::new(self.imgs[k].clone())
    }
    fn button(&self,tone:brand::Tone,state:brand::State)->ImageNode{
        brand::material(brand::SurfaceKind::Button,tone,state).image(self.brand_buttons[&(tone,state)].clone())
    }
    fn display_font(&self,size:f32)->TextFont {
        TextFont{font:self.display.clone().into(),..TextFont::from_font_size(size)}
    }
    fn action_font(&self,size:f32)->TextFont {
        TextFont{font:self.action.clone().into(),..TextFont::from_font_size(size)}
    }
    /// Existing body and numeric readback remain Fira; do not infer a role
    /// from size or from the contents of localized dynamic text.
    fn font(&self, size: f32, bold: bool) -> TextFont {
        TextFont {
            font: if bold {
                self.bold.clone()
            } else {
                self.regular.clone()
            }
            .into(),
            ..TextFont::from_font_size(size)
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Home,
    // Optional native selected-world creation. Studio/legacy opens Solo as before.
    NewWorld,
    Continue,
    Invite,
    ProductInvitation,
    SplitReassign,
    Settings,
    Display, Graphics, GraphicsDetails, Accessibility, Controls, ControlMouse, ControlPad, Bindings,
    Audio,
    Pause,
    Host,
    Shop,
    Journal,
    Industry,
    Camp,
}
/// Camera marker supplied by the caller. No camera, world, session or preference is owned here.
#[derive(Component)]
pub struct FieldbookCamera;
/// Logical size when rendering a texture; leave None to use the primary window.
#[derive(Resource, Default)]
pub struct BookViewport(pub Option<Vec2>);
/// Queries/commands that must be validated and executed by the real game.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum FieldIntent {
    StartSolo,
    Host { port: u16 },
    Join { address: String, code: String },
    Resume,
    Purchase { id: String },
    ReducedMotion(bool),
}
/// Actual selected-profile/fresh-slot read. An occupied row does NOT claim
/// decoded checkpoint validity; Continue is independently offered by its owner.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub enum ForestFreshRole {Ready,Unsupported,Unconfigured,Occupied,InvitationMissing,#[default] Unavailable}
impl ForestFreshRole{
    pub fn ready(self)->bool{self==Self::Ready}
    pub fn reason(self,lang:Language)->Option<&'static str>{match self{
        Self::Ready=>None,Self::Unsupported=>Some(lang.text("Nicht in diesem Profil","Not in this profile")),
        Self::Unconfigured=>Some(lang.text("Kein privater Speicherplatz","No private save slot")),
        Self::Occupied=>Some(lang.text("Speicherplatz belegt","Save slot occupied")),
        Self::InvitationMissing=>Some(lang.text("Kein privater Einladungsweg","No private invitation path")),
        Self::Unavailable=>Some(lang.text("Speicherplatz nicht verfügbar","Save slot unavailable")),
    }}
}
/// Typed product-only draft scopes. The actual owner independently checks
/// the existing transport policy and the exact selected private slot.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub enum ForestProductNetworkScope{#[default] LocalOnly,TrustedLan}
/// Native product presentation only; absent for Studio and historical
/// candidate paths. A continuation generation is issued by the real owner.
#[derive(Resource,Clone,Debug,Default,PartialEq,Eq)]
pub struct ForestProductNetworkRead{
    pub can_choose:bool,
    pub resume_choice:Option<u64>,
    /// Successful Host publication path only, never the invitation token.
    pub invitation_path:Option<String>,
}
/// Typed local two-player device choice (entity bits from the native owner,
/// not a guessed controller number or a second local simulation).
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub enum ForestSplitPrimary{#[default] KeyboardMouse,Gamepad(u64)}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct ForestSplitPadChoice{pub id:u64,pub label:String}
#[derive(Resource,Clone,Debug,Default,PartialEq,Eq)]
pub struct ForestLocalSplitRead{
    pub can_choose:bool,pub resume_choice:Option<u64>,pub can_reassign_partner:bool,
    pub active_primary:Option<ForestSplitPrimary>,pub pads:Vec<ForestSplitPadChoice>,
}
/// Optional Forest-native access snapshot. Omit in isolated studio use.
/// The actual session owner updates this only from current validated state.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ForestBookAccess {
    pub can_continue: bool,
    /// Real native owner opens this exact bounded choice only when both
    /// private role slots are present and no explicit preference was given.
    pub continue_choice: Option<u64>,
    pub can_save: bool,
    pub can_leave: bool,
    pub fresh_solo:ForestFreshRole,
    pub fresh_host:ForestFreshRole,
    pub can_join_file: bool,
    pub busy: bool,
}
/// Presentation-only E289 DTO. The actual native profile owner supplies
/// the selected size and its three validated physical dimensions, never the
/// Studio UI or guest. This resource is absent on historical/studio routes.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub enum ForestPlanetSize {Small,#[default] Medium,Large}
impl ForestPlanetSize{
    pub const ALL:[Self;3]=[Self::Small,Self::Medium,Self::Large];
    pub const fn index(self)->usize{match self{Self::Small=>0,Self::Medium=>1,Self::Large=>2}}
    fn label(self,lang:Language)->&'static str{match self{
        Self::Small=>lang.text("Klein","Small"),Self::Medium=>lang.text("Mittel","Medium"),Self::Large=>lang.text("Groß","Large"),
    }}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct ForestSizeDimensions{pub diameter_m:u32,pub area_m2:u64}
#[derive(Resource,Clone,Copy,Debug,PartialEq,Eq)]
pub struct ForestSizeRead{
    pub selected:ForestPlanetSize,pub can_choose:bool,
    /// Small, Medium, Large, from the actual configured physical profiles.
    pub dimensions:[ForestSizeDimensions;3],
}
impl ForestSizeRead{
    pub fn valid(self)->bool{
        self.dimensions.iter().all(|d|d.diameter_m>0&&d.area_m2>0)&&self.dimensions.windows(2)
            .all(|p|p[0].diameter_m<p[1].diameter_m&&p[0].area_m2<p[1].area_m2)
    }
}
fn may_open_creation(role:ForestFreshRole,size:Option<ForestSizeRead>)->bool{
    role.ready()||matches!(role,ForestFreshRole::Occupied|ForestFreshRole::Unavailable)&&size.is_some_and(|r|r.valid()&&r.can_choose)
}
/// Only actual applied graphics profile and master gain, supplied by the
/// existing native visual/audio owner. Absent in the isolated Studio proof.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ForestGraphicsLevel { Low, #[default] Balanced, High }
impl ForestGraphicsLevel {
    pub fn next(self) -> Self {
        match self { Self::Low=>Self::Balanced,Self::Balanced=>Self::High,Self::High=>Self::Low }
    }
    fn label(self,lang:Language)->&'static str {
        match self { Self::Low=>lang.text("Niedrig","Low"),Self::Balanced=>lang.text("Ausgewogen","Balanced"),Self::High=>lang.text("Hoch","High") }
    }
}
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForestBookSettings {
    pub graphics: ForestGraphicsLevel,
    pub master_volume_percent: u8,
    /// None means no actual native visor owner is installed, not Off.
    pub visor_frost:Option<bool>,
}
/// Current camera/presentation readback, not a graphics setting or a native
/// acceptance result. Optional effects must not imply GPU support from High.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ForestGraphicsEffect {
    OffByProfile, NotRequested, DevicePending, DeviceUnavailable,
    ViewportUnavailable, InGameOnly, AwaitingProof, Installed,
}
impl ForestGraphicsEffect {
    fn label(self,lang:Language)->&'static str {match self {
        Self::OffByProfile=>lang.text("Profil aus","Profile off"),
        Self::NotRequested=>lang.text("nicht gew\u{00e4}hlt","Not selected"),
        Self::DevicePending=>lang.text("Ger\u{00e4}t offen","Device pending"),
        Self::DeviceUnavailable=>lang.text("GPU nicht geeignet","GPU unsupported"),
        Self::ViewportUnavailable=>lang.text("Aufl\u{00f6}sung ungeeignet","Viewport unsupported"),
        Self::InGameOnly=>lang.text("im Spiel pr\u{00fc}fen","Check in game"),
        Self::AwaitingProof=>lang.text("Voraussetzung offen","Prerequisite pending"),
        Self::Installed=>lang.text("Kamera aktiv","Camera active"),
    }}
}
#[derive(Resource,Clone,Copy,Debug,PartialEq,Eq)]
pub struct ForestBookGraphicsStatus {
    pub graphics:ForestGraphicsLevel,
    pub msaa_samples:u32,
    pub taa:bool,
    pub hdr:bool,
    pub bloom:bool,
    pub ssao:ForestGraphicsEffect,
    pub reflection:ForestGraphicsEffect,
}
impl ForestBookGraphicsStatus {
    fn subtitle(self,lang:Language)->String {
        let switch=|on|if on { lang.text("an","on") }else{lang.text("aus","off")};
        let aa=match (self.taa,self.msaa_samples) {
            (true,1)=>"TAA".to_owned(),
            (true,n)=>format!("TAA + {n}x MSAA"),
            (false,1)=>lang.text("AA aus","AA off").to_owned(),
            (false,n)=>format!("{n}x MSAA"),
        };
        format!("{}: {aa}  |  HDR {}  |  Bloom {}\nSSAO: {}  |  {}: {}",
            lang.text("Kamera","Camera"),switch(self.hdr),switch(self.bloom),self.ssao.label(lang),
            lang.text("Wasser","Water"),self.reflection.label(lang))
    }
}
/// Actual separately adjustable graphics effects from the existing renderer.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ForestGraphicsDetail { Shadows, DistanceFog, Bloom, Ssao }
#[derive(Resource,Clone,Copy,Debug,PartialEq,Eq)]
pub struct ForestGraphicsDetails {pub shadows:bool,pub distance_fog:bool,pub bloom:bool,pub ssao:Option<bool>}
/// Optional, applied native mixer read. The fieldbook owns no gain or preference.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ForestAudioGroup { Ui, World, Tools, Machines, Ambience }
impl ForestAudioGroup {
    pub const ALL:[Self;5]=[Self::Ui,Self::World,Self::Tools,Self::Machines,Self::Ambience];
    const fn index(self)->usize {match self {Self::Ui=>0,Self::World=>1,Self::Tools=>2,Self::Machines=>3,Self::Ambience=>4}}
    fn label(self,lang:Language)->&'static str {match self {
        Self::Ui=>lang.text("Menü","Menu"),Self::World=>lang.text("Welt","World"),
        Self::Tools=>lang.text("Werkzeuge","Tools"),Self::Machines=>lang.text("Maschinen","Machines"),
        Self::Ambience=>lang.text("Umgebung","Ambience"),
    }}
}
#[derive(Resource,Clone,Copy,Debug,PartialEq,Eq)]
pub struct ForestBookAudio {
    pub master_volume_percent:u8,
    /// Ui, World, Tools, Machines, Ambience, in ForestAudioGroup::ALL order.
    pub group_percent:[u8;5],
}
impl ForestBookAudio {
    pub fn valid(self)->bool {self.master_volume_percent<=100&&self.group_percent.into_iter().all(|v|v<=100)}
    pub fn percent(self,group:ForestAudioGroup)->u8 {self.group_percent[group.index()]}
}
fn audio_step(percent:u8,raise:bool)->u8 {
    if raise {percent.saturating_add(10).min(100)} else {percent.saturating_sub(10)}
}
/// One actual local language selection, shared by the existing fieldbook,
/// HUD and map adapters. Omit in historical/isolated UI: German remains
/// the default and no nonfunctional settings action is exposed.
#[derive(Resource,Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct ForestBookLanguage(pub Language);
/// Native input owner opens a gameplay modal this frame. Its same physical
/// pad edge must not become another raw menu action before release/next frame.
#[derive(Resource,Default)]
pub struct ForestPadTransitionLock(pub bool);
/// Optional one-frame read delivered by the native shared neutral pad owner.
/// Presence with all fields false is a real no-action frame, NEVER a request
/// to inspect raw controllers again. Historical isolated callers may omit it.
#[derive(Resource,Default,Clone,Copy,Debug,PartialEq,Eq)]
pub struct ForestMenuPadRead {pub up:bool,pub down:bool,pub activate:bool,pub back:bool}
/// Only the role, never a path, checkpoint, or authority. The native owner
/// must revalidate both actual selected slots and the current menu lifetime.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ForestContinueRole { Solo, Host }
/// These commands contain no world authority or join token. The caller must
/// validate private ticket paths, selected slots, role and generation itself.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum ForestBookIntent {
    Continue,
    ContinueRole{role:ForestContinueRole,choice:u64},
    Pause,
    Save,
    Leave,
    DiscardUnsaved{token:u64},
    JoinPrivateFile { path: String },
    ProductHost{scope:ForestProductNetworkScope,bind_ipv4:String,port:u16,resume_choice:Option<u64>},
    ProductJoinPrivateFile{scope:ForestProductNetworkScope,path:String},
    StartLocalSplit{primary:ForestSplitPrimary,partner_pad:u64,resume_choice:Option<u64>},
    ReassignLocalSplit{partner_pad:u64},
    SetGraphics(ForestGraphicsLevel),
    SetGraphicsDetail{detail:ForestGraphicsDetail,enabled:bool},
    Display(DisplayCommand),
    Controls(ControlCommand),
    SetMasterVolume(u8),
    SetAudioGroup { group:ForestAudioGroup, percent:u8 },
    SetVisorFrost(bool),
    SetLanguage(Language),
    SelectPlanetSize(ForestPlanetSize),
    Industry {world_epoch:u64,world_profile:u64,command:ForestIndustryCommand},
}
/// Native production action DTO, never a quote, debit, placement or authority.
/// The real caller must check the same actual world and command/offer serial.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ForestIndustryCommand {
    // Presentation-only paged row. Never a dispatchable industry order.
    ReadOnly,
    InspectRank{track:u8,rank:u8},
    QuoteStorage,
    QuoteSolar{storage_id:u32},
    QuoteGasTap{field_id:u32},
    QuotePipeline{from_id:u32},
    QuoteGasGenerator{from_id:u32,storage_id:u32},
    QuoteRobot{large:bool},
    AssignRobot{robot_id:u32},
    PauseRobot{robot_id:u32,paused:bool},
    CancelRobot{robot_id:u32},
    ConfirmOffer{serial:u64},
    QuoteStation{target:u8},
    ConfirmStation{target:u8,review:u64},
    PurchaseRank{track:u8,rank:u8},
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct ForestIndustryOption {
    pub title:String,pub detail:String,pub availability:String,pub enabled:bool,pub command:ForestIndustryCommand,
}
#[derive(Resource,Clone,Debug,Default,PartialEq,Eq)]
pub struct ForestBookIndustry {
    pub world:Option<(u64,u64)>,pub summary:String,pub options:Vec<ForestIndustryOption>,
}
/// Presentation-only verb supplied by the actual game owner; no price or
/// action is inferred from arbitrary display strings, and no new intent.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum CatalogActionLabel { PurchaseRequest, Equip, Equipped, Unavailable }
impl CatalogActionLabel {
    fn text(self,lang:Language)->&'static str {match self {
        Self::PurchaseRequest=>lang.text("Kauf anfragen","Request purchase"),Self::Equip=>lang.text("Ausrüsten","Equip"),
        Self::Equipped=>lang.text("Ausgerüstet","Equipped"),Self::Unavailable=>lang.text("Nicht verfügbar","Unavailable"),
    }}
}
/// Only view data. The game supplies authoritative eligibility and a display-formatted quote.
#[derive(Clone, Debug)]
pub struct CatalogItem {
    pub id: String,
    pub name: String,
    pub caption: String,
    pub illustration: String,
    pub price_label: String,
    pub action_label: CatalogActionLabel,
    pub available: bool,
    pub availability_label: String,
    /// Optional actual native view-only projection (never an independent offer/debit).
    pub live:Option<CatalogLive>,
}
#[derive(Resource, Default)]
pub struct BookData {
    pub catalog: Vec<CatalogItem>,
    pub port_suggestion: String,
    /// Optional synchronous transport-syntax check; the connected client still requires host acceptance.
    pub check_join: Option<fn(&str, &str) -> bool>,
}
/// Optional currently confirmed native journal. No estimates are invented by UI.
#[derive(Resource,Clone,Debug,Default,PartialEq,Eq)]
pub struct ForestBookJournal { pub rows:Vec<(String,String)> }
#[derive(Resource, Default)]
pub struct FieldState {
    pub page: Page,
    pub dusk: bool,
    pub quiet: bool,
    address: String,
    code: String,
    drawn: Option<Page>,
    drawn_access: Option<ForestBookAccess>,
    drawn_size: Option<ForestSizeRead>,
    drawn_network:Option<ForestProductNetworkRead>,
    drawn_split:Option<ForestLocalSplitRead>,split_primary:ForestSplitPrimary,split_partner:Option<u64>,
    product_scope:ForestProductNetworkScope,
    product_ipv4:String,
    drawn_settings: Option<ForestBookSettings>,
    drawn_audio: Option<ForestBookAudio>,
    e293:settings_pages::SettingsState,
    drawn_language: Option<Language>,
    drawn_journal: Option<Vec<String>>,
    drawn_industry: Option<shop_pages::IndustryPageKey>,
    drawn_shop_layout:Option<ShopLayout>,
    restore: Option<Action>,
    trail: Vec<(Page, Action)>,
    port: String,
    catalog_index: usize,
    industry_index: usize,
    pub notice: String,
    discard_serial:u64,
    discard_confirmation:Option<u64>,
    settings_notice:Option<String>,
    hidden: bool,
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Solo,
    StartSolo,
    SelectPlanetSize(ForestPlanetSize),
    Host,
    Invite,
    ProductInvitation,
    ProductScope(ForestProductNetworkScope),
    SplitPrimary,SplitPartner,StartSplit,SplitReassign,ConfirmSplitReassign,
    Settings,
    Back,
    Join,
    Quiet,
    Dusk,
    Radio,
    Shelf,
    Notes,
    Industry,
    IndustryNext,
    IndustryPrev,
    IndustryCategory(u8),
    IndustrySelect(usize),
    IndustryOrder,
    Browse,
    ShopPrev,
    ShopCategory(u8),
    ShopSelect(usize),
    Order,
    Quit,
    Resume,
    StartHost,
    Continue,
    ContinueSolo,
    ContinueHost,
    Save,
    Leave,
    DiscardUnsaved(u64),
    Graphics,
    Setting(SettingsAction),
    MasterVolume,
    Audio,
    AudioMaster { raise:bool },
    AudioGroup { group:ForestAudioGroup, raise:bool },
    VisorFrost,
    Language,
}
#[derive(Component)]
pub struct Code;
#[derive(Component)]
struct Address;
#[derive(Component)]
struct Port;
#[derive(Component)]
struct ProductIpv4;
/// Focus participation belongs to the fieldbook's actual edit widget, not
/// to the current address/port/code validation marker installed on it.
#[derive(Component)]
struct FieldbookEdit;
#[derive(Component)]
struct Primary;
#[derive(Component)]
struct BrandedAction;
#[derive(Component)]
struct BrandedSelected;
/// Main-menu presentation outside the title page: plain lettering on dark
/// ground, the painted plaque only on the selection or the main action.
#[derive(Component)]
struct PlainAction;
/// Small selectable tab which may use the short plaque on an ivory page.
#[derive(Component)]
struct ShortPlaque;
/// Only true native Home choices get the cinematic, freestanding treatment.
#[derive(Component)]
struct HomeAction;
#[derive(Component)]
struct HomeFallback;
#[derive(Component)]
struct HomeFallbackLogo;
#[derive(Component)]
struct View;
#[derive(Component)]
struct Sheet;
#[derive(Component)]
struct ShopSheet(ShopLayout);
#[derive(Component)]
struct Viewport;
#[derive(Component)]
struct Bounds;
#[derive(Component)]
struct Sticker;
#[derive(Component)]
struct Ring(Entity);
#[derive(Component,Default)]
struct FocusVisual{focused:bool,quiet:bool,transition:Option<brand_motion::Transition>}
#[derive(Component)]
struct ErrRing;
#[derive(Component)]
struct Hint;
#[derive(Component)]
struct OptionLabel(Action);
#[derive(Component,Clone,Copy)]
enum AudioText {Value(Option<ForestAudioGroup>),Notice}
#[derive(Component)]
struct AudioAdjustment(i32);
/// Native remapped settings own keyboard/pad activation. Keep Bevy's
/// accessibility node and our existing focus/style; replace only the raw
/// Enter/Space Button observer path, not Studio's historical button widget.
#[derive(Component)]
struct SemanticFieldButton;
#[derive(Resource,Default)]
struct NativeActionFrame{used:bool}
fn clear_native_action_frame(mut frame:ResMut<NativeActionFrame>){frame.used=false;}
/// Exact current Cancel action for the physical capture poll. A mouse click
/// elsewhere remains a possible actual remap, never a guessed cancellation.
pub(crate) fn capture_cancel_pointer(world:&mut World)->bool{
    if !world.get_resource::<FieldState>().is_some_and(|s|!s.hidden&&s.page==Page::Bindings)
        ||!world.get_resource::<ControlSettings>().is_some_and(|s|s.capture().is_some()){return false;}
    let mut q=world.query_filtered::<(&Action,&Hovered),Without<InteractionDisabled>>();
    q.iter(world).any(|(a,h)|*a==Action::Setting(SettingsAction::CancelCapture)&&h.get())
}
#[derive(Component)]
struct JournalValue(usize);
#[derive(Component)]
struct GraphicsStatusText;
#[derive(Component,Clone,Copy)]
enum IndustryValue {Summary,Detail,Availability}
#[derive(Component,Clone,Copy)]
struct IndustryButtonBinding {world:(u64,u64),command:ForestIndustryCommand}
pub struct FieldbookPlugin;
impl Plugin for FieldbookPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FieldState>()
            .init_resource::<BookData>()
            .init_resource::<BookViewport>()
            .init_resource::<NativeActionFrame>()
            .add_systems(First,clear_native_action_frame)
            .add_message::<FieldIntent>()
            .add_message::<ForestBookIntent>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (viewport, escape, rebuild, semantic_action_buttons, update_graphics_status, settings_pages::update_display_status, settings_pages::update_persistence_notice, update_audio_values, update_journal_values, update_industry_values, shop_pages::update_shop_wallet, validate, forest_gamepad_navigation, style).chain(),
            )
            .add_systems(PostUpdate, apply_lunex.after(UiSystems::Compute))
            .add_observer(activated)
            .add_observer(semantic_pointer_press)
            .add_observer(semantic_pointer_click)
            .add_observer(semantic_pointer_release)
            .add_observer(semantic_pointer_drag_end)
            .add_observer(semantic_pointer_cancel);
        cabin::install(app);
    }
}
fn semantic_action_buttons(mut c:Commands,controls:Option<Res<ControlSettings>>,buttons:Query<(Entity,Has<Button>,Has<SemanticFieldButton>),With<Action>>){
    for (entity,button,semantic) in &buttons{
        if controls.is_some()&&button{
            // Removing Button itself retains its required accessibility node.
            c.entity(entity).remove::<Button>().insert(SemanticFieldButton);
        }else if controls.is_none()&&semantic{
            c.entity(entity).remove::<SemanticFieldButton>().insert(Button);
        }
    }
}
fn semantic_pointer_press(mut ev:On<PointerPress>,q:Query<Has<InteractionDisabled>,With<SemanticFieldButton>>,mut c:Commands){
    if ev.button==PointerButton::Primary&&q.get(ev.entity).is_ok_and(|disabled|!disabled){
        ev.propagate(false);c.entity(ev.entity).insert(Pressed);
    }
}
fn semantic_pointer_click(mut ev:On<PointerClick>,q:Query<Has<InteractionDisabled>,With<SemanticFieldButton>>,mut c:Commands){
    // PointerClick itself witnesses a matched press/release on the same
    // concrete target. Independent semantic key/pad paths use Activate once.
    if ev.button==PointerButton::Primary&&q.get(ev.entity).is_ok_and(|disabled|!disabled){
        ev.propagate(false);c.trigger(Activate{entity:ev.entity});
    }
}
fn semantic_pointer_release(mut ev:On<PointerRelease>,q:Query<(),With<SemanticFieldButton>>,mut c:Commands){
    if ev.button==PointerButton::Primary&&q.contains(ev.entity){ev.propagate(false);c.entity(ev.entity).remove::<Pressed>();}
}
fn semantic_pointer_drag_end(mut ev:On<PointerDragEnd>,q:Query<(),With<SemanticFieldButton>>,mut c:Commands){
    if q.contains(ev.entity){ev.propagate(false);c.entity(ev.entity).remove::<Pressed>();}
}
fn semantic_pointer_cancel(mut ev:On<PointerCancel>,q:Query<(),With<SemanticFieldButton>>,mut c:Commands){
    if q.contains(ev.entity){ev.propagate(false);c.entity(ev.entity).remove::<Pressed>();}
}
fn setup(mut c: Commands, s: Res<AssetServer>, data: Res<BookData>, mut state: ResMut<FieldState>) {
    state.port = data.port_suggestion.clone();
    let mut imgs: BTreeMap<&'static str, Handle<Image>> = ART[..].iter()
        .map(|&k| (k, s.load(format!("{ROOT}/{k}.png")))).collect();
    for (key,path) in [
        ("alw-logo","ui/alw/foundation/logo.png"),
        // Same four semantic keys as the older paper book, newly modelled art.
        ("icon-solo","ui/alw/menu/icon-solo.png"),
        ("icon-duo","ui/alw/menu/icon-duo.png"),
        ("icon-settings","ui/alw/menu/icon-settings.png"),
        ("icon-back","ui/alw/menu/icon-back.png"),
        ("alw-plaque",brand::PLAQUE),
        ("alw-plaque-short",brand::PLAQUE_SHORT),
        ("alw-plaque-focus",brand::PLAQUE_FOCUS),
        ("alw-plaque-short-focus",brand::PLAQUE_SHORT_FOCUS),
        ("alw-setting-display","ui/alw/map_settings/setting-display.png"),
        ("alw-setting-graphics","ui/alw/map_settings/setting-graphics.png"),
        ("alw-setting-audio","ui/alw/map_settings/setting-audio.png"),
        ("alw-setting-controls","ui/alw/map_settings/setting-controls.png"),
        ("alw-setting-comfort","ui/alw/map_settings/setting-comfort.png"),
        ("alw-setting-mouse","ui/alw/map_settings/setting-mouse.png"),
        ("alw-setting-pad","ui/alw/map_settings/setting-pad.png"),
        ("alw-setting-keyboard","ui/alw/map_settings/setting-keyboard.png"),
        ("alw-setting-bindings","ui/alw/map_settings/setting-bindings.png"),
        ("alw-setting-restore","ui/alw/map_settings/setting-restore.png"),
        ("alw-sheet",brand::material(brand::SurfaceKind::Dialog,brand::Tone::Secondary,brand::State::Normal).path),
        ("alw-focus",brand::FOCUS_RING),
        ("alw-fps-track",brand::material(brand::SurfaceKind::Track,brand::Tone::Secondary,brand::State::Normal).path),
        ("alw-fps-thumb",brand::material(brand::SurfaceKind::Thumb,brand::Tone::Secondary,brand::State::Normal).path),
        ("alw-fps-thumb-disabled",brand::material(brand::SurfaceKind::Thumb,brand::Tone::Secondary,brand::State::Disabled).path),
    ] { imgs.insert(key,s.load(path)); }
    let brand_buttons=[brand::Tone::Primary,brand::Tone::Secondary].into_iter().flat_map(|tone|
        brand::State::ALL.into_iter().map(move |state|(tone,state))).map(|(tone,state)|
            ((tone,state),s.load(brand::material(brand::SurfaceKind::Button,tone,state).path))).collect();
    c.insert_resource(Art {
        imgs,brand_buttons,
        bold: s.load(brand::FONT_HEAD),
        regular: s.load(brand::FONT_BODY),
        display: s.load(brand::FONT_DISPLAY),
        action: s.load(brand::FONT_ACTION),
    });
    c.spawn((
        UiLayoutRoot::new_2d(),
        Viewport,
        Dimension::from((1463., 823.)),
        Pickable::IGNORE,
    ))
    .with_children(|v| {
        v.spawn((
            Bounds,
            Pickable::IGNORE,
            UiLayout::boundary()
                .pos1(Ab((0., 0.)))
                .pos2(Ab((600., 704.)))
                .pack(),
        ));
    });
}
fn viewport(
    w: Query<&Window, With<PrimaryWindow>>,
    f: Res<BookViewport>,
    ui: Res<UiScale>,
    mut dim: Single<&mut Dimension, With<Viewport>>,
) {
    let Some(size) =
        f.0.or_else(|| w.single().ok().map(|w| Vec2::new(w.width(), w.height())))
    else {
        return;
    };
    // Honor existing engine/UI scale without globally changing HUD scale.
    let d = size / ui.0.max(0.01);
    if ***dim != d {
        ***dim = d;
    }
}
fn paper_layout(size: Vec2, book: Vec2) -> (Vec2, f32) {
    let zoom = (size.y / 820.).min(size.x / 660.).clamp(0.1, 2.4);
    let extent = book * zoom;
    let left = (size.x * 0.03)
        .clamp(8., 64.)
        .min((size.x - extent.x).max(0.));
    (
        Vec2::new(left, (size.y - extent.y) * 0.5) + (extent - book) * 0.5,
        zoom,
    )
}
/// These are two authored layouts of the same shop, not a second UI or
/// a scaled-down wide page. The logical viewport includes current UiScale.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) enum ShopLayout{Wide,Compact}
impl ShopLayout{
    pub(super) const fn extent(self)->Vec2{
        match self{Self::Wide=>Vec2::new(1400.,780.),Self::Compact=>Vec2::new(624.,468.)}
    }
}
fn shop_layout(screen:Vec2)->ShopLayout{
    if screen.is_finite()&&screen.x>=1100.&&screen.y>=620.{ShopLayout::Wide}else{ShopLayout::Compact}
}
fn shop_canvas_layout(screen:Vec2,layout:ShopLayout)->(Vec2,f32){
    let extent=layout.extent();
    // At the actual 640x480 minimum, compact's 624x468 + 6px margins
    // fits at 1x; its authored 50px core targets stay usable.
    let margin=match layout{ShopLayout::Wide=>(screen.min_element()*0.025).clamp(4.,24.),
        ShopLayout::Compact=>(screen.min_element()*0.0125).clamp(2.,6.)};
    let usable=(screen-Vec2::splat(margin*2.)).max(Vec2::ONE);
    let z=(usable.x/extent.x).min(usable.y/extent.y).clamp(0.001,2.4);
    // UiTransform scales from center. Actual hit targets and the exact
    // authored layout scale together; no alternate input/navigation owner.
    ((screen-extent)*0.5,z)
}
fn apply_lunex(
    dim: Single<&Dimension, With<Viewport>>,
    bounds: Single<&Dimension, With<Bounds>>,
    mut sheet: Query<(&mut Node,&mut UiTransform,Option<&ShopSheet>),(With<Sheet>,Without<HomeFallbackLogo>)>,
    mut fallbacks:Query<&mut Visibility,With<HomeFallback>>,
    mut logos:Query<&mut Node,(With<HomeFallbackLogo>,Without<Sheet>)>,
    menu:Option<Res<cabin::MenuScene>>,
) {
    if bounds.x < 550. {
        return;
    }
    let size=Vec2::new(dim.x,dim.y);let book=Vec2::new(bounds.x,bounds.y);
    let premium=!fallbacks.is_empty();
    let scene=menu.as_deref().is_some_and(cabin::MenuScene::active);
    for mut v in &mut fallbacks{
        v.set_if_neq(if scene{Visibility::Hidden}else{Visibility::Inherited});
    }
    let (offset,z)=if scene||premium{
        let l=cabin::layout(size,book,premium);
        for mut n in &mut logos{
            let expected=(px(l.logo.min.x),px(l.logo.min.y),px(l.logo.width()),px(l.logo.height()));
            if (n.left,n.top,n.width,n.height)!=expected{(n.left,n.top,n.width,n.height)=expected;}
        }
        (l.book_offset,l.zoom)
    }else{paper_layout(size,book)};
    for (mut n,mut tr,shop) in &mut sheet{
        let (extent,offset,z)=if let Some(shop)=shop{
            // The marker is the mode used to create these exact actionable
            // rows. Never resize old wide children with the compact extent.
            let (o,f)=shop_canvas_layout(size,shop.0);(shop.0.extent(),o,f)
        }else{(book,offset,z)};
        let v=(px(extent.x),px(extent.y),px(offset.x),px(offset.y));
        if (n.width, n.height, n.left, n.top) != v {
            (n.width, n.height, n.left, n.top) = v;
        }
        tr.set_if_neq(UiTransform::from_scale(Vec2::splat(z)));
    }
}
fn pos(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        ..default()
    }
}
fn image(c: &mut Commands, p: Entity, a: &Art, k: &str, x: f32, y: f32, w: f32, h: f32) -> Entity {
    c.spawn((ChildOf(p), Pickable::IGNORE, a.img(k), pos(x, y, w, h)))
        .id()
}
#[allow(clippy::too_many_arguments)]
fn text(
    c: &mut Commands,
    p: Entity,
    a: &Art,
    v: &str,
    x: f32,
    y: f32,
    w: f32,
    size: f32,
    bold: bool,
    ink: Color,
) -> Entity {
    c.spawn((
        ChildOf(p),
        Pickable::IGNORE,
        Text::new(v),
        a.font(size, bold),
        TextColor(ink),
        Node {
            height: Val::Auto,
            ..pos(x, y, w, 54.)
        },
    ))
    .id()
}
/// Only prominent headings use the approved display type. Action labels use
/// the rounded face explicitly, leaving live balances, metric values, captions,
/// body and editable input unchanged in Fira.
fn heading_text(c:&mut Commands,p:Entity,a:&Art,v:&str,x:f32,y:f32,w:f32,size:f32,ink:Color)->Entity{
    let e=text(c,p,a,v,x,y,w,size,true,ink);
    c.entity(e).insert(a.display_font(size));e
}
fn action_text(c:&mut Commands,p:Entity,a:&Art,v:&str,x:f32,y:f32,w:f32,size:f32,ink:Color)->Entity{
    let e=text(c,p,a,v,x,y,w,size,true,ink);
    c.entity(e).insert(a.action_font(size));e
}
fn action(c:&mut Commands,p:Entity,a:&Art,key:Action,caption:&str,icon:&str,y:f32,primary:bool,order:i32)->Entity {
    action_sized(c,p,a,key,caption,icon,y,primary,order,70.)
}
fn action_sized(
    c: &mut Commands,
    p: Entity,
    a: &Art,
    key: Action,
    caption: &str,
    icon: &str,
    y: f32,
    primary: bool,
    order: i32,
    height:f32,
) -> Entity {
    let e = c
        .spawn((
            ChildOf(p),
            Name::new(caption.to_owned()),
            Button,
            key,
            Hovered::default(),
            TabIndex(order),
            BrandedAction,
            a.button(if primary{brand::Tone::Primary}else{brand::Tone::Secondary},brand::State::Normal),
            pos(74., y, 442., height),
        ))
        .id();
    if primary {
        c.entity(e).insert(Primary);
    }
    let icon_size=(height-8.).clamp(14.,42.);
    image(c,e,a,icon,18.,(height-icon_size)*0.5,icon_size,icon_size);
    let size=if height<44.{19.}else if height<52.{21.}else{24.};
    let top=if matches!(key,Action::SelectPlanetSize(_))||height<=60.&&matches!(key,Action::Solo|Action::Host){5.}
        else{(height-size*1.25)*0.5};
    let label=action_text(c,e,a,caption,76.,top,338.,size,if primary{brand::INK}else{brand::CREAM});
    if matches!(key, Action::Dusk | Action::Quiet) {
        c.entity(label).insert(OptionLabel(key));
    }
    let ring = image(c,e,a,"alw-focus",-4.,-4.,450.,height+8.);
    c.entity(ring).insert((Ring(e),FocusVisual::default(),Visibility::Hidden));
    e
}
/// Cinematic main menu uses the actual existing buttons and semantic inputs,
/// not an independent navigation widget. Its plaque is only visual state.
fn home_text(c:&mut Commands,p:Entity,a:&Art,label:&str,x:f32,y:f32,w:f32,size:f32,bold:bool,ink:Color)->Entity{
    let e=text(c,p,a,label,x,y,w,size,bold,ink);
    c.entity(e).insert(TextShadow{offset:Vec2::new(1.5,2.),color:Color::srgba(0.025,0.07,0.09,0.88)});
    e
}
fn home_action(c:&mut Commands,p:Entity,a:&Art,key:Action,caption:&str,reason:Option<&str>,y:f32,order:i32)->Entity{
    let mut image=a.button(brand::Tone::Primary,brand::State::Focus);
    image.color=Color::NONE;
    let e=c.spawn((ChildOf(p),Name::new(reason.map_or_else(||caption.to_owned(),|r|format!("{caption}: {r}"))),
        Button,key,Hovered::default(),TabIndex(order),BrandedAction,HomeAction,image,
        pos(74.,y,442.,76.))).id();
    // The approved painted ice cap consumes ~65 logical pixels at 76px
    // tall. Keep lettering safely on the light interior in every state.
    let title=home_text(c,e,a,caption,76.,if reason.is_some(){13.}else{16.},307.,34.,false,brand::CREAM);
    c.entity(title).insert(a.action_font(34.));
    if let Some(reason)=reason {home_text(c,e,a,reason,76.,49.,307.,16.,false,brand::MUTED);}
    // The true focused button retains an unmistakable shape/arrow as well as color.
    // The cue has no picker or tab/activation component.
    let cue=home_text(c,e,a,"›",384.,10.,32.,42.,true,brand::INK);
    c.entity(cue).insert((Ring(e),Visibility::Hidden));
    e
}
const HOME_ROW_Y:[f32;6]=[24.,108.,192.,276.,390.,474.];
/// Focus wins over hover for the single warm plaque; an unfocused mouse
/// hover gets ice-tinted lettering, never a conflicting second focus box.
fn home_visual(active:bool,hovered:bool,pressed:bool,disabled:bool)->(brand::State,Color,Color){
    if disabled{return (brand::State::Disabled,Color::NONE,brand::MUTED);}
    if active{
        let state=if pressed{brand::State::Pressed}else{brand::State::Focus};
        return(state,Color::WHITE,brand::material(brand::SurfaceKind::Button,brand::Tone::Primary,state).ink);
    }
    (brand::State::Normal,Color::NONE,if pressed{brand::WARM}else if hovered{brand::ICE}else{brand::CREAM})
}
fn planet_size_rows(c:&mut Commands,p:Entity,a:&Art,read:ForestSizeRead,lang:Language,
    y:f32,step:f32,height:f32,buttons:&mut Vec<(Action,Entity)>){
    if !read.valid(){
        text(c,p,a,lang.text("Weltgrößen nicht verfügbar.","Planet sizes unavailable."),83.,y+15.,420.,22.,true,RUST);
        return;
    }
    for (i,size) in ForestPlanetSize::ALL.into_iter().enumerate(){
        let selected=size==read.selected;
        let label=if selected{format!("{} · {}",size.label(lang),lang.text("Ausgewählt","Selected"))}
            else{size.label(lang).to_owned()};
        let key=Action::SelectPlanetSize(size);
        let e=action_sized(c,p,a,key,&label,"icon-solo",y+i as f32*step,selected,i as i32,height);
        if selected{c.entity(e).insert(BrandedSelected);}
        let d=read.dimensions[size.index()];
        let number=|n:f64,precision:usize|{let v=format!("{n:.precision$}");if lang==Language::De{v.replace('.',",")}else{v}};
        let details=format!("{} km {}  ·  {} km²",number(f64::from(d.diameter_m)/1000.,1),
            lang.text("Durchmesser","diameter"),number(d.area_m2 as f64/1_000_000.,2));
        text(c,e,a,&details,76.,height-22.,338.,15.,false,SECONDARY);
        c.entity(e).insert(Name::new(format!("{label}: {details}")));
        if read.can_choose{buttons.push((key,e));}
        else{c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}
    }
}
/// Small adjustment buttons use the same paper art, focus, Activate and
/// disabled handling as every other existing fieldbook button.
fn audio_adjust(c:&mut Commands,p:Entity,a:&Art,key:Action,name:&str,x:f32,y:f32,raise:bool,order:i32,enabled:bool)->Entity {
    let e=c.spawn((ChildOf(p),Name::new(name.to_owned()),Button,key,AudioAdjustment(order),Hovered::default(),
        a.img(if enabled{"button-rest"}else{"button-disabled"}),pos(x,y,62.,44.))).id();
    if enabled {c.entity(e).insert(TabIndex(order));}else{c.entity(e).insert(InteractionDisabled);}
    text(c,e,a,if raise{"+"}else{"−"},22.,3.,40.,28.,true,INK);
    let ring=image(c,e,a,"focus-ring",-1.,-1.,64.,46.);
    c.entity(ring).insert((Ring(e),Visibility::Hidden));
    e
}
fn other_audio_adjustment(action:Action)->Option<Action>{match action{
    Action::AudioMaster{raise}=>Some(Action::AudioMaster{raise:!raise}),
    Action::AudioGroup{group,raise}=>Some(Action::AudioGroup{group,raise:!raise}),
    _=>None,
}}
fn normalized(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect()
}
fn code_valid(s: &str) -> bool {
    let s = normalized(s);
    s.len() == 8
        && s.bytes()
            .all(|v| b"23456789ABCDEFGHJKMNPQRSTUVWXYZ".contains(&v))
}
fn draft_ready(s: &FieldState, data: &BookData) -> bool {
    !s.address.trim().is_empty()
        && code_valid(&s.code)
        && data
            .check_join
            .is_some_and(|check| check(s.address.trim(), &normalized(&s.code)))
}
fn port_number(s: &str) -> Option<u16> {
    if s.trim().is_empty() {
        Some(0)
    } else {
        s.trim().parse().ok()
    }
}
fn product_bind_draft(scope:ForestProductNetworkScope,ipv4:&str)->Option<String>{
    match scope{
        ForestProductNetworkScope::LocalOnly=>Some("127.0.0.1".to_owned()),
        ForestProductNetworkScope::TrustedLan=>{
            let ip:std::net::Ipv4Addr=ipv4.trim().parse().ok()?;
            let [a,b,_,_]=ip.octets();
            (a==10||(a==172&&(16..=31).contains(&b))||(a==192&&b==168)).then(||ip.to_string())
        },
    }
}
fn product_scope_rows(c:&mut Commands,p:Entity,a:&Art,selected:ForestProductNetworkScope,lang:Language,allowed:bool,buttons:&mut Vec<(Action,Entity)>){
    for (i,(scope,caption)) in [(ForestProductNetworkScope::LocalOnly,lang.text("Nur lokal","Local only")),
        (ForestProductNetworkScope::TrustedLan,lang.text("Privates LAN · unverschlüsselt","Trusted LAN · unencrypted"))].into_iter().enumerate(){
        let key=Action::ProductScope(scope);
        let e=action_sized(c,p,a,key,caption,"icon-duo",230.+i as f32*51.,selected==scope,i as i32,48.);
        if allowed{buttons.push((key,e));}else{c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}
    }
}
fn short_device(label:&str)->String{label.chars().take(24).collect()}
fn split_choices_valid(read:&ForestLocalSplitRead,primary:ForestSplitPrimary,partner:Option<u64>)->bool{
    read.can_choose&&partner.is_some_and(|id|read.pads.iter().any(|p|p.id==id))
        &&match primary{ForestSplitPrimary::KeyboardMouse=>true,
            ForestSplitPrimary::Gamepad(id)=>partner!=Some(id)&&read.pads.iter().any(|p|p.id==id)}
}
fn cycle_split_primary(read:&ForestLocalSplitRead,current:ForestSplitPrimary,partner:Option<u64>)->ForestSplitPrimary{
    let choices:Vec<_>=std::iter::once(ForestSplitPrimary::KeyboardMouse).chain(read.pads.iter()
        .filter(|p|partner!=Some(p.id)).map(|p|ForestSplitPrimary::Gamepad(p.id))).collect();
    choices[choices.iter().position(|v|*v==current).map_or(0,|i|(i+1)%choices.len())]
}
fn cycle_split_partner(read:&ForestLocalSplitRead,current:Option<u64>,primary:ForestSplitPrimary)->Option<u64>{
    let choices:Vec<_>=read.pads.iter().filter(|p|primary!=ForestSplitPrimary::Gamepad(p.id)).map(|p|p.id).collect();
    if choices.is_empty(){return None;}
    Some(choices[current.and_then(|id|choices.iter().position(|v|*v==id)).map_or(0,|i|(i+1)%choices.len())])
}
fn product_host_ready(access:&ForestBookAccess,network:&ForestProductNetworkRead)->bool{
    network.can_choose&&!access.busy&&(access.fresh_host.ready()||network.resume_choice.is_some())
}
fn edit(
    c: &mut Commands,
    p: Entity,
    a: &Art,
    label: &str,
    val: &str,
    y: f32,
    code: bool,
) -> Entity {
    text(c, p, a, label, 85., y, 415., 19., true, SECONDARY);
    let casing = c
        .spawn((
            ChildOf(p),
            a.img("button-rest"),
            pos(74., y + 26., 442., 64.),
            Pickable::IGNORE,
        ))
        .id();
    let mut field = c.spawn((
        ChildOf(casing),
        Name::new(label.to_owned()),
        TextInput,
        FieldbookEdit,
        EditableText {
            max_characters: Some(if code { 16 } else { 180 }),
            ..EditableText::new(val)
        },
        a.font(26., true),
        TextCursorStyle::default(),
        TextLayout::no_wrap(),
        TextColor(INK),
        TabIndex(if code { 1 } else { 0 }),
        Node {
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(11.)),
            ..pos(39., 12., 368., 44.)
        },
    ));
    let e = if code {
        field.insert(Code).id()
    } else {
        field.insert(Address).id()
    };
    if code {
        let err = image(c, casing, a, "error-ring", 1., 0., 440., 64.);
        c.entity(err).insert((ErrRing, Visibility::Hidden));
    }
    let ring = image(c, casing, a, "focus-ring", -3., -4., 448., 72.);
    c.entity(ring).insert((Ring(e), Visibility::Hidden));
    e
}
fn escape(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<FieldState>,
    access: Option<Res<ForestBookAccess>>,
    transition:Option<Res<ForestPadTransitionLock>>,
    (display,controls):(Option<Res<DisplayReadback>>,Option<Res<ControlSettings>>),
    native_menu:Option<Res<ForestMenuPadRead>>,
    mut forest: MessageWriter<ForestBookIntent>,
    mut intents: MessageWriter<FieldIntent>,
) {
    if !keys.just_pressed(KeyCode::Escape) || access.as_ref().is_some_and(|a| a.busy) {
        return;
    }
    // Native mapped menu Back arrives through the sole semantic keyboard/pad
    // read below. Raw Escape is retained only as the emergency cancellation
    // of an actual pending display or binding capture; historical Studio
    // still has its original keyboard observer and Escape navigation.
    if controls.is_some(){
        if settings_pages::is_page(state.page)&&!state.hidden&&!native_menu.as_ref().is_some_and(|r|r.back){
            let _=settings_pages::back_allowed(&state,display.as_deref(),controls.as_deref(),&mut forest);
        }
        return;
    }
    if state.hidden {
        if access.is_some()&&!transition.as_ref().is_some_and(|lock|lock.0) {
            forest.write(ForestBookIntent::Pause);
        }
        return;
    }
    if !settings_pages::back_allowed(&state,display.as_deref(),controls.as_deref(),&mut forest){return;}
    if state.page == Page::Pause && access.is_some() && state.trail.is_empty() {
        intents.write(FieldIntent::Resume);
    } else if state.page == Page::Camp {
        visit(&mut state, Page::Pause, Action::Radio);
    } else if state.page != Page::Home {
        go_back(&mut state);
    }
}
/// The real Forest-specific menu uses the same native InputFocus and Activate
/// as mouse/keyboard. No hidden or Busy navigation, no gameplay control poll.
fn controller_next(current: Option<usize>, len: usize, forward: bool) -> Option<usize> {
    if len == 0 { return None; }
    match current.filter(|i| *i < len) {
        Some(i) if forward => Some((i+1)%len),
        Some(i) => Some(if i==0 {len-1} else {i-1}),
        None => Some(if forward {0} else {len-1}),
    }
}
fn forest_gamepad_navigation(
    mut commands: Commands,
    access: Option<Res<ForestBookAccess>>,
    transition:Option<Res<ForestPadTransitionLock>>,
    mut native:Option<ResMut<ForestMenuPadRead>>,
    mut state: ResMut<FieldState>,
    pads: Query<(Entity,&Gamepad)>,
    windows: Query<&Window,With<PrimaryWindow>>,
    candidates: Query<(Entity,&TabIndex,Has<Action>),
        (Without<InteractionDisabled>,Or<(With<Action>,With<FieldbookEdit>)>)>,
    disabled: Query<(),(With<Action>,With<InteractionDisabled>)>,
    mut focus: ResMut<InputFocus>,
    mut intents: MessageWriter<FieldIntent>,
    mut forest:MessageWriter<ForestBookIntent>,
    (display,controls):(Option<Res<DisplayReadback>>,Option<Res<ControlSettings>>),
) {
    // Consume this exact read even if the actual book became hidden/busy or
    // a simultaneous modal edge wins; never replay it on a later page/frame.
    let read=native.as_deref_mut().map(std::mem::take);
    let Some(access)=access else {return;};
    if state.hidden || access.busy || transition.as_ref().is_some_and(|lock|lock.0)
        || windows.single().ok().is_none_or(|w| !w.focused) { return; }
    use GamepadButton as B;
    let mut keys: Vec<_>=candidates.iter().filter(|(_,tab,_)|tab.0>=0).collect();
    keys.sort_unstable_by_key(|(e,tab,_)|(tab.0,e.to_bits()));
    // A validated Join/Host action can become disabled under focus. Never let
    // the real menu strand focus on it, even with no controller connected.
    if focus.get().is_some_and(|e|disabled.contains(e)) {
        if let Some((e,_,_))=keys.first(){focus.set(*e,FocusCause::Navigated);}
        else {focus.clear();}
    }
    let read=if let Some(read)=read{read}else{
        // Only historical isolated callers that do not install the actual
        // native pad reader use the prior raw menu-only comparison path.
        let Some((_,pad))=pads.iter()
            .filter(|(_,p)|[B::DPadUp,B::DPadDown,B::South,B::East].into_iter().any(|b|p.just_pressed(b)))
            .min_by_key(|(e,_)|e.to_bits()) else {return;};
        ForestMenuPadRead{up:pad.just_pressed(B::DPadUp),down:pad.just_pressed(B::DPadDown),
            activate:pad.just_pressed(B::South),back:pad.just_pressed(B::East)}
    };
    if read.back {
        if !settings_pages::back_allowed(&state,display.as_deref(),controls.as_deref(),&mut forest){return;}
        if state.page == Page::Pause && state.trail.is_empty() {
            intents.write(FieldIntent::Resume);
        } else if state.page != Page::Home {
            go_back(&mut state);
        }
        return;
    }
    if state.page==Page::Bindings&&controls.as_ref().is_some_and(|r|r.blocked()){return;}
    let up=read.up;
    let down=read.down;
    let current=focus.get().and_then(|e|keys.iter().position(|(id,_,_)|*id==e));
    if up != down {
        if let Some(i)=controller_next(current,keys.len(),down) {
            focus.set(keys[i].0,FocusCause::Navigated);
        }
    } else if !up && read.activate {
        if let Some(i)=current {
            let (entity,_,is_action)=keys[i];
            if is_action { commands.trigger(Activate{entity}); }
        }
        // Text input is a real focus target; there is no invented
        // controller-only keyboard or automatic private file selection.
    }
}
fn visit(s: &mut FieldState, next: Page, via: Action) {
    s.discard_confirmation=None;
    if matches!(next,Page::Host|Page::Invite){s.product_scope=ForestProductNetworkScope::LocalOnly;s.product_ipv4.clear();
        s.split_primary=ForestSplitPrimary::KeyboardMouse;s.split_partner=None;}
    s.trail.push((s.page, via));
    s.page = next;
    s.restore = None;
    s.notice.clear();
}
fn go_back(s: &mut FieldState) {
    s.discard_confirmation=None;
    if matches!(s.page,Page::Host|Page::Invite|Page::SplitReassign){s.product_scope=ForestProductNetworkScope::LocalOnly;s.product_ipv4.clear();
        s.split_primary=ForestSplitPrimary::KeyboardMouse;s.split_partner=None;}
    if let Some((page, key)) = s.trail.pop() {
        s.page = page;
        s.restore = Some(key)
    } else {
        s.page = Page::Home;
        s.restore = Some(Action::Solo)
    }
    s.notice.clear();
}
fn activated(
    ev: On<Activate>,
    btn: Query<&Action, Without<InteractionDisabled>>,
    (industry_buttons,order_buttons):(Query<&IndustryButtonBinding>,Query<&shop_pages::ShopOrderBinding>),
    mut state: ResMut<FieldState>,
    data: Res<BookData>,
    access: Option<Res<ForestBookAccess>>,
    sizes:Option<Res<ForestSizeRead>>,
    (network,split):(Option<Res<ForestProductNetworkRead>>,Option<Res<ForestLocalSplitRead>>),
    (product_ip_edit,product_port_edit,product_path_edit):(Query<&EditableText,With<ProductIpv4>>,Query<&EditableText,With<Port>>,Query<&EditableText,With<Address>>),
    (settings,display,controls,details,mut action_frame):(Option<Res<ForestBookSettings>>,Option<Res<DisplayReadback>>,Option<Res<ControlSettings>>,Option<Res<ForestGraphicsDetails>>,ResMut<NativeActionFrame>),
    audio: Option<Res<ForestBookAudio>>,
    language:Option<Res<ForestBookLanguage>>,
    (industry,loading):(Option<Res<ForestBookIndustry>>,Option<Res<loading::LoadingScreen>>),
    mut intents: MessageWriter<FieldIntent>,
    mut forest: MessageWriter<ForestBookIntent>,
    mut exit:MessageWriter<AppExit>,
) {
    if state.hidden || access.as_ref().is_some_and(|a| a.busy)
        || loading.as_ref().is_some_and(|l|l.blocks_input()) {
        return;
    }
    let Ok(a) = btn.get(ev.entity) else { return };
    if state.page==Page::Bindings&&controls.as_ref().is_some_and(|r|r.blocked())
        &&!matches!(*a,Action::Setting(SettingsAction::CancelCapture)){return;}
    if state.page==Page::Display&&display.as_ref().is_some_and(|r|r.pending.is_some())
        &&!matches!(*a,Action::Setting(SettingsAction::DisplayConfirm|SettingsAction::DisplayCancel)|Action::Back){return;}
    if controls.is_some()&&access.is_some(){
        if action_frame.used{return;}
        action_frame.used=true;
    }
    let size_read=sizes.as_deref().copied().filter(|_|access.is_some());
    match *a {
        Action::Solo if split.is_none()&&access.as_ref().is_none_or(|a|may_open_creation(a.fresh_solo,size_read)) => {
            if size_read.is_some(){visit(&mut state,Page::NewWorld,*a);}
            else{intents.write(FieldIntent::StartSolo);}
        }
        Action::StartSolo if split.is_none()&&state.page==Page::NewWorld&&access.as_ref().is_some_and(|a|a.fresh_solo.ready())
            &&size_read.is_some_and(ForestSizeRead::valid)=>{
            intents.write(FieldIntent::StartSolo);
        }
        Action::SelectPlanetSize(size) if matches!(state.page,Page::NewWorld|Page::Host)
            &&size_read.is_some_and(|r|r.valid()&&r.can_choose&&r.selected!=size)=>{
            // No local selection or optimistic display. The owner validates
            // this typed intent against the currently admitted whole world.
            state.restore=Some(*a);
            forest.write(ForestBookIntent::SelectPlanetSize(size));
        }
        Action::Host if split.as_ref().is_some_and(|r|r.can_choose||size_read.is_some_and(|s|s.can_choose))=>visit(&mut state,Page::Host,*a),
        Action::Host if split.is_none()&&access.as_ref().is_none_or(|a|may_open_creation(a.fresh_host,size_read)) => visit(&mut state, Page::Host, *a),
        Action::Invite if split.is_none()&&access.as_ref().is_none_or(|a|a.can_join_file) => visit(&mut state, Page::Invite, *a),
        Action::SplitPrimary if state.page==Page::Host&&split.as_ref().is_some_and(|r|r.can_choose)=>{
            state.split_primary=cycle_split_primary(split.as_ref().unwrap(),state.split_primary,state.split_partner);
            state.drawn=None;state.restore=Some(*a);
        }
        Action::SplitPartner if state.page==Page::Host&&split.as_ref().is_some_and(|r|r.can_choose)=>{
            state.split_partner=cycle_split_partner(split.as_ref().unwrap(),state.split_partner,state.split_primary);
            state.drawn=None;state.restore=Some(*a);
        }
        Action::SplitReassign if state.page==Page::Pause&&split.as_ref().is_some_and(|r|r.can_reassign_partner)=>{
            visit(&mut state,Page::SplitReassign,*a);state.split_partner=None;
        }
        Action::SplitPartner if state.page==Page::SplitReassign&&split.as_ref().is_some_and(|r|r.can_reassign_partner)=>{
            let read=split.as_ref().unwrap();
            if let Some(primary)=read.active_primary{
                state.split_partner=cycle_split_partner(read,state.split_partner,primary);state.drawn=None;state.restore=Some(*a);
            }
        }
        Action::ConfirmSplitReassign if state.page==Page::SplitReassign=>{
            if let (Some(read),Some(partner_pad))=(split.as_ref().filter(|r|r.can_reassign_partner),state.split_partner){
                if read.active_primary.is_some_and(|p|p!=ForestSplitPrimary::Gamepad(partner_pad))
                    &&read.pads.iter().any(|p|p.id==partner_pad){forest.write(ForestBookIntent::ReassignLocalSplit{partner_pad});}
            }
        }
        Action::StartSplit if state.page==Page::Host=>{
            if let Some(read)=split.as_ref().filter(|r|split_choices_valid(r,state.split_primary,state.split_partner)){
                if let Some(partner_pad)=state.split_partner{
                    forest.write(ForestBookIntent::StartLocalSplit{primary:state.split_primary,partner_pad,resume_choice:read.resume_choice});
                }
            }
        }
        Action::ProductScope(scope) if matches!(state.page,Page::Host|Page::Invite)&&network.as_ref().is_some_and(|r|r.can_choose)=>{
            if state.product_scope!=scope{state.product_scope=scope;state.product_ipv4.clear();state.drawn=None;state.restore=Some(*a);}
        }
        Action::ProductInvitation if state.page==Page::Pause&&network.as_ref().is_some_and(|r|r.invitation_path.is_some())=>{
            visit(&mut state,Page::ProductInvitation,*a);
        }
        Action::Settings => visit(&mut state, Page::Settings, *a),
        Action::Setting(command) if access.is_some()=>settings_pages::activated(&mut state,command,
            display.as_deref(),controls.as_deref(),settings.as_deref(),details.as_deref().copied(),&mut forest),
        Action::Audio if access.is_some()&&state.page==Page::Settings&&audio.as_ref().is_some_and(|r|r.valid()) => visit(&mut state,Page::Audio,*a),
        Action::Back => {if settings_pages::back_allowed(&state,display.as_deref(),controls.as_deref(),&mut forest){go_back(&mut state);}},
        Action::Graphics if access.is_some() => {
            if let Some(settings)=settings.as_ref() {
                state.restore=Some(*a);
                forest.write(ForestBookIntent::SetGraphics(settings.graphics.next()));
            }
        }
        Action::MasterVolume if access.is_some()&&state.page==Page::Settings&&!audio.as_ref().is_some_and(|r|r.valid()) => {
            if let Some(settings)=settings.as_ref() {
                let v=settings.master_volume_percent.min(100);
                let next=if v>=100 {0} else {(v/25+1)*25};
                state.restore=Some(*a);
                forest.write(ForestBookIntent::SetMasterVolume(next));
            }
        }
        Action::AudioMaster{raise} if access.is_some()&&state.page==Page::Audio => {
            if let Some(read)=audio.as_ref().filter(|r|r.valid()) {
                let percent=audio_step(read.master_volume_percent,raise);
                if percent!=read.master_volume_percent {
                    forest.write(ForestBookIntent::SetMasterVolume(percent));
                }
            }
        }
        Action::AudioGroup{group,raise} if access.is_some()&&state.page==Page::Audio => {
            if let Some(read)=audio.as_ref().filter(|r|r.valid()) {
                let current=read.percent(group);
                let percent=audio_step(current,raise);
                if percent!=current {
                    forest.write(ForestBookIntent::SetAudioGroup{group,percent});
                }
            }
        }
        Action::VisorFrost if access.is_some()&&matches!(state.page,Page::Settings|Page::GraphicsDetails|Page::Accessibility)=>{
            if let Some(enabled)=settings.as_ref().and_then(|s|s.visor_frost){
                state.restore=Some(*a);
                forest.write(ForestBookIntent::SetVisorFrost(!enabled));
            }
        }
        Action::Language if access.is_some() && matches!(state.page,Page::Settings|Page::Accessibility) => {
            if let Some(language)=language.as_ref(){
                state.restore=Some(*a);
                forest.write(ForestBookIntent::SetLanguage(language.0.other()));
            }
        }
        Action::Continue if split.as_ref().is_some_and(|r|r.can_choose&&r.resume_choice.is_some())&&state.page==Page::Home=>{
            visit(&mut state,Page::Host,*a);
        }
        Action::Continue if split.is_none()&&state.page==Page::Home&&access.as_ref().is_some_and(|a| a.can_continue) => {
            forest.write(ForestBookIntent::Continue);
        }
        Action::ContinueSolo|Action::ContinueHost if state.page==Page::Continue=>{
            if let Some(choice)=access.as_ref().and_then(|a|a.continue_choice){
                let role=if *a==Action::ContinueSolo{ForestContinueRole::Solo}else{ForestContinueRole::Host};
                forest.write(ForestBookIntent::ContinueRole{role,choice});
            }
        }
        Action::Save if access.as_ref().is_some_and(|a| a.can_save) => {
            forest.write(ForestBookIntent::Save);
        }
        Action::Leave if access.as_ref().is_some_and(|a| a.can_leave) => {
            forest.write(ForestBookIntent::Leave);
        }
        // The freshly drawn, distinct discard control carries the exact
        // live warning token. An old Leave button can never become consent.
        Action::DiscardUnsaved(token) if access.as_ref().is_some_and(|a|a.can_leave)
            &&state.discard_confirmation()==Some(token)=>{
            forest.write(ForestBookIntent::DiscardUnsaved{token});
        }
        Action::Join if state.page==Page::Invite&&network.as_ref().is_some_and(|n|n.can_choose)
            &&access.as_ref().is_some_and(|a|a.can_join_file)=>{
            // Read the exact current text widget at the physical activation.
            // A same-frame edit cannot submit the previous private path.
            if let Ok(field)=product_path_edit.single(){let value=field.value().to_string();let path=value.trim();
                if !path.is_empty(){forest.write(ForestBookIntent::ProductJoinPrivateFile{scope:state.product_scope,path:path.to_owned()});}
            }
        }
        Action::Join if network.is_none()&&access.as_ref().is_some_and(|a| a.can_join_file)
            && !state.address.trim().is_empty() => {
            forest.write(ForestBookIntent::JoinPrivateFile { path: state.address.trim().to_owned() });
        }
        Action::Join if access.is_none() && draft_ready(&state, &data) => {
            intents.write(FieldIntent::Join {
                address: state.address.trim().into(),
                code: normalized(&state.code),
            });
        }
        Action::Dusk if access.is_none() => state.dusk = !state.dusk,
        Action::Quiet => {
            state.quiet = !state.quiet;
            intents.write(FieldIntent::ReducedMotion(state.quiet));
        }
        Action::Industry if access.is_some()=>{state.industry_index=0;visit(&mut state,Page::Industry,*a);},
        Action::IndustryNext|Action::IndustryPrev|Action::IndustryCategory(_)|Action::IndustrySelect(_) if state.page==Page::Industry=>{
            if let Some(d)=industry.as_deref(){shop_pages::navigate_industry(&mut state,d,*a);}
        }
        Action::IndustryOrder if state.page==Page::Industry=>{
            if let (Some(data),Ok(binding))=(industry.as_ref(),industry_buttons.get(ev.entity)) {
                // A still-visible button belongs to the exact world and row
                // that created it; never reinterpret an old click after the
                // native owner's offers have changed or reordered.
                if data.world==Some(binding.world)&&data.options.get(state.industry_index)
                    .is_some_and(|o|o.enabled&&o.command==binding.command&&!matches!(o.command,ForestIndustryCommand::ReadOnly|ForestIndustryCommand::InspectRank{..})) {
                    let (world_epoch,world_profile)=binding.world;
                    forest.write(ForestBookIntent::Industry{world_epoch,world_profile,command:binding.command});
                }
            }
        }
        Action::Notes => visit(&mut state, Page::Journal, *a),
        Action::Shelf => {state.catalog_index=usize::MAX;visit(&mut state, Page::Shop, *a);},
        Action::Resume => {
            intents.write(FieldIntent::Resume);
        }
        Action::Radio => visit(&mut state, Page::Pause, *a),
        Action::Browse|Action::ShopPrev|Action::ShopCategory(_)|Action::ShopSelect(_) if state.page==Page::Shop=>
            shop_pages::navigate_shop(&mut state,&data,*a),
        Action::Quit if state.page==Page::Home&&access.as_ref().is_none_or(|a|!a.can_leave)=>{exit.write(AppExit::Success);},
        Action::StartHost if split.is_none()&&state.page==Page::Host&&network.is_some()=>{
            // The UI's synchronized drafts drive appearance only. Bind the
            // exact live input widget values on this activation, not a
            // previous-frame IP/port, and fail closed on missing controls.
            let port=product_port_edit.single().ok().and_then(|field|port_number(&field.value().to_string()));
            let bind_ipv4=match state.product_scope{
                ForestProductNetworkScope::LocalOnly=>product_bind_draft(state.product_scope,""),
                ForestProductNetworkScope::TrustedLan=>product_ip_edit.single().ok().and_then(|field|product_bind_draft(state.product_scope,&field.value().to_string())),
            };
            if let (Some(a),Some(n),Some(port),Some(bind_ipv4))=(access.as_ref(),network.as_ref(),port,bind_ipv4){
                if product_host_ready(a,n){forest.write(ForestBookIntent::ProductHost{scope:state.product_scope,bind_ipv4,port,resume_choice:n.resume_choice});}
            }
        }
        Action::StartHost if split.is_none()&&state.page==Page::Host&&network.is_none()&&access.as_ref().is_none_or(|a|a.fresh_host.ready())
            &&size_read.is_none_or(ForestSizeRead::valid) => {
            if let Some(port) = port_number(&state.port) {
                intents.write(FieldIntent::Host { port });
            }
        }
        Action::Order if state.page==Page::Shop=>{
            if let Ok(binding)=order_buttons.get(ev.entity){
                if let Some(id)=shop_pages::selected_order(&state,&data,binding){intents.write(FieldIntent::Purchase{id});}
            }
        }
        _ => {}
    }
}
impl FieldState {
    /// Only the actual native owner opens the role chooser after refreshing
    /// its private saves. Keep existing Back/Esc/East focus restoration.
    pub fn present_continue_choice(&mut self){
        if !self.hidden&&self.page==Page::Home{visit(self,Page::Continue,Action::Continue);}
    }
    /// Explicit handoff for accepted/failed commands. The renderer never starts rounds, pays, or saves.
    pub fn present(&mut self, page: Page, notice: impl Into<String>) {
        self.discard_confirmation=None;
        self.page = page;
        self.product_scope=ForestProductNetworkScope::LocalOnly;
        self.product_ipv4.clear();self.split_primary=ForestSplitPrimary::KeyboardMouse;self.split_partner=None;
        self.hidden = false;
        self.drawn = None;
        self.restore = None;
        self.notice = notice.into();
        self.trail.clear();
    }
    /// The actual save owner can offer explicit discard only after a real
    /// failed checkpoint. The token is presentation-bound, never derived
    /// from notice text or an old ordinary Leave activation.
    pub fn present_discard_warning(&mut self,notice:impl Into<String>)->Option<u64>{
        self.present(Page::Pause,notice);
        self.discard_serial=self.discard_serial.checked_add(1)?;
        self.discard_confirmation=Some(self.discard_serial);
        Some(self.discard_serial)
    }
    pub fn discard_confirmation(&self)->Option<u64>{
        (!self.hidden&&self.page==Page::Pause&&self.drawn==Some(Page::Pause))
            .then_some(self.discard_confirmation).flatten()
    }
    pub fn revoke_discard_confirmation(&mut self){
        if self.discard_confirmation.take().is_some(){self.notice.clear();self.drawn=None;}
    }
    /// Actual native workbench shortcut retains the normal Back path to Pause.
    /// Caller is responsible for accepted live local session/economy access.
    pub fn present_workbench(&mut self,notice:impl Into<String>) {
        let index=if !self.hidden&&self.page==Page::Shop{self.catalog_index}else{usize::MAX};
        self.present(Page::Pause,notice);
        self.trail.push((Page::Pause,Action::Shelf));
        self.catalog_index=index;self.page=Page::Shop;
        if index!=usize::MAX{self.restore=Some(Action::ShopSelect(index));}
    }
    /// A native accepted/denied production action keeps normal back navigation.
    pub fn present_industry(&mut self,notice:impl Into<String>) {
        if self.hidden || self.page!=Page::Industry {
            self.present(Page::Pause,"");self.trail.push((Page::Pause,Action::Notes));
            self.trail.push((Page::Journal,Action::Industry));self.page=Page::Industry;
        }
        self.notice=notice.into();self.drawn=None;self.restore=Some(Action::IndustryOrder);
    }
    /// Optional local preference rejection/success text; retain the audio
    /// page and actual Back trail, never display an optimistic gain.
    pub fn present_audio_notice(&mut self,notice:impl Into<String>) {
        if !self.hidden&&self.page==Page::Audio{self.notice=notice.into();}
    }
    /// Keep a typed preference notice independently of the current menu,
    /// page/trail and transient interaction notice. Startup and background
    /// failures must survive until the user can actually read/dismiss them.
    pub fn present_settings_notice(&mut self,notice:impl Into<String>){
        let next=notice.into();
        if self.settings_notice.as_ref()!=Some(&next){self.settings_notice=Some(next);}
    }
    /// Called only after the actual session owner accepts Start/Resume.
    /// The menu is despawned, not left over the gameplay camera.
    pub fn hide_for_gameplay(&mut self) {
        self.discard_confirmation=None;
        self.hidden = true;
        self.drawn = None;
        self.restore = None;
        self.trail.clear();
        self.address.clear();
        self.code.clear();
        self.product_scope=ForestProductNetworkScope::LocalOnly;
        self.product_ipv4.clear();self.split_primary=ForestSplitPrimary::KeyboardMouse;self.split_partner=None;
        self.notice.clear();
    }
    pub fn is_hidden(&self) -> bool { self.hidden }
}
fn rebuild(
    mut c: Commands,
    a: Res<Art>,
    mut s: ResMut<FieldState>,
    old: Query<Entity, With<View>>,
    cam: Single<Entity, With<FieldbookCamera>>,
    data: Res<BookData>,
    server: Res<AssetServer>,
    mut focus: ResMut<InputFocus>,
    access: Option<Res<ForestBookAccess>>,
    (sizes,network,split,logical_viewport):(Option<Res<ForestSizeRead>>,Option<Res<ForestProductNetworkRead>>,Option<Res<ForestLocalSplitRead>>,Single<&Dimension,With<Viewport>>),
    (settings,display,controls,details):(Option<Res<ForestBookSettings>>,Option<Res<DisplayReadback>>,Option<Res<ControlSettings>>,Option<Res<ForestGraphicsDetails>>),
    audio: Option<Res<ForestBookAudio>>,
    language:Option<Res<ForestBookLanguage>>,
    old_action:Query<&Action>,
    journal: Option<Res<ForestBookJournal>>,
    industry:Option<Res<ForestBookIndustry>>,
) {
    if s.hidden {
        if !old.is_empty() {
            for e in &old { c.entity(e).despawn(); }
            focus.clear();
        }
        s.drawn = None;
        return;
    }
    let actual_access=access.as_ref().map(|a|**a);
    let actual_size=sizes.as_deref().copied().filter(|_|actual_access.is_some());
    let actual_network=network.as_deref().cloned().filter(|_|actual_access.is_some());
    let actual_split=split.as_deref().cloned().filter(|_|actual_access.is_some());
    let split_changed=matches!(s.page,Page::Home|Page::Host|Page::Pause|Page::SplitReassign)&&s.drawn_split!=actual_split;
    let network_changed=matches!(s.page,Page::Host|Page::Invite|Page::Pause|Page::ProductInvitation)&&s.drawn_network!=actual_network;
    let size_changed=matches!(s.page,Page::Home|Page::NewWorld|Page::Host)&&s.drawn_size!=actual_size;
    let actual_settings=settings.as_ref().map(|v|**v);
    let actual_audio=audio.as_ref().map(|v|**v).filter(|v|v.valid());
    let audio_presence_changed=s.drawn_audio.is_some()!=actual_audio.is_some();
    let actual_language=language.as_ref().map(|v|v.0);
    let native_settings=actual_access.is_some()&&(actual_settings.is_some()||display.is_some()||controls.is_some());
    let settings_changed=settings_pages::changed(&mut s,display.as_deref(),controls.as_deref(),details.as_deref().copied());
    let lang=actual_language.unwrap_or_default();
    let language_changed=s.drawn_language!=actual_language;
    let home_access_changed=s.page==Page::Home&&s.drawn_access!=actual_access;
    // Viewport runs before rebuild in the existing chain. Only crossing
    // authored modes invalidates the widgets, not every pixel/DPI adjustment.
    let actual_shop_layout=(s.page==Page::Shop).then(||shop_layout(Vec2::new(logical_viewport.x,logical_viewport.y)));
    let shop_layout_changed=s.page==Page::Shop&&s.drawn_shop_layout!=actual_shop_layout;
    // Genuine affordability/owned-row changes can rebuild the shop, but
    // must not redirect keyboard/controller focus to its first category.
    let shop_offer_changed=s.page==Page::Shop&&s.drawn==Some(Page::Shop)&&data.is_changed();
    let shop_mode_restore=s.page==Page::Shop&&s.drawn==Some(Page::Shop)&&shop_layout_changed;
    let previous_action=if language_changed||home_access_changed||size_changed||network_changed||split_changed||settings_changed||settings_pages::is_page(s.page)&&s.drawn_settings!=actual_settings||s.page==Page::Audio&&audio_presence_changed||shop_offer_changed||shop_mode_restore{focus.get().and_then(|e|old_action.get(e).ok()).copied()}else{None};
    let actual_journal=journal.as_deref().map(|j|j.rows.iter().take(8).map(|(label,_)|label.clone()).collect::<Vec<_>>());
    let actual_industry=if s.page==Page::Industry{
        if s.drawn==Some(Page::Industry)&&industry.as_ref().is_some_and(|j|!j.is_changed()){
            s.drawn_industry.clone()
        }else{
            industry.as_deref().map(|j|{shop_pages::prepare_industry_selection(&mut s,j);shop_pages::industry_page_key(j,s.industry_index)})
        }
    }else{None};
    let changed=language_changed||s.drawn_access!=actual_access||size_changed||network_changed||split_changed||settings_changed
        || (matches!(s.page,Page::Settings|Page::Graphics|Page::GraphicsDetails|Page::Accessibility) && (s.drawn_settings!=actual_settings||audio_presence_changed))
        || (s.page==Page::Audio && audio_presence_changed)
        || (s.page==Page::Journal && s.drawn_journal!=actual_journal)
        || (s.page==Page::Industry && s.drawn_industry!=actual_industry)
        || shop_layout_changed;
    if s.drawn == Some(s.page) && !(s.page == Page::Shop && data.is_changed()) && !changed {
        return;
    }
    s.drawn = Some(s.page);
    s.drawn_access=actual_access;
    s.drawn_size=actual_size;
    s.drawn_network=actual_network.clone();s.drawn_split=actual_split.clone();
    s.drawn_settings=actual_settings;
    s.drawn_audio=actual_audio;
    s.drawn_language=actual_language;
    s.drawn_journal=actual_journal;
    s.drawn_industry=actual_industry;
    s.drawn_shop_layout=actual_shop_layout;
    for e in &old {
        c.entity(e).despawn();
    }
    let cinematic=s.page==Page::Home&&access.is_some();
    let root = c
        .spawn((
            View,
            Name::new(if cinematic{"A Little Warmer main menu"}else{"Feldbuch"}),
            TabGroup::modal(),
            UiTargetCamera(*cam),
            Node {
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .id();
    let p=if cinematic{
        // A matte with logo exists only if the real detached stage is absent.
        // Cabin's actual target has its own layer and logo, never duplicate them.
        let fallback=c.spawn((ChildOf(root),HomeFallback,Name::new("A Little Warmer fallback"),
            Node{width:percent(100.),height:percent(100.),position_type:PositionType::Absolute,..default()},
            BackgroundColor(brand::EDGE),Pickable::IGNORE)).id();
        let fallback_logo=image(&mut c,fallback,&a,"alw-logo",0.,0.,1.,1.);
        c.entity(fallback_logo).insert(HomeFallbackLogo);
        c.spawn((ChildOf(root),Sheet,Name::new("Cinematic main menu actions"),pos(45.,58.,600.,704.),Pickable::IGNORE)).id()
    }else if s.page==Page::Shop{
        // Same root, navigation, InputFocus and owner; only the view's visual canvas differs.
        let layout=actual_shop_layout.expect("actual Shop page layout");
        let extent=layout.extent();
        // The shop is a page of the main menu: no framed sheet, just its
        // dark warm fade over the still visible world.
        c.spawn((ChildOf(root),Name::new("Shop readability fade"),Pickable::IGNORE,
            Node{position_type:PositionType::Absolute,width:percent(100.),height:percent(100.),..default()},
            shop_pages::backdrop()));
        c.spawn((ChildOf(root),Sheet,ShopSheet(layout),Name::new("A Little Warmer equipment shop"),
            pos(0.,0.,extent.x,extent.y),Pickable::IGNORE)).id()
    }else{
        c.spawn((ChildOf(root),Sheet,Name::new("Leinenband mit Papierlage"),a.img("alw-sheet"),
            pos(45.,58.,600.,704.),Pickable::IGNORE)).id()
    };
    let (page_no, title, sub, first) = match s.page {
        Page::Home => (
            "01",
            "A Little Warmer",
            lang.text("Aufbrechen. Auftauen. Zusammen.","Explore. Thaw. Together."),
            Action::Solo,
        ),
        Page::NewWorld => ("12",lang.text("Neue Welt","New world"),
            lang.text("Wie groß soll deine Expedition werden?","How big will your expedition be?"),
            actual_size.map_or(Action::Back,|r|Action::SelectPlanetSize(r.selected))),
        Page::Continue => ("10",lang.text("Fortsetzen","Continue"),
            lang.text("Welchen Spielstand möchtest du fortsetzen?","Which saved world would you like to continue?"),Action::ContinueSolo),
        Page::ProductInvitation => ("13",lang.text("Einladung","Invitation"),
            lang.text("Private Datei nur mit deinem Mitspieler teilen.","Share this private file only with your teammate."),Action::Back),
        Page::Invite => (
            "02",
            lang.text("Einladung","Invitation"),
            lang.text("Zu zweit taut es sich leichter.","Thawing is better together."),
            actual_network.as_ref().map_or(Action::Join,|_|Action::ProductScope(s.product_scope)),
        ),
        Page::Settings => (
            "03",
            lang.text("Einstellungen","Settings"),
            lang.text("Mach es dir gemütlich.","Make yourself comfortable."),
            if native_settings{Action::Setting(SettingsAction::Display)}else{Action::Quiet},
        ),
        Page::Display=>("16",lang.text("Anzeige","Display"),lang.text("Nur aktuelle Hardware-Modi.","Current hardware modes only."),
            Action::Setting(SettingsAction::DisplayMode)),
        Page::Graphics=>("17",lang.text("Grafik","Graphics"),lang.text("Tatsaechliche Qualitaetsstufe.","Actual graphics quality."),
            Action::Setting(SettingsAction::Preset(actual_settings.map_or(ForestGraphicsLevel::Balanced,|s|s.graphics)))),
        Page::GraphicsDetails=>("18",lang.text("Grafikdetails","Graphics details"),lang.text("Einzelne Effekte separat einstellen.","Set individual effects."),
            Action::Setting(SettingsAction::Detail(ForestGraphicsDetail::Shadows))),
        Page::Accessibility=>("19",lang.text("Komfort","Comfort"),lang.text("Sprache und Lesbarkeit.","Language and accessibility."),Action::Quiet),
        Page::Controls=>("20",lang.text("Steuerung","Controls"),lang.text("Tastatur, Maus und Controller.","Keyboard, mouse and controller."),
            Action::Setting(SettingsAction::InputMethod)),
        Page::ControlMouse=>("21",lang.text("Maus & Blick","Mouse & look"),lang.text("Empfindlichkeit und Blickrichtung.","Sensitivity and look direction."),
            Action::Setting(SettingsAction::MouseSensitivity(false))),
        Page::ControlPad=>("22",lang.text("Controller","Controller"),lang.text("Totzone, Blicktempo und Sticks.","Deadzone, look speed and sticks."),
            Action::Setting(SettingsAction::PadDeadzone(false))),
        Page::Bindings=>("23",lang.text("Belegung","Bindings"),lang.text("Aktuelle echte Tastenbelegung.","Current actual bindings."),
            Action::Back),
        Page::Audio => ("11",lang.text("Audio","Audio"),
            lang.text("Welt regelt alle Spieltöne zusammen.","World adjusts all in-game sounds."),Action::AudioMaster{raise:false}),
        Page::SplitReassign=>("15",lang.text("P2-Gerät wählen","Choose P2 device"),lang.text("Ein anderes Gerät ausdrücklich zuweisen.","Explicitly assign a different device."),Action::SplitPartner),
        Page::Host if actual_split.is_some()=>("14",lang.text("Lokaler Koop","Local co-op"),
            lang.text("Zwei Geräte · eine gemeinsame Welt.","Two devices · one shared world."),Action::SplitPrimary),
        Page::Host => (
            "04",
            lang.text("Funkstation","Radio room"),
            lang.text("Eine Einladung für deinen Mitspieler.","An invitation for your teammate."),
            actual_network.as_ref().map_or(actual_size.map_or(Action::StartHost,|r|Action::SelectPlanetSize(r.selected)),|_|Action::ProductScope(s.product_scope)),
        ),
        Page::Pause => (
            "05",
            lang.text("Kleine Pause","Take a break"),
            lang.text("Die Handschuhe liegen auf der Bank.","The gloves are on the bench."),
            Action::Resume,
        ),
        Page::Journal => (
            "06",
            lang.text("Feldnotizen","Field notes"),
            lang.text("Aus Glütchens Expeditionsheft.","From the expedition journal."),
            Action::Back,
        ),
        Page::Shop => (
            "07",
            lang.text("Werkbank","Workbench"),
            lang.text("Ausrüstung für den nächsten Schritt.","Gear for your next step."),
            Action::ShopCategory(0),
        ),
        Page::Industry => ("09",lang.text("Versorgung","Supplies"),lang.text("Forschung und Aufbau.","Research and construction."),Action::IndustryNext),
        Page::Camp => (
            "08",
            lang.text("Im Feld","In the field"),
            lang.text("Der nächste Fund wartet unterm Eis.","Your next discovery waits beneath the ice."),
            Action::Radio,
        ),
    };
    if cinematic{
        text(&mut c,p,&a,"A Little Warmer",74.,0.,442.,20.,true,Color::NONE);
    }else if s.page!=Page::Shop{
        text(
            &mut c,
            p,
            &a,
            &format!("STATION  N° 01     /     {}   {page_no}",lang.text("FELDBUCH","FIELDBOOK")),
            80.,
            78.,
            416.,
            17.,
            true,
            RUST,
        );
        heading_text(
            &mut c,
            p,
            &a,
            title,
            77.,
            109.,
            439.,
            if s.page==Page::Home{47.}else if settings_pages::is_page(s.page){51.}else{59.},
            INK,
        );
        let subtitle = if access.is_some() && !s.notice.is_empty() { s.notice.as_str() } else { sub };
        let subtitle_entity=text(&mut c, p, &a, subtitle, 81., 196., 435., 23., false, SECONDARY);
        if s.page==Page::Audio{c.entity(subtitle_entity).insert(AudioText::Notice);}
        if s.page==Page::Graphics&&access.is_some()||s.page==Page::Settings&&access.is_some()&&!native_settings{c.entity(subtitle_entity).insert(GraphicsStatusText);}
        if s.page==Page::Display{c.entity(subtitle_entity).insert(settings_pages::DisplayStatusText);}
        if s.page!=Page::Home{
            let sticker=image(&mut c,p,&a,"glutchen-sticker",443.,26.,99.,99.);
            c.entity(sticker).insert(Sticker);
        }
    }
    if access.as_ref().is_some_and(|a| a.busy) {
        if cinematic{
            home_text(&mut c,p,&a,lang.text("Vorgang läuft …","Working …"),104.,245.,390.,28.,true,brand::CREAM);
        }else if s.page==Page::Shop{
            let layout=actual_shop_layout.expect("actual Shop page layout");
            let extent=layout.extent();
            let width=(extent.x*0.80).min(520.);
            let e=text(&mut c,p,&a,lang.text("Vorgang läuft …","Working …"),(extent.x-width)*0.5,extent.y*0.46,width,
                if layout==ShopLayout::Compact{24.}else{32.},true,brand::CREAM);
            c.entity(e).insert(TextLayout::justify(Justify::Center));
            // An in-flight real purchase temporarily retires its action
            // buttons. Keep the actual inspected row rather than silently
            // jumping to the first category when the real result arrives.
            if data.catalog.get(s.catalog_index).is_some(){s.restore=Some(Action::ShopSelect(s.catalog_index));}
            else if s.restore.is_none(){s.restore=previous_action;}
        }else{text(&mut c,p,&a,lang.text("Vorgang läuft …","Working …"),83.,335.,420.,25.,true,INK);}
        focus.clear();
        return;
    }
    if settings_pages::is_page(s.page){
        settings_pages::persistence_footer(&mut c,p,&a,lang);
    }
    let initial = if s.page==Page::Home&&actual_split.is_some(){Action::Host}
    else if s.page==Page::Home {
        access.as_ref().map_or(first,|a|if a.can_continue{Action::Continue}else if may_open_creation(a.fresh_solo,actual_size){Action::Solo}
            else if may_open_creation(a.fresh_host,actual_size){Action::Host}else if a.can_join_file{Action::Invite}else{Action::Settings})
    }else{first};
    let restore = s.restore.take().or(previous_action).unwrap_or(initial);
    let mut buttons = vec![];
    let mut field_focus = None;
    match s.page {
        Page::Home if actual_split.is_some()=>{
            let read=actual_split.as_ref().unwrap();
            let enabled=read.can_choose||actual_size.is_some_and(|s|s.can_choose);
            let label=if read.resume_choice.is_some(){lang.text("Lokalen Koop fortsetzen","Continue local co-op")}else{lang.text("Lokalen Koop starten","Start local co-op")};
            let e=home_action(&mut c,p,&a,Action::Host,label,None,24.,0);
            if enabled{buttons.push((Action::Host,e));}else{c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}
            home_text(&mut c,p,&a,lang.text("Tastatur/Maus + Controller oder zwei Controller.","Keyboard/mouse + controller, or two controllers."),104.,118.,402.,21.,false,brand::CREAM);
            home_text(&mut c,p,&a,lang.text("Gemeinsame Nähe · zum erneuten Beitreten zum Startpunkt zurück.","Stay together nearby · return to the start point to rejoin."),104.,190.,402.,19.,false,brand::MUTED);
            buttons.push((Action::Settings,home_action(&mut c,p,&a,Action::Settings,lang.text("Einstellungen","Settings"),None,322.,1)));
            buttons.push((Action::Quit,home_action(&mut c,p,&a,Action::Quit,lang.text("Beenden","Quit"),None,406.,2)));
        }
        Page::Home => {
            if let Some(access) = access.as_ref() {
                for (i,(key,label,enabled,reason)) in [
                    (Action::Continue, lang.text("Fortsetzen","Continue"), access.can_continue,None),
                    (Action::Solo, lang.text("Neue Welt","New world"), may_open_creation(access.fresh_solo,actual_size),
                        if access.fresh_solo==ForestFreshRole::Unsupported{Some(lang.text("Nur Host und Gast","Host and guest only"))}
                        else if access.fresh_solo==ForestFreshRole::Occupied&&may_open_creation(access.fresh_solo,actual_size){Some(lang.text("Andere Größe wählen","Choose another size"))}else{access.fresh_solo.reason(lang)}),
                    (Action::Host, lang.text("Runde hosten","Host a world"), may_open_creation(access.fresh_host,actual_size),
                        if access.fresh_host==ForestFreshRole::Unsupported{Some(lang.text("Nur lokales Solo","Local solo only"))}
                        else if access.fresh_host==ForestFreshRole::Occupied&&may_open_creation(access.fresh_host,actual_size){Some(lang.text("Andere Größe wählen","Choose another size"))}else{access.fresh_host.reason(lang)}),
                    (Action::Invite, lang.text("Beitreten","Join"), access.can_join_file,None),
                    (Action::Settings, lang.text("Einstellungen","Settings"), true,None),
                    (Action::Quit, lang.text("Beenden","Quit"),true,None),
                ].into_iter().enumerate() {
                    let e=home_action(&mut c,p,&a,key,label,reason,HOME_ROW_Y[i],i as i32);
                    if !enabled || access.busy {
                        c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();
                    } else { buttons.push((key,e)); }
                }
            } else {
            for (i, (k, l, ico)) in [
                (Action::Solo, lang.text("Solo spielen","Play solo"), "icon-solo"),
                (Action::Host, lang.text("Runde hosten","Host a world"), "icon-duo"),
                (Action::Invite, lang.text("Einladung einlösen","Use invitation"), "icon-duo"),
                (Action::Settings, lang.text("Einstellungen","Settings"), "icon-settings"),
            ]
            .into_iter()
            .enumerate()
            {
                buttons.push((
                    k,
                    action(
                        &mut c,
                        p,
                        &a,
                        k,
                        l,
                        ico,
                        249. + (i as f32) * 83.,
                        i == 0,
                        i as i32,
                    ),
                ));
            }
            }
        }
        Page::NewWorld=>{
            if let Some(read)=actual_size{
                planet_size_rows(&mut c,p,&a,read,lang,239.,65.,60.,&mut buttons);
                text(&mut c,p,&a,lang.text("Klein für kurze Expeditionen. Groß für lange Abenteuer.",
                    "Small for short expeditions. Large for long adventures."),82.,441.,430.,18.,false,SECONDARY);
                let note=access.as_ref().and_then(|a|a.fresh_solo.reason(lang));
                text(&mut c,p,&a,note.unwrap_or(lang.text("Werkzeugleistung und Preise ändern sich nicht.",
                    "Tool power and prices stay the same.")),82.,482.,430.,17.,note.is_some(),if note.is_some(){RUST}else{SECONDARY});
            }else{
                text(&mut c,p,&a,lang.text("Weltgrößen nicht verfügbar.","Planet sizes unavailable."),82.,264.,430.,24.,true,RUST);
            }
            let enabled=access.as_ref().is_some_and(|a|a.fresh_solo.ready())&&actual_size.is_some_and(ForestSizeRead::valid);
            let e=action_sized(&mut c,p,&a,Action::StartSolo,lang.text("Welt erstellen","Create world"),"icon-solo",522.,enabled,3,56.);
            if enabled{buttons.push((Action::StartSolo,e));}else{c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}
            buttons.push((Action::Back,action_sized(&mut c,p,&a,Action::Back,lang.text("Zurück","Back"),"icon-back",582.,false,4,52.)));
        }
        Page::Continue=>{
            let enabled=access.as_ref().is_some_and(|a|a.continue_choice.is_some());
            for (i,(key,label,icon)) in [
                (Action::ContinueSolo,lang.text("Solo-Spielstand","Solo save"),"icon-solo"),
                (Action::ContinueHost,lang.text("Host-Spielstand","Host save"),"icon-duo"),
            ].into_iter().enumerate(){
                let e=action(&mut c,p,&a,key,label,icon,277.+i as f32*84.,i==0&&enabled,i as i32);
                if enabled{buttons.push((key,e));}else{c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}
            }
            text(&mut c,p,&a,lang.text("Die beiden Spielstände bleiben getrennt.","The two save slots remain separate."),83.,480.,430.,21.,false,SECONDARY);
            buttons.push((Action::Back,action(&mut c,p,&a,Action::Back,lang.text("Zurück","Back"),"icon-back",560.,false,2)));
        }
        Page::ProductInvitation=>{
            if let Some(path)=actual_network.as_ref().and_then(|n|n.invitation_path.as_deref()){
                text(&mut c,p,&a,lang.text("Erstellte private Einladungsdatei:","Created private invitation file:"),83.,244.,430.,21.,true,INK);
                text(&mut c,p,&a,path,83.,286.,430.,19.,false,SECONDARY);
                text(&mut c,p,&a,lang.text("Der Inhalt ist privat. Nicht öffentlich posten.","Its contents are private. Do not post publicly."),83.,486.,430.,20.,false,RUST);
            }else{text(&mut c,p,&a,lang.text("Keine aktuelle Einladung.","No current invitation."),83.,285.,430.,22.,false,SECONDARY);}
            buttons.push((Action::Back,action_sized(&mut c,p,&a,Action::Back,lang.text("Zurück","Back"),"icon-back",580.,false,1,53.)));
        }
        Page::Invite if actual_network.is_some()=>{
            let n=actual_network.as_ref().unwrap();
            product_scope_rows(&mut c,p,&a,s.product_scope,lang,n.can_choose,&mut buttons);
            let field=edit(&mut c,p,&a,lang.text("Private Einladungsdatei","Private invitation file"),&s.address,350.,false);
            if n.can_choose&&access.as_ref().is_some_and(|a|a.can_join_file){c.entity(field).insert(TabIndex(2));}
            else{c.entity(field).remove::<TabIndex>();}
            text(&mut c,p,&a,lang.text("Nur private Datei; kein Zugangscode im Bild.","Private file only; no access code on screen."),83.,452.,430.,18.,false,SECONDARY);
            let valid=n.can_choose&&access.as_ref().is_some_and(|a|a.can_join_file)&&!s.address.trim().is_empty();
            let join=action_sized(&mut c,p,&a,Action::Join,lang.text("Beitreten","Join"),"icon-duo",520.,valid,3,54.);
            if valid{buttons.push((Action::Join,join));}else{c.entity(join).insert(InteractionDisabled).remove::<TabIndex>();}
            buttons.push((Action::Back,action_sized(&mut c,p,&a,Action::Back,lang.text("Zurück","Back"),"icon-back",580.,false,4,52.)));
        }
        Page::Invite => {
            if let Some(access) = access.as_ref() {
                field_focus=Some(edit(&mut c,p,&a,lang.text("Private Einladungsdatei","Private invitation file"),&s.address,245.,false));
                let hint=text(&mut c,p,&a,lang.text("Dateipfad, kein Zugangscode im Bild.","File path, no access code on screen."),82.,355.,435.,19.,false,SECONDARY);
                c.entity(hint).insert(Hint);
                let join=action(&mut c,p,&a,Action::Join,lang.text("Beitreten","Join"),"icon-duo",440.,true,1);
                if !access.can_join_file || access.busy || s.address.trim().is_empty() {
                    c.entity(join).insert(InteractionDisabled).remove::<TabIndex>();
                } else { buttons.push((Action::Join,join)); }
                buttons.push((Action::Back,action(&mut c,p,&a,Action::Back,lang.text("Zurück","Back"),"icon-back",530.,false,2)));
            } else {
            let _ = edit(
                &mut c,
                p,
                &a,
                lang.text("Adresse der Station","Station address"),
                &s.address,
                242.,
                false,
            );
            field_focus = Some(edit(&mut c, p, &a, lang.text("Einladungscode","Invitation code"), &s.code, 345., true));
            let h = text(
                &mut c,
                p,
                &a,
                lang.text("8 Zeichen von deinem Mitspieler","8 characters from your teammate"),
                82.,
                441.,
                475.,
                18.,
                false,
                SECONDARY,
            );
            c.entity(h).insert(Hint);
            buttons.push((
                Action::Join,
                action(
                    &mut c,
                    p,
                    &a,
                    Action::Join,
                    lang.text("Beitreten","Join"),
                    "icon-duo",
                    480.,
                    true,
                    2,
                ),
            ));
            buttons.push((
                Action::Back,
                action(
                    &mut c,
                    p,
                    &a,
                    Action::Back,
                    lang.text("Zurück","Back"),
                    "icon-back",
                    555.,
                    false,
                    3,
                ),
            ));
            }
        }
        Page::Settings if native_settings=>{settings_pages::draw(&mut c,p,&a,&s,lang,display.as_deref(),controls.as_deref(),settings.as_deref(),details.as_deref().copied(),actual_audio.is_some(),actual_language.is_some(),&mut buttons);}
        Page::Display|Page::Graphics|Page::GraphicsDetails|Page::Accessibility|Page::Controls|Page::ControlMouse|Page::ControlPad|Page::Bindings=>{
            settings_pages::draw(&mut c,p,&a,&s,lang,display.as_deref(),controls.as_deref(),settings.as_deref(),details.as_deref().copied(),actual_audio.is_some(),actual_language.is_some(),&mut buttons);
        }
        Page::Settings => {
            text(
                &mut c,
                p,
                &a,
                lang.text("DARSTELLUNG","DISPLAY"),
                83.,
                251.,
                420.,
                18.,
                true,
                RUST,
            );
            if let (Some(_),Some(settings))=(access.as_ref(),settings.as_ref()) {
                let graphics=format!("{}: {}",lang.text("Grafik","Graphics"),settings.graphics.label(lang));
                let volume=format!("{}: {} %",lang.text("Lautstärke","Volume"),settings.master_volume_percent.min(100));
                let mut rows=vec![
                    (Action::Quiet,lang.text("Ruhige Bewegung: Aus","Reduced motion: Off"),"icon-settings"),
                    (Action::Graphics,graphics.as_str(),"icon-solo"),
                    if actual_audio.is_some(){(Action::Audio,lang.text("Audio & Lautstärke","Audio & volume"),"icon-duo")}
                    else{(Action::MasterVolume,volume.as_str(),"icon-duo")},
                ];
                if let Some(enabled)=settings.visor_frost{
                    let label=if enabled{lang.text("Visierfrost: Ein","Visor frost: On")}else{lang.text("Visierfrost: Aus","Visor frost: Off")};
                    rows.push((Action::VisorFrost,label,"icon-settings"));
                }
                if actual_language.is_some(){rows.push((Action::Language,lang.text("Sprache: Deutsch","Language: English"),"icon-settings"));}
                rows.push((Action::Back,lang.text("Zurück","Back"),"icon-back"));
                // The optional native visor and language make six actual
                // rows at most. Keep Back within the original page bounds.
                let (step,height)=if rows.len()>=6{(53.,48.)}else if rows.len()==5{(65.,58.)}else{(84.,70.)};
                for (i,(key,label,icon)) in rows.into_iter().enumerate() {
                    let e=action_sized(&mut c,p,&a,key,label,icon,281.+i as f32*step,false,i as i32,height);
                    buttons.push((key,e));
                }
            } else {
            for (i, (k, l, ico)) in [
                (Action::Quiet, lang.text("Ruhige Bewegung: Aus","Reduced motion: Off"), "icon-settings"),
                (Action::Dusk, lang.text("Himmel: Eistag","Sky: Frosty day"), "icon-solo"),
                (Action::Back, lang.text("Zurück","Back"), "icon-back"),
            ]
            .into_iter()
            .enumerate()
            {
                if k == Action::Dusk && access.is_some() {
                    if actual_audio.is_some(){buttons.push((Action::Audio,action(&mut c,p,&a,Action::Audio,
                        lang.text("Audio & Lautstärke","Audio & volume"),"icon-duo",288.+i as f32*89.,false,i as i32)));}
                    continue;
                }
                buttons.push((
                    k,
                    action(
                        &mut c,
                        p,
                        &a,
                        k,
                        l,
                        ico,
                        288. + (i as f32) * 89.,
                        false,
                        i as i32,
                    ),
                ));
            }
            }
        }
        Page::Audio => {
            if let Some(read)=actual_audio.filter(|_|access.is_some()) {
                let rows=std::iter::once((None,lang.text("Gesamt","Master"),read.master_volume_percent))
                    .chain(ForestAudioGroup::ALL.into_iter().map(|g|(Some(g),g.label(lang),read.percent(g))));
                for (i,(group,label,percent)) in rows.enumerate() {
                    let y=249.+i as f32*51.;
                    text(&mut c,p,&a,label,83.,y+6.,202.,24.,true,INK);
                    let value=format!("{percent} %");
                    let e=text(&mut c,p,&a,&value,286.,y+7.,83.,23.,true,SECONDARY);
                    c.entity(e).insert(AudioText::Value(group));
                    for (n,raise) in [false,true].into_iter().enumerate(){
                        let key=match group {None=>Action::AudioMaster{raise},Some(group)=>Action::AudioGroup{group,raise}};
                        let enabled=audio_step(percent,raise)!=percent;
                        let name=format!("{}: {}",label,if raise{lang.text("Lauter","Increase")}else{lang.text("Leiser","Decrease")});
                        let e=audio_adjust(&mut c,p,&a,key,&name,374.+n as f32*72.,y,raise,(i*2+n) as i32,enabled);
                        if enabled{buttons.push((key,e));}
                    }
                }
            }else{
                text(&mut c,p,&a,lang.text("Audio-Einstellungen nicht verfügbar.","Audio settings unavailable."),
                    83.,292.,420.,24.,true,SECONDARY);
            }
            buttons.push((Action::Back,action_sized(&mut c,p,&a,Action::Back,lang.text("Zurück","Back"),"icon-back",573.,false,12,52.)));
        }
        Page::SplitReassign=>{
            if let Some(read)=actual_split.as_ref(){
                let selected=s.split_partner.and_then(|id|read.pads.iter().find(|p|p.id==id)).map_or_else(||lang.text("Controller wählen","Choose controller").to_owned(),|p|short_device(&p.label));
                let choice=action(&mut c,p,&a,Action::SplitPartner,&format!("P2  ·  {selected}"),"icon-duo",272.,false,0);
                if read.can_reassign_partner{buttons.push((Action::SplitPartner,choice));}else{c.entity(choice).insert(InteractionDisabled).remove::<TabIndex>();}
                text(&mut c,p,&a,lang.text("Zur Rückkehr beide zum Startpunkt. P2 drückt Select, nachdem das Menü geschlossen wurde.","Return to the start point. P2 presses Select after closing the menu."),83.,364.,430.,20.,false,SECONDARY);
                let valid=read.can_reassign_partner&&s.split_partner.is_some_and(|id|read.active_primary.is_some_and(|p|p!=ForestSplitPrimary::Gamepad(id))&&read.pads.iter().any(|p|p.id==id));
                let confirm=action(&mut c,p,&a,Action::ConfirmSplitReassign,lang.text("Gerät zuweisen","Assign device"),"icon-duo",475.,valid,1);
                if valid{buttons.push((Action::ConfirmSplitReassign,confirm));}else{c.entity(confirm).insert(InteractionDisabled).remove::<TabIndex>();}
            }
            buttons.push((Action::Back,action_sized(&mut c,p,&a,Action::Back,lang.text("Zurück","Back"),"icon-back",565.,false,2,51.)));
        }
        Page::Host if actual_split.is_some()=>{
            let read=actual_split.as_ref().unwrap();
            if let Some(size)=actual_size{planet_size_rows(&mut c,p,&a,size,lang,226.,54.,49.,&mut buttons);}
            else{text(&mut c,p,&a,lang.text("Wähle die beiden Geräte eindeutig zu.","Assign a distinct device to each player."),83.,270.,430.,22.,false,SECONDARY);}
            let primary=match s.split_primary{ForestSplitPrimary::KeyboardMouse=>lang.text("Tastatur/Maus","Keyboard/mouse").to_owned(),
                ForestSplitPrimary::Gamepad(id)=>read.pads.iter().find(|p|p.id==id).map_or_else(||lang.text("Nicht verbunden","Disconnected").to_owned(),|p|short_device(&p.label))};
            let partner=s.split_partner.and_then(|id|read.pads.iter().find(|p|p.id==id)).map_or_else(||lang.text("Controller wählen","Choose controller").to_owned(),|p|short_device(&p.label));
            for (i,(key,caption)) in [(Action::SplitPrimary,format!("P1  ·  {primary}")),(Action::SplitPartner,format!("P2  ·  {partner}"))].into_iter().enumerate(){
                let e=action_sized(&mut c,p,&a,key,&caption,"icon-duo",389.+i as f32*54.,false,3+i as i32,50.);
                if read.can_choose{buttons.push((key,e));}else{c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}
            }
            let valid=split_choices_valid(read,s.split_primary,s.split_partner)&&actual_size.is_none_or(ForestSizeRead::valid);
            let label=if read.resume_choice.is_some(){lang.text("Zusammen fortsetzen","Continue together")}else{lang.text("Zusammen starten","Start together")};
            let start=action_sized(&mut c,p,&a,Action::StartSplit,label,"icon-duo",504.,valid,5,55.);
            if valid{buttons.push((Action::StartSplit,start));}else{c.entity(start).insert(InteractionDisabled).remove::<TabIndex>();}
            buttons.push((Action::Back,action_sized(&mut c,p,&a,Action::Back,lang.text("Zurück","Back"),"icon-back",565.,false,6,51.)));
        }
        Page::Host if actual_network.is_some()=>{
            let n=actual_network.as_ref().unwrap();
            product_scope_rows(&mut c,p,&a,s.product_scope,lang,n.can_choose,&mut buttons);
            let allowed=access.as_ref().is_some_and(|a|product_host_ready(a,n));
            if s.product_scope==ForestProductNetworkScope::TrustedLan{
                let field=edit(&mut c,p,&a,lang.text("Private IPv4-Adresse (kein Hostname)","Private IPv4 address (no hostname)"),&s.product_ipv4,336.,false);
                c.entity(field).remove::<Address>().insert((ProductIpv4,TabIndex(2)));
                if !allowed{c.entity(field).remove::<TabIndex>();}
            }else{text(&mut c,p,&a,lang.text("127.0.0.1 · nur dieser Computer","127.0.0.1 · this computer only"),83.,350.,430.,21.,false,SECONDARY);}
            let port=edit(&mut c,p,&a,lang.text("Port (0 oder leer = automatisch)","Port (0 or blank = automatic)"),&s.port,428.,false);
            c.entity(port).remove::<Address>().insert((Port,TabIndex(3)));
            if !allowed{c.entity(port).remove::<TabIndex>();}
            let valid=allowed&&port_number(&s.port).is_some()&&product_bind_draft(s.product_scope,&s.product_ipv4).is_some();
            let caption=if n.resume_choice.is_some(){lang.text("Host fortsetzen","Continue as host")}else{lang.text("Runde öffnen","Open world")};
            let start=action_sized(&mut c,p,&a,Action::StartHost,caption,"icon-duo",526.,valid,4,54.);
            if valid{buttons.push((Action::StartHost,start));}else{c.entity(start).insert(InteractionDisabled).remove::<TabIndex>();}
            buttons.push((Action::Back,action_sized(&mut c,p,&a,Action::Back,lang.text("Zurück","Back"),"icon-back",585.,false,5,50.)));
        }
        Page::Host if actual_size.is_some()=>{
            let read=actual_size.expect("selected native size read");
            planet_size_rows(&mut c,p,&a,read,lang,230.,60.,56.,&mut buttons);
            let port=edit(&mut c,p,&a,
                lang.text("Lokaler Port · leer für automatische Wahl","Local port · blank for automatic selection"),&s.port,410.,false);
            c.entity(port).remove::<Address>().insert((Port,TabIndex(3)));
            let host_allowed=access.as_ref().is_some_and(|a|a.fresh_host.ready())&&read.valid();
            if !host_allowed{c.entity(port).remove::<TabIndex>();}
            else if !read.can_choose{field_focus=Some(port);}
            let hint=text(&mut c,p,&a,lang.text("0 wählt einen freien Port.","0 selects an available port."),82.,502.,432.,17.,false,SECONDARY);
            c.entity(hint).insert(Hint);
            let start=action_sized(&mut c,p,&a,Action::StartHost,lang.text("Runde öffnen","Open world"),"icon-duo",528.,host_allowed,4,53.);
            if host_allowed{buttons.push((Action::StartHost,start));}
            else{c.entity(start).insert(InteractionDisabled).remove::<TabIndex>();}
            buttons.push((Action::Back,action_sized(&mut c,p,&a,Action::Back,lang.text("Zurück","Back"),"icon-back",585.,false,5,50.)));
        }
        Page::Host => {
            image(&mut c, p, &a, "postcard-radio", 76., 235., 438., 123.);
            let e = edit(
                &mut c,
                p,
                &a,
                lang.text("Lokaler Port · leer für automatische Wahl","Local port · blank for automatic selection"),
                &s.port,
                365.,
                false,
            );
            c.entity(e).remove::<Address>().insert(Port);
            let host_allowed=access.as_ref().is_none_or(|a|a.fresh_host.ready());
            if host_allowed{field_focus=Some(e);}else{c.entity(e).remove::<TabIndex>();}
            let e = text(
                &mut c,
                p,
                &a,
                lang.text("0 wählt einen freien Port.","0 selects an available port."),
                82.,
                461.,
                432.,
                18.,
                false,
                SECONDARY,
            );
            c.entity(e).insert(Hint);
            let start=action(&mut c,p,&a,Action::StartHost,lang.text("Runde öffnen","Open world"),"icon-duo",493.,host_allowed,1);
            if host_allowed{buttons.push((Action::StartHost,start));}
            else{c.entity(start).insert(InteractionDisabled).remove::<TabIndex>();}
            buttons.push((
                Action::Back,
                action(
                    &mut c,
                    p,
                    &a,
                    Action::Back,
                    lang.text("Zurück","Back"),
                    "icon-back",
                    565.,
                    false,
                    2,
                ),
            ));
        }
        Page::Camp => {
            image(&mut c, p, &a, "postcard-camp", 76., 244., 438., 123.);
            let notice = if s.notice.is_empty() {
                lang.text("Lichtung an der Basis","Clearing near the base")
            } else {
                &s.notice
            };
            text(
                &mut c, p, &a, notice, 83., 383., 419., 21., false, SECONDARY,
            );
            buttons.push((
                Action::Radio,
                action(
                    &mut c,
                    p,
                    &a,
                    Action::Radio,
                    lang.text("Pause öffnen","Open pause menu"),
                    "icon-settings",
                    451.,
                    true,
                    0,
                ),
            ));
            buttons.push((
                Action::Back,
                action(
                    &mut c,
                    p,
                    &a,
                    Action::Back,
                    lang.text("Zur Startseite","Main menu"),
                    "icon-back",
                    540.,
                    false,
                    1,
                ),
            ));
        }
        Page::Pause => {
            if let Some(access) = access.as_ref() {
                let mut rows=vec![
                    (Action::Resume,lang.text("Weitermachen","Resume"),"icon-back",true),
                    (Action::Shelf,lang.text("Werkbank","Workbench"),"icon-settings",true),
                    (Action::Notes,lang.text("Feldnotizen","Field notes"),"icon-solo",true),
                    (Action::Settings,lang.text("Einstellungen","Settings"),"icon-settings",true),
                    (Action::Save,lang.text("Speichern","Save"),"icon-solo",access.can_save),
                    (if let Some(token)=s.discard_confirmation{
                        Action::DiscardUnsaved(token)
                    }else{Action::Leave},
                    if s.discard_confirmation.is_some(){lang.text("Ungesichert verlassen","Discard unsaved progress")}
                    else{lang.text("Runde verlassen","Leave world")},"icon-back",access.can_leave),
                ];
                if actual_network.as_ref().is_some_and(|r|r.invitation_path.is_some()){
                    rows.insert(3,(Action::ProductInvitation,lang.text("Private Einladung","Private invitation"),"icon-duo",true));
                }
                if actual_split.as_ref().is_some_and(|r|r.can_reassign_partner){
                    rows.insert(3,(Action::SplitReassign,lang.text("P2-Gerät neu zuweisen","Reassign P2 device"),"icon-duo",true));
                }
                let compact=rows.len()>6;
                for (i,(key,label,icon,enabled)) in rows.into_iter().enumerate() {
                    let e=action_sized(&mut c,p,&a,key,label,icon,244.+i as f32*(if compact{55.}else{66.}),i==0,i as i32,if compact{51.}else{61.});
                    if !enabled || access.busy {
                        c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();
                    } else { buttons.push((key,e)); }
                }
            } else {
            for (i, (key, label, icon)) in [
                (Action::Resume, lang.text("Weitermachen","Resume"), "icon-back"),
                (Action::Shelf, lang.text("Werkbank ansehen","Open workbench"), "icon-settings"),
                (Action::Notes, lang.text("Feldnotizen lesen","Read field notes"), "icon-solo"),
                (Action::Settings, lang.text("Einstellungen","Settings"), "icon-settings"),
            ]
            .into_iter()
            .enumerate()
            {
                buttons.push((
                    key,
                    action(
                        &mut c,
                        p,
                        &a,
                        key,
                        label,
                        icon,
                        248. + i as f32 * 84.,
                        i == 0,
                        i as i32,
                    ),
                ));
            }
            }
        }
        Page::Journal => {
            if access.is_some() {
                if let Some(data)=journal.as_ref().filter(|j|!j.rows.is_empty()) {
                    for (i,(label,value)) in data.rows.iter().take(8).enumerate() {
                        let y=231.+i as f32*36.;
                        text(&mut c,p,&a,label,83.,y,172.,16.,true,RUST);
                        let e=text(&mut c,p,&a,value,257.,y,254.,19.,false,INK);
                        c.entity(e).insert(JournalValue(i));
                    }
                }else{ text(&mut c,p,&a,lang.text("Noch keine bestätigten Spielstandsdaten.","No confirmed world data yet."),83.,285.,421.,25.,false,INK); }
                buttons.push((Action::Industry,action_sized(&mut c,p,&a,Action::Industry,lang.text("Versorgung & Forschung","Supply & research"),"icon-settings",533.,true,0,50.)));
                buttons.push((Action::Back,action_sized(&mut c,p,&a,Action::Back,lang.text("Heft zuklappen","Close journal"),"icon-back",587.,false,1,48.)));
            }else{
            image(&mut c, p, &a, "postcard-thaw", 76., 247., 438., 123.);
            text(
                &mut c,
                p,
                &a,
                lang.text("01   /   DIE ERSTE LICHTUNG","01   /   THE FIRST CLEARING"),
                83.,
                391.,
                416.,
                17.,
                true,
                RUST,
            );
            text(
                &mut c,
                p,
                &a,
                lang.text("Wo gestern Eis lag, steht heute ein Grashalm. Glütchen hat ihn ins Heft gezeichnet.","Where ice lay yesterday, a blade of grass stands today. It is sketched in the journal."),
                83.,
                430.,
                407.,
                25.,
                false,
                INK,
            );
            buttons.push((
                Action::Back,
                action(
                    &mut c,
                    p,
                    &a,
                    Action::Back,
                    lang.text("Heft zuklappen","Close journal"),
                    "icon-back",
                    558.,
                    true,
                    0,
                ),
            ));
            }
        }
        Page::Industry => shop_pages::render_industry(&mut c,p,&a,&server,&mut s,industry.as_deref(),lang,&mut buttons),
        Page::Shop => shop_pages::render_shop(&mut c,p,&a,&server,&mut s,&data,lang,&mut buttons,access.is_some(),
            actual_shop_layout.expect("actual Shop page layout")),
    }
    if cinematic{
        if !s.notice.is_empty(){home_text(&mut c,p,&a,&s.notice,104.,567.,405.,18.,false,brand::CREAM);}
        home_text(&mut c,p,&a,lang.text("TAB  WÄHLEN   ·   ENTER  ÖFFNEN","TAB  SELECT   ·   ENTER  OPEN"),104.,652.,405.,16.,false,brand::MUTED);
    }else if s.page!=Page::Shop{
        text(
            &mut c,
            p,
            &a,
            if s.page==Page::Industry {
                ""
            } else if s.page == Page::Home {
                lang.text("TAB   AUSWÄHLEN     ·     ENTER   ÖFFNEN","TAB   SELECT     ·     ENTER   OPEN")
            } else {
                lang.text("ESC   ZURÜCK      ·      TAB   WEITER","ESC   BACK      ·      TAB   NEXT")
            },
            83.,
            642.,
            432.,
            16.,
            true,
            SECONDARY,
        );
    }
    if let Some(e) = field_focus.or_else(|| {
        buttons.iter().find(|(k, _)| *k == restore)
            .or_else(||other_audio_adjustment(restore).and_then(|other|buttons.iter().find(|(k,_)|*k==other)))
            .or_else(||if s.page==Page::Shop&&data.catalog.get(s.catalog_index).is_some(){
                // Offer changes can invalidate Order; the existing actual
                // inspected row remains the logical alternative in both modes.
                buttons.iter().find(|(key,_)|*key==Action::ShopSelect(s.catalog_index))
            }else{None})
            .or_else(|| buttons.first()).map(|p| p.1)
    }) {
        focus.set(e, FocusCause::Navigated);
    } else {
        focus.clear();
    }
}
/// Actual gain changes update the six existing captions and endpoint buttons
/// in place. Do not recreate Focus/Cue entities on every accepted click.
/// Update only the existing subtitle. Never rebuild Settings, its buttons or
/// focus for a changing camera read, and never replace an actual error notice.
fn update_graphics_status(state:Res<FieldState>,settings:Option<Res<ForestBookSettings>>,
    status:Option<Res<ForestBookGraphicsStatus>>,language:Option<Res<ForestBookLanguage>>,
    mut labels:Query<(&mut Text,&mut TextFont),With<GraphicsStatusText>>) {
    if state.hidden||!matches!(state.page,Page::Settings|Page::Graphics){return;}
    let lang=language.as_ref().map_or(Language::De,|v|v.0);
    let current=status.as_deref().copied().filter(|r|settings.as_ref().is_some_and(|s|s.graphics==r.graphics));
    let (value,size)=if !state.notice.is_empty(){(state.notice.clone(),23.)}
        else if let Some(read)=current{(read.subtitle(lang),17.)}
        else if settings.is_some(){(lang.text("Kamera noch nicht bereit.","Camera not ready yet.").to_owned(),23.)}
        else{(lang.text("Mach es dir gem\u{00fc}tlich.","Make yourself comfortable.").to_owned(),23.)};
    for (mut text,mut font) in &mut labels{
        if text.0!=value{text.0.clone_from(&value);}
        let size=bevy::text::FontSize::Px(size);
        if font.font_size!=size{font.font_size=size;}
    }
}
fn update_audio_values(mut c:Commands,state:Res<FieldState>,audio:Option<Res<ForestBookAudio>>,
    language:Option<Res<ForestBookLanguage>>,mut focus:ResMut<InputFocus>,
    mut labels:Query<(&AudioText,&mut Text)>,buttons:Query<(Entity,&Action,&AudioAdjustment,Has<InteractionDisabled>)>) {
    if state.hidden||state.page!=Page::Audio{return;}
    if !state.is_changed()&&!audio.as_ref().is_some_and(|r|r.is_changed())&&!language.as_ref().is_some_and(|r|r.is_changed()){return;}
    let lang=language.as_ref().map_or(Language::De,|v|v.0);
    let read=audio.as_ref().map(|v|**v).filter(|v|v.valid());
    for (field,mut label) in &mut labels{
        let current=match *field{
            AudioText::Notice=>if state.notice.is_empty(){lang.text("Welt regelt alle Spieltöne zusammen.","World adjusts all in-game sounds.").to_owned()}else{state.notice.clone()},
            AudioText::Value(group)=>{let Some(read)=read else{continue;};format!("{} %",group.map_or(read.master_volume_percent,|g|read.percent(g)))},
        };
        if label.0!=current{label.0=current;}
    }
    let Some(read)=read else{return;};
    let enabled=|key:Action|->bool{match key{
        Action::AudioMaster{raise}=>audio_step(read.master_volume_percent,raise)!=read.master_volume_percent,
        Action::AudioGroup{group,raise}=>audio_step(read.percent(group),raise)!=read.percent(group),_=>false,
    }};
    for (entity,key,order,disabled) in &buttons{
        let ready=enabled(*key);
        if disabled==ready {
            if ready{c.entity(entity).remove::<InteractionDisabled>().insert(TabIndex(order.0));}
            else{c.entity(entity).insert(InteractionDisabled).remove::<TabIndex>();}
        }
        if !ready&&focus.get()==Some(entity){
            if let Some(other)=other_audio_adjustment(*key){
                if let Some((e,_,_,_))=buttons.iter().find(|(_,k,_,_)|**k==other&&enabled(**k)){
                    focus.set(e,FocusCause::Navigated);
                }
            }
        }
    }
}
/// Live Host receipts may update statistics while the book is open. Do not
/// rebuild the paper, back button or focus ring on each authoritative frame.
fn update_journal_values(journal:Option<Res<ForestBookJournal>>,mut values:Query<(&JournalValue,&mut Text)>) {
    let Some(journal)=journal else{return;};
    if !journal.is_changed(){return;}
    for (row,mut text) in &mut values {
        if let Some((_,value))=journal.rows.get(row.0) {if text.0!=*value {text.0.clone_from(value);}}
    }
}
/// Content-only updates preserve the actual button entities/focus until the
/// owner changes the option ID/title/world or eligibility itself.
fn update_industry_values(data:Option<Res<ForestBookIndustry>>,state:Res<FieldState>,mut values:Query<(&IndustryValue,&mut Text)>) {
    let Some(data)=data else{return;};if !data.is_changed(){return;}
    for (field,mut text) in &mut values {
        let current=match field {IndustryValue::Summary=>Some(&data.summary),
            IndustryValue::Detail=>data.options.get(state.industry_index).map(|o|&o.detail),
            IndustryValue::Availability=>data.options.get(state.industry_index).map(|o|&o.availability)};
        if let Some(value)=current {if text.0!=*value {text.0.clone_from(value);}}
    }
}
#[allow(clippy::type_complexity)]
fn validate(
    mut c: Commands,
    fields: Query<(&EditableText, Has<Code>), Or<(With<Address>, With<Code>)>>,
    mut s: ResMut<FieldState>,
    btn: Query<(Entity, &Action, Has<InteractionDisabled>)>,
    port: Query<&EditableText, With<Port>>,
    ipv4:Query<&EditableText,With<ProductIpv4>>,
    data: Res<BookData>,
    access: Option<Res<ForestBookAccess>>,
    sizes:Option<Res<ForestSizeRead>>,
    (network,split):(Option<Res<ForestProductNetworkRead>>,Option<Res<ForestLocalSplitRead>>),
    language:Option<Res<ForestBookLanguage>>,
    mut hints: Query<(&mut Text, &mut TextColor), With<Hint>>,
    mut err: Query<&mut Visibility, With<ErrRing>>,
) {
    let lang=language.as_ref().map_or(Language::De,|v|v.0);
    if s.hidden || !matches!(s.page, Page::Invite | Page::Host) || split.is_some() {
        return;
    }
    if let Some(a) = access.as_ref() {
        if s.page == Page::Invite {
            for (field, code) in &fields {
                if !code {
                    let value=field.value().to_string();
                    if s.address != value { s.address=value; }
                }
            }
            let valid = a.can_join_file && !a.busy && !s.address.trim().is_empty()&&network.as_ref().is_none_or(|n|n.can_choose);
            let join_tab=if network.is_some(){3}else{1};
            for (e,_,off) in btn.iter().filter(|(_,key,_)| **key == Action::Join) {
                if off == valid {
                    if valid { c.entity(e).remove::<InteractionDisabled>().insert(TabIndex(join_tab)); }
                    else { c.entity(e).insert(InteractionDisabled).remove::<TabIndex>(); }
                }
            }
            return;
        }
    }
    if s.page == Page::Host {
        if let Ok(p) = port.single() {
            let v = p.value().to_string();
            if s.port != v {
                s.port = v;
            }
        }
        if let Some(n)=network.as_ref(){
            if let Ok(field)=ipv4.single(){let v=field.value().to_string();if s.product_ipv4!=v{s.product_ipv4=v;}}
            let valid=access.as_ref().is_some_and(|a|product_host_ready(a,n))&&port_number(&s.port).is_some()
                &&product_bind_draft(s.product_scope,&s.product_ipv4).is_some();
            for (e,_,off) in btn.iter().filter(|(_,key,_)|**key==Action::StartHost){
                if valid==off{if valid{c.entity(e).remove::<InteractionDisabled>().insert(TabIndex(4));}
                    else{c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}}
            }
            return;
        }
        let size_read=sizes.as_deref().copied().filter(|_|access.is_some());
        let host_allowed=access.as_ref().is_none_or(|a|a.fresh_host.ready())&&size_read.is_none_or(ForestSizeRead::valid);
        let start_tab=if size_read.is_some(){4}else{1};
        let valid = host_allowed && port_number(&s.port).is_some() && !access.as_ref().is_some_and(|a| a.busy);
        for (mut h, mut color) in &mut hints {
            let msg = if !host_allowed {
                access.as_ref().and_then(|a|a.fresh_host.reason(lang)).unwrap_or(lang.text("Host nicht verfuegbar","Hosting unavailable"))
            } else if valid {
                lang.text("0 wählt einen freien Port.","0 selects an available port.")
            } else {
                lang.text("Port ungültig · Erlaubt sind 0 bis 65535.","Invalid port · Use 0 to 65535.")
            };
            if h.0 != msg {
                h.0 = msg.into();
            }
            color.set_if_neq(TextColor(if valid { SECONDARY } else { RUST }));
        }
        for (e, _, off) in btn.iter().filter(|(_, key, _)| **key == Action::StartHost) {
            if valid == off {
                if valid {
                    c.entity(e)
                        .remove::<InteractionDisabled>()
                        .insert(TabIndex(start_tab));
                } else {
                    c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();
                }
            }
        }
        return;
    }
    for (text, code) in &fields {
        let value = text.value().to_string();
        let current = if code { &s.code } else { &s.address };
        if value != *current {
            if code {
                s.code = value
            } else {
                s.address = value
            }
        }
    }
    let invalid = !s.code.is_empty() && !code_valid(&s.code);
    for mut v in &mut err {
        v.set_if_neq(if invalid {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (mut h, mut ink) in &mut hints {
        let content = if invalid {
            lang.text("Noch kein gültiger Code · 8 Zeichen nötig","No valid code yet · 8 characters required")
        } else if code_valid(&s.code) && s.address.trim().is_empty() {
            lang.text("Die Adresse der Station fehlt noch.","The station address is missing.")
        } else if code_valid(&s.code) && !draft_ready(&s, &data) {
            lang.text("Adresse für diesen Zugang nicht gültig.","Address not valid for this invitation.")
        } else if draft_ready(&s, &data) {
            lang.text("Einladung vollständig · bereit zum Prüfen.","Invitation complete · ready to check.")
        } else {
            lang.text("8 Zeichen von deinem Mitspieler","8 characters from your teammate")
        };
        if h.0 != content {
            h.0 = content.into();
        }
        ink.set_if_neq(TextColor(if invalid { RUST } else { SECONDARY }));
    }
    for (e, _, off) in btn.iter().filter(|(_, key, _)| **key == Action::Join) {
        if off == draft_ready(&s, &data) {
            if off {
                c.entity(e)
                    .remove::<InteractionDisabled>()
                    .insert(TabIndex(2));
            } else {
                c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();
            }
        }
    }
}
/// The original approved artwork is deliberately not stretched onto short
/// category buttons. Bevy's nine-slice uses min(target/source) to scale caps:
/// with width/height >= the source ratio that is precisely the height scale.
fn plaque_shape(node:&Node,short:bool)->Option<brand::Plaque>{
    let (Val::Px(w),Val::Px(h))=(node.width,node.height) else{return None;};
    brand::Plaque::for_size(w,h).filter(|p|short||*p==brand::Plaque::Long)
}
fn plaque_key(shape:brand::Plaque)->&'static str{
    match shape{brand::Plaque::Long=>"alw-plaque",brand::Plaque::Short=>"alw-plaque-short"}
}
fn branded_image(a:&Art,img:&mut ImageNode,tone:brand::Tone,state:brand::State,plaque:Option<brand::Plaque>,tint:Color){
    let chosen=if let Some(shape)=plaque{&a.imgs[plaque_key(shape)]}else{&a.brand_buttons[&(tone,state)]};
    if img.image!=*chosen{
        img.image=chosen.clone();
        img.image_mode=if let Some(shape)=plaque{shape.mode()}else{a.button(tone,state).image_mode};
    }
    if img.color!=tint{img.color=tint;}
}
/// Keyboard/controller outline in the exact plaque silhouette. Controls too
/// narrow for a plaque keep the existing focus frame.
fn plaque_ring(c:&mut Commands,a:&Art,button:Entity,w:f32,h:f32)->Entity{
    let ring=if let Some(shape)=brand::Plaque::for_size(w,h){
        let m=brand::Plaque::focus_margin(h);
        let key=match shape{brand::Plaque::Long=>"alw-plaque-focus",brand::Plaque::Short=>"alw-plaque-short-focus"};
        c.spawn((ChildOf(button),Pickable::IGNORE,a.img(key).with_mode(shape.focus_mode()),pos(-m,-m,w+2.*m,h+2.*m))).id()
    }else{image(c,button,a,"alw-focus",-2.,-2.,w+4.,h+4.)};
    c.entity(ring).insert((Ring(button),Visibility::Hidden));
    ring
}
/// Which picture, tint and lettering a plain control shows. Selection keeps
/// its plaque while pressed or hovered; everything else stays unboxed.
fn plain_visual(active:bool,hovered:bool,pressed:bool,disabled:bool)->(Color,Color){
    if disabled{return(Color::NONE,brand::MUTED);}
    if active{
        let tint=if pressed{Color::srgb(0.86,0.84,0.80)}else if hovered{Color::srgb(1.06,1.05,1.02)}else{Color::WHITE};
        return(tint,brand::INK);
    }
    if pressed{(Color::WHITE.with_alpha(0.62),brand::WARM)}
    else if hovered{(Color::WHITE.with_alpha(0.40),brand::ICE)}
    else{(Color::NONE,brand::CREAM)}
}
/// A single dedicated shadow on the existing visual button; it adds no
/// pointer target, layout transform, animation loop, material owner or input.
/// Reuse its small list and write only when actual semantic state changes.
fn style_glow(c:&mut Commands,entity:Entity,existing:Option<Mut<BoxShadow>>,visual:brand::VisualState){
    let g=brand::interaction_glow(visual);
    if let Some(mut shadow)=existing{
        if !g.matches(&shadow){g.write(&mut shadow);}
    }else if g.selected.is_some()||g.focus.is_some(){
        c.entity(entity).insert(g.box_shadow());
    }
}
fn style(
    mut c:Commands,
    a: Res<Art>,
    server:Res<AssetServer>,
    s: Res<FieldState>,
    language:Option<Res<ForestBookLanguage>>,
    focus: Res<InputFocus>,
    time:Res<Time>,
    mut buttons: Query<(
        Entity,Has<Primary>,(Has<BrandedAction>,Has<PlainAction>,Has<ShortPlaque>),Has<BrandedSelected>,Has<HomeAction>,Option<&Children>,
        &Hovered,
        Has<Pressed>,
        Has<InteractionDisabled>,
        &Node,
        &mut ImageNode,
        Option<&mut BoxShadow>,
    ), With<Action>>,
    mut ink:Query<(&mut TextColor,Option<&mut TextShadow>)>,
    mut rings:Query<(&Ring,&mut Visibility,Option<(&mut FocusVisual,&mut UiTransform)>)>,
    mut captions: Query<(&OptionLabel, &mut Text)>,
) {
    let lang=language.as_ref().map_or(Language::De,|v|v.0);
    let home_focus=focus.get().filter(|f|buttons.iter().any(|(entity,_,_,_,home,_,_,_,off,_,_,_)|entity==*f&&home&&!off))
        .or_else(||buttons.iter().filter_map(|(e,_,_,_,home,_,hover,pressed,off,_,_,_)|
            (home&&!off&&(hover.get()||pressed)).then_some(e)).min());
    let plaque_ready=["alw-plaque","alw-plaque-short"].iter().all(|k|server.is_loaded_with_dependencies(a.imgs[*k].id()));
    for (entity,primary,(branded,plain,short),selected,home,children,hover,press,off,node,mut img,shadow) in &mut buttons {
        let focused=focus.get()==Some(entity);
        if home{
            let active=home_focus==Some(entity);
            let (state,tint,mut label)=home_visual(active,hover.get(),press,off);
            let plaque=(plaque_ready&&active&&!off&&!press).then(||plaque_shape(node,false)).flatten();
            if plaque.is_some(){label=brand::INK;}
            branded_image(&a,&mut img,brand::Tone::Primary,state,plaque,tint);
            style_glow(&mut c,entity,shadow,brand::VisualState{selected:active,focused,disabled:off,pressed:press,hovered:hover.get(),..default()});
            if let Some(children)=children{
                for child in children.iter(){
                    if let Ok((mut color,shadow))=ink.get_mut(child){
                        color.set_if_neq(TextColor(label));
                        if let Some(mut shadow)=shadow{
                            let expected=if tint==Color::NONE{Color::srgba(0.025,0.07,0.09,0.88)}else{Color::NONE};
                            if shadow.color!=expected{shadow.color=expected;}
                        }
                    }
                }
            }
            continue;
        }
        if plain{
            let active=primary||selected;
            let (tint,label)=plain_visual(active,hover.get(),press,off);
            let plaque=(plaque_ready&&active&&!off).then(||plaque_shape(node,true)).flatten();
            let (tone,state)=if active{(brand::Tone::Primary,brand::State::Normal)}else{(brand::Tone::Secondary,brand::State::Hover)};
            branded_image(&a,&mut img,tone,state,plaque,tint);
            if let Some(children)=children{
                for child in children.iter(){if let Ok((mut color,_))=ink.get_mut(child){color.set_if_neq(TextColor(label));}}
            }
            continue;
        }
        if branded{
            let tone=if primary{brand::Tone::Primary}else{brand::Tone::Secondary};
            let visual=brand::VisualState{hovered:hover.get(),focused,pressed:press,selected,disabled:off,..default()};
            let state=visual.state();let mat=brand::material(brand::SurfaceKind::Button,tone,state);
            let plaque=(plaque_ready&&primary&&!off&&!press).then(||plaque_shape(node,short)).flatten();
            branded_image(&a,&mut img,tone,state,plaque,Color::WHITE);
            style_glow(&mut c,entity,shadow,visual);
            let label=if plaque.is_some(){brand::INK}else{mat.ink};
            if let Some(children)=children{
                for child in children.iter(){if let Ok((mut color,_))=ink.get_mut(child){color.set_if_neq(TextColor(label));}}
            }
            continue;
        }
        let name = if off {
            "button-disabled"
        } else if press {
            "button-down"
        } else if hover.get() {
            "button-hot"
        } else if primary {
            "button-primary"
        } else {
            "button-rest"
        };
        if img.image != a.imgs[name] {
            img.image = a.imgs[name].clone();
        }
    }
    for (r,mut v,motion) in &mut rings {
        let focused=focus.get()==Some(r.0);
        v.set_if_neq(if focused{Visibility::Inherited}else{Visibility::Hidden});
        // Only the decorative, non-pickable ring animates. The true fieldbook
        // button has a fixed hitbox and its actual focus is instantaneous.
        if let Some((mut m,mut tr))=motion{
            if m.focused!=focused||m.quiet!=s.quiet{
                m.focused=focused;m.quiet=s.quiet;
                m.transition=if focused&&!s.quiet{Some(brand_motion::transition_to(
                    brand_motion::Pose{scale:0.985,..default()},brand_motion::Pose::default(),
                    brand_motion::MotionKind::Focus,brand_motion::MotionPolicy::Full))}else{None};
                if m.transition.is_none(){tr.set_if_neq(UiTransform::from_scale(Vec2::ONE));}
            }
            if let Some(t)=m.transition.as_mut(){
                let pose=t.advance(time.delta_secs(),brand_motion::MotionPolicy::Full);
                tr.set_if_neq(UiTransform::from_scale(Vec2::splat(pose.scale)));
                if t.done(){m.transition=None;}
            }
        }
    }
    for (k, mut t) in &mut captions {
        let label = match k.0 {
            Action::Quiet => {
                if s.quiet {
                    lang.text("Ruhige Bewegung: Ein","Reduced motion: On")
                } else {
                    lang.text("Ruhige Bewegung: Aus","Reduced motion: Off")
                }
            }
            Action::Dusk => {
                if s.dusk {
                    lang.text("Himmel: Aprikosenabend","Sky: Apricot evening")
                } else {
                    lang.text("Himmel: Eistag","Sky: Frosty day")
                }
            }
            _ => continue,
        };
        if t.0 != label {
            t.0 = label.into();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn painted_plaque_preserves_caps_and_rejects_small_categories(){
        use super::{brand::Plaque,plaque_shape,pos};
        for short in [false,true]{
            assert_eq!(plaque_shape(&pos(0.,0.,442.,76.),short),Some(Plaque::Long));
            assert_eq!(plaque_shape(&pos(0.,0.,294.,50.),short),Some(Plaque::Long));
            assert_eq!(plaque_shape(&pos(0.,0.,76.,76.),short),None);
        }
        // Small categories use the short master, and only where asked for.
        for tab in [pos(0.,0.,143.,50.),pos(0.,0.,158.,58.),pos(0.,0.,110.,52.)]{
            assert_eq!(plaque_shape(&tab,false),None);assert_eq!(plaque_shape(&tab,true),Some(Plaque::Short));
        }
        let NodeImageMode::Sliced(s)=Plaque::Long.mode()else{panic!("expected a sliced plaque")};
        assert_eq!(s.border.min_inset.x,500.);assert_eq!(s.border.max_inset.x,400.);
        assert!((76./526.*500.-72.24335_f32).abs()<0.01);
    }
    #[test]
    fn real_shop_canvas_selects_compact_and_centers_without_tiny_wide_fallback() {
        for (s,expected) in [
            (Vec2::new(640.,480.),ShopLayout::Compact),(Vec2::new(960.,540.),ShopLayout::Compact),
            (Vec2::new(1099.,620.),ShopLayout::Compact),(Vec2::new(1100.,619.),ShopLayout::Compact),
            (Vec2::new(1100.,620.),ShopLayout::Wide),(Vec2::new(1280.,720.),ShopLayout::Wide),
            (Vec2::new(1920.,1080.),ShopLayout::Wide),(Vec2::new(3440.,1440.),ShopLayout::Wide),
            (Vec2::new(720.,1280.),ShopLayout::Compact),
        ]{
            let layout=shop_layout(s);
            assert_eq!(layout,expected);
            let (o,z)=shop_canvas_layout(s,layout);
            let extent=layout.extent();let scaled=extent*z;
            let left=o+(extent-scaled)*0.5;
            assert!(left.cmpge(Vec2::splat(-0.02)).all()&&(left+scaled).cmple(s+Vec2::splat(0.02)).all());
            assert!((left+scaled*0.5-s*0.5).length()<0.01);
            if layout==ShopLayout::Compact{assert!(50.*z>=48.);}
        }
    }
    #[test]
    fn plain_shop_controls_follow_the_main_menu_states(){
        use super::{brand,plain_visual};
        assert_eq!(plain_visual(false,false,false,false),(Color::NONE,brand::CREAM));
        assert_eq!(plain_visual(true,false,false,false),(Color::WHITE,brand::INK));
        assert_eq!(plain_visual(true,true,true,true),(Color::NONE,brand::MUTED));
        assert_eq!(plain_visual(false,true,false,false).1,brand::ICE);
        assert_ne!(plain_visual(true,false,true,false).0,Color::WHITE);
    }
    #[test]
    fn cinematic_optional_actions_are_not_filled_and_unavailable_stays_dim() {
        let (_,inactive,text)=super::home_visual(false,false,false,false);
        assert_eq!(inactive,Color::NONE);assert_eq!(text,super::brand::CREAM);
        let (_,hovered,text)=super::home_visual(false,true,false,false);
        assert_eq!(hovered,Color::NONE);assert_eq!(text,super::brand::ICE);
        let (_,focus,_)=super::home_visual(true,false,false,false);assert_eq!(focus,Color::WHITE);
        let (_,disabled,text)=super::home_visual(true,true,true,true);
        assert_eq!(disabled,Color::NONE);assert_eq!(text,super::brand::MUTED);
    }
    #[test]
    fn discard_warning_token_is_drawn_once_and_revoked_by_navigation(){
        let mut state=FieldState::default();
        let token=state.present_discard_warning("save failed").unwrap();
        assert_eq!(state.discard_confirmation(),None); // not yet drawn
        state.drawn=Some(Page::Pause);
        assert_eq!(state.discard_confirmation(),Some(token));
        visit(&mut state,Page::Settings,Action::Settings);
        go_back(&mut state);
        state.drawn=Some(Page::Pause);
        assert_eq!(state.discard_confirmation(),None);
        let fresh=state.present_discard_warning("save failed again").unwrap();
        assert_ne!(fresh,token);
        state.drawn=Some(Page::Pause);
        assert_eq!(state.discard_confirmation(),Some(fresh));
        state.hide_for_gameplay();
        assert_eq!(state.discard_confirmation(),None);
        let after=state.present_discard_warning("save failed").unwrap();
        assert_ne!(after,fresh);
        state.revoke_discard_confirmation();
        state.drawn=Some(Page::Pause);
        assert_eq!(state.discard_confirmation(),None);
    }

    use super::*;
    #[test]
    fn product_network_draft_only_admits_explicit_private_ipv4_and_current_continue(){
        let local=ForestProductNetworkScope::LocalOnly;let lan=ForestProductNetworkScope::TrustedLan;
        assert_eq!(product_bind_draft(local,"8.8.8.8").as_deref(),Some("127.0.0.1"));
        for ip in ["10.1.2.3","172.16.0.4","172.31.9.9","192.168.1.12"]{
            assert_eq!(product_bind_draft(lan,ip).as_deref(),Some(ip));
        }
        for ip in ["","localhost","127.0.0.1","0.0.0.0","8.8.8.8","172.15.0.1","172.32.0.1","169.254.1.1","::1"]{
            assert!(product_bind_draft(lan,ip).is_none());
        }
        let access=ForestBookAccess{fresh_host:ForestFreshRole::Occupied,..default()};
        let mut read=ForestProductNetworkRead{can_choose:true,..default()};
        assert!(!product_host_ready(&access,&read));
        read.resume_choice=Some(7);assert!(product_host_ready(&access,&read));
        read.can_choose=false;assert!(!product_host_ready(&access,&read));
        let mut s=FieldState::default();visit(&mut s,Page::Host,Action::Host);
        s.product_scope=lan;s.product_ipv4="192.168.1.12".into();go_back(&mut s);
        assert_eq!(s.product_scope,local);assert!(s.product_ipv4.is_empty());
    }
    #[test]
    fn fieldbook_is_inside_viewport_at_720p_ultrawide_and_small_window() {
        for size in [
            Vec2::new(1280., 720.),
            Vec2::new(3440., 1440.),
            Vec2::new(640., 480.),
            Vec2::new(400., 740.),
        ] {
            let b = Vec2::new(600., 704.);
            let (offset, z) = paper_layout(size, b);
            let top_left = offset + (b - b * z) * 0.5;
            assert!(
                top_left.min_element() >= -0.01 && (top_left + b * z - size).max_element() <= 0.01
            );
        }
    }
    #[test]
    fn returning_from_a_nested_page_restores_the_original_row() {
        let mut s = FieldState::default();
        s.present(Page::Camp, "");
        visit(&mut s, Page::Pause, Action::Radio);
        visit(&mut s, Page::Shop, Action::Shelf);
        go_back(&mut s);
        assert_eq!((s.page, s.restore), (Page::Pause, Some(Action::Shelf)));
    }
    #[test]
    fn controller_focus_wraps_without_disabled_or_empty_candidates() {
        assert_eq!(controller_next(None,0,true),None);
        assert_eq!(controller_next(None,3,true),Some(0));
        assert_eq!(controller_next(None,3,false),Some(2));
        assert_eq!(controller_next(Some(2),3,true),Some(0));
        assert_eq!(controller_next(Some(0),3,false),Some(2));
    }
    #[test]
    fn trusted_lan_dpad_focus_visits_actual_edit_fields_and_respects_back(){
        use bevy::ecs::world::CommandQueue;
        #[derive(Resource,Default)]
        struct SeenActivations(Vec<Entity>);
        let mut app=App::new();
        app.init_resource::<InputFocus>()
            .init_resource::<FieldState>()
            .init_resource::<ForestMenuPadRead>()
            .init_resource::<SeenActivations>()
            .insert_resource(ForestBookAccess{fresh_host:ForestFreshRole::Ready,..default()})
            .add_message::<FieldIntent>()
            .add_message::<ForestBookIntent>()
            .add_observer(|ev:On<Activate>,mut seen:ResMut<SeenActivations>|{
                seen.0.push(ev.entity);
            })
            .add_systems(Update,forest_gamepad_navigation);
        let lan=ForestProductNetworkScope::TrustedLan;
        let local=ForestProductNetworkScope::LocalOnly;
        {
            let world=app.world_mut();
            world.spawn((Window{focused:true,..default()},PrimaryWindow));
            let mut s=world.resource_mut::<FieldState>();
            visit(&mut s,Page::Host,Action::Host);
            s.product_scope=lan;
            s.product_ipv4="192.168.1.12".into();
        }
        let parent=app.world_mut().spawn_empty().id();
        // These are the existing approved tab positions. Use the actual
        // edit() constructor so the production marker and subsequent change
        // from Address to ProductIpv4/Port are exercised, with no GPU/art.
        let art=Art{
            imgs:["button-rest","focus-ring","error-ring"].into_iter().map(|k|(k,Handle::default())).collect(),
            brand_buttons:default(),bold:default(),regular:default(),display:default(),action:default(),
        };
        let mut queue=CommandQueue::default();
        let (scope,ip,port,back)={
            let mut c=Commands::new(&mut queue,app.world_mut());
            c.spawn((ChildOf(parent),Action::ProductScope(local),TabIndex(0)));
            let scope=c.spawn((ChildOf(parent),Action::ProductScope(lan),TabIndex(1))).id();
            let ip=edit(&mut c,parent,&art,"Private IPv4","192.168.1.12",336.,false);
            c.entity(ip).remove::<Address>().insert((ProductIpv4,TabIndex(2)));
            let port=edit(&mut c,parent,&art,"Port","0",428.,false);
            c.entity(port).remove::<Address>().insert((Port,TabIndex(3)));
            // A disabled start cannot intercept focus even if its TabIndex
            // has not yet been removed during an authoritative update.
            c.spawn((ChildOf(parent),Action::StartHost,TabIndex(4),InteractionDisabled));
            let back=c.spawn((ChildOf(parent),Action::Back,TabIndex(5))).id();
            // An unrelated editor must not enter this fieldbook's D-pad
            // traversal merely because it has an actual text input and tab.
            c.spawn((TextInput,EditableText::new("other owner"),TabIndex(4)));
            (scope,ip,port,back)
        };
        queue.apply(app.world_mut());
        assert!(app.world().get::<FieldbookEdit>(ip).is_some());
        assert!(app.world().get::<FieldbookEdit>(port).is_some());
        assert!(app.world().get::<Address>(ip).is_none());
        assert!(app.world().get::<ProductIpv4>(ip).is_some());
        assert!(app.world().get::<Port>(port).is_some());

        let step=|app:&mut App,read:ForestMenuPadRead,expected:Entity|{
            *app.world_mut().resource_mut::<ForestMenuPadRead>()=read;
            app.update();
            assert_eq!(app.world().resource::<InputFocus>().get(),Some(expected));
        };
        let down=ForestMenuPadRead{down:true,..default()};
        let up=ForestMenuPadRead{up:true,..default()};
        let activate=ForestMenuPadRead{activate:true,..default()};
        app.world_mut().resource_mut::<InputFocus>().set(scope,FocusCause::Navigated);
        step(&mut app,down,ip);
        step(&mut app,activate,ip); // editing gets focus, never Action::Activate
        step(&mut app,down,port);
        step(&mut app,activate,port);
        assert!(app.world().resource::<SeenActivations>().0.is_empty());
        step(&mut app,down,back);
        step(&mut app,activate,back); // the actual action event is still emitted
        assert_eq!(app.world().resource::<SeenActivations>().0.as_slice(),&[back]);
        step(&mut app,up,port);
        step(&mut app,up,ip);
        step(&mut app,up,scope);

        // A non-admitted host removes the tab indices from both fields;
        // retaining their typed widgets is not permission to focus them.
        app.world_mut().entity_mut(ip).remove::<TabIndex>();
        app.world_mut().entity_mut(port).remove::<TabIndex>();
        step(&mut app,down,back);
        app.world_mut().entity_mut(ip).insert(TabIndex(2));
        app.world_mut().entity_mut(port).insert(TabIndex(3));
        step(&mut app,up,port);
        step(&mut app,up,ip);
        // Back retains precedence even while the actual IPv4 edit has focus;
        // the same real go_back path clears the private LAN draft.
        *app.world_mut().resource_mut::<ForestMenuPadRead>()=ForestMenuPadRead{
            back:true,activate:true,..default()
        };
        app.update();
        let s=app.world().resource::<FieldState>();
        assert_eq!(s.page,Page::Home);
        assert_eq!(s.restore,Some(Action::Host));
        assert_eq!(s.product_scope,local);
        assert!(s.product_ipv4.is_empty());
        assert_eq!(app.world().resource::<SeenActivations>().0.as_slice(),&[back]);
    }
    #[test]
    fn forest_visibility_returns_only_after_owner_presents_page() {
        let mut s = FieldState::default();
        s.address = "private-ticket".into();
        s.code = "temporary".into();
        s.hide_for_gameplay();
        assert!(s.is_hidden());
        assert!(s.address.is_empty() && s.code.is_empty());
        s.present(Page::Pause, "confirmed");
        assert!(!s.is_hidden());
        assert_eq!(s.page, Page::Pause);
        assert!(s.trail.is_empty());
    }
    #[test]
    fn language_changes_only_the_display_of_existing_typed_actions(){
        let request=ForestBookIntent::SetLanguage(ForestBookLanguage::default().0.other());
        assert_eq!(request,ForestBookIntent::SetLanguage(Language::En));
        for label in [CatalogActionLabel::PurchaseRequest,CatalogActionLabel::Equip,CatalogActionLabel::Equipped,CatalogActionLabel::Unavailable]{
            assert_ne!(label.text(Language::De),label.text(Language::En));
        }
        assert_eq!(ForestGraphicsLevel::Balanced.label(Language::De),"Ausgewogen");
        assert_eq!(ForestGraphicsLevel::Balanced.label(Language::En),"Balanced");
    }
    #[test]
    fn audio_read_is_typed_bounded_and_back_trail_is_real(){
        let read=ForestBookAudio{master_volume_percent:50,group_percent:[0,20,40,60,100]};
        assert!(read.valid());assert_eq!(read.percent(ForestAudioGroup::Tools),40);
        assert!(!ForestBookAudio{master_volume_percent:101,..read}.valid());
        assert_eq!((audio_step(95,true),audio_step(5,false),audio_step(100,true),audio_step(0,false)),(100,0,100,0));
        let key=Action::AudioGroup{group:ForestAudioGroup::Tools,raise:true};
        assert_eq!(other_audio_adjustment(key),Some(Action::AudioGroup{group:ForestAudioGroup::Tools,raise:false}));
        let mut state=FieldState::default();visit(&mut state,Page::Settings,Action::Settings);visit(&mut state,Page::Audio,Action::Audio);
        state.present_audio_notice("readback pending");go_back(&mut state);
        assert_eq!((state.page,state.restore),(Page::Settings,Some(Action::Audio)));
    }
    #[test]
    fn fresh_role_reasons_do_not_claim_checkpoint_or_unsupported_role(){
        assert!(ForestFreshRole::Ready.ready());assert!(ForestFreshRole::Ready.reason(Language::De).is_none());
        for status in [ForestFreshRole::Unsupported,ForestFreshRole::Unconfigured,ForestFreshRole::Occupied,
            ForestFreshRole::InvitationMissing,ForestFreshRole::Unavailable]{
            assert!(!status.ready());assert!(status.reason(Language::De).is_some());assert!(status.reason(Language::En).is_some());
        }
    }
    #[test]
    fn field_eligibility_never_bypasses_the_authoritative_validator() {
        let mut s = FieldState::default();
        s.address = "localhost".into();
        s.code = "abCD-23 45".into();
        let mut d = BookData::default();
        assert!(code_valid(&s.code));
        assert!(!draft_ready(&s, &d));
        d.check_join = Some(|addr, code| addr == "localhost" && code == "ABCD2345");
        assert!(draft_ready(&s, &d));
        s.code = "O1LIO1LI".into();
        assert!(!draft_ready(&s, &d));
        assert_eq!(port_number(""), Some(0));
        assert_eq!(port_number("65536"), None);
    }
}


#[cfg(test)]
mod e289_size_menu_contract_tests{
    use super::*;
    #[test]
    fn native_size_navigation_offers_occupied_slots_without_optimistic_selection(){
        let read=ForestSizeRead{selected:ForestPlanetSize::default(),can_choose:true,dimensions:[
            ForestSizeDimensions{diameter_m:2000,area_m2:12_566_371},
            ForestSizeDimensions{diameter_m:4000,area_m2:50_265_482},
            ForestSizeDimensions{diameter_m:12500,area_m2:490_873_852},
        ]};
        assert_eq!(read.selected,ForestPlanetSize::Medium);
        assert!(read.valid());
        assert!(may_open_creation(ForestFreshRole::Occupied,Some(read)));
        assert!(!may_open_creation(ForestFreshRole::Unsupported,Some(read)));
        assert!(!may_open_creation(ForestFreshRole::Occupied,None));
        assert!(!may_open_creation(ForestFreshRole::Occupied,Some(ForestSizeRead{can_choose:false,..read})));
        let mut state=FieldState::default();visit(&mut state,Page::NewWorld,Action::Solo);
        assert_eq!(state.page,Page::NewWorld);
        go_back(&mut state);assert_eq!((state.page,state.restore),(Page::Home,Some(Action::Solo)));
        let intent=ForestBookIntent::SelectPlanetSize(ForestPlanetSize::Large);
        assert_eq!(intent,ForestBookIntent::SelectPlanetSize(ForestPlanetSize::Large));
        assert_eq!(read.selected,ForestPlanetSize::Medium);
    }
}
