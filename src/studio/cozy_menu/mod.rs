//! Native input and layout for the isolated fieldbook. No game/host/network API.

use bevy::{
    input_focus::{
        FocusCause, InputFocus,
        tab_navigation::{TabGroup, TabIndex},
    },
    picking::hover::Hovered,
    prelude::*,
    text::{EditableText, TextCursorStyle},
    ui::{InteractionDisabled, Pressed},
    ui_widgets::{Activate, Button, TextInput},
    window::PrimaryWindow,
};
use bevy_lunex::prelude::{Ab, Dimension, UiLayout, UiLayoutRoot, UiSystems};
use std::collections::BTreeMap;
const INK: Color = Color::srgb_u8(23, 61, 66);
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
    bold: Handle<Font>,
    regular: Handle<Font>,
}
impl Art {
    pub fn loaded(&self, s: &AssetServer) -> bool {
        self.imgs
            .values()
            .all(|h| s.is_loaded_with_dependencies(h.id()))
            && s.is_loaded_with_dependencies(self.bold.id())
            && s.is_loaded_with_dependencies(self.regular.id())
    }
    fn img(&self, k: &str) -> ImageNode {
        ImageNode::new(self.imgs[k].clone())
    }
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
    Invite,
    Settings,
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
/// Optional Forest-native access snapshot. Omit in isolated studio use.
/// The actual session owner updates this only from current validated state.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ForestBookAccess {
    pub can_continue: bool,
    pub can_save: bool,
    pub can_leave: bool,
    pub can_host: bool,
    pub can_join_file: bool,
    pub busy: bool,
}
/// Only actual applied graphics profile and master gain, supplied by the
/// existing native visual/audio owner. Absent in the isolated Studio proof.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ForestGraphicsLevel { Low, #[default] Balanced, High }
impl ForestGraphicsLevel {
    pub fn next(self) -> Self {
        match self { Self::Low=>Self::Balanced,Self::Balanced=>Self::High,Self::High=>Self::Low }
    }
    fn label(self)->&'static str {
        match self { Self::Low=>"Niedrig",Self::Balanced=>"Ausgewogen",Self::High=>"Hoch" }
    }
}
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForestBookSettings {
    pub graphics: ForestGraphicsLevel,
    pub master_volume_percent: u8,
}
/// Native input owner opens a gameplay modal this frame. Its same physical
/// pad edge must not become another raw menu action before release/next frame.
#[derive(Resource,Default)]
pub struct ForestPadTransitionLock(pub bool);
/// These commands contain no world authority or join token. The caller must
/// validate private ticket paths, selected slots, role and generation itself.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum ForestBookIntent {
    Continue,
    Pause,
    Save,
    Leave,
    JoinPrivateFile { path: String },
    SetGraphics(ForestGraphicsLevel),
    SetMasterVolume(u8),
    Industry {world_epoch:u64,world_profile:u64,command:ForestIndustryCommand},
}
/// Native production action DTO, never a quote, debit, placement or authority.
/// The real caller must check the same actual world and command/offer serial.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ForestIndustryCommand {
    QuoteStorage,
    QuoteSolar{storage_id:u32},
    QuoteGasTap{field_id:u32},
    QuotePipeline{from_id:u32},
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
    fn text(self)->&'static str {match self {
        Self::PurchaseRequest=>"Kauf anfragen",Self::Equip=>"Ausrüsten",
        Self::Equipped=>"Ausgerüstet",Self::Unavailable=>"Nicht verfügbar",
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
    drawn_settings: Option<ForestBookSettings>,
    drawn_journal: Option<Vec<String>>,
    drawn_industry: Option<(Option<(u64,u64)>,Option<(ForestIndustryCommand,String,bool)>,bool)>,
    restore: Option<Action>,
    trail: Vec<(Page, Action)>,
    port: String,
    catalog_index: usize,
    industry_index: usize,
    pub notice: String,
    hidden: bool,
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Solo,
    Host,
    Invite,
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
    IndustryOrder,
    Browse,
    Order,
    Resume,
    StartHost,
    Continue,
    Save,
    Leave,
    Graphics,
    MasterVolume,
}
#[derive(Component)]
pub struct Code;
#[derive(Component)]
struct Address;
#[derive(Component)]
struct Port;
#[derive(Component)]
struct Primary;
#[derive(Component)]
struct View;
#[derive(Component)]
struct Sheet;
#[derive(Component)]
struct Viewport;
#[derive(Component)]
struct Bounds;
#[derive(Component)]
struct Sticker;
#[derive(Component)]
struct Ring(Entity);
#[derive(Component)]
struct ErrRing;
#[derive(Component)]
struct Hint;
#[derive(Component)]
struct OptionLabel(Action);
#[derive(Component)]
struct JournalValue(usize);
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
            .add_message::<FieldIntent>()
            .add_message::<ForestBookIntent>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (viewport, escape, rebuild, update_journal_values, update_industry_values, validate, forest_gamepad_navigation, style, animate).chain(),
            )
            .add_systems(PostUpdate, apply_lunex.after(UiSystems::Compute))
            .add_observer(activated);
    }
}
fn setup(mut c: Commands, s: Res<AssetServer>, data: Res<BookData>, mut state: ResMut<FieldState>) {
    state.port = data.port_suggestion.clone();
    let imgs = ART[..]
        .iter()
        .map(|&k| (k, s.load(format!("{ROOT}/{k}.png"))))
        .collect();
    c.insert_resource(Art {
        imgs,
        bold: s.load("fonts/FiraSans-Bold.ttf"),
        regular: s.load("fonts/FiraSans-Regular.ttf"),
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
fn apply_lunex(
    dim: Single<&Dimension, With<Viewport>>,
    bounds: Single<&Dimension, With<Bounds>>,
    mut sheet: Query<(&mut Node, &mut UiTransform), With<Sheet>>,
) {
    if bounds.x < 550. {
        return;
    }
    let (offset, z) = paper_layout(Vec2::new(dim.x, dim.y), Vec2::new(bounds.x, bounds.y));
    for (mut n, mut tr) in &mut sheet {
        let v = (px(bounds.x), px(bounds.y), px(offset.x), px(offset.y));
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
            a.img(if primary {
                "button-primary"
            } else {
                "button-rest"
            }),
            pos(74., y, 442., height),
        ))
        .id();
    if primary {
        c.entity(e).insert(Primary);
    }
    image(c, e, a, icon, 18., (height-44.)*0.5, 42., 42.);
    let label = text(c, e, a, caption, 76., (height-40.)*0.5, 338., 26., true, INK);
    if matches!(key, Action::Dusk | Action::Quiet) {
        c.entity(label).insert(OptionLabel(key));
    }
    let ring = image(c, e, a, "focus-ring", -1., -1., 444., height+2.);
    c.entity(ring).insert((Ring(e), Visibility::Hidden));
    e
}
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
    mut forest: MessageWriter<ForestBookIntent>,
    mut intents: MessageWriter<FieldIntent>,
) {
    if !keys.just_pressed(KeyCode::Escape) || access.as_ref().is_some_and(|a| a.busy) {
        return;
    }
    if state.hidden {
        if access.is_some()&&!transition.as_ref().is_some_and(|lock|lock.0) {
            forest.write(ForestBookIntent::Pause);
        }
        return;
    }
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
    mut state: ResMut<FieldState>,
    pads: Query<(Entity,&Gamepad)>,
    windows: Query<&Window,With<PrimaryWindow>>,
    candidates: Query<(Entity,&TabIndex,Has<Action>),
        (Without<InteractionDisabled>,Or<(With<Action>,With<Address>,With<Code>,With<Port>)>)>,
    disabled: Query<(),(With<Action>,With<InteractionDisabled>)>,
    mut focus: ResMut<InputFocus>,
    mut intents: MessageWriter<FieldIntent>,
) {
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
    let Some((_,pad))=pads.iter()
        .filter(|(_,p)|[B::DPadUp,B::DPadDown,B::South,B::East].into_iter().any(|b|p.just_pressed(b)))
        .min_by_key(|(e,_)|e.to_bits()) else {return;};
    if pad.just_pressed(B::East) {
        if state.page == Page::Pause && state.trail.is_empty() {
            intents.write(FieldIntent::Resume);
        } else if state.page != Page::Home {
            go_back(&mut state);
        }
        return;
    }
    let up=pad.just_pressed(B::DPadUp);
    let down=pad.just_pressed(B::DPadDown);
    let current=focus.get().and_then(|e|keys.iter().position(|(id,_,_)|*id==e));
    if up != down {
        if let Some(i)=controller_next(current,keys.len(),down) {
            focus.set(keys[i].0,FocusCause::Navigated);
        }
    } else if !up && pad.just_pressed(B::South) {
        if let Some(i)=current {
            let (entity,_,is_action)=keys[i];
            if is_action { commands.trigger(Activate{entity}); }
        }
        // Text input is a real focus target; there is no invented
        // controller-only keyboard or automatic private file selection.
    }
}
fn visit(s: &mut FieldState, next: Page, via: Action) {
    s.trail.push((s.page, via));
    s.page = next;
    s.restore = None;
    s.notice.clear();
}
fn go_back(s: &mut FieldState) {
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
    industry_buttons:Query<&IndustryButtonBinding>,
    mut state: ResMut<FieldState>,
    data: Res<BookData>,
    access: Option<Res<ForestBookAccess>>,
    settings: Option<Res<ForestBookSettings>>,
    industry:Option<Res<ForestBookIndustry>>,
    mut intents: MessageWriter<FieldIntent>,
    mut forest: MessageWriter<ForestBookIntent>,
) {
    if state.hidden || access.as_ref().is_some_and(|a| a.busy) {
        return;
    }
    let Ok(a) = btn.get(ev.entity) else { return };
    match *a {
        Action::Solo => {
            intents.write(FieldIntent::StartSolo);
        }
        Action::Host if access.as_ref().is_none_or(|a|a.can_host) => visit(&mut state, Page::Host, *a),
        Action::Invite if access.as_ref().is_none_or(|a|a.can_join_file) => visit(&mut state, Page::Invite, *a),
        Action::Settings => visit(&mut state, Page::Settings, *a),
        Action::Back => go_back(&mut state),
        Action::Graphics if access.is_some() => {
            if let Some(settings)=settings.as_ref() {
                state.restore=Some(*a);
                forest.write(ForestBookIntent::SetGraphics(settings.graphics.next()));
            }
        }
        Action::MasterVolume if access.is_some() => {
            if let Some(settings)=settings.as_ref() {
                let v=settings.master_volume_percent.min(100);
                let next=if v>=100 {0} else {(v/25+1)*25};
                state.restore=Some(*a);
                forest.write(ForestBookIntent::SetMasterVolume(next));
            }
        }
        Action::Continue if access.as_ref().is_some_and(|a| a.can_continue) => {
            forest.write(ForestBookIntent::Continue);
        }
        Action::Save if access.as_ref().is_some_and(|a| a.can_save) => {
            forest.write(ForestBookIntent::Save);
        }
        Action::Leave if access.as_ref().is_some_and(|a| a.can_leave) => {
            forest.write(ForestBookIntent::Leave);
        }
        Action::Join if access.as_ref().is_some_and(|a| a.can_join_file)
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
        Action::IndustryNext if state.page==Page::Industry=>{
            if let Some(data)=industry.as_ref().filter(|v|!v.options.is_empty()) {
                state.industry_index=(state.industry_index+1)%data.options.len();state.drawn=None;state.restore=Some(*a);state.notice.clear();
            }
        }
        Action::IndustryOrder if state.page==Page::Industry=>{
            if let (Some(data),Ok(binding))=(industry.as_ref(),industry_buttons.get(ev.entity)) {
                // A still-visible button belongs to the exact world and row
                // that created it; never reinterpret an old click after the
                // native owner's offers have changed or reordered.
                if data.world==Some(binding.world)&&data.options.get(state.industry_index)
                    .is_some_and(|o|o.enabled&&o.command==binding.command) {
                    let (world_epoch,world_profile)=binding.world;
                    forest.write(ForestBookIntent::Industry{world_epoch,world_profile,command:binding.command});
                }
            }
        }
        Action::Notes => visit(&mut state, Page::Journal, *a),
        Action::Shelf => visit(&mut state, Page::Shop, *a),
        Action::Resume => {
            intents.write(FieldIntent::Resume);
        }
        Action::Radio => visit(&mut state, Page::Pause, *a),
        Action::Browse if !data.catalog.is_empty() => {
            state.catalog_index = (state.catalog_index + 1) % data.catalog.len();
            state.drawn = None;
            state.restore = Some(*a);
            state.notice.clear();
        }
        Action::StartHost if access.as_ref().is_none_or(|a|a.can_host) => {
            if let Some(port) = port_number(&state.port) {
                intents.write(FieldIntent::Host { port });
            }
        }
        Action::Order => {
            if let Some(item) = data
                .catalog
                .get(state.catalog_index)
                .filter(|x| x.available)
            {
                intents.write(FieldIntent::Purchase {
                    id: item.id.clone(),
                });
            }
        }
        _ => {}
    }
}
impl FieldState {
    /// Explicit handoff for accepted/failed commands. The renderer never starts rounds, pays, or saves.
    pub fn present(&mut self, page: Page, notice: impl Into<String>) {
        self.page = page;
        self.hidden = false;
        self.drawn = None;
        self.restore = None;
        self.notice = notice.into();
        self.trail.clear();
    }
    /// Actual native workbench shortcut retains the normal Back path to Pause.
    /// Caller is responsible for accepted live local session/economy access.
    pub fn present_workbench(&mut self,notice:impl Into<String>) {
        self.present(Page::Pause,notice);
        self.trail.push((Page::Pause,Action::Shelf));
        self.page=Page::Shop;
    }
    /// A native accepted/denied production action keeps normal back navigation.
    pub fn present_industry(&mut self,notice:impl Into<String>) {
        if self.hidden || self.page!=Page::Industry {
            self.present(Page::Pause,"");self.trail.push((Page::Pause,Action::Notes));
            self.trail.push((Page::Journal,Action::Industry));self.page=Page::Industry;
        }
        self.notice=notice.into();self.drawn=None;self.restore=Some(Action::IndustryOrder);
    }
    /// Called only after the actual session owner accepts Start/Resume.
    /// The menu is despawned, not left over the gameplay camera.
    pub fn hide_for_gameplay(&mut self) {
        self.hidden = true;
        self.drawn = None;
        self.restore = None;
        self.trail.clear();
        self.address.clear();
        self.code.clear();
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
    settings: Option<Res<ForestBookSettings>>,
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
    let actual_settings=settings.as_ref().map(|v|**v);
    let actual_journal=journal.as_deref().map(|j|j.rows.iter().take(8).map(|(label,_)|label.clone()).collect::<Vec<_>>());
    let actual_industry=industry.as_deref().map(|j|(j.world,j.options.get(s.industry_index.min(j.options.len().saturating_sub(1)))
        .map(|o|(o.command,o.title.clone(),o.enabled)),j.options.len()>1));
    let changed=s.drawn_access!=actual_access
        || (s.page==Page::Settings && s.drawn_settings!=actual_settings)
        || (s.page==Page::Journal && s.drawn_journal!=actual_journal)
        || (s.page==Page::Industry && s.drawn_industry!=actual_industry);
    if s.drawn == Some(s.page) && !(s.page == Page::Shop && data.is_changed()) && !changed {
        return;
    }
    s.drawn = Some(s.page);
    s.drawn_access=actual_access;
    s.drawn_settings=actual_settings;
    s.drawn_journal=actual_journal;
    s.drawn_industry=actual_industry;
    for e in &old {
        c.entity(e).despawn();
    }
    let root = c
        .spawn((
            View,
            Name::new("Feldbuch"),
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
    let p = c
        .spawn((
            ChildOf(root),
            Sheet,
            Name::new("Leinenband mit Papierlage"),
            a.img("fieldbook"),
            pos(45., 58., 600., 704.),
            Pickable::IGNORE,
        ))
        .id();
    let (page_no, title, sub, first) = match s.page {
        Page::Home => (
            "01",
            "Eisplanet",
            "Aufbrechen. Auftauen. Zusammen.",
            Action::Solo,
        ),
        Page::Invite => (
            "02",
            "Einladung",
            "Zu zweit taut es sich leichter.",
            Action::Join,
        ),
        Page::Settings => (
            "03",
            "Einstellungen",
            "Mach es dir gemütlich.",
            Action::Quiet,
        ),
        Page::Host => (
            "04",
            "Funkstation",
            "Eine Einladung für deinen Mitspieler.",
            Action::StartHost,
        ),
        Page::Pause => (
            "05",
            "Kleine Pause",
            "Die Handschuhe liegen auf der Bank.",
            Action::Resume,
        ),
        Page::Journal => (
            "06",
            "Feldnotizen",
            "Aus Glütchens Expeditionsheft.",
            Action::Back,
        ),
        Page::Shop => (
            "07",
            "Werkbank",
            "Ausrüstung für den nächsten Schritt.",
            Action::Browse,
        ),
        Page::Industry => ("09","Versorgung","Forschung und Aufbau.",Action::IndustryNext),
        Page::Camp => (
            "08",
            "Im Feld",
            "Der nächste Fund wartet unterm Eis.",
            Action::Radio,
        ),
    };
    text(
        &mut c,
        p,
        &a,
        &format!("STATION  N° 01     /     FELDBUCH   {page_no}"),
        80.,
        78.,
        416.,
        17.,
        true,
        RUST,
    );
    text(
        &mut c,
        p,
        &a,
        title,
        77.,
        109.,
        439.,
        if s.page == Page::Settings { 53. } else { 66. },
        true,
        INK,
    );
    let subtitle = if access.is_some() && !s.notice.is_empty() { s.notice.as_str() } else { sub };
    text(&mut c, p, &a, subtitle, 81., 196., 435., 23., false, SECONDARY);
    let sticker = image(&mut c, p, &a, "glutchen-sticker", 443., 26., 99., 99.);
    c.entity(sticker).insert(Sticker);
    if access.as_ref().is_some_and(|a| a.busy) {
        text(&mut c,p,&a,"Vorgang läuft …",83.,335.,420.,25.,true,INK);
        focus.clear();
        return;
    }
    let initial = if s.page == Page::Home && access.as_ref().is_some_and(|a| a.can_continue) {
        Action::Continue
    } else { first };
    let restore = s.restore.take().unwrap_or(initial);
    let mut buttons = vec![];
    let mut field_focus = None;
    match s.page {
        Page::Home => {
            if let Some(access) = access.as_ref() {
                for (i,(key,label,icon,enabled)) in [
                    (Action::Continue, "Fortsetzen", "icon-back", access.can_continue),
                    (Action::Solo, "Neue Welt", "icon-solo", true),
                    (Action::Host, "Runde hosten", "icon-duo", access.can_host),
                    (Action::Invite, "Beitreten", "icon-duo", access.can_join_file),
                    (Action::Settings, "Einstellungen", "icon-settings", true),
                ].into_iter().enumerate() {
                    let e=action(&mut c,p,&a,key,label,icon,237.+i as f32*75.,
                                 i==0 && access.can_continue || i==1 && !access.can_continue,
                                 i as i32);
                    if !enabled || access.busy {
                        c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();
                    } else { buttons.push((key,e)); }
                }
            } else {
            for (i, (k, l, ico)) in [
                (Action::Solo, "Solo spielen", "icon-solo"),
                (Action::Host, "Runde hosten", "icon-duo"),
                (Action::Invite, "Einladung einlösen", "icon-duo"),
                (Action::Settings, "Einstellungen", "icon-settings"),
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
        Page::Invite => {
            if let Some(access) = access.as_ref() {
                field_focus=Some(edit(&mut c,p,&a,"Private Einladungsdatei",&s.address,245.,false));
                let hint=text(&mut c,p,&a,"Dateipfad, kein Zugangscode im Bild.",82.,355.,435.,19.,false,SECONDARY);
                c.entity(hint).insert(Hint);
                let join=action(&mut c,p,&a,Action::Join,"Beitreten","icon-duo",440.,true,1);
                if !access.can_join_file || access.busy || s.address.trim().is_empty() {
                    c.entity(join).insert(InteractionDisabled).remove::<TabIndex>();
                } else { buttons.push((Action::Join,join)); }
                buttons.push((Action::Back,action(&mut c,p,&a,Action::Back,"Zurück","icon-back",530.,false,2)));
            } else {
            let _ = edit(
                &mut c,
                p,
                &a,
                "Adresse der Station",
                &s.address,
                242.,
                false,
            );
            field_focus = Some(edit(&mut c, p, &a, "Einladungscode", &s.code, 345., true));
            let h = text(
                &mut c,
                p,
                &a,
                "8 Zeichen von deinem Mitspieler",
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
                    "Beitreten",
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
                    "Zurück",
                    "icon-back",
                    555.,
                    false,
                    3,
                ),
            ));
            }
        }
        Page::Settings => {
            text(
                &mut c,
                p,
                &a,
                "DARSTELLUNG",
                83.,
                251.,
                420.,
                18.,
                true,
                RUST,
            );
            if let (Some(_),Some(settings))=(access.as_ref(),settings.as_ref()) {
                let graphics=format!("Grafik: {}",settings.graphics.label());
                let volume=format!("Lautstärke: {} %",settings.master_volume_percent.min(100));
                for (i,(key,label,icon)) in [
                    (Action::Quiet,"Ruhige Bewegung: Aus","icon-settings"),
                    (Action::Graphics,graphics.as_str(),"icon-solo"),
                    (Action::MasterVolume,volume.as_str(),"icon-duo"),
                    (Action::Back,"Zurück","icon-back"),
                ].into_iter().enumerate() {
                    let e=action(&mut c,p,&a,key,label,icon,281.+i as f32*84.,false,i as i32);
                    buttons.push((key,e));
                }
            } else {
            for (i, (k, l, ico)) in [
                (Action::Quiet, "Ruhige Bewegung: Aus", "icon-settings"),
                (Action::Dusk, "Himmel: Eistag", "icon-solo"),
                (Action::Back, "Zurück", "icon-back"),
            ]
            .into_iter()
            .enumerate()
            {
                if k == Action::Dusk && access.is_some() { continue; }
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
        Page::Host => {
            image(&mut c, p, &a, "postcard-radio", 76., 235., 438., 123.);
            let e = edit(
                &mut c,
                p,
                &a,
                "Lokaler Port · leer für automatische Wahl",
                &s.port,
                365.,
                false,
            );
            c.entity(e).remove::<Address>().insert(Port);
            field_focus = Some(e);
            let e = text(
                &mut c,
                p,
                &a,
                "0 wählt einen freien Port.",
                82.,
                461.,
                432.,
                18.,
                false,
                SECONDARY,
            );
            c.entity(e).insert(Hint);
            buttons.push((
                Action::StartHost,
                action(
                    &mut c,
                    p,
                    &a,
                    Action::StartHost,
                    "Runde öffnen",
                    "icon-duo",
                    493.,
                    true,
                    1,
                ),
            ));
            buttons.push((
                Action::Back,
                action(
                    &mut c,
                    p,
                    &a,
                    Action::Back,
                    "Zurück",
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
                "Lichtung an der Basis"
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
                    "Pause öffnen",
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
                    "Zur Startseite",
                    "icon-back",
                    540.,
                    false,
                    1,
                ),
            ));
        }
        Page::Pause => {
            if let Some(access) = access.as_ref() {
                for (i,(key,label,icon,enabled)) in [
                    (Action::Resume,"Weitermachen","icon-back",true),
                    (Action::Shelf,"Werkbank","icon-settings",true),
                    (Action::Notes,"Feldnotizen","icon-solo",true),
                    (Action::Settings,"Einstellungen","icon-settings",true),
                    (Action::Save,"Speichern","icon-solo",access.can_save),
                    (Action::Leave,"Runde verlassen","icon-back",access.can_leave),
                ].into_iter().enumerate() {
                    let e=action_sized(&mut c,p,&a,key,label,icon,244.+i as f32*66.,i==0,i as i32,61.);
                    if !enabled || access.busy {
                        c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();
                    } else { buttons.push((key,e)); }
                }
            } else {
            for (i, (key, label, icon)) in [
                (Action::Resume, "Weitermachen", "icon-back"),
                (Action::Shelf, "Werkbank ansehen", "icon-settings"),
                (Action::Notes, "Feldnotizen lesen", "icon-solo"),
                (Action::Settings, "Einstellungen", "icon-settings"),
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
                }else{ text(&mut c,p,&a,"Noch keine bestätigten Spielstandsdaten.",83.,285.,421.,25.,false,INK); }
                buttons.push((Action::Industry,action_sized(&mut c,p,&a,Action::Industry,"Versorgung & Forschung","icon-settings",533.,true,0,50.)));
                buttons.push((Action::Back,action_sized(&mut c,p,&a,Action::Back,"Heft zuklappen","icon-back",587.,false,1,48.)));
            }else{
            image(&mut c, p, &a, "postcard-thaw", 76., 247., 438., 123.);
            text(
                &mut c,
                p,
                &a,
                "01   /   DIE ERSTE LICHTUNG",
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
                "Wo gestern Eis lag, steht heute ein Grashalm. Glütchen hat ihn ins Heft gezeichnet.",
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
                    "Heft zuklappen",
                    "icon-back",
                    558.,
                    true,
                    0,
                ),
            ));
            }
        }
        Page::Industry => {
            if let Some(data)=industry.as_ref() {
                let e=text(&mut c,p,&a,&data.summary,83.,242.,426.,19.,false,INK);c.entity(e).insert(IndustryValue::Summary);
                if !data.options.is_empty() {
                    s.industry_index=s.industry_index.min(data.options.len()-1);
                    let option=&data.options[s.industry_index];
                    text(&mut c,p,&a,&option.title,83.,323.,426.,27.,true,INK);
                    let e=text(&mut c,p,&a,&option.detail,83.,364.,426.,19.,false,INK);c.entity(e).insert(IndustryValue::Detail);
                    let e=text(&mut c,p,&a,&option.availability,83.,417.,426.,18.,false,SECONDARY);c.entity(e).insert(IndustryValue::Availability);
                    let caption=match option.command {ForestIndustryCommand::ConfirmOffer{..}|ForestIndustryCommand::ConfirmStation{..}=>"Kauf bestätigen",
                        ForestIndustryCommand::PurchaseRank{..}=>"Rang erforschen", ForestIndustryCommand::AssignRobot{..}=>"Route zuweisen", ForestIndustryCommand::PauseRobot{paused:true,..}=>"Pausieren", ForestIndustryCommand::PauseRobot{paused:false,..}=>"Fortsetzen", ForestIndustryCommand::CancelRobot{..}=>"Auftrag beenden",_=>"Angebot prüfen"};
                    let e=action_sized(&mut c,p,&a,Action::IndustryOrder,caption,"icon-settings",463.,true,0,55.);
                                        if let Some(world)=data.world.filter(|_|option.enabled) {
                        c.entity(e).insert(IndustryButtonBinding{world,command:option.command});buttons.push((Action::IndustryOrder,e));
                    }else{c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}
                    let e=action_sized(&mut c,p,&a,Action::IndustryNext,"Weiterblättern","icon-solo",522.,false,1,55.);
                    if data.options.len()>1 {buttons.push((Action::IndustryNext,e));}else{c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}
                }else{text(&mut c,p,&a,"Noch keine bestätigten Angebote.",83.,335.,426.,23.,false,INK);}
            }else{text(&mut c,p,&a,"Keine bestätigte Versorgungs- oder Forschungsautorität.",83.,286.,426.,23.,false,INK);}
            buttons.push((Action::Back,action_sized(&mut c,p,&a,Action::Back,"Zurück","icon-back",582.,false,2,55.)));
        }
        Page::Shop => {
            if let Some(item) = data.catalog.get(s.catalog_index) {
                image(&mut c, p, &a, "postcard-field", 76., 242., 438., 123.);
                c.spawn((
                    ChildOf(p),
                    Pickable::IGNORE,
                    ImageNode::new(server.load(item.illustration.clone())),
                    pos(107., 248., 105., 105.),
                ));
                text(&mut c, p, &a, &item.name, 233., 259., 273., 26., true, INK);
                text(
                    &mut c,
                    p,
                    &a,
                    &item.price_label,
                    234.,
                    313.,
                    251.,
                    20.,
                    true,
                    RUST,
                );
                text(
                    &mut c,
                    p,
                    &a,
                    &item.caption,
                    83.,
                    376.,
                    426.,
                    21.,
                    false,
                    INK,
                );
                text(
                    &mut c,
                    p,
                    &a,
                    if s.notice.is_empty() {
                        &item.availability_label
                    } else {
                        &s.notice
                    },
                    83.,
                    425.,
                    425.,
                    18.,
                    false,
                    SECONDARY,
                );
                let e = action(
                    &mut c,
                    p,
                    &a,
                    Action::Order,
                    item.action_label.text(),
                    "icon-settings",
                    460.,
                    true,
                    0,
                );
                if !item.available {
                    c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();
                } else {
                    buttons.push((Action::Order, e));
                }
            }
            let browse = action(&mut c,p,&a,Action::Browse,"Weiterblättern","icon-solo",528.,false,1);
            if data.catalog.len() < 2 {
                c.entity(browse).insert(InteractionDisabled).remove::<TabIndex>();
            } else {
                buttons.push((Action::Browse,browse));
            }
            buttons.push((
                Action::Back,
                action(
                    &mut c,
                    p,
                    &a,
                    Action::Back,
                    "Zurück",
                    "icon-back",
                    594.,
                    false,
                    2,
                ),
            ));
        }
    }
    text(
        &mut c,
        p,
        &a,
        if s.page == Page::Shop {
            ""
        } else if s.page == Page::Home {
            "TAB   AUSWÄHLEN     ·     ENTER   ÖFFNEN"
        } else {
            "ESC   ZURÜCK      ·      TAB   WEITER"
        },
        83.,
        642.,
        432.,
        16.,
        true,
        SECONDARY,
    );
    if let Some(e) = field_focus.or_else(|| {
        buttons.iter().find(|(k, _)| *k == restore).or_else(|| buttons.first()).map(|p| p.1)
    }) {
        focus.set(e, FocusCause::Navigated);
    } else {
        focus.clear();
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
    data: Res<BookData>,
    access: Option<Res<ForestBookAccess>>,
    mut hints: Query<(&mut Text, &mut TextColor), With<Hint>>,
    mut err: Query<&mut Visibility, With<ErrRing>>,
) {
    if s.hidden || !matches!(s.page, Page::Invite | Page::Host) {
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
            let valid = a.can_join_file && !a.busy && !s.address.trim().is_empty();
            for (e,_,off) in btn.iter().filter(|(_,key,_)| **key == Action::Join) {
                if off == valid {
                    if valid { c.entity(e).remove::<InteractionDisabled>().insert(TabIndex(1)); }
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
        let host_allowed=access.as_ref().is_none_or(|a|a.can_host);
        let valid = host_allowed && port_number(&s.port).is_some() && !access.as_ref().is_some_and(|a| a.busy);
        for (mut h, mut color) in &mut hints {
            let msg = if !host_allowed {
                "Host in diesem lokalen Profil nicht verfuegbar."
            } else if valid {
                "0 wählt einen freien Port."
            } else {
                "Port ungültig · Erlaubt sind 0 bis 65535."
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
                        .insert(TabIndex(1));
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
            "Noch kein gültiger Code · 8 Zeichen nötig"
        } else if code_valid(&s.code) && s.address.trim().is_empty() {
            "Die Adresse der Station fehlt noch."
        } else if code_valid(&s.code) && !draft_ready(&s, &data) {
            "Adresse für diesen Zugang nicht gültig."
        } else if draft_ready(&s, &data) {
            "Einladung vollständig · bereit zum Prüfen."
        } else {
            "8 Zeichen von deinem Mitspieler"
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
fn style(
    a: Res<Art>,
    s: Res<FieldState>,
    focus: Res<InputFocus>,
    mut buttons: Query<(
        Has<Primary>,
        &Hovered,
        Has<Pressed>,
        Has<InteractionDisabled>,
        &mut ImageNode,
    ), With<Action>>,
    mut rings: Query<(&Ring, &mut Visibility)>,
    mut captions: Query<(&OptionLabel, &mut Text)>,
) {
    for (primary, hover, press, off, mut img) in &mut buttons {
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
    for (r, mut v) in &mut rings {
        v.set_if_neq(if focus.get() == Some(r.0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (k, mut t) in &mut captions {
        let label = match k.0 {
            Action::Quiet => {
                if s.quiet {
                    "Ruhige Bewegung: Ein"
                } else {
                    "Ruhige Bewegung: Aus"
                }
            }
            Action::Dusk => {
                if s.dusk {
                    "Himmel: Aprikosenabend"
                } else {
                    "Himmel: Eistag"
                }
            }
            _ => continue,
        };
        if t.0 != label {
            t.0 = label.into();
        }
    }
}
fn animate(t: Res<Time>, s: Res<FieldState>, mut q: Query<&mut UiTransform, With<Sticker>>) {
    for mut tr in &mut q {
        let angle = if s.quiet {
            0.
        } else {
            (t.elapsed_secs() * 1.4).sin() * 0.017
        };
        tr.rotation = Rot2::radians(angle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
