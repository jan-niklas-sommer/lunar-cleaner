//! A Little Warmer (E345): the one presentation contract for native Lunex UI.
//! No input, gameplay, settings, audio, or navigation owner is created here.
use bevy::{prelude::*, sprite::{BorderRect, TextureSlicer}, ui::{ShadowStyle, VisualBox}};

pub const INK: Color = Color::srgb_u8(0x18,0x38,0x3f);
pub const SURFACE: Color = Color::srgb_u8(0x19,0x48,0x52);
pub const CARD: Color = Color::srgb_u8(0x28,0x5c,0x65);
pub const EDGE: Color = Color::srgb_u8(0x12,0x32,0x3b);
pub const CREAM: Color = Color::srgb_u8(0xff,0xf1,0xd6);
pub const MUTED: Color = Color::srgb_u8(0xbc,0xd9,0xd8);
pub const ICE: Color = Color::srgb_u8(0x99,0xd5,0xe7);
pub const WARM: Color = Color::srgb_u8(0xf8,0xb8,0x5a);
pub const COPPER: Color = Color::srgb_u8(0xcc,0x65,0x39);
pub const SUCCESS: Color = Color::srgb_u8(0xb5,0xe5,0xb1);
pub const ERROR: Color = Color::srgb_u8(0xff,0xb5,0xa1);

