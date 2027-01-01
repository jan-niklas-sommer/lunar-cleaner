//! Read-only fleet instruments. Lunex supplies the safe rectangle for every card.
use super::*;
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot};
use crate::{locale::Language,cozy_menu::brand};
#[path="hud_locale.rs"]
mod hud_locale;

const INK: Color = brand::INK;
const PAPER: Color = Color::srgb_u8(255, 242, 207);
const GOLD: Color = Color::srgb_u8(249, 194, 115);
const MINT: Color = Color::srgb_u8(168, 229, 199);
const RUST: Color = brand::IVORY_ACCENT;

#[derive(Component)]
pub(super) struct Viewport;
#[derive(Component)]
pub(super) struct Safe;
#[derive(Component, Clone, Copy)]
pub(super) enum Dock {
    Wallet,
    Instrument,
    Guide,
    Message,
    Garage,
}
/// The legacy route owns the on-foot guide/wallet. The native fieldbook
/// owns that presentation on the modern route; its Fleet cards are visible
/// only when seated or in the garage. Use one guard for both hiding and paint.
fn fleet_cards_active(legacy:bool,driven:bool,menu:bool)->bool{
    legacy||driven||menu
}
impl Dock {
    fn visible(self,legacy:bool,driven:bool,menu:bool,shop:bool,has_message:bool)->bool{
        !shop&&fleet_cards_active(legacy,driven,menu)&&match self{
            Self::Garage=>menu,
            Self::Instrument=>!menu&&driven,
            Self::Message=>!menu&&has_message,
            _=>!menu,
        }
    }
    fn size(self) -> Vec2 {
        match self {
            Self::Wallet => Vec2::new(252., 109.),
            Self::Instrument => Vec2::new(344., 108.),
            Self::Guide => Vec2::new(880., 69.),
            Self::Message => Vec2::new(634., 46.),
            Self::Garage => Vec2::new(884., 562.),
        }
    }
}
#[derive(Component)]
pub(super) enum Label {
    Wallet,
    Area,
    Speed,
    Name,
    Meter,
    Guide,
    Keys,
    Message,
    Account,
    Action,
    Selection,
    Comparison,
    Status(usize),
    // Existing static garage rows now have presentation-only labels so an
    // actual language selection can refresh them in place.
    GarageTitle,GarageHeader(usize),TierName(usize),TierDevice(usize),TierWidth(usize),TierArea(usize),TierPrice(usize),
}
impl Label{fn static_garage(&self)->bool{matches!(self,Self::GarageTitle|Self::GarageHeader(_)|Self::TierName(_)|Self::TierDevice(_)|Self::TierWidth(_)|Self::TierArea(_)|Self::TierPrice(_))}}
#[derive(Default)]
pub(super) struct LanguagePaintCache{open:bool,language:Option<Language>}
#[derive(Component)]
pub(super) enum Tint {
    Battery,
    Tier(usize),
}
/// Same selection rule as the main menu: the chosen row carries the painted
/// plaque, all others are lettering on the dark sheet.
const fn tier_row(label:&Label)->Option<usize>{
    match label{
        Label::TierName(i)|Label::TierDevice(i)|Label::TierWidth(i)|Label::TierArea(i)|Label::TierPrice(i)|Label::Status(i)=>Some(*i),
        _=>None,
    }
}
fn tier_ink(label:&Label,selected:bool)->Color{
    match (label,selected){
        (Label::TierDevice(_),true)=>brand::IVORY_TEXT,
        (Label::TierPrice(_),true)=>brand::IVORY_ACCENT,
        (_,true)=>brand::INK,
        (Label::TierDevice(_),false)=>brand::MUTED,
        (Label::TierPrice(_),false)=>brand::WARM,
        (_,false)=>brand::CREAM,
    }
}
fn plaque(assets:&AssetServer)->ImageNode{
    let shape=brand::Plaque::Long;
    ImageNode::new(assets.load(shape.path())).with_mode(shape.mode())
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        ..default()
    }
}

fn panel(c: &mut Commands, dock: Dock, color: Color) -> Entity {
    let v = dock.size();
    c.spawn((
        dock,
        Pickable::IGNORE,
        Visibility::Hidden,
        GlobalZIndex(10),
        BackgroundColor(color),
        Node {
            border_radius: BorderRadius::all(px(20.)),
            ..rect(0., 0., v.x, v.y)
        },
    ))
    .id()
}

