//! Glütchens Feldtasche: a passive local HUD skin. No gameplay events or authority.
//! Install UiLunexPlugins first. Feed a fresh HudSnapshot from the current local
//! player's confirmed data and supply the camera's logical UI target size.
use bevy::prelude::*;
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiSystems};
use std::collections::BTreeMap;
use bevy::{text::{Justify,LineBreak},ui::UiTransform};
#[path = "../../menu/brand.rs"]
pub(crate) mod brand;
use brand::{CREAM,MUTED};
const ROOT: &str = "ui/alw/hud";
const PIECES: [&str; 8] = [
    "pouch",
    "radio",
    "instrument",
    "scan",
    "notice",
    "price",
    "reticle",
    "track",
];

#[derive(Resource, Clone, Copy, PartialEq)]
pub struct HudViewport(pub Vec2);
impl Default for HudViewport {
    fn default() -> Self {
        Self(Vec2::new(1280., 720.))
    }
}
/// Strings are localized, formatted by the gameplay/UI adapter. No mission,
/// money, unlock or heat arithmetic is performed here. None hides that detail.
#[derive(Resource, Clone, PartialEq, Default)]
pub struct HudSnapshot {
    pub active: bool,
    pub wallet: Option<String>,
    pub next_goal: Option<String>,
    pub radio: Option<String>,
    pub device: Option<DeviceView>,
    pub scan: Option<ScanView>,
    pub notice: Option<NoticeView>,
    pub reticle: bool,
    pub reduced_motion: bool,
}
#[derive(Clone, PartialEq)]
pub struct DeviceView {
    pub category: String,
    pub name: String,
    /// Relative Bevy asset path of an approved equipment icon.
    pub icon: String,
    pub meter: Option<MeterView>,
}
#[derive(Clone, PartialEq)]
pub struct MeterView {
    /// Already formatted by caller: e.g. "Tank · 18 %" or "Feld · 61 %".
    pub label: String,
    pub fraction: f32,
}
#[derive(Clone, PartialEq)]
pub struct ScanView {
    pub title: String, // "Bodenprobe · 042"
    pub material: String,
    pub detail: String,
    /// Absent for undiscovered or unreadable strata.
    pub icon: Option<String>,
}
#[derive(Clone, PartialEq)]
pub struct NoticeView {
    /// Unique within the local epoch; change ID to play a new reveal.
    pub id: u64,
    pub text: String,
}
fn fraction(f: f32) -> f32 {
    if f.is_finite() { f.clamp(0., 1.) } else { 0. }
}
fn short(s: &str, limit: usize) -> String {
    if limit==0{return String::new();}
    let mut out=String::with_capacity(limit.min(s.len()));let mut count=0;
    for word in s.split_whitespace(){
        for c in (!out.is_empty()).then_some(' ').into_iter().chain(word.chars()){
            if count==limit{out.pop();out.push('…');return out;}
            out.push(c);count+=1;
        }
    }
    out
}
#[derive(Resource)]
pub struct HudArt {
    pieces: BTreeMap<&'static str, Handle<Image>>,
    normal: Handle<Font>,
    bold: Handle<Font>,
    mono: Handle<Font>,
}
impl HudArt {
    pub fn loaded(&self, srv: &AssetServer) -> bool {
        self.pieces
            .values()
            .all(|h| srv.is_loaded_with_dependencies(h.id()))
            && srv.is_loaded_with_dependencies(self.normal.id())
            && srv.is_loaded_with_dependencies(self.bold.id())
            && srv.is_loaded_with_dependencies(self.mono.id())
    }
}
#[derive(Component)]
struct LayoutRoot;
#[derive(Component)]
struct SafeArea;
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Dock {
    Wallet,
    Goal,
    Radio,
    Device,
    Scan,
    Notice,
    Aim,
}
impl Dock {
    const ALL:[Self;7]=[Self::Wallet,Self::Goal,Self::Radio,Self::Device,Self::Scan,Self::Notice,Self::Aim];
    fn size(self) -> Vec2 {
        let (w, h) = match self {
            Self::Wallet => (232., 54.),
            Self::Goal => (232., 44.),
            Self::Radio => (190., 48.),
            Self::Device => (252., 78.),
            Self::Scan => (244., 76.),
            Self::Notice => (400., 62.),
            Self::Aim => (23., 23.),
        };
        Vec2::new(w, h)
    }
    fn visible(self, v: &HudSnapshot) -> bool {
        v.active
            && match self {
                Self::Wallet => v.wallet.is_some(),
                Self::Goal => v.wallet.is_some() && v.next_goal.is_some(),
                Self::Radio => v.radio.is_some(),
                Self::Device => v.device.is_some(),
                Self::Scan => v.scan.is_some(),
                Self::Notice => v.notice.is_some(),
                Self::Aim => v.reticle,
            }
    }
}
#[derive(Component, Clone, Copy)]
enum Label {
    Wallet,
    Goal,
    Radio,
    DeviceCategory,
    DeviceName,
    DeviceMeter,
    ScanTitle,
    Material,
    Detail,
    Notice,
}
/// Only visual progress interpolation. The label is always the last actual
/// confirmed string and the gauge owns no progression or equipment state.
#[derive(Component,Default)]
struct Gauge {current:f32,target:Option<f32>,device:String}
#[derive(Component,Default)]
struct LabelCache(String);
#[derive(Component)]
struct HudIcon {
    scan: bool,
    path: String,
}
#[derive(Resource, Default)]
struct Reveal {
    id: Option<u64>,
    t: f32,
}
/// Nothing is drawn until the adapter explicitly activates a snapshot.
pub struct FieldHudPlugin;
/// Native adapter publishes confirmed data before this existing presentation
/// chain. Studio callers need no extra scheduling or marker.
#[derive(SystemSet,Clone,Copy,Debug,Eq,PartialEq,Hash)]
pub struct FieldHudContentSet;
impl Plugin for FieldHudPlugin {
    fn build(&self, a: &mut App) {
        a.init_resource::<HudSnapshot>()
            .init_resource::<HudViewport>()
            .init_resource::<Reveal>()
            .add_systems(Startup, spawn)
            .add_systems(Update, (viewport, update_content, update_meter, update_reveal).chain().in_set(FieldHudContentSet))
            .add_systems(
                PostUpdate,
                layout
                    .after(UiSystems::Compute)
                    .before(bevy::ui::UiSystems::Prepare),
            );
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
fn img(
    c: &mut Commands,
    p: Entity,
    handle: Handle<Image>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> Entity {
    c.spawn((
        ChildOf(p),
        Pickable::IGNORE,
        ImageNode::new(handle),
        pos(x, y, w, h),
    ))
    .id()
}
#[allow(clippy::too_many_arguments)]
fn label(
    c: &mut Commands,
    p: Entity,
    a: &HudArt,
    k: Option<Label>,
    s: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fs: f32,
    bold: bool,
    color: Color,
) {
    let mut e = c.spawn((
        ChildOf(p),
        Pickable::IGNORE,
        Text::new(s),
        if matches!(k,Some(Label::Notice|Label::Goal)){TextLayout::new(Justify::Left,LineBreak::WordOrCharacter)}else{TextLayout::no_wrap()},
        TextFont {
            font: if matches!(k,Some(Label::Wallet)){a.mono.clone()}else if bold {a.bold.clone()}else{a.normal.clone()}.into(),
            ..TextFont::from_font_size(fs)
        },
        TextColor(color),
        Node {
            overflow: Overflow::clip(),
            ..pos(x, y, w, h)
        },
    ));
    if let Some(k) = k {
        e.insert((k,LabelCache::default()));
    }
}
fn spawn(mut c: Commands, srv: Res<AssetServer>) {
    let a = HudArt {
        pieces: PIECES
            .iter()
            .map(|&s| (s, srv.load(format!("{ROOT}/{s}.png"))))
            .collect(),
        normal: srv.load(brand::FONT_BODY),
        bold: srv.load(brand::FONT_HEAD),
        mono: srv.load(brand::FONT_METRIC),
    };
    c.spawn((
        Name::new("A Little Warmer: existing Lunex safe area"),
        LayoutRoot,
        UiLayoutRoot::new_2d(),
        Dimension::from((1280., 720.)),
        Pickable::IGNORE,
    ))
    .with_child((
        SafeArea,
        UiLayout::boundary()
            .pos1(Ab(14.))
            .pos2(Rl(100.) - Ab(14.))
            .pack(),
        Pickable::IGNORE,
    ));
    for (dock, key) in [
        (Dock::Wallet, "pouch"),
        (Dock::Goal, "price"),
        (Dock::Radio, "radio"),
        (Dock::Device, "instrument"),
        (Dock::Scan, "scan"),
        (Dock::Notice, "notice"),
        (Dock::Aim, "reticle"),
    ] {
        let sz = dock.size();
        let p = c
            .spawn((
                Name::new(format!("A Little Warmer HUD {dock:?}")),
                dock,
                Pickable::IGNORE,
                Visibility::Hidden,
                GlobalZIndex(-1),
                UiTransform::IDENTITY,
                pos(0., 0., sz.x, sz.y),
            ))
            .id();
        img(&mut c, p, a.pieces[key].clone(), 0., 0., sz.x, sz.y);
        match dock {
            Dock::Wallet => label(&mut c,p,&a,Some(Label::Wallet),"",54.,10.,163.,34.,24.,true,CREAM),
            Dock::Goal => label(&mut c,p,&a,Some(Label::Goal),"",33.,5.,191.,34.,14.,true,CREAM),
            Dock::Radio => label(&mut c,p,&a,Some(Label::Radio),"",46.,10.,135.,27.,16.,true,CREAM),
            Dock::Device => {
                c.spawn((ChildOf(p),HudIcon{scan:false,path:String::new()},ImageNode::default(),Pickable::IGNORE,
                    pos(16.,15.,43.,43.),Visibility::Hidden));
                label(&mut c,p,&a,Some(Label::DeviceCategory),"",73.,7.,166.,15.,12.,true,MUTED);
                label(&mut c,p,&a,Some(Label::DeviceName),"",73.,19.,164.,23.,18.,true,CREAM);
                label(&mut c,p,&a,Some(Label::DeviceMeter),"",73.,42.,165.,18.,13.,true,CREAM);
                let g=c.spawn((ChildOf(p),Gauge::default(),Pickable::IGNORE,
                    Node{overflow:Overflow::clip(),..pos(73.,60.,0.,7.)})).id();
                // Reveal a printed master; never stretch the pigment or create GPU assets per tick.
                img(&mut c,g,a.pieces["track"].clone(),0.,0.,166.,7.);
            }
            Dock::Scan => {
                label(&mut c,p,&a,Some(Label::ScanTitle),"",62.,8.,168.,18.,12.,true,MUTED);
                label(&mut c,p,&a,Some(Label::Material),"",62.,22.,170.,24.,18.,true,CREAM);
                label(&mut c,p,&a,Some(Label::Detail),"",62.,47.,171.,22.,13.,false,CREAM);
                c.spawn((ChildOf(p),HudIcon{scan:true,path:String::new()},ImageNode::default(),Pickable::IGNORE,
                    pos(16.,25.,35.,35.),Visibility::Hidden));
            }
            Dock::Notice => label(&mut c,p,&a,Some(Label::Notice),"",43.,9.,343.,43.,15.,true,CREAM),
            Dock::Aim => {}
        }
    }
    c.insert_resource(a);
}
fn viewport(v: Res<HudViewport>, mut d: Single<&mut Dimension, With<LayoutRoot>>) {
    let size = v.0;
    if size.is_finite() && size.min_element() > 0. && ***d != size {
        ***d = size;
    }
}
fn update_content(
    v: Res<HudSnapshot>,
    srv: Res<AssetServer>,
    mut txt: Query<(&Label, &mut LabelCache, &mut Text, &mut TextFont)>,
    mut bars: Query<&mut Gauge>,
    mut boxes: Query<(&Dock, &mut Visibility), Without<HudIcon>>,
    mut icons: Query<(&mut HudIcon, &mut ImageNode, &mut Visibility), Without<Dock>>,
) {
    if !v.is_changed() {
        return;
    }
    for (d, mut vis) in &mut boxes {
        vis.set_if_neq(if d.visible(&v) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (kind, mut cached, mut s, mut font) in &mut txt {
        let (value, limit, normal, small) = match kind {
            Label::Wallet => (v.wallet.as_deref().unwrap_or(""), 18, 24., 14.),
            Label::Goal => (v.next_goal.as_deref().unwrap_or(""), 60, 14., 12.),
            Label::Radio => (v.radio.as_deref().unwrap_or(""), 22, 16., 12.),
            Label::DeviceCategory => (
                v.device.as_ref().map_or("", |d| d.category.as_str()),
                25,
                12.,
                10.,
            ),
            Label::DeviceName => (
                v.device.as_ref().map_or("", |d| d.name.as_str()),
                29,
                18.,
                13.,
            ),
            Label::DeviceMeter => (
                v.device
                    .as_ref()
                    .and_then(|d| d.meter.as_ref())
                    .map_or("", |m| m.label.as_str()),
                28,
                13.,
                11.,
            ),
            Label::ScanTitle => (
                v.scan.as_ref().map_or("", |d| d.title.as_str()),
                28,
                12.,
                11.,
            ),
            Label::Material => (
                v.scan.as_ref().map_or("", |d| d.material.as_str()),
                25,
                19.,
                13.,
            ),
            Label::Detail => (
                v.scan.as_ref().map_or("", |d| d.detail.as_str()),
                31,
                14.,
                11.,
            ),
            Label::Notice => (
                v.notice.as_ref().map_or("", |d| d.text.as_str()),
                100,
                15.,
                12.,
            ),
        };
        // Snapshots may change every receipt; a static name/hint is not reformatted.
        if cached.0==value{continue;}
        cached.0.clear();cached.0.push_str(value);
        let output = short(value, limit);
        let chars = output.chars().count();
        let threshold=match kind {
            Label::Wallet=>10, Label::DeviceName=>16, Label::Material=>15,
            Label::DeviceMeter=>20, _=>limit*2/3,
        };
        let pt = if chars > threshold { small } else { normal };
        if font.font_size != bevy::text::FontSize::Px(pt) {
            font.font_size = bevy::text::FontSize::Px(pt);
        }
        if s.0 != output {
            s.0 = output;
        }
    }
    let meter = v.active.then(||v.device.as_ref().and_then(|d|d.meter.as_ref().map(|m|(d.icon.as_str(),fraction(m.fraction))))).flatten();
    for mut bar in &mut bars {
        if let Some((device,goal))=meter{
            if bar.target.is_none()||bar.device!=device{bar.current=goal;bar.device.clear();bar.device.push_str(device);}
            if bar.target!=Some(goal){bar.target=Some(goal);}
        }else if bar.target.is_some(){bar.target=None;bar.current=0.;bar.device.clear();}
    }
    for (mut icon, mut img, mut vis) in &mut icons {
        let next = if icon.scan {
            v.scan.as_ref().and_then(|s| s.icon.as_deref())
        } else {
            v.device.as_ref().map(|d| d.icon.as_str())
        }
        .filter(|s| !s.is_empty());
        vis.set_if_neq(if next.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Some(path) = next {
            if path != icon.path {
                img.image = srv.load(branded_icon_path(path));
                icon.path = path.into();
            }
        }
    }
}
/// Keep canonical legacy art until the specific new icon is approved.
/// The bulk concept alias table is deliberately not a runtime authority.
fn branded_icon_path(path:&str)->String{
    let id=path.strip_prefix("studio/cozy/icons/equipment/raster/")
        .or_else(||path.strip_prefix("studio/cozy/icons/status/raster/"))
        .and_then(|leaf|leaf.strip_suffix("-48.png"));
    id.and_then(|id|brand::approved_icon_path(id,64)).unwrap_or_else(||path.to_owned())
}
fn meter_step(current:f32,goal:f32,reduced:bool,dt:f32)->f32{
    let (current,goal)=(fraction(current),fraction(goal));
    if reduced||(current-goal).abs()<0.002{return goal;}
    let dt=if dt.is_finite(){dt.clamp(0.,0.1)}else{0.};
    current+(goal-current)*(1.-(-dt*18.).exp())
}
fn update_meter(v:Res<HudSnapshot>,time:Res<Time>,mut bars:Query<(&mut Gauge,&mut Node)>){
    for (mut bar,mut node) in &mut bars{
        let goal=bar.target.unwrap_or(0.);
        let value=meter_step(bar.current,goal,v.reduced_motion,time.delta_secs());
        if bar.current!=value{bar.current=value;}
        let width=px(166.*fraction(value));if node.width!=width{node.width=width;}
    }
}
fn update_reveal(v: Res<HudSnapshot>, time: Res<Time>, mut r: ResMut<Reveal>) {
    let id = v.active.then(|| v.notice.as_ref().map(|n| n.id)).flatten();
    if id != r.id {
        r.id = id;
        r.t = 0.;
    }
    if r.t < 1. {
        r.t = if v.reduced_motion {
            1.
        } else {
            (r.t + time.delta_secs() / 0.18).min(1.)
        };
    }
}
/// Actual visibility affects only presentation fit. A hidden warning or
/// scanner must not make all other visible labels needlessly microscopic.
#[derive(Clone,Copy)]
struct DockPresence([bool;7]);
impl DockPresence {
    fn from_snapshot(v:&HudSnapshot)->Self{Self(Dock::ALL.map(|d|d.visible(v)))}
    fn has(self,d:Dock)->bool{self.0[d as usize]}
    fn value(self,d:Dock)->Vec2{if self.has(d){d.size()}else{Vec2::ZERO}}
}
/// Pure presentation bounds in that player's camera's logical UI target.
/// Progress left, funds & base right; the existing notice occupies the centre
/// only when it matters. Other docks never reduce the actual aim area.
fn dock_rect(dock:Dock,wh:Vec2,safe:Vec2,reveal:f32,shown:DockPresence)->(Vec2,Vec2,f32){
    let safe=safe.min(wh).max(Vec2::ZERO);
    let inset=(wh-safe)*0.5;
    let gap=8.;
    let (wallet,goal,radio,device,scan,notice)=(shown.value(Dock::Wallet),shown.value(Dock::Goal),
        shown.value(Dock::Radio),shown.value(Dock::Device),shown.value(Dock::Scan),shown.value(Dock::Notice));
    let pair_gap=|a:f32,b:f32|if a>0.&&b>0.{gap}else{0.};
    let fit=|available:f32,needed:f32|if needed>0.{(available/needed).clamp(0.01,1.)}else{1.};
    let right_width=wallet.x.max(radio.x);
    let radio_gap=pair_gap(wallet.y,radio.y);
    // Bottom row and both top-side groups each use their real visible widths.
    let mut scale=fit(safe.x-pair_gap(device.x,scan.x),device.x+scan.x)
        .min(fit(safe.x-pair_gap(goal.x,right_width),goal.x+right_width))
        .min(fit(safe.x,notice.x));
    let top_height=goal.y.max(wallet.y+radio.y);
    let available_half=(wh.y*0.5-inset.y-Dock::Aim.size().y*0.5-gap).max(0.);
    scale=scale.min(fit(available_half,device.y.max(scan.y)));
    // Choose the layout that preserves the larger actual font size. An
    // extra-short half-screen can keep the centre notice alongside, whereas
    // a tall/narrow viewport can keep it below the corner groups. This
    // decision does not depend on reveal animation or an unconfirmed value.
    let wide_scale=if notice.x==0.
        {scale.min(fit(available_half-radio_gap,top_height))}
        else{scale.min(fit(safe.x-2.*gap,notice.x+2.*goal.x.max(right_width)))
            .min(fit(available_half-radio_gap,top_height)).min(fit(available_half,notice.y))};
    let stack_scale=scale.min(fit(available_half-radio_gap-pair_gap(top_height,notice.y),top_height+notice.y));
    let wide=notice.x==0.||wide_scale>=stack_scale;
    scale=if wide{wide_scale}else{stack_scale};
    let size=dock.size()*scale;
    let occupied_top=(goal.y*scale).max((wallet.y+radio.y)*scale+radio_gap);
    let top_y=if wide{inset.y}else{inset.y+occupied_top+pair_gap(top_height,notice.y)};
    let xleft=inset.x;let ybottom=wh.y-inset.y-size.y;
    match dock{
        Dock::Aim=>((wh-Dock::Aim.size())*0.5,Dock::Aim.size(),1.),
        Dock::Wallet=>(Vec2::new(wh.x-inset.x-size.x,inset.y),size,scale),
        Dock::Goal=>(Vec2::new(xleft,inset.y),size,scale),
        Dock::Radio=>(Vec2::new(wh.x-inset.x-size.x,inset.y+wallet.y*scale+radio_gap),size,scale),
        Dock::Device=>(Vec2::new(xleft,ybottom),size,scale),
        Dock::Scan=>(Vec2::new(wh.x-inset.x-size.x,ybottom),size,scale),
        // The small reveal never crosses another visible panel's safe row.
        Dock::Notice=>(Vec2::new((wh.x-size.x)*0.5,(top_y-(1.-reveal).powi(2)*4.).max(inset.y)),size,scale),
    }
}
/// Anchor cards to the actual existing Lunex safe area. The reticle remains
/// exact target centre; scale around each computed sprite centre.
fn layout(v:Res<HudViewport>,snapshot:Res<HudSnapshot>,safe:Single<&Dimension,With<SafeArea>>,r:Res<Reveal>,
    mut roots:Query<(&Dock,&mut Node,&mut UiTransform)>) {
    let wh=v.0;let safe=Vec2::new(safe.x,safe.y);
    if !wh.is_finite()||!safe.is_finite()||safe.min_element()<1.{return;}
    let shown=DockPresence::from_snapshot(&snapshot);
    for (dock,mut node,mut transform) in &mut roots{
        let (origin,size,scale)=dock_rect(*dock,wh,safe,r.t,shown);
        let base=dock.size();let local_origin=origin+(size-base)*0.5;
        let p=if *dock==Dock::Aim{(px(local_origin.x),px(local_origin.y))}else{(px(local_origin.x.round()),px(local_origin.y.round()))};
        if (node.left,node.top)!=p{node.left=p.0;node.top=p.1;}
        let scale=Vec2::splat(scale);if transform.scale!=scale{transform.scale=scale;}
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hud_scaling_keeps_the_real_viewport_clear_at_720p_and_split(){
        let docks=Dock::ALL;
        let all=DockPresence([true;7]);
        for wh in [Vec2::new(1280.,720.),Vec2::new(1920.,1080.),Vec2::new(2560.,1440.),Vec2::new(3440.,1440.),Vec2::new(2560.,1080.),Vec2::new(640.,720.),Vec2::new(1280.,360.),Vec2::new(640.,360.),Vec2::new(640.,240.),Vec2::new(882.,720.),Vec2::new(891.,720.),Vec2::new(908.,720.)]{
            let safe=wh-Vec2::splat(28.);
            // Every visibility subset, including loading-only and narrow
            // local split. No authority fields are inferred from absence.
            for mask in 0u8..128 {
                let shown=DockPresence(std::array::from_fn(|i|mask&(1<<i)!=0));
                let bounds=docks.map(|dock|dock_rect(dock,wh,safe,0.,shown));
                for (i,(a,extent,_)) in bounds.into_iter().enumerate(){
                    if !shown.0[i]{continue;}
                    assert!(a.cmpge(Vec2::ZERO).all()&&(a+extent).cmple(wh).all(),"off-camera {:?} {wh:?}",docks[i]);
                    for (j,(b,other,_)) in bounds.into_iter().enumerate().skip(i+1){
                        if !shown.0[j]{continue;}
                        let overlapping=a.cmplt(b+other).all()&&b.cmplt(a+extent).all();assert!(!overlapping,"overlap {:?}/{:?} at {wh:?}",docks[i],docks[j]);
                    }
                }
                assert_eq!(bounds[6].0+bounds[6].1*0.5,wh*0.5);
            }
            let wallet=dock_rect(Dock::Wallet,wh,safe,1.,all);
            let goal=dock_rect(Dock::Goal,wh,safe,1.,all);
            assert!(goal.0.x<wallet.0.x,"progress is left; wallet right");
        }
        let wh=Vec2::new(640.,360.);let safe=wh-Vec2::splat(28.);
        let calm=DockPresence([true,true,true,true,true,false,true]);
        assert!(dock_rect(Dock::Wallet,wh,safe,1.,calm).2>dock_rect(Dock::Wallet,wh,safe,1.,all).2);
        let short=Vec2::new(640.,240.);
        assert!(dock_rect(Dock::Wallet,short,short-Vec2::splat(28.),1.,all).2>0.65);
    }
    #[test]
    fn original_icon_path_is_only_rekeyed_for_individually_approved_e346_icons(){
        for id in ["feuerzeug","ice-snow","raumschiff","other"]{
            let legacy=format!("studio/cozy/icons/equipment/raster/{id}-48.png");
            let approved=brand::approved_icon_path(id,64);
            let actual=branded_icon_path(&legacy);
            assert_eq!(actual,approved.clone().unwrap_or(legacy));
            if let Some(path)=approved{assert!(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(path).is_file());}
        }
        assert_eq!(branded_icon_path("custom/icon.png"),"custom/icon.png");
        assert_eq!(branded_icon_path("studio/cozy/icons/status/raster/../bad-48.png"),"studio/cozy/icons/status/raster/../bad-48.png");
    }
    #[test]
    fn painted_gauge_never_overshoots_and_respects_reduced_motion(){
        let up=meter_step(0.2,0.8,false,0.016);assert!(up>0.2&&up<0.8);
        let down=meter_step(0.8,0.2,false,0.016);assert!(down<0.8&&down>0.2);
        assert_eq!(meter_step(0.2,0.8,true,0.016),0.8);
        assert_eq!(meter_step(0.2,0.8,false,f32::NAN),0.2);
    }
    #[test]
    fn original_hud_masters_have_the_declared_rgba_dimensions(){
        let directory=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(ROOT);
        for (name,w,h) in [("pouch",232,54),("price",232,44),("radio",190,48),("instrument",252,78),("scan",244,76),("notice",400,62),("reticle",23,23),("track",166,7)]{
            let bytes=std::fs::read(directory.join(format!("{name}.png"))).unwrap();
            assert_eq!(&bytes[..8],b"\x89PNG\r\n\x1a\n");assert_eq!(&bytes[12..16],b"IHDR");
            assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()),w*2);
            assert_eq!(u32::from_be_bytes(bytes[20..24].try_into().unwrap()),h*2);
            assert_eq!(bytes[25],6,"{name} RGBA");
        }
    }
    #[test]
    fn no_nan_or_negative_bars() {
        assert_eq!(fraction(f32::NAN), 0.);
        assert_eq!(fraction(4.), 1.);
        assert_eq!(fraction(-4.), 0.);
    }
    #[test]
    fn no_ghost_or_locked_data() {
        let mut s = HudSnapshot::default();
        s.active = true;
        s.wallet = Some("0,00".into());
        assert!(!Dock::Goal.visible(&s));
        assert!(!Dock::Scan.visible(&s));
        s.next_goal = Some("Feuerzeug".into());
        assert!(Dock::Goal.visible(&s));
        s.active = false;
        assert!(!Dock::Goal.visible(&s));
    }
    #[test]
    fn long_umlauts_do_not_split_utf8() {
        assert_eq!(
            short(
                "Äther   über
Öl",
                40
            ),
            "Äther über Öl"
        );
        assert_eq!(short("ÄÖÜüß", 4), "ÄÖÜ…");
    }
}