/// Approved handcrafted headline and rounded action face. Use explicit roles
/// rather than silently changing the existing small-text/metric font system.
pub const FONT_DISPLAY: &str = "fonts/Fraunces-Bold.ttf";
pub const FONT_ACTION: &str = "fonts/Nunito-Bold.ttf";
pub const FONT_HEAD: &str = "fonts/FiraSans-Bold.ttf";
pub const FONT_BODY: &str = "fonts/FiraSans-Regular.ttf";
pub const FONT_METRIC: &str = "fonts/FiraMono-Medium.ttf";
pub const DISPLAY: f32 = 32.;
pub const HEADING: f32 = 24.;
pub const BODY: f32 = 18.;
pub const CAPTION: f32 = 16.;
pub const METRIC: f32 = 17.;
pub const SPACE: [f32;5] = [8.,12.,16.,24.,32.];
pub const MIN_TARGET: f32 = 48.;
pub const RADIUS: f32 = 12.;
pub const FOCUS_GAP: f32 = 4.;
pub const FOCUS_WIDTH: f32 = 2.;
pub const NINE_SLICE_SOURCE: f32 = 24.;
pub const NINE_SLICE_SCALE: f32 = 0.5;
pub const ICON_GRID: [u32;3] = [24,48,96];

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tone { Primary, #[default] Secondary }

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum State {
    #[default] Normal, Hover, Focus, Pressed, Selected, Disabled, Error, Success
}
impl State {
    pub const ALL: [Self;8] = [Self::Normal,Self::Hover,Self::Focus,Self::Pressed,Self::Selected,Self::Disabled,Self::Error,Self::Success];
    const fn index(self)->usize { self as usize }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurfaceKind { Button, Card, Dialog, Field, Tab, Track, Thumb, Checkbox }

#[derive(Clone, Copy, Debug)]
pub struct Material {
    pub path: &'static str,
    pub fallback: Color,
    pub ink: Color,
    pub edge: Color,
    pub source_inset: f32,
}
impl Material {
    /// Each handle is loaded by the screen once and retained by AssetServer.
    /// Keep a solid fallback visible until the chosen asset is actually loaded.
    pub fn image(self, handle: Handle<Image>) -> ImageNode {
        ImageNode::new(handle)
            .with_mode(NodeImageMode::Sliced(TextureSlicer{
                border: BorderRect::from([self.source_inset;4]),
                max_corner_scale:NINE_SLICE_SCALE,
                ..default()
            }))
            .with_visual_box(VisualBox::BorderBox)
    }
}
macro_rules! states {
    ($family:literal) => { [
        concat!("ui/alw/foundation/",$family,"-normal.png"),
        concat!("ui/alw/foundation/",$family,"-hover.png"),
        concat!("ui/alw/foundation/",$family,"-focus.png"),
        concat!("ui/alw/foundation/",$family,"-pressed.png"),
        concat!("ui/alw/foundation/",$family,"-selected.png"),
        concat!("ui/alw/foundation/",$family,"-disabled.png"),
        concat!("ui/alw/foundation/",$family,"-error.png"),
        concat!("ui/alw/foundation/",$family,"-success.png"),
    ] }
}
const PRIMARY:[&str;8]=states!("button-primary");
const SECONDARY:[&str;8]=states!("button-secondary");
const CARDS:[&str;8]=states!("card");
const DIALOGS:[&str;8]=states!("dialog");
const FIELDS:[&str;8]=states!("field");
const TABS:[&str;8]=states!("tab");
const TRACKS:[&str;8]=states!("track");
const THUMBS:[&str;8]=states!("thumb");
const CHECKBOXES:[&str;8]=states!("checkbox");

pub const FOCUS_RING:&str="ui/alw/foundation/focus-ring.png";
pub const BRAND_SEAL:&str="ui/alw/foundation/brand-seal.png";
pub const LOGO:&str="ui/alw/foundation/logo.png";
/// The approved hand-painted main-menu plaque is the one selection/readout
/// surface of the whole game. Its snow, ice and ember caps are never stretched:
/// every shape below is derived from those same pixels (tools/ui_art/platten.html).
pub const PLAQUE:&str="ui/alw/foundation/plaque-ivory.png";
pub const PLAQUE_SHORT:&str="ui/alw/foundation/plaque-short.png";
pub const PLAQUE_FOCUS:&str="ui/alw/foundation/plaque-focus.png";
pub const PLAQUE_SHORT_FOCUS:&str="ui/alw/foundation/plaque-short-focus.png";
/// Large windows in the same painted frame: dark for maps and lists with
/// cream lettering, ivory for pages that are read.
pub const SHEET_NIGHT:&str="ui/alw/foundation/sheet-night.png";
pub const SHEET_IVORY:&str="ui/alw/foundation/sheet-ivory.png";
/// Readable accents on ivory. The light accents above are for dark ground.
pub const IVORY_TEXT:Color=Color::srgb_u8(54,85,81);
pub const IVORY_ACCENT:Color=Color::srgb_u8(131,57,38);
pub const IVORY_SUCCESS:Color=Color::srgb_u8(38,92,66);

#[allow(dead_code)]
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Plaque { Long, Short }
#[allow(dead_code)]
impl Plaque {
    const LONG:Vec2=Vec2::new(2152.,526.);
    const SHORT:Vec2=Vec2::new(540.,263.);
    /// Below the narrowest authored shape both caps would overlap.
    pub fn for_size(w:f32,h:f32)->Option<Self>{
        if !w.is_finite()||!h.is_finite()||h<=0.{None}
        else if w>=h*(Self::LONG.x/Self::LONG.y){Some(Self::Long)}
        else if w>=h*(Self::SHORT.x/Self::SHORT.y){Some(Self::Short)}
        else{None}
    }
    pub const fn path(self)->&'static str{match self{Self::Long=>PLAQUE,Self::Short=>PLAQUE_SHORT}}
    pub const fn focus_path(self)->&'static str{match self{Self::Long=>PLAQUE_FOCUS,Self::Short=>PLAQUE_SHORT_FOCUS}}
    fn sliced(border:[f32;4])->NodeImageMode{
        NodeImageMode::Sliced(TextureSlicer{border:BorderRect::from(border),max_corner_scale:1.,..default()})
    }
    pub fn mode(self)->NodeImageMode{
        Self::sliced(match self{Self::Long=>[500.,400.,120.,120.],Self::Short=>[250.,200.,60.,60.]})
    }
    /// Both outlines are half-size rasters with a 12px transparent margin.
    pub fn focus_mode(self)->NodeImageMode{Self::sliced([262.,212.,72.,72.])}
    /// Logical margin which puts the outline just outside a control.
    pub fn focus_margin(height:f32)->f32{height*24./526.}
}
#[allow(dead_code)]
pub fn sheet_mode()->NodeImageMode{
    NodeImageMode::Sliced(TextureSlicer{border:BorderRect::from([200.,160.,136.,132.]),
        max_corner_scale:NINE_SLICE_SCALE,..default()})
}

/// Only individually visually approved icon aliases may enter production.
/// A selected size is part of the asset contract; the release manifest
/// independently verifies each exact local file. Unapproved IDs use the
/// caller's real existing icon, never a fabricated or guessed replacement.
pub fn approved_icon_path(id: &str, size: u32) -> Option<String> {
    if !matches!(size, 64|96|128|192|512) { return None; }
    let approved=include_str!("../../assets/ui/alw/icons/approved-aliases.txt");
    let canonical=approved.lines().map(str::trim)
        .filter(|line|!line.is_empty()&&!line.starts_with('#'))
        .filter_map(|line|line.split_once('='))
        .find_map(|(source,target)|(source.trim()==id).then_some(target.trim()))?;
    if canonical.is_empty()||!canonical.bytes().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||matches!(c,b'_'|b'-')){
        return None;
    }
    Some(format!("ui/alw/icons/raster/{canonical}-{size}.png"))
}

/// Disabled/selected/notification text or symbol is still required by the
/// actual screen. This material is never a substitute for the real state.
pub fn material(kind: SurfaceKind, tone: Tone, state: State)->Material{
    let (paths, fill, ink) = match (kind,tone){
        (SurfaceKind::Button,Tone::Primary)=>(&PRIMARY,WARM,INK),
        (SurfaceKind::Button,_)=>(&SECONDARY,CARD,CREAM),
        (SurfaceKind::Card,_)=>(&CARDS,CARD,CREAM),
        (SurfaceKind::Dialog,_)=>(&DIALOGS,CREAM,INK),
        (SurfaceKind::Field,_)=>(&FIELDS,SURFACE,CREAM),
        (SurfaceKind::Tab,_)=>(&TABS,CREAM,INK),
        (SurfaceKind::Track,_)=>(&TRACKS,EDGE,CREAM),
        (SurfaceKind::Thumb,_)=>(&THUMBS,WARM,INK),
        (SurfaceKind::Checkbox,_)=>(&CHECKBOXES,SURFACE,CREAM),
    };
    let (fallback,ink)=if state==State::Disabled{(EDGE,MUTED)}else{(fill,ink)};
    let edge=match state{
        State::Focus=>if ink==INK{EDGE}else{WARM},
        State::Selected=>ICE,
        State::Error=>ERROR,
        State::Success=>SUCCESS,
        _=>EDGE,
    };
    let source_inset=match (kind,tone){
        (SurfaceKind::Card|SurfaceKind::Dialog,_)=>48.,
        (SurfaceKind::Button,Tone::Primary)=>40.,
        _=>NINE_SLICE_SOURCE,
    };
    Material{path:paths[state.index()], fallback, ink, edge,source_inset}
}
/// Explicit text ownership: choose the real semantic label, not a generic
/// decorative glyph alone. Keyboard-focus indicator is independent of state.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct VisualState {
    pub hovered:bool,pub focused:bool,pub pressed:bool,pub selected:bool,
    pub disabled:bool,pub invalid:bool,pub confirmed:bool,
}
impl VisualState{
    pub fn state(self)->State{
        if self.disabled{State::Disabled}
        else if self.invalid{State::Error}
        else if self.pressed{State::Pressed}
        else if self.confirmed{State::Success}
        else if self.selected{State::Selected}
        else if self.focused{State::Focus}
        else if self.hovered{State::Hover}
        else{State::Normal}
    }
    /// Outline must persist on any focused control even with pressed,
    /// selected or error styling. The actual focus owner remains InputFocus.
    pub fn focus_ring(self)->bool{self.focused}
}
/// Paint-only halo settings. Independent warm selection and cool real focus
/// never replace the semantic border, label, checkmark or actual focus ring.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct GlowSpec {
    pub color:Color, pub alpha:f32, pub blur_px:f32, pub spread_px:f32,
}
impl GlowSpec {
    pub fn shadow(self)->ShadowStyle{self.shadow_at(self.alpha)}
    /// A finite bounded transient alpha for an optional visual-only tween.
    pub fn shadow_at(self,alpha:f32)->ShadowStyle{
        let alpha=if alpha.is_finite(){alpha.clamp(0.,self.alpha)}else{0.};
        ShadowStyle{color:self.color.with_alpha(alpha),x_offset:Val::ZERO,y_offset:Val::ZERO,
            spread_radius:Val::Px(self.spread_px),blur_radius:Val::Px(self.blur_px)}
    }
}
/// A warm luminous rim (not a flash or world-space light). The focus halo
/// is smaller and ice-colored, so selection and keyboard focus coexist.
pub const SELECTED_GLOW:GlowSpec=GlowSpec{color:WARM,alpha:0.48,blur_px:11.,spread_px:2.5};
pub const FOCUS_GLOW:GlowSpec=GlowSpec{color:ICE,alpha:0.26,blur_px:5.5,spread_px:1.};
#[derive(Clone,Copy,Debug,Default,PartialEq)]
pub struct InteractionGlow{pub selected:Option<GlowSpec>,pub focus:Option<GlowSpec>}
pub fn interaction_glow(visual:VisualState)->InteractionGlow{
    InteractionGlow{
        selected:(visual.selected&&!visual.disabled&&!visual.invalid).then_some(SELECTED_GLOW),
        focus:visual.focus_ring().then_some(FOCUS_GLOW),
    }
}
impl InteractionGlow {
    fn styles(self)->impl Iterator<Item=ShadowStyle>{
        [self.selected,self.focus].into_iter().flatten().map(GlowSpec::shadow)
    }
    /// Initialize only the dedicated decorative shadow component. Never
    /// replace an independent physical/drop shadow on a different node.
    pub fn box_shadow(self)->BoxShadow{BoxShadow(self.styles().collect())}
    /// Compare first; callers only borrow an ECS Mut<BoxShadow> mutably when
    /// this returns false, avoiding idle change ticks/temporary Vecs.
    pub fn matches(self,shadow:&BoxShadow)->bool{self.styles().eq(shadow.0.iter().copied())}
    /// Reuse existing storage; only call on an actual visual-state change.
    pub fn write(self,shadow:&mut BoxShadow){shadow.0.clear();shadow.0.extend(self.styles());}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn no_state_masks_focus_or_allows_pressed_disabled(){
        let s=VisualState{hovered:true,focused:true,pressed:true,selected:true,disabled:true,..default()};
        assert_eq!(s.state(),State::Disabled);assert!(s.focus_ring());
        let s=VisualState{invalid:true,disabled:false,..s};
        assert_eq!(s.state(),State::Error);assert!(s.focus_ring());
    }
    #[test]fn selected_and_focused_glows_are_independent_and_reuse_shadow_storage(){
        let selected=VisualState{selected:true,..default()};
        let s=interaction_glow(selected);
        assert_eq!(s.selected,Some(SELECTED_GLOW));assert_eq!(s.focus,None);
        let mut shadow=s.box_shadow();assert!(s.matches(&shadow));
        let both=interaction_glow(VisualState{focused:true,..selected});
        assert_ne!(both.focus.unwrap().color,both.selected.unwrap().color);
        assert!(!both.matches(&shadow));both.write(&mut shadow);assert!(both.matches(&shadow));
        assert_eq!(shadow.0.len(),2);
        let capacity=shadow.0.capacity();
        // A disabled/error control cannot masquerade as an active purchase;
        // the actual focus remains visible even if it is now unavailable.
        for blocked in [VisualState{disabled:true,focused:true,..selected},VisualState{invalid:true,focused:true,..selected}]{
            let g=interaction_glow(blocked);assert_eq!(g.selected,None);assert_eq!(g.focus,Some(FOCUS_GLOW));
            assert!(blocked.focus_ring());g.write(&mut shadow);assert!(g.matches(&shadow));
            assert_eq!(shadow.0.capacity(),capacity);
        }
        let hover=interaction_glow(VisualState{hovered:true,..default()});
        assert_eq!(hover,InteractionGlow::default());
        hover.write(&mut shadow);assert!(shadow.0.is_empty());assert_eq!(shadow.0.capacity(),capacity);
    }
    #[test]fn font_roles_are_optional_new_static_files_without_changing_metrics(){
        let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        assert_eq!(FONT_BODY,"fonts/FiraSans-Regular.ttf");assert_eq!(FONT_METRIC,"fonts/FiraMono-Medium.ttf");
        for (font,bytes) in [(FONT_DISPLAY,72492),(FONT_ACTION,132148)]{
            assert_eq!(std::fs::metadata(root.join(font)).unwrap().len(),bytes);
        }
    }
    #[test]fn plaque_shapes_never_overlap_their_painted_caps(){
        assert_eq!(Plaque::for_size(442.,76.),Some(Plaque::Long));
        assert_eq!(Plaque::for_size(158.,58.),Some(Plaque::Short));
        for (w,h) in [(76.,76.),(94.,50.),(f32::NAN,40.),(100.,0.)]{assert_eq!(Plaque::for_size(w,h),None);}
        let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for (path,w,h) in [(PLAQUE,2152,526),(PLAQUE_SHORT,540,263),(PLAQUE_FOCUS,1100,287),(PLAQUE_SHORT_FOCUS,563,287),
            (SHEET_NIGHT,640,520),(SHEET_IVORY,640,520)]{
            let png=std::fs::read(root.join(path)).unwrap();
            let size=|at:usize|u32::from_be_bytes(png[at..at+4].try_into().unwrap());
            assert_eq!((size(16),size(20)),(w,h),"{path}");
        }
    }
    #[test]fn all_materials_are_dedicated_nonempty_local_assets(){
        use std::{collections::BTreeSet,path::Path};
        let kinds=[SurfaceKind::Button,SurfaceKind::Card,SurfaceKind::Dialog,SurfaceKind::Field,SurfaceKind::Tab,SurfaceKind::Track,SurfaceKind::Thumb,SurfaceKind::Checkbox];
        let mut files=BTreeSet::new();
        for kind in kinds{
            for tone in [Tone::Primary,Tone::Secondary]{
                for state in State::ALL{
                    let m=material(kind,tone,state);
                    assert!([24.,40.,48.].contains(&m.source_inset));
                    assert!(Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(m.path).is_file());
                    files.insert(m.path);
                }
            }
        }
        assert_eq!(files.len(),72);
    }
}