fn swatch(c: &mut Commands, p: Entity, box_: [f32; 4], color: Color) -> Entity {
    let [x, y, w, h] = box_;
    c.spawn((
        ChildOf(p),
        Pickable::IGNORE,
        BackgroundColor(color),
        Node {
            border_radius: BorderRadius::all(px(11.)),
            ..rect(x, y, w, h)
        },
    ))
    .id()
}
struct Fonts {
    bold: Handle<Font>,
    display: Handle<Font>,
    regular: Handle<Font>,
}
impl Fonts {
    #[allow(clippy::too_many_arguments)]
    fn line(
        &self,
        c: &mut Commands,
        p: Entity,
        label: Option<Label>,
        value: &str,
        bounds: [f32; 3],
        size: f32,
        bold: bool,
        color: Color,
    ) {
        let [x, y, w] = bounds;
        // Only window titles are this large; they share the menu's display face.
        let face = if bold && size >= 30. {
            &self.display
        } else if bold {
            &self.bold
        } else {
            &self.regular
        };
        let mut line = c.spawn((
            ChildOf(p),
            Pickable::IGNORE,
            Text::new(value),
            TextLayout::no_wrap(),
            TextFont {
                font: face.clone().into(),
                ..TextFont::from_font_size(size)
            },
            TextColor(color),
            Node {
                overflow: Overflow::clip(),
                ..rect(x, y, w, size * 1.5)
            },
        ));
        if let Some(key) = label {
            line.insert(key);
        }
    }
}

pub(super) fn setup(mut c: Commands, assets: Res<AssetServer>, f: Res<Fleet>) {
    c.spawn((
        Viewport,
        UiLayoutRoot::new_2d(),
        Dimension::from((1280., 720.)),
        Pickable::IGNORE,
    ))
    .with_child((
        Safe,
        UiLayout::boundary()
            .pos1(Ab(16.))
            .pos2(Rl(100.) - Ab(16.))
            .pack(),
        Pickable::IGNORE,
    ));
    let font = Fonts {
        bold: assets.load(brand::FONT_ACTION),
        display: assets.load(brand::FONT_DISPLAY),
        regular: assets.load(brand::FONT_BODY),
    };
    let art = |c: &mut Commands, p: Entity, key: &str, node: Node| {
        c.spawn((
            ChildOf(p),
            Pickable::IGNORE,
            node,
            ImageNode::new(assets.load(format!("ui/alw/hud/{key}.png"))),
        ));
    };
    let p = panel(&mut c, Dock::Wallet, Color::NONE);
    art(&mut c, p, "price", rect(0., 57., 232., 52.));
    art(&mut c, p, "pouch", rect(0., 0., 252., 59.));
    font.line(
        &mut c,
        p,
        None,
        "WALDPLANET    /    KONTO",
        [64., 12., 170.],
        11.,
        true,
        INK,
    );
    font.line(
        &mut c,
        p,
        Some(Label::Wallet),
        "",
        [64., 22., 170.],
        22.,
        true,
        INK,
    );
    font.line(
        &mut c,
        p,
        Some(Label::Area),
        "",
        [51., 73., 166.],
        14.,
        true,
        RUST,
    );
    let p = panel(&mut c, Dock::Instrument, Color::NONE);
    art(&mut c, p, "vehicle", rect(0., 0., 344., 108.));
    font.line(
        &mut c,
        p,
        Some(Label::Speed),
        "",
        [60., 31., 62.],
        24.,
        true,
        INK,
    );
    font.line(&mut c, p, None, "km/h", [61., 62., 57.], 13., true, RUST);
    font.line(
        &mut c,
        p,
        Some(Label::Name),
        "",
        [128., 25., 190.],
        18.,
        true,
        INK,
    );
    font.line(
        &mut c,
        p,
        Some(Label::Meter),
        "",
        [128., 49., 190.],
        15.,
        true,
        brand::IVORY_TEXT,
    );
    let bar = swatch(&mut c, p, [128., 76., 150., 7.], MINT);
    c.entity(bar).insert(Tint::Battery);
    let p = panel(&mut c, Dock::Guide, Color::NONE);
    c.entity(p).insert(plaque(&assets));
    font.line(
        &mut c,
        p,
        Some(Label::Guide),
        "",
        [76., 12., 772.],
        17.,
        true,
        INK,
    );
    font.line(
        &mut c,
        p,
        Some(Label::Keys),
        "",
        [76., 35., 772.],
        15.,
        false,
        brand::IVORY_TEXT,
    );
    let p = panel(&mut c, Dock::Message, Color::NONE);
    c.entity(p).insert(plaque(&assets));
    font.line(
        &mut c,
        p,
        Some(Label::Message),
        "",
        [56., 11., 556.],
        17.,
        true,
        RUST,
    );

    let p = panel(&mut c, Dock::Garage, Color::NONE);
    c.entity(p).insert(ImageNode::new(assets.load(brand::SHEET_NIGHT)).with_mode(brand::sheet_mode()));
    font.line(
        &mut c,
        p,
        Some(Label::GarageTitle),
        if f.unified {"Feldservice"} else {"Fahrzeughalle"},
        [106., 22., 342.],
        30.,
        true,
        PAPER,
    );
    font.line(
        &mut c,
        p,
        Some(Label::Account),
        "",
        [535., 31., 313.],
        19.,
        true,
        GOLD,
    );
    for (i,(x, w, s)) in [
        (31., 232., "STUFE   /   FAHRZEUG"),
        (309., 96., "SPUR"),
        (412., 114., "MAX. FLÄCHE"),
        (553., 114., "PREIS"),
        (696., 154., if f.unified {"BESITZ"} else {"GARAGE"}),
    ].into_iter().enumerate() {
        font.line(&mut c, p, Some(Label::GarageHeader(i)), s, [x, 74., w], 13., true, MINT);
    }
    for (i, tier) in f.profiles.tiers.iter().enumerate() {
        let row = swatch(&mut c,p,[22.,99.+i as f32*64.,840.,59.],Color::NONE);
        // The plaque's own silhouette + digit give the selected state even
        // without colour perception. This is not a fake mouse purchase button.
        c.entity(row).insert((Tint::Tier(i),plaque(&assets).with_color(Color::NONE)));
        swatch(&mut c,row,[16.,14.,27.,31.],brand::EDGE);
        font.line(&mut c,row,None,&(i+1).to_string(),[23.,16.,20.],19.,true,brand::CREAM);
        // IDs come from the frozen real garage catalogue, not filenames read
        // as vehicle choices. Only the approved stable five have ALW art.
        let icon=brand::approved_icon_path(&tier.id,96).or_else(||{
            let old=match tier.id.as_str(){
                "g_klasse"|"cessna"|"unimog"|"hovercraft"=>tier.id.as_str(),
                "ufo"=>"raumschiff", // actual historical five-tier HUD alias; not a new game ID
                _=>return None,
            };
            Some(format!("studio/cozy/icons/equipment/raster/{old}-48.png"))
        });
        if let Some(path)=icon{
            c.spawn((ChildOf(row),Pickable::IGNORE,rect(48.,2.,53.,53.),ImageNode::new(assets.load(path))));
        }
        font.line(
            &mut c,
            row,
            Some(Label::TierName(i)),
            &tier.name,
            [111., 9., 173.],
            19.,
            true,
            brand::CREAM,
        );
        font.line(
            &mut c,
            row,
            Some(Label::TierDevice(i)),
            &tier.device,
            [111., 32., 174.],
            14.,
            false,
            brand::MUTED,
        );
        font.line(
            &mut c,
            row,
            Some(Label::TierWidth(i)),
            &if tier.can_heat() {
                format!("{:.1} m", tier.width_m).replace('.', ",")
            } else {
                "–".into()
            },
            [293., 17., 93.],
            18.,
            true,
            brand::CREAM,
        );
        font.line(
            &mut c,
            row,
            Some(Label::TierArea(i)),
            &format!("{:.0} m²/s",tier.area_m2_s()),
            [396., 17., 135.],
            18.,
            true,
            brand::CREAM,
        );
        font.line(
            &mut c,
            row,
            Some(Label::TierPrice(i)),
            &format!("{:.2} €",tier.price),
            [537., 17., 133.],
            18.,
            true,
            brand::WARM,
        );
        font.line(
            &mut c,
            row,
            Some(Label::Status(i)),
            "",
            [676., 17., 146.],
            17.,
            true,
            brand::CREAM,
        );
    }
    font.line(
        &mut c,
        p,
        Some(Label::Selection),
        "",
        [40., 427., 804.],
        17.,
        true,
        PAPER,
    );
    font.line(&mut c,p,Some(Label::Comparison),"",[40.,453.,804.],15.,false,MINT);
    let action=swatch(&mut c,p,[34.,484.,816.,50.],Color::NONE);
    c.entity(action).insert(plaque(&assets));
    font.line(
        &mut c,
        p,
        Some(Label::Action),
        "",
        [96., 496., 730.],
        17.,
        true,
        INK,
    );
}

fn notice(f: &Fleet, play: &authority::Presentation, pilot: &Pilot, ready: bool) -> String {
    if play.fatal_visual {
        return play.status.to_owned();
    }
    if !ready {
        return "Wald und Schneedecke werden geladen …".into();
    }
    if f.recall > 0. {
        return format!(
            "Rückkehr zur Basis   ·   {:.0} %",
            100. * f.recall / f.profiles.station_recall_s
        );
    }
    if !f.msg.is_empty() {
        if f.gamepad {
            return f
                .msg
                .replace("R halten", "Select halten")
                .replace("R zur Basis", "Select zur Basis")
                .replace("L zum Laden", "Steuerkreuz hoch zum Laden")
                .replace("Strg", "LB")
                .replace("R für Rückholung", "Select für Rückholung");
        }
        return f.msg.clone();
    }
    if !pilot.captured && !f.menu {
        return if f.gamepad {
            "Linken Stick bewegen, um fortzufahren"
        } else {
            "Ins Spiel klicken, um fortzufahren"
        }
        .into();
    }
    if f.driven && !f.menu {
        let t = &f.profiles.tiers[f.index.unwrap_or(f.choice)];
        if t.can_heat() && f.altitude > t.work_altitude_m && f.work.mode != Mode::Off {
            return format!("Zum Heizen auf höchstens {:.1} m sinken", t.work_altitude_m)
                .replace('.', ",");
        }
    } else if !f.menu {
        return play.status.to_owned();
    }
    String::new()
}

/// Only the actual same confirmed wallet/paid Fleet can provide a
/// selected next-tier price ETA. This is financial, not a berth permit;
/// any actual service obstacle remains independently visible in Selection.
fn selected_price_eta(f:&Fleet,a:&FleetAvailability,session:Option<&NativeSessionPlay>,
    owner:Option<&crate::global_extended_owner::ExtendedSessionOwner>,language:Option<Language>)->Option<String>{
    use crate::global_progress_stats::{Eta,Scope};
    let row=a.tiers.get(a.selected)?;
    if !matches!(row.ownership,TierAvailability::Buy|TierAvailability::Funds){return None;}
    let (session,owner)=(session?,owner?);
    if session.bridge.extended_world_identity()!=Some(owner.world_identity())||owner.fault().is_some(){return None;}
    let profile=owner.fleet_profile()?;
    let research=owner.paid_fleet_machine_factors().ok()?;
    let proof=f.garage_ledger().ok()?;
    if proof.owned()[a.selected]||!proof.matches_researched_profile(profile,research)
        ||profile.tiers.get(a.selected)?.price.to_bits()!=row.price.to_bits(){return None;}
    let report=owner.progress_report(&session.bridge,Scope::Team,None,Some(row.price)).ok()?;
    if language==Some(Language::En){return Some(hud_locale::price_eta(report.team_next_purchase_eta));}
    Some(match report.team_next_purchase_eta{
        Eta::Complete=>"Preis gedeckt".into(),
        Eta::Estimate{seconds} if seconds.is_finite()&&seconds>=0.=>{
            if seconds<60.{format!("Preis ~{seconds:.0} s")}else{format!("Preis ~{:.1} min",seconds/60.)}
        }
        Eta::Waiting=>"Preis-ETA: Messung".into(),Eta::Stopped=>"Preis-ETA: Stillstand".into(),
        Eta::Unstable=>"Preis-ETA: schwankt".into(),_=>"Preis-ETA offen".into(),
    })
}
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn paint(
    f: Option<Res<Fleet>>,
    play: PlayRead,
    pilot: Res<Pilot>,
    world: Res<WorldView>,
    stream: Res<GlobalStreamRender>,
    paid_rows:(Option<Res<crate::native_industry_scene::IndustryPresentation>>,Option<Res<crate::native_robots::RobotPresentation>>),
    window: Single<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mut viewport: Single<&mut Dimension, (With<Viewport>, Without<Safe>)>,
    safe: Single<&Dimension, With<Safe>>,
    old: Query<&ChildOf, With<GlobalHud>>,
    mut original: Query<&mut Node, (Without<Dock>, Without<Tint>)>,
    mut cards: Query<(&Dock, &mut Node, &mut Visibility, &mut UiTransform), Without<Tint>>,
    mut tints: Query<(&Tint, &mut Node, &mut BackgroundColor,Option<&mut ImageNode>), Without<Dock>>,
    mut lines: Query<(&Label, &mut Text, &mut TextColor)>,
    mut progression:(Option<Res<NativeSessionPlay>>,Option<Res<crate::global_extended_owner::ExtendedSessionOwner>>,
        Option<Res<crate::native_fleet::NativeFleetFrame>>,Option<Res<crate::global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>>,
        Option<Res<crate::cozy_menu::ForestBookLanguage>>,Local<LanguagePaintCache>,Option<Res<ControlSettings>>),
) {
    let (Some(f),Some(play)) = (f,play.view()) else {
        for (_, _, mut vis, _) in &mut cards { vis.set_if_neq(Visibility::Hidden); }
        *progression.5=LanguagePaintCache::default();return;
    };
    // The historical on-foot help/shop is a separate visible owner.
    if play.legacy {
        for parent in &old {
            if let Ok(mut n) = original.get_mut(parent.parent()) {
                let display = if play.shop {
                    Display::Flex
                } else {
                    Display::None
                };
                if n.display != display {
                    n.display = display;
                }
            }
        }
    }
    let size = Vec2::new(window.width(), window.height()) / scale.0.max(0.01);
    if size.min_element() <= 0. {
        *progression.5=LanguagePaintCache::default();return;
    }
    // Keep Lunex's actual safe-area root current even when none of our
    // cards are visible. A resize on foot must be reflected on opening.
    if ***viewport != size {
        ***viewport = size;
    }
    if !fleet_cards_active(play.legacy,f.driven,f.menu) {
        // All the native on-foot Fleet cards have always been hidden. Only
        // enforce visibility here; don't build their notices/price labels,
        // alter tints or lay them out. The actual fieldbook/HUD still owns
        // native on-foot help, controls and notifications. No stale render
        // cache survives a reopen: the active path paints all current rows,
        // including the static garage language on the very next entry.
        for (_, _, mut vis, _) in &mut cards { vis.set_if_neq(Visibility::Hidden); }
        *progression.5=LanguagePaintCache::default();
        return;
    }
    // Historical/preview paths never change their old German labels even if
    // an unrelated Resource exists. The native fieldbook has one actual
    // current local language choice, not a Fleet-specific preference.
    let language=if play.legacy{None}else{progression.4.as_deref().map(|l|l.0)};
    let english=language==Some(Language::En);
    // The historical controller calls control_authority with None even if a
    // settings resource is present. The native controller actually reads the
    // optional settings resource and gates the permitted device.
    let hints=hud_locale::MappedHints::current(play.legacy,progression.6.as_deref(),
        f.gamepad,language.unwrap_or_default());
    let refresh_static=f.menu&&(!progression.5.open||progression.5.language!=language);
    // A nonlegacy presentation without its optional actual language uses
    // German on the next real menu open as well. Historical layouts retain
    // their exact originally spawned captions.
    let static_language=(!play.legacy).then_some(language.unwrap_or_default());
    *progression.5=LanguagePaintCache{open:f.menu,language};
    let extent = Vec2::new(safe.x, safe.y);
    let margin = if extent.min_element() > 0. {
        ((size - extent) * 0.5).clamp(Vec2::ZERO, Vec2::splat(32.))
    } else {
        Vec2::splat(16.)
    };
    let usable = size - 2. * margin;
    let zoom = (usable.x / 884.).min(usable.y / 665.).clamp(0.1, 1.65);
    let ready=f.ready && stream.observers_ready() && play.snow_ready;
    let mapped_notice=hints.as_ref().and_then(|h|hud_locale::mapped_notice(&f,&play,&pilot,ready,h));
    let msg=mapped_notice.unwrap_or_else(||if english{hud_locale::notice(&f,&play,&pilot,ready)}else{notice(&f,&play,&pilot,ready)});
    for (d, mut node, mut vis, mut transform) in &mut cards {
        let show=d.visible(play.legacy,f.driven,f.menu,play.shop,!msg.is_empty());
        vis.set_if_neq(if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if !show {
            continue;
        }
        let unscaled = d.size();
        let card = unscaled * zoom;
        let pos = match d {
            Dock::Wallet => margin,
            Dock::Instrument => Vec2::new(size.x - margin.x - card.x, margin.y),
            Dock::Garage => (size - card) * 0.5,
            Dock::Guide => Vec2::new((size.x - card.x) * 0.5, size.y - margin.y - card.y),
            Dock::Message => Vec2::new((size.x - card.x) * 0.5, margin.y + 115. * zoom),
        } + (card - unscaled) * 0.5;
        let xy = (px(pos.x.round()), px(pos.y.round()));
        if (node.left, node.top) != xy {
            (node.left, node.top) = xy;
        }
        transform.set_if_neq(UiTransform::from_scale(Vec2::splat(zoom)));
    }
    if play.shop {
        *progression.5=LanguagePaintCache::default();return;
    }
    let i = f.index.unwrap_or(f.choice);
    let t = &f.profiles.tiers[i];
    let choice = &f.profiles.tiers[f.choice];
    // Evaluate the physical selected-pad preview only while the real menu
    // is open. Ownership and wallet are borrowed from the actual live state.
    let paid=crate::native_fleet::PaidObstacles::new(paid_rows.0.as_deref(),paid_rows.1.as_deref());
    let availability=(!play.legacy&&f.unified&&f.menu).then(||{
        if f.hd_wood_world().is_some(){
            // Actual selected HD offers are the last positively confirmed
            // quote from this same owner's before-stream control frame. The
            // current stream tick has advanced since that query; never fake
            // readiness by querying an old HD prefix as if it were current.
            if let Some(quote)=progression.2.as_deref().zip(progression.0.as_deref()).and_then(|(gate,actual)|
                gate.confirmed_hd_quote(actual,&f,&pilot,&world,&stream,f.choice,progression.3.as_deref())) {return quote;}
        }
        // Bound HD with no valid quote resolves this old wrapper to Loading;
        // the actual unbound historical case takes the unchanged old path.
        f.availability(&world,&pilot,play.economy,play.frost,paid.query(),!play.fatal_visual,
            f.ready&&stream.observers_ready()&&play.snow_ready,play.foot_grounded)
    });
    let price_eta=availability.as_ref().and_then(|a|selected_price_eta(&f,a,progression.0.as_deref(),progression.1.as_deref(),language));
    let energy_free=f.profiles.energy_free_players();
    let flight=f.driven&&f.arcade_aircraft(i);
    let throttle=f.aircraft.map_or(0.,|s|s.throttle);
    let fraction=if energy_free{0.}else{(f.garage.battery[i]/f.research_machine.capacity_kwh(t)).clamp(0.,1.)};
    for (k, mut node, mut bg,image) in &mut tints {
        let color = match k {
            Tint::Tier(j) => {
                if let Some(mut image)=image{
                    let tint=if *j==f.choice{Color::WHITE}else{Color::NONE};
                    if image.color!=tint{image.color=tint;}
                }
                Color::NONE
            }
            Tint::Battery => {
                let display=if energy_free&&!flight{Display::None}else{Display::Flex};
                if node.display!=display{node.display=display;}
                let width = px(150. * if flight {throttle as f32} else {fraction as f32});
                if node.width != width {
                    node.width = width;
                }
                if f.work.active { GOLD } else { MINT }
            }
        };
        if bg.0 != color {
            bg.0 = color;
        }
    }
    let key = |kb: &'static str, pad: &'static str| if f.gamepad { pad } else { kb };
    let wallet = if english{hud_locale::wallet(&play)}else if play.economy.sandbox() {
        "Freies Spiel".into()
    } else {
        format!("{:.2} €", play.economy.balance()).replace('.', ",")
    };
    let english_choice=(english&&f.menu).then(||hud_locale::model_name(choice,Language::En));
    for (k, mut text, mut ink) in &mut lines {
        if let Some(row)=tier_row(k){ink.set_if_neq(TextColor(tier_ink(k,row==f.choice)));}
        if k.static_garage(){
            // No per-frame formatting of immutable rows. Reopening or an
            // actual language change refreshes them from the real profile.
            if refresh_static{if let Some(value)=static_language.and_then(|lang|hud_locale::static_value(k,&f,lang)){
                if text.0!=value{text.0=value;}
            }}
            continue;
        }
        let garage = matches!(
            k,
            Label::Status(_) | Label::Selection | Label::Comparison | Label::Action | Label::Account
        );
        if garage != f.menu {
            continue;
        }
        let mapped=hints.as_ref().and_then(|h|hud_locale::mapped_value(k,&f,&play,availability.as_ref(),h));
        let value=if let Some(value)=mapped{value}else if english{
            hud_locale::value(k,&f,&play,availability.as_ref(),price_eta.as_deref(),fraction,&msg,english_choice.as_deref().unwrap_or(""),&wallet)
        }else{match k {
            Label::Wallet=>wallet.clone(),
            Label::Area if f.driven && i==PLANE=>format!("{:.0} m geflogen", f.travel),
            Label::Area if f.driven && !t.can_heat()=>format!("{:.0} m gefahren", f.travel),
            Label::Area=>format!("{:.1} m² schneefrei",play.economy.area()).replace('.',","),
            Label::Account=>format!("Spielkonto     {wallet}"),
            Label::Speed=>format!("{:.0}",f.speed.abs()*3.6),
            Label::Name=>format!("{} · {}",t.name,if f.charging{"Lädt"}else if t.can_heat(){f.work.mode.name()}else{"Fahrt"}),
            Label::Meter if flight=>format!("Gas {:.0} % | {:.1} m",100.*throttle,f.altitude).replace('.',","),
            Label::Meter if energy_free && !t.can_heat()=>format!("{:.0} m Strecke",f.travel),
            Label::Meter if energy_free=>format!("Ist {:.1} m²/s",if f.work.active{f.rate}else{0.}).replace('.',","),
            Label::Meter if !t.can_heat()=>format!("Akku {:.0} %   ·   {:.1} kWh",100.*fraction,f.garage.battery[i]).replace('.',","),
            Label::Meter=>format!("Akku {:.0} %   ·   Ist {:.1} m²/s",100.*fraction,if f.work.active {f.rate}else{0.}).replace('.',","),
            Label::Message=>msg.clone(),
            Label::Status(j) if availability.is_some()=>{
                let a=availability.as_ref().unwrap();let row=a.tiers[*j];
                match row.ownership {
                    TierAvailability::Owned if f.driven&&f.index==Some(*j)=>"Im Einsatz".into(),
                    TierAvailability::Owned if energy_free=>"Besitz".into(),
                    TierAvailability::Owned=>format!("Besitz / {:.0}%",100.*(row.battery_kwh/row.capacity_kwh).clamp(0.,1.)),
                    TierAvailability::Buy=>"Kaufbar".into(),
                    TierAvailability::Predecessor=>"Gesperrt".into(),
                    TierAvailability::Funds=>"Zu teuer".into(),
                    TierAvailability::Unavailable=>"Nicht aktiv".into(),
                }
            },
            Label::Status(j)=>if f.driven&&f.index==Some(*j){"Im Einsatz"}
                else if f.garage.owned[*j]{"Startklar"}
                else if *j>0&&!f.garage.owned[*j-1]{"Gesperrt"}else{"Zum Kauf"}.into(),
            Label::Selection if !msg.is_empty()=>msg.clone(),
            Label::Selection if availability.is_some()=>{
                let a=availability.as_ref().unwrap();let row=a.tiers[a.selected];
                let authored=match a.authored{AuthoredGarageAvailability::NoRegisteredStation=>"Keine gebaute Garage"};
                let access=if a.selected_pad!=FieldService::Ready {a.selected_pad.label()}
                    else{match row.ownership {
                        TierAvailability::Predecessor=>"Vorherige Stufe fehlt",TierAvailability::Funds=>"Guthaben reicht nicht",
                        TierAvailability::Unavailable=>"Fahrzeuge nicht aktiv",_=>"Feldservice bereit"}};
                if row.ownership==TierAvailability::Owned&&energy_free {format!("{} | Besitz | {} | {}",choice.name,access,authored)}
                else if row.ownership==TierAvailability::Owned {format!("{} | Akku {:.1}/{:.1} kWh | {} | {}",choice.name,row.battery_kwh,row.capacity_kwh,access,authored)}
                else{format!("{} | {:.2} EUR | {} | {}",choice.name,row.price,access,authored)}
            },
            Label::Selection if energy_free && !choice.can_heat()=>format!("{}    ·    Nur Transport    ·    Höchsttempo {:.0} km/h",choice.name,choice.travel_speed_m_s*3.6),
            Label::Selection if energy_free=>format!("{}    ·    Arbeitstempo {:.0} km/h    ·    Max. {:.1} m²/s",choice.name,choice.work_speed_m_s*3.6,choice.area_m2_s()).replace('.',","),
            Label::Selection if !choice.can_heat()=>format!("{}    ·    Nur Transport    ·    Höchsttempo {:.0} km/h    ·    Akku {:.1} kWh",
                choice.name,choice.travel_speed_m_s*3.6,f.research_machine.capacity_kwh(choice)).replace('.',","),
            Label::Selection=>format!("{}    ·    Arbeitstempo {:.0} km/h    ·    Akku {:.1} kWh    ·    Heizung {:.0} kW",
                choice.name,choice.work_speed_m_s*3.6,f.research_machine.capacity_kwh(choice),choice.heat_kw).replace('.',","),
            Label::Comparison=>{
                let travel=choice.travel_speed_m_s*3.6;
                let operation=if choice.can_heat(){format!("Arbeit {:.0} km/h",choice.work_speed_m_s*3.6)}else{"Nur Transport".into()};
                // Existing actual effective energy routine at full configured
                // moving/working demand for one hour, hence kWh/h = kW.
                // This is a comparable planning value, not measured current.
                let demand=f.research_machine.energy_kwh(choice,3600.,true,choice.can_heat());
                let capacity=f.research_machine.capacity_kwh(choice);
                let mut detail=if energy_free{format!("Reise {:.0} km/h | {} | Max. {:.1} m²/s",travel,operation,choice.area_m2_s())}
                else{format!("Reise {:.0} km/h | {} | Akku {:.1} kWh | Volllast {:.1} kW | {:.2} €/kWh",
                    travel,operation,capacity,demand,choice.price_per_kwh)};
                if let Some(eta)=price_eta.as_ref(){detail.push_str(" | ");detail.push_str(eta);}
                detail.replace('.',",")
            },
            Label::Action if availability.is_some()=>{
                let a=availability.as_ref().unwrap();let row=a.tiers[a.selected];
                let action=if a.selected_pad!=FieldService::Ready {a.selected_pad.label()}
                    else{match row.ownership{
                        TierAvailability::Owned=>"einsteigen",TierAvailability::Buy=>"kaufen & einsteigen",
                        TierAvailability::Predecessor=>"Vorstufe fehlt",TierAvailability::Funds=>"Zu wenig Geld",
                        TierAvailability::Unavailable=>"Nicht aktiv"}};
                if a.selected_pad==FieldService::Ready&&matches!(row.ownership,TierAvailability::Owned|TierAvailability::Buy) {
                    format!("{} waehlen     {} {}     {} schliessen",key("1-5 / Pfeile","Steuerkreuz"),key("Enter","A"),action,key("Esc","B"))
                }else{format!("{} waehlen      {}      {} schliessen",key("1-5 / Pfeile","Steuerkreuz"),action,key("Esc","B"))}
            },
            Label::Action=>format!("{}   wählen        {}   {}        {}   schließen",
                key("1–5 oder Pfeiltasten","Steuerkreuz"),key("Enter","A"),
                if f.garage.owned[f.choice]{"einsteigen"}else{"kaufen und einsteigen"},key("Esc","B")),
            Label::Guide if !f.driven=>format!("{}     ·     {} Garage     ·     {} einsteigen     ·     {} halten für Rückkehr",
                play.economy.selected().name,key("G","Start"),key("F","X"),key("R","Select")),
            Label::Keys if !f.driven=>key(
                "WASD laufen     ·     Linke Maustaste heizen     ·     B Werkzeuge     ·     Esc Maus lösen",
                "Start öffnet die Fahrzeughalle     ·     Steuerkreuz wählen     ·     A einsteigen").into(),
            Label::Guide if flight=>{
                let state=if !f.airborne_aircraft(){"Boden / Anrollen"}else if f.profiles.cessna_flight().is_some_and(|c|f.speed<c.stall_speed_m_s){"WARNUNG: Stroemungsabriss"}else{"Reiseflug"};
                format!("Transportflug | {state} | {} {}",key("V","Kreuz rechts"),if f.cockpit{"Aussenansicht"}else{"Cockpit"})
            },
            Label::Keys if flight=>key(
                "W/S Gas  |  A/D Kurve  |  Shift/Strg Nase  |  F nur am Boden  |  R zur Basis halten",
                "L-Stick Gas/Kurve  |  RB/LB Nase  |  X nur am Boden  |  Select zur Basis halten").into(),
            Label::Guide if i==PLANE=>format!("Transportflug   ·   {:.1} m Höhe   ·   {} Höhe   ·   {} {}",
                f.altitude,key("Leertaste/Strg","RB/LB"),key("V","Kreuz rechts"),if f.cockpit{"Außenansicht"}else{"Cockpit"}).replace('.',","),
            Label::Keys if i==PLANE&&energy_free=>key(
                "WASD fliegen   ·   F aussteigen   ·   G Garage   ·   R halten zur Basis",
                "L-Stick fliegen   ·   X aussteigen   ·   Start Garage   ·   Select zur Basis").into(),
            Label::Keys if i==PLANE=>key(
                "WASD fliegen   ·   F aussteigen   ·   L laden   ·   G Garage   ·   R halten zur Basis",
                "L-Stick fliegen   ·   X aussteigen   ·   Kreuz hoch laden   ·   Start Garage   ·   Select zur Basis").into(),
            Label::Guide if !t.can_heat()=>format!("Nur Transport    ·    {} fahren    ·    {} {}    ·    {} aussteigen",
                key("WASD","L-Stick"),key("V","Kreuz rechts"),if f.cockpit{"Außenansicht"}else{"Cockpit"},key("F","X")),
            Label::Keys if !t.can_heat()&&energy_free=>key(
                "C Blick zurücksetzen    ·    G Garage    ·    R halten zur Basis",
                "L3 Blick zurücksetzen    ·    Start Garage    ·    Select halten zur Basis").into(),
            Label::Keys if !t.can_heat()=>key(
                "C Blick zurücksetzen    ·    L laden    ·    G Garage    ·    R halten zur Basis",
                "L3 Blick zurücksetzen    ·    Kreuz hoch laden    ·    Start Garage    ·    Select halten zur Basis").into(),
            Label::Guide=>{
                let action=match (f.work.mode,i==UFO) {
                    (Mode::Off,_)=>key("M Automatik starten","Y Automatik starten"),
                    (Mode::Auto,false) if f.work.tracker.building=>key("Haus im Fokus  ·  M manuell","Haus im Fokus  ·  Y manuell"),
                    (Mode::Auto,false) if f.work.tracker.site.is_some()=>key("Baum im Fokus  ·  M manuell","Baum im Fokus  ·  Y manuell"),
                    (Mode::Auto,false) if f.work.tracker.sweeping=>key("Rundumsuche  ·  M manuell","Rundumsuche  ·  Y manuell"),
                    (Mode::Auto,_)=>key("M zu Manuell","Y zu Manuell"),
                    (Mode::Manual,true)=>key("Linke Maustaste halten zum Heizen","RT halten zum Heizen"),
                    (Mode::Manual,false)=>key("Maus 360°  ·  links heizen","R-Stick 360°  ·  RT heizen"),
                };
                let altitude=if t.climb_m_s>0. {format!("    ·    {:.1} m Höhe",f.altitude).replace('.',",")}else{String::new()};
                let prefix = if t.front_lead_m>0. {"Front + "}else{""};
                format!("{prefix}{}    ·    {}    ·    {} aus{}",t.device,action,key("X","Kreuz runter"),altitude)
            }
            Label::Keys if f.manual_roof()=>key(
                "WASD fahren   ·   C nach vorn   ·   V Zieloptik   ·   M Modus   ·   F aussteigen   ·   G Garage",
                "L-Stick fahren   ·   L3 nach vorn   ·   Kreuz rechts Sicht   ·   Y Modus   ·   X aussteigen").into(),
            Label::Keys=>{
                let climb=if t.climb_m_s>0.{key("  ·  Leertaste/Strg Höhe","  ·  RB/LB Höhe")}else{""};
                let charge=if energy_free{""}else{key("  ·  L laden","  ·  Kreuz hoch laden")};
                format!("{}{}  ·  {} Sicht{}  ·  {} aussteigen  ·  {} Garage  ·  {} zur Basis",
                    key("WASD","L-Stick"),climb,key("V","Kreuz rechts"),charge,key("F","X"),key("G","Start"),key("R","Select"))
            },
            // Static rows are handled before this existing dynamic match.
            _=>continue,
        }};
        if text.0 != value {
            text.0 = value;
        }
    }
}

#[cfg(test)]
mod fleet_hud_visibility_regressions {
    use super::*;
    #[test]
    fn native_hidden_foot_path_never_suppresses_a_legacy_or_active_card() {
        let docks=[Dock::Wallet,Dock::Instrument,Dock::Guide,Dock::Message,Dock::Garage];
        // Native foot path is the only mode excluded from dynamic painting.
        // Include all combinations of modal/mounted state and notice text,
        // comparing with the original per-card visibility contract.
        for legacy in [false,true] { for driven in [false,true] { for menu in [false,true] {
            assert_eq!(fleet_cards_active(legacy,driven,menu),legacy||driven||menu);
            for shop in [false,true] { for has_message in [false,true] {
                for dock in docks {
                    let before=!shop&&(legacy||driven||menu)&&match dock {
                        Dock::Garage=>menu,
                        Dock::Instrument=>!menu&&driven,
                        Dock::Message=>!menu&&has_message,
                        _=>!menu,
                    };
                    assert_eq!(dock.visible(legacy,driven,menu,shop,has_message),before);
                    if !fleet_cards_active(legacy,driven,menu){
                        assert!(!before);
                    }
                }
            }}
        }}}
        assert!(Dock::Guide.visible(true,false,false,false,false));
        assert!(Dock::Message.visible(true,false,false,false,true));
        assert!(Dock::Instrument.visible(false,true,false,false,false));
        assert!(Dock::Garage.visible(false,false,true,false,false));
    }
}
