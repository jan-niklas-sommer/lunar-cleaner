//! E191 opt-in native main-menu/settings/report acceptance. No game round,
//! network, raw logs, direct prefs/report data mutation or desktop input.
//! Synthetic native keyboard messages through InputSystems, real UI focus
//! and Activate handlers. Only fresh explicitly marked local test profile.
use super::{ReportControl, build_id, build_label};
use crate::{
    input::InputMode,
    menu::{options::Setting, widgets::WidgetKey},
    preferences::{LocalLanguage, Preferences, WalkLayout},
    session::{GameState, Role},
    studio::{
        display::Profile,
        report::{
            ImageState, MetricGroup, Scene, ViewClass,
            ui::{ReportAction, ReportActionTag, ReportLanguage, ReportPanel},
        },
    },
};
use bevy::{
    camera::RenderTarget,
    ecs::system::{SystemParam, SystemState},
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
    },
    input_focus::{FocusCause, InputFocus},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    text::TextLayoutInfo,
    ui::{CalculatedClip, ComputedNode, ComputedUiRenderTargetInfo, ComputedUiTargetCamera, InteractionDisabled, UiGlobalTransform},
    ui_widgets::Button,
    window::{PrimaryWindow, WindowRef},
};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};

const MARKER: &str = "EISPLANET-E191-LOCAL-REVIEW-V1";
const STEPS: &str = "E191 test report: open Settings, change language, return to menu.";
const DISCARD_STEPS: &str = "E191 test draft: intentionally discard this temporary note.";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Prepare,
    Restart,
}
impl Phase {
    fn file(self) -> &'static str {
        match self {
            Self::Prepare => "prepare.ok",
            Self::Restart => "restart.ok",
        }
    }
}
const CAPTURE_ATTEMPTS: u8 = 5;
#[derive(Debug, Clone, Copy)]
enum CaptureStatus {
    Pending,
    Retry(Instant),
    Accepted,
    Failed,
}
struct CaptureAttempt {
    path: PathBuf,
    attempt: u8,
    status: CaptureStatus,
}
/// Measure actual captured RGB pixels, independently of ECS node layout.
/// The already-checked menu text must be accompanied by visible theme/text
/// coverage in the expected panel region. A black or merely flat frame is
/// NOT evidence. The metric is a technical gate, not visual/OCR acceptance.
#[derive(Debug, Clone, Copy)]
struct CaptureCoverage {
    nonblack: f64,
    bright: f64,
    cyan: f64,
}
impl CaptureCoverage {
    fn measure(width: u32, height: u32, rgb: &[u8], main: bool) -> Option<Self> {
        let (w, h) = (width as usize, height as usize);
        if w < 400 || h < 300 || w.checked_mul(h)?.checked_mul(3)? != rgb.len() {
            return None;
        }
        let (left, right) = if main {
            (0, w * 48 / 100)
        } else {
            (w / 8, w * 7 / 8)
        };
        let (top, bottom) = (h / 10, h * 9 / 10);
        let (mut total, mut lit, mut panel, mut bright, mut cyan) = (0u64, 0u64, 0u64, 0u64, 0u64);
        // Bounded 3px sample grid; use actual RGB8 readback before file IO.
        for y in (0..h).step_by(3) {
            for x in (0..w).step_by(3) {
                let i = (y * w + x) * 3;
                let (r, g, b) = (
                    i16::from(rgb[i]),
                    i16::from(rgb[i + 1]),
                    i16::from(rgb[i + 2]),
                );
                let high = r.max(g).max(b);
                let low = r.min(g).min(b);
                total += 1;
                if high >= 32 {
                    lit += 1;
                }
                if x >= left && x < right && y >= top && y < bottom {
                    panel += 1;
                    if low >= 180 && high - low <= 45 {
                        bright += 1;
                    }
                    if b >= 120 && g >= 120 && g - r >= 28 && b - r >= 28 {
                        cyan += 1;
                    }
                }
            }
        }
        (total > 0 && panel > 0).then(|| Self {
            nonblack: lit as f64 / total as f64,
            bright: bright as f64 / panel as f64,
            cyan: cyan as f64 / panel as f64,
        })
    }
    fn ready(self) -> bool {
        self.nonblack >= 0.15 && self.bright >= 0.002 && self.cyan >= 0.0015
    }
}

// These regions are calibrated ONLY to the supplied 1280x720 Cozy native
// references. Do not silently apply them to another aspect, UI-scale, theme,
// or a future layout. A current rendered readback is still mandatory.
const COZY_SIZE: UVec2 = UVec2::new(1280, 720);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CozyCaptureView {
    Home,
    // The production Core fieldbook has a different layout from the
    // original Studio examples. Keep their calibrated gates independent.
    ProductionHome,
    ProductionSettings,
    Settings,
    Hud,
    HudScan,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CozyRegion {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}
impl CozyRegion {
    const fn new(left: usize, top: usize, right: usize, bottom: usize) -> Self {
        Self { left, top, right, bottom }
    }
    fn contains(self, point: Vec2) -> bool {
        point.is_finite()
            && point.x >= self.left as f32 && point.x < self.right as f32
            && point.y >= self.top as f32 && point.y < self.bottom as f32
    }
    fn contains_region(self, other: Self) -> bool {
        other.left >= self.left && other.top >= self.top
            && other.right <= self.right && other.bottom <= self.bottom
            && other.right > other.left && other.bottom > other.top
    }
    fn overlaps(self, rhs: Self) -> bool {
        self.left < rhs.right && self.right > rhs.left && self.top < rhs.bottom && self.bottom > rhs.top
    }
    fn measure(self, rgb: &[u8]) -> CozyInks {
        let (mut samples, mut paper, mut ink) = (0u64, 0u64, 0u64);
        for y in (self.top..self.bottom).step_by(2) {
            for x in (self.left..self.right).step_by(2) {
                let i = (y * COZY_SIZE.x as usize + x) * 3;
                let (r, g, b) = (i16::from(rgb[i]), i16::from(rgb[i + 1]), i16::from(rgb[i + 2]));
                // Color neighborhoods around actual cream #FFF1CF and teal
                // ink #173D42; the broad legacy cyan/neutral tests are not
                // reused to admit Cozy screenshots.
                paper += u64::from(cozy_paper(r, g, b));
                ink += u64::from(cozy_ink(r, g, b));
                samples += 1;
            }
        }
        CozyInks { paper: paper as f64 / samples as f64, ink: ink as f64 / samples as f64 }
    }
}
fn cozy_paper(r: i16, g: i16, b: i16) -> bool {
    r >= 230 && g >= 205 && (150..=237).contains(&b) && r - g >= 5 && g - b >= 12
}
fn cozy_ink(r: i16, g: i16, b: i16) -> bool {
    r <= 58 && (32..=110).contains(&g) && (35..=115).contains(&b)
        && g - r >= 12 && (g - b).abs() <= 25
}
fn cozy_button_tint(r: i16, g: i16, b: i16) -> bool {
    // Genuine Core Home button artwork: active amber (245,178,114 in
    // aafa60f) or idle mint (213,232,217). Paper itself is neither. The
    // local dark-glyph check is also mandatory, as mint can occur in scenery.
    let amber = r >= 215 && (145..=220).contains(&g) && (60..=160).contains(&b)
        && r - g >= 18 && g - b >= 20;
    let mint = (145..=225).contains(&r) && (175..=245).contains(&g)
        && (155..=237).contains(&b) && g - r >= 8 && (0..=32).contains(&(g-b))
        && r.max(g).max(b) - r.min(g).min(b) <= 65;
    amber || mint
}
const COZY_HEADER: CozyRegion = CozyRegion::new(80, 55, 500, 255);
const COZY_BODY: CozyRegion = CozyRegion::new(80, 255, 500, 610);
const COZY_WALLET: CozyRegion = CozyRegion::new(82, 25, 219, 67);
const COZY_DEVICE: CozyRegion = CozyRegion::new(92, 630, 236, 686);
const COZY_RADIO: CozyRegion = CozyRegion::new(1101, 23, 1247, 58);
const COZY_SAMPLE: CozyRegion = CozyRegion::new(1040, 615, 1248, 689);
// Core Home: the left fieldbook only, not fixed old action Y coordinates.
// Local ROIs are derived from the exact laid-out glyph quads in this envelope.
const COZY_PRODUCTION_TITLE: CozyRegion = CozyRegion::new(80, 55, 520, 250);
const COZY_PRODUCTION_ACTIONS: CozyRegion = CozyRegion::new(80, 140, 520, 625);
const COZY_PRODUCTION_ANCHORS: usize = 4;
// E237 centers the actual 560px book. Preserve old calibration for archived
// negative/legacy images, but measure new localized captions in its real lane.
const COZY_CENTER_TITLE: CozyRegion=CozyRegion::new(415,55,875,250);
const COZY_CENTER_ACTIONS: CozyRegion=CozyRegion::new(415,135,875,625);
const COZY_CENTER_HEADER_PAPER: CozyRegion=CozyRegion::new(430,55,855,190);
const COZY_CENTER_BODY_PAPER: CozyRegion=CozyRegion::new(430,310,855,610);
const COZY_SECTION_ANCHORS:usize=6;
// Separate centered production Settings book at 1280x720/default UI scale.
// Header/footer are sticky; the focused actual Language/Graphics row may
// scroll vertically rather than live at a fixed old Y coordinate.
const COZY_SETTINGS_HEADER: CozyRegion = CozyRegion::new(145, 32, 1135, 180);
const COZY_SETTINGS_BODY: CozyRegion = CozyRegion::new(145, 100, 1135, 635);
const COZY_SETTINGS_FOOTER: CozyRegion = CozyRegion::new(145, 545, 1135, 696);
const COZY_SETTINGS_PAPER: [CozyRegion; 3] = [CozyRegion::new(145,45,1135,130),
    CozyRegion::new(145,150,1135,600), CozyRegion::new(145,610,1135,680)];
const COZY_SETTINGS_ANCHORS: usize = 8;
const SETTINGS_FOCUS_KEY: &str = "menu:Change(Language, 1)";
const SETTINGS_CONTROLS: [&str; 3] = [SETTINGS_FOCUS_KEY, "menu:Back", "menu:ApplyOptions"];
#[derive(Clone, Copy, Debug)]
struct CozyInks { paper: f64, ink: f64 }
impl CozyInks {
    fn meets(self, paper: f64, ink: f64) -> bool {
        self.paper >= paper && self.ink >= ink
    }
}
#[derive(Clone, Copy, Debug)]
struct CozyCoverage {
    header: CozyInks,
    body: CozyInks,
    wallet: CozyInks,
    device: CozyInks,
    radio: CozyInks,
    sample: CozyInks,
}
impl CozyCoverage {
    fn measure(width: u32, height: u32, rgb: &[u8]) -> Option<Self> {
        if (width, height) != (COZY_SIZE.x, COZY_SIZE.y)
            || (width as usize).checked_mul(height as usize)?.checked_mul(3)? != rgb.len()
        {
            return None;
        }
        Some(Self {
            header: COZY_HEADER.measure(rgb),
            body: COZY_BODY.measure(rgb),
            wallet: COZY_WALLET.measure(rgb),
            device: COZY_DEVICE.measure(rgb),
            radio: COZY_RADIO.measure(rgb),
            sample: COZY_SAMPLE.measure(rgb),
        })
    }
    fn ready(self, view: CozyCaptureView) -> bool {
        match view {
            CozyCaptureView::Home | CozyCaptureView::Settings => {
                self.header.meets(0.50, 0.04) && self.body.meets(0.30, 0.015)
            }
            // Production Home must use its own actual local anchor ROIs;
            // there is no broad-pixel-only fallback.
            CozyCaptureView::ProductionHome | CozyCaptureView::ProductionSettings => false,
            CozyCaptureView::Hud | CozyCaptureView::HudScan => {
                self.wallet.meets(0.65, 0.015)
                    && self.device.meets(0.012, 0.25)
                    && self.radio.meets(0.02, 0.20)
                    && (view != CozyCaptureView::HudScan || self.sample.meets(0.65, 0.01))
            }
        }
    }
}
/// Physical-pixel geometry around the actual expected label quads. This is
/// intentionally a small glyph-local color test, not the percentage of ink
/// anywhere in the whole fieldbook. Sample every pixel (thin fonts and
/// antialiasing are otherwise sensitive to the 2px sampling phase).
#[derive(Clone, Copy, Debug)]
struct LocalCozyInk {
    paper: f64,
    ink: f64,
    tint: f64,
    ink_pixels: u32,
}
impl LocalCozyInk {
    fn measure(region: CozyRegion, rgb: &[u8]) -> Self {
        let (mut samples, mut paper, mut ink, mut tint) = (0u32, 0u32, 0u32, 0u32);
        for y in region.top..region.bottom {
            for x in region.left..region.right {
                let i = (y * COZY_SIZE.x as usize + x) * 3;
                let (r, g, b) = (i16::from(rgb[i]), i16::from(rgb[i + 1]), i16::from(rgb[i + 2]));
                paper += u32::from(cozy_paper(r, g, b));
                ink += u32::from(cozy_ink(r, g, b));
                tint += u32::from(cozy_button_tint(r, g, b));
                samples += 1;
            }
        }
        Self {
            paper: f64::from(paper) / f64::from(samples),
            ink: f64::from(ink) / f64::from(samples),
            tint: f64::from(tint) / f64::from(samples),
            ink_pixels: ink,
        }
    }
    fn title_ready(self) -> bool {
        self.paper >= 0.30 && self.ink >= 0.10
    }
    fn action_ready(self) -> bool {
        // Bound to visible caption quads with a 3px margin. aafa60f's
        // complete old render has 25+ dark ink pixels and ~.86+ tint even
        // with its admittedly thin caption; its actual partial readback has
        // the caption, but zero tint. Do not equate this with font-legibility
        // quality approval (the corrected bold caption needs visual review).
        self.tint >= 0.55 && self.ink >= 0.006 && self.ink_pixels >= 16
    }
}
fn production_regions_valid(regions: &[CozyRegion; COZY_PRODUCTION_ANCHORS]) -> bool {production_regions_valid_at(regions,false)}
fn production_regions_valid_at(regions:&[CozyRegion;COZY_PRODUCTION_ANCHORS],centered:bool)->bool{
    let (title,actions)=if centered{(COZY_CENTER_TITLE,COZY_CENTER_ACTIONS)}else{(COZY_PRODUCTION_TITLE,COZY_PRODUCTION_ACTIONS)};
    title.contains_region(regions[0])
        && regions[0].right - regions[0].left >= 40
        && regions[0].bottom - regions[0].top >= 12
        && regions[1..].iter().all(|&r| actions.contains_region(r)
            && (20..=350).contains(&(r.right - r.left))
            && (9..=48).contains(&(r.bottom - r.top)))
        // Localized title and three action rows must be independent, in
        // the real menu order, not multiple labels over the same color patch.
        && regions.windows(2).all(|pair| pair[0].bottom <= pair[1].top)
}
#[derive(Clone, Copy, Debug)]
struct ProductionHomeCoverage {
    header_paper: f64,
    body_paper: f64,
    title: LocalCozyInk,
    actions: [LocalCozyInk; 3],
}
impl ProductionHomeCoverage {
    fn measure(width: u32, height: u32, rgb: &[u8], regions: &[CozyRegion; COZY_PRODUCTION_ANCHORS]) -> Option<Self> {
        Self::measure_at(width,height,rgb,regions,false)
    }
    fn measure_at(width:u32,height:u32,rgb:&[u8],regions:&[CozyRegion;COZY_PRODUCTION_ANCHORS],centered:bool)->Option<Self>{
        if !production_regions_valid_at(regions,centered){return None;}
        let broad=CozyCoverage::measure(width,height,rgb)?;
        let (header_paper,body_paper)=if centered{(COZY_CENTER_HEADER_PAPER.measure(rgb).paper,COZY_CENTER_BODY_PAPER.measure(rgb).paper)}else{(broad.header.paper,broad.body.paper)};
        let [title, solo, host, join] = regions.map(|r| LocalCozyInk::measure(r, rgb));
        Some(Self { header_paper, body_paper,
            title, actions: [solo, host, join] })
    }
    fn ready(self) -> bool {
        self.header_paper >= 0.50 && self.body_paper >= 0.30
            && self.title.title_ready() && self.actions.into_iter().all(LocalCozyInk::action_ready)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct SettingsSemanticWitness {
    // title, Language/current value, Graphics/current value, focused +,
    // Cancel/Apply. Each final three anchors also owns an actual WidgetKey.
    regions: [CozyRegion; COZY_SETTINGS_ANCHORS],
    controls: [Entity; 3],
    control_regions: [CozyRegion; 3],
}
impl SettingsSemanticWitness {
    fn valid(&self) -> bool {
        let r = &self.regions;
        let valid_label = |allowed: CozyRegion, item: CozyRegion, min_width: usize| {
            allowed.contains_region(item) && item.right - item.left >= min_width
                && (8..=52).contains(&(item.bottom - item.top))
        };
        if !valid_label(COZY_SETTINGS_HEADER,r[0],40)
            || !(1..5).all(|i| valid_label(COZY_SETTINGS_BODY,r[i],20))
            || !valid_label(COZY_SETTINGS_BODY,r[5],8)
            || !valid_label(COZY_SETTINGS_FOOTER,r[6],20)
            || !valid_label(COZY_SETTINGS_FOOTER,r[7],20) { return false; }
        // Header, scrolled active option cards, and fixed footer must be
        // separate; same-card label above value and focused plus beside its
        // real value. Labels/values may be in either responsive column.
        if r[1..6].iter().any(|a| a.top < r[0].bottom || a.bottom > r[6].top.min(r[7].top))
            || r[1].bottom > r[2].top || r[3].bottom > r[4].top
            || r[2].right > r[5].left || r[2].bottom <= r[5].top || r[5].bottom <= r[2].top
            || r[6].right > r[7].left || r[6].bottom <= r[7].top || r[7].bottom <= r[6].top
            || r.iter().enumerate().any(|(i,a)| r[i+1..].iter().any(|b| a.overlaps(*b)))
        { return false; }
        let permitted = [COZY_SETTINGS_BODY,COZY_SETTINGS_FOOTER,COZY_SETTINGS_FOOTER];
        self.control_regions.iter().enumerate().all(|(i,&button)| permitted[i].contains_region(button)
            && button.contains_region(r[i+5]) && button.right - button.left >= 20
            && button.bottom - button.top >= 20)
            && self.controls.iter().copied().collect::<std::collections::BTreeSet<_>>().len() == 3
    }
}
#[derive(Clone, Copy, Debug)]
struct ProductionSettingsCoverage {
    paper_header: f64,
    paper_body: f64,
    paper_footer: f64,
    title: LocalCozyInk,
    option_text: [LocalCozyInk; 4],
    focus_caption: LocalCozyInk,
    footer_captions: [LocalCozyInk; 2],
    control_art: [LocalCozyInk; 3],
}
impl ProductionSettingsCoverage {
    fn measure(width: u32, height: u32, rgb: &[u8], witness: &SettingsSemanticWitness) -> Option<Self> {
        if (width,height) != (COZY_SIZE.x,COZY_SIZE.y)
            || (width as usize).checked_mul(height as usize)?.checked_mul(3)? != rgb.len()
            || !witness.valid() { return None; }
        let [paper_header,paper_body,paper_footer] = COZY_SETTINGS_PAPER.map(|r| r.measure(rgb).paper);
        let [title,language,language_value,graphics,graphics_value,focus_caption,cancel,apply] =
            witness.regions.map(|r| LocalCozyInk::measure(r,rgb));
        Some(Self { paper_header,paper_body,paper_footer,title,
            option_text:[language,language_value,graphics,graphics_value],focus_caption,
            footer_captions:[cancel,apply],control_art:witness.control_regions.map(|r|LocalCozyInk::measure(r,rgb)) })
    }
    fn ready(self) -> bool {
        // Old dark-Cyan panels can themselves look like ink: require the
        // actual centered paper book AND dark text on paper in each visible
        // option. Approved native Home's small paper caption has .787 paper,
        // .059 ink; its tinted actual action caption has .735 tint/.107 ink.
        self.paper_header >= 0.45 && self.paper_body >= 0.40 && self.paper_footer >= 0.30
            && self.title.title_ready()
            && self.option_text.into_iter().all(|a| a.paper >= 0.45 && a.ink >= 0.02 && a.ink_pixels >= 12)
            && self.focus_caption.tint >= 0.45 && self.focus_caption.ink >= 0.02 && self.focus_caption.ink_pixels >= 6
            && self.footer_captions.into_iter().all(LocalCozyInk::action_ready)
            && self.control_art.into_iter().all(|a|a.tint >= 0.35)
    }
}
/// Each separated E237 category gets its own real screenshot. Same pixel
/// thresholds as the old combined witness, no duplicate/synthetic anchors.
#[derive(Clone,Debug,PartialEq,Eq)]
struct SectionSettingsWitness {
    regions:[CozyRegion;COZY_SECTION_ANCHORS],
    controls:[Entity;3],control_regions:[CozyRegion;3],
}
impl SectionSettingsWitness{
    fn valid(&self)->bool{
        let r=&self.regions;
        let valid=|allowed:CozyRegion,v:CozyRegion,width:usize|allowed.contains_region(v)&&v.right-v.left>=width&&(8..=52).contains(&(v.bottom-v.top));
        if !valid(COZY_SETTINGS_HEADER,r[0],40)||!valid(COZY_SETTINGS_BODY,r[1],20)||!valid(COZY_SETTINGS_BODY,r[2],20)||!valid(COZY_SETTINGS_BODY,r[3],8)||!valid(COZY_SETTINGS_FOOTER,r[4],20)||!valid(COZY_SETTINGS_FOOTER,r[5],20){return false;}
        if r[1..4].iter().any(|a|a.top<r[0].bottom||a.bottom>r[4].top.min(r[5].top))||r[1].bottom>r[2].top||r[2].right>r[3].left||r[2].bottom<=r[3].top||r[3].bottom<=r[2].top||r[4].right>r[5].left||r[4].bottom<=r[5].top||r[5].bottom<=r[4].top||r.iter().enumerate().any(|(i,a)|r[i+1..].iter().any(|b|a.overlaps(*b))){return false;}
        let allowed=[COZY_SETTINGS_BODY,COZY_SETTINGS_FOOTER,COZY_SETTINGS_FOOTER];
        self.controls.iter().copied().collect::<std::collections::BTreeSet<_>>().len()==3&&self.control_regions.iter().enumerate().all(|(i,&b)|allowed[i].contains_region(b)&&b.contains_region(r[i+3])&&b.right-b.left>=20&&b.bottom-b.top>=20)
    }
    fn pixels_ready(&self,width:u32,height:u32,rgb:&[u8])->bool{
        if (width,height)!=(COZY_SIZE.x,COZY_SIZE.y)||rgb.len()!=width as usize*height as usize*3||!self.valid(){return false;}
        let [ph,pb,pf]=COZY_SETTINGS_PAPER.map(|r|r.measure(rgb).paper);
        let [title,label,value,focus,cancel,apply]=self.regions.map(|r|LocalCozyInk::measure(r,rgb));
        ph>=0.45&&pb>=0.40&&pf>=0.30&&title.title_ready()&&[label,value].into_iter().all(|a|a.paper>=0.45&&a.ink>=0.02&&a.ink_pixels>=12)&&focus.tint>=0.45&&focus.ink>=0.02&&focus.ink_pixels>=6&&[cancel,apply].into_iter().all(LocalCozyInk::action_ready)&&self.control_regions.iter().all(|r|LocalCozyInk::measure(*r,rgb).tint>=0.35)
    }
}
/// Exact strings are supplied by the actual local view owner (not guessed
/// from the screenshot or from a filename). The region is fixed by the
/// calibrated layout; a different page can have matching colors but not
/// matching visible anchor text. This type carries no authority/game state.
#[derive(Clone, Debug)]
pub(crate) struct CozyCaptureSpec {
    view: CozyCaptureView,
    labels: Vec<(CozyRegion, String)>,
    centered_home:bool,
    section:Option<Setting>,
}
impl CozyCaptureSpec {
    pub(crate) fn menu(view: CozyCaptureView, title: &str, action: &str) -> Option<Self> {
        if !matches!(view, CozyCaptureView::Home | CozyCaptureView::Settings)
            || title.trim().is_empty() || action.trim().is_empty() || title == action
        {
            return None;
        }
        Some(Self { view, labels: vec![(COZY_HEADER, title.into()), (COZY_BODY, action.into())],centered_home:false,section:None })
    }
    /// The actual fresh production Home has these four localized required
    /// labels. Use each rendered caption's own tight glyph ROI, and require
    /// all three real action button artworks, not just the first text label.
    fn production_home(title: &str, solo: &str, host: &str, join: &str) -> Option<Self> {
        let texts = [title, solo, host, join];
        if texts.iter().any(|text| text.trim().is_empty())
            || texts.iter().map(|text| text.trim()).collect::<std::collections::BTreeSet<_>>().len() != texts.len()
        { return None; }
        Some(Self { view: CozyCaptureView::ProductionHome,centered_home:false,section:None, labels: vec![
            (COZY_PRODUCTION_TITLE, title.into()),
            (COZY_PRODUCTION_ACTIONS, solo.into()),
            (COZY_PRODUCTION_ACTIONS, host.into()),
            (COZY_PRODUCTION_ACTIONS, join.into()),
        ] })
    }
    fn centered_home(title:&str,solo:&str,coop:&str,options:&str)->Option<Self>{
        let mut spec=Self::production_home(title,solo,coop,options)?;
        spec.centered_home=true;
        spec.labels[0].0=COZY_CENTER_TITLE;
        for (region,_) in &mut spec.labels[1..]{*region=COZY_CENTER_ACTIONS;}
        Some(spec)
    }
    /// Review the actual live Language/Graphics section after the native
    /// review has focused Language +. Use the same title/value implementation
    /// as the production settings menu, including current preview choices.
    fn production_settings(prefs: &Preferences) -> Self {
        let lang = prefs.language;
        Self { view: CozyCaptureView::ProductionSettings,centered_home:false,section:None, labels: vec![
            (COZY_SETTINGS_HEADER,lang.text("Einstellungen","Settings").into()),
            (COZY_SETTINGS_BODY,Setting::Language.title(prefs).into()),
            (COZY_SETTINGS_BODY,Setting::Language.value(prefs)),
            (COZY_SETTINGS_BODY,Setting::Graphics.title(prefs).into()),
            (COZY_SETTINGS_BODY,Setting::Graphics.value(prefs)),
            (COZY_SETTINGS_BODY,"+".into()),
            (COZY_SETTINGS_FOOTER,lang.text("Abbrechen","Cancel").into()),
            (COZY_SETTINGS_FOOTER,lang.text("Übernehmen","Apply").into()),
        ] }
    }
    fn production_settings_section(prefs:&Preferences,setting:Setting)->Self{
        let lang=prefs.language;
        Self{view:CozyCaptureView::ProductionSettings,centered_home:false,section:Some(setting),labels:vec![
            (COZY_SETTINGS_HEADER,lang.text("Einstellungen","Settings").into()),
            (COZY_SETTINGS_BODY,setting.title(prefs).into()),
            (COZY_SETTINGS_BODY,setting.value(prefs)),
            (COZY_SETTINGS_BODY,"+".into()),
            (COZY_SETTINGS_FOOTER,lang.text("Abbrechen","Cancel").into()),
            (COZY_SETTINGS_FOOTER,lang.text("Übernehmen","Apply").into()),
        ]}
    }
    fn section_focus(&self)->&'static str{if self.section==Some(Setting::Graphics){"menu:Change(Graphics, 1)"}else{SETTINGS_FOCUS_KEY}}
    /// A representative populated HUD: use the actual wallet, device and
    /// radio values supplied by the confirmed HUD adapter. Optional scan is
    /// an additional required visible material, not invented from a planet.
    pub(crate) fn hud(wallet: &str, device: &str, radio: &str, sample: Option<&str>) -> Option<Self> {
        let mut labels = vec![(COZY_WALLET, wallet.into()), (COZY_DEVICE, device.into()), (COZY_RADIO, radio.into())];
        if let Some(sample) = sample { labels.push((COZY_SAMPLE, sample.into())); }
        if labels.iter().any(|(_, text): &(CozyRegion, String)| text.trim().is_empty()) {
            return None;
        }
        Some(Self { view: if sample.is_some() { CozyCaptureView::HudScan } else { CozyCaptureView::Hud }, labels,centered_home:false,section:None })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CozySemanticWitness {
    camera: Entity,
    anchors: Vec<Entity>,
    // Only the production Home uses actual per-label geometry. Store it in
    // the witness so a replaced/moved layout during readback fails closed.
    local_regions: Option<[CozyRegion; COZY_PRODUCTION_ANCHORS]>,
    settings: Option<SettingsSemanticWitness>,
    section_settings:Option<SectionSettingsWitness>,
}
/// Same glyph quad geometry as Bevy's UI renderer, including actual atlas
/// dimensions. Require every glyph corner inside allowed physical book ROI
/// and inherited clip; reject malformed/wrapped/clipped action text.
fn production_glyph_region(
    allowed: CozyRegion,
    node: &ComputedNode,
    transform: &UiGlobalTransform,
    layout: &TextLayoutInfo,
    clip: Option<&CalculatedClip>,
) -> Option<CozyRegion> {
    let line = layout.glyphs.first()?.line_index;
    if layout.glyphs.iter().any(|g| g.line_index != line) { return None; }
    let affine = transform.affine();
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    for glyph in &layout.glyphs {
        let half = glyph.atlas_info.rect.size() * 0.5;
        if !half.is_finite() || half.x < 0.0 || half.y < 0.0 { return None; }
        let origin = node.content_box().min + glyph.position;
        for offset in [Vec2::new(-half.x, -half.y), Vec2::new(half.x, -half.y),
            Vec2::new(-half.x, half.y), Vec2::new(half.x, half.y)] {
            let p = affine.transform_point2(origin + offset);
            if !allowed.contains(p) || clip.is_some_and(|c| !c.contains_point(p)) { return None; }
            min = min.min(p);
            max = max.max(p);
        }
    }
    if !min.is_finite() || !max.is_finite() { return None; }
    // Small local margin for adjacent actual button fill; floor/ceil to
    // stable physical integer pixels, never sample outside book envelope.
    let tight = CozyRegion::new(
        (min.x.floor() - 3.0).max(0.0) as usize,
        (min.y.floor() - 3.0).max(0.0) as usize,
        (max.x.ceil() + 3.0) as usize,
        (max.y.ceil() + 3.0) as usize,
    );
    allowed.contains_region(tight).then_some(tight)
}
/// Actual button quad, in the same physical coordinates as the child
/// glyphs. It must really be contained in the focused scrolled body or
/// fixed footer and inherited clip, not just exist as a native entity.
fn settings_button_region(allowed: CozyRegion,node: &ComputedNode,transform: &UiGlobalTransform,
    clip: Option<&CalculatedClip>) -> Option<CozyRegion> {
    let half = node.size() * 0.5;
    if !half.is_finite() || half.x <= 0. || half.y <= 0. {return None;}
    let affine = transform.affine();
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    for corner in [Vec2::new(-half.x,-half.y),Vec2::new(half.x,-half.y),Vec2::new(-half.x,half.y),Vec2::new(half.x,half.y)] {
        let p = affine.transform_point2(corner);
        if !allowed.contains(p) || clip.is_some_and(|c| !c.contains_point(p)) { return None; }
        min = min.min(p); max = max.max(p);
    }
    let r = CozyRegion::new(min.x.floor() as usize,min.y.floor() as usize,max.x.ceil() as usize,max.y.ceil() as usize);
    allowed.contains_region(r).then_some(r)
}
#[derive(SystemParam)]
struct CozyUiProbe<'w, 's> {
    labels: Query<'w, 's, (
        Entity, &'static Text, &'static TextColor, &'static ComputedNode,
        &'static UiGlobalTransform, &'static InheritedVisibility,
        &'static ComputedUiTargetCamera, &'static ComputedUiRenderTargetInfo,
        &'static TextLayoutInfo, Option<&'static CalculatedClip>,Option<&'static crate::menu::theme::TypeRole>,
    )>,
    cameras: Query<'w, 's, (&'static Camera, &'static RenderTarget)>,
    primary: Query<'w, 's, Entity, With<PrimaryWindow>>,
    parents: Query<'w,'s,&'static ChildOf>,
    button_keys: Query<'w,'s,(&'static WidgetKey,Has<InteractionDisabled>),With<Button>>,
    button_nodes: Query<'w,'s,(&'static ComputedNode,&'static UiGlobalTransform,&'static InheritedVisibility,
        &'static ComputedUiTargetCamera,&'static ComputedUiRenderTargetInfo,Option<&'static CalculatedClip>),With<Button>>,
    focus: Option<Res<'w,InputFocus>>,
}
impl CozyUiProbe<'_, '_> {
    // Many unrelated settings render "+". Check the actual owning
    // button, exactly the current native InputFocus for Language+, never a
    // coincidentally similar glyph elsewhere or an InteractionDisabled key.
    fn settings_widget_identity(&self,label:Entity,index:usize) -> Option<Entity> {
        self.settings_widget_identity_at(label,index,5,SETTINGS_FOCUS_KEY)
    }
    fn settings_widget_identity_at(&self,label:Entity,index:usize,offset:usize,focus_key:&str)->Option<Entity>{
        let i=index.checked_sub(offset)?;
        let expected=*([focus_key,"menu:Back","menu:ApplyOptions"].get(i)?);
        let mut entity = label;
        for _ in 0..16 {
            if let Ok((key,disabled)) = self.button_keys.get(entity) {
                return (!disabled && key.0 == expected
                    && (i != 0 || self.focus.as_ref().and_then(|f| f.get()) == Some(entity))).then_some(entity);
            }
            entity = self.parents.get(entity).ok()?.parent();
        }
        None
    }
    fn settings_widget(&self,label:Entity,index:usize,camera:Entity) -> Option<(Entity,CozyRegion)> {
        self.settings_widget_at(label,index,camera,5,SETTINGS_FOCUS_KEY)
    }
    fn settings_widget_at(&self,label:Entity,index:usize,camera:Entity,offset:usize,focus_key:&str)->Option<(Entity,CozyRegion)>{
        let entity=self.settings_widget_identity_at(label,index,offset,focus_key)?;
        let (node,transform,visible,target,info,clip) = self.button_nodes.get(entity).ok()?;
        if !visible.get() || node.is_empty() || info.physical_size() != COZY_SIZE || target.get() != Some(camera) { return None; }
        let allowed = if index == offset {COZY_SETTINGS_BODY} else {COZY_SETTINGS_FOOTER};
        Some((entity,settings_button_region(allowed,node,transform,clip)?))
    }
    fn witness(&self, spec: &CozyCaptureSpec) -> Option<CozySemanticWitness> {
        let primary = self.primary.single().ok()?;
        let mut candidates = BTreeMap::<Entity, Vec<Vec<(Entity, Option<CozyRegion>,Option<(Entity,CozyRegion)>)>>>::new();
        for (entity, text, color, node, transform, visibility, target, info, layout, clip,role) in &self.labels {
            // Mirror the real UI draw extraction: invisible/empty/unlaid-out
            // text, off-target cameras, or fully clipped nodes do not count.
            if !visibility.get() || node.is_empty() || !node.size().is_finite()
                || color.0.alpha() <= 0.1 || layout.glyphs.is_empty()
                || info.physical_size() != COZY_SIZE
            {
                continue;
            }
            let Some(camera) = target.get() else { continue; };
            let Ok((cam, rt)) = self.cameras.get(camera) else { continue; };
            if !cam.is_active || cam.viewport.is_some()
                || !(matches!(rt, RenderTarget::Window(WindowRef::Primary))
                    || matches!(rt, RenderTarget::Window(WindowRef::Entity(e)) if *e == primary))
            {
                continue;
            }
            // The UI renderer transforms laid-out glyph positions by the
            // node content-box origin. Count glyph centers in the expected
            // physical region and actual clip, not just a nonempty Text.
            for (index, (region, expected)) in spec.labels.iter().enumerate() {
                if text.0.trim()!=expected.trim(){continue;}
                if spec.section.is_some()&&index==1&&role!=Some(&crate::menu::theme::TypeRole::Heading){continue;}
                if spec.centered_home&&index>0{
                    let expected=["menu:OpenSolo","menu:OpenCoop","menu:Options"][index-1];
                    let mut e=entity;let mut owns=false;
                    for _ in 0..16{
                        if let Ok((key,disabled))=self.button_keys.get(e){owns=!disabled&&key.0==expected;break;}
                        let Ok(p)=self.parents.get(e)else{break}; e=p.parent();
                    }
                    if !owns{continue;}
                }
                let visible = layout.glyphs.iter().filter(|glyph| {
                    let point = transform.affine().transform_point2(node.content_box().min + glyph.position);
                    region.contains(point) && clip.is_none_or(|clip| clip.contains_point(point))
                }).count();
                if visible == 0 || visible.saturating_mul(4) < layout.glyphs.len().saturating_mul(3) {
                    continue;
                }
                let local = if matches!(spec.view,CozyCaptureView::ProductionHome|CozyCaptureView::ProductionSettings) {
                    let Some(tight) = production_glyph_region(*region, node, transform, layout, clip) else { continue; };
                    Some(tight)
                } else { None };
                let offset=if spec.section.is_some(){3}else{5};
                let control = if spec.view == CozyCaptureView::ProductionSettings && index >= offset {
                    let Some(widget)=self.settings_widget_at(entity,index,camera,offset,spec.section_focus())else{continue};
                    Some(widget)
                } else {None};
                candidates.entry(camera).or_insert_with(|| vec![vec![]; spec.labels.len()])[index].push((entity, local, control));
            }
        }
        // All anchors must be distinct, on one real active primary UI
        // camera, and unambiguous. A stale/duplicate view does not qualify.
        let mut complete = candidates.into_iter().filter_map(|(camera, slots)| {
            if slots.iter().any(|s| s.len() != 1) { return None; }
            let anchors: Vec<_> = slots.iter().map(|s| s[0].0).collect();
            let unique = anchors.iter().copied().collect::<std::collections::BTreeSet<_>>();
            if unique.len() != anchors.len() { return None; }
            let local_regions = if spec.view == CozyCaptureView::ProductionHome {
                let local: [CozyRegion; COZY_PRODUCTION_ANCHORS] = slots.iter()
                    .map(|s| s[0].1).collect::<Option<Vec<_>>>()?.try_into().ok()?;
                if !production_regions_valid_at(&local,spec.centered_home) { return None; }
                Some(local)
            } else { None };
            let settings = if spec.view == CozyCaptureView::ProductionSettings && spec.section.is_none() {
                let regions: [CozyRegion;COZY_SETTINGS_ANCHORS] = slots.iter()
                    .map(|s|s[0].1).collect::<Option<Vec<_>>>()?.try_into().ok()?;
                let buttons: [(Entity,CozyRegion);3] = slots[5..].iter()
                    .map(|s|s[0].2).collect::<Option<Vec<_>>>()?.try_into().ok()?;
                let found = SettingsSemanticWitness { regions,controls:buttons.map(|b|b.0),control_regions:buttons.map(|b|b.1) };
                if !found.valid() { return None; }
                Some(found)
            } else {None};
            let section_settings=if spec.section.is_some(){
                let regions:[CozyRegion;COZY_SECTION_ANCHORS]=slots.iter().map(|s|s[0].1).collect::<Option<Vec<_>>>()?.try_into().ok()?;
                let buttons:[(Entity,CozyRegion);3]=slots[3..].iter().map(|s|s[0].2).collect::<Option<Vec<_>>>()?.try_into().ok()?;
                let found=SectionSettingsWitness{regions,controls:buttons.map(|b|b.0),control_regions:buttons.map(|b|b.1)};
                if !found.valid(){return None;} Some(found)
            }else{None};
            Some(CozySemanticWitness { camera, anchors, local_regions, settings,section_settings })
        });
        let first = complete.next()?;
        complete.next().is_none().then_some(first)
    }
}
/// Public within the core, for a future production Cozy capture adapter.
/// The snapshot is a live ECS witness, not proof pixels have been rendered.
pub(crate) fn cozy_live_witness(world: &mut World, spec: &CozyCaptureSpec) -> Option<CozySemanticWitness> {
    let mut system = SystemState::<CozyUiProbe>::new(world);
    system.get(world).ok()?.witness(spec)
}
/// Accept only the same actual visible anchors immediately before request and
/// at readback plus the independent calibrated localized pixels. This is a
/// capture-readiness gate, not OCR, not preference/receipt/visual acceptance.
pub(crate) fn cozy_capture_accepts(
    spec: &CozyCaptureSpec,
    before: &CozySemanticWitness,
    current: Option<&CozySemanticWitness>,
    width: u32,
    height: u32,
    rgb: &[u8],
) -> bool {
    if current != Some(before) { return false; }
    if spec.view == CozyCaptureView::ProductionHome {
        return before.local_regions.as_ref()
            .and_then(|r| ProductionHomeCoverage::measure_at(width,height,rgb,r,spec.centered_home))
            .is_some_and(ProductionHomeCoverage::ready);
    }
    if spec.view == CozyCaptureView::ProductionSettings {
        if spec.section.is_some(){return before.section_settings.as_ref().is_some_and(|w|w.pixels_ready(width,height,rgb));}
        return before.settings.as_ref().and_then(|w|ProductionSettingsCoverage::measure(width,height,rgb,w))
            .is_some_and(ProductionSettingsCoverage::ready);
    }
    CozyCoverage::measure(width, height, rgb).is_some_and(|c| c.ready(spec.view))
}

#[derive(Resource)]
struct Review {
    phase: Phase,
    profile: PathBuf,
    proof: PathBuf,
    step: u8,
    from: Instant,
    since: Instant,
    frame: u32,
    released: Option<KeyCode>,
    armed: Option<(Entity, Instant)>,
    capture: Option<CaptureAttempt>,
    accepted_captures: u8,
    cozy_home_capture: bool,
    baseline: Option<Preferences>,
    original: Option<Vec<u8>>,
    done: bool,
}
impl Review {
    fn next(&mut self, step: u8) {
        self.step = step;
        self.since = Instant::now();
        self.armed = None;
        self.capture = None;
        info!("REVIEW E191 {:?} stage={step}", self.phase);
    }
    fn age(&self) -> f64 {
        self.since.elapsed().as_secs_f64()
    }
}
fn local_folder(path: &Path) -> bool {
    if !path.is_absolute() || !path.is_dir() {
        return false;
    }
    for p in path.ancestors() {
        let Ok(m) = fs::symlink_metadata(p) else {
            return false;
        };
        if m.file_type().is_symlink() {
            return false;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return false;
            }
        }
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
        {
            return false;
        }
    }
    true
}
fn regular_file(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_file() || meta.file_type().is_symlink() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    true
}
fn absent(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}
fn prepare_review(phase: Phase) -> Option<Review> {
    if std::env::args_os().count() != 1
        || std::env::vars_os().any(|(key, _)| {
            let k = key.to_string_lossy();
            ((k.starts_with("EISPLANET_REVIEW_") && k != "EISPLANET_REVIEW_SIZE")
                || k == "EISPLANET_START"
                || k == "EISPLANET_DEMO")
        })
    {
        return None;
    }
    // Parent provides an isolated fresh profile, never an existing game slot.
    let profile = PathBuf::from(std::env::var_os("EISPLANET_E191_REVIEW_PROFILE")?);
    let actual = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let proof = PathBuf::from(std::env::var_os("EISPLANET_E191_REVIEW_PROOF")?);
    if !local_folder(&profile) || !local_folder(&proof) || !local_folder(&actual) {
        return None;
    }
    let cp = profile.canonicalize().ok()?;
    let ca = actual.canonicalize().ok()?;
    let ce = proof.canonicalize().ok()?;
    // Both siblings must be inside the explicitly named NEW review root,
    // not any arbitrary marked LocalAppData or linked real game directory.
    let parent = cp.parent()?;
    if cp != ca
        || cp.file_name()?.to_str()? != "profile"
        || ce.file_name()?.to_str()? != "proof"
        || ce.parent() != Some(parent)
        || !parent.file_name()?.to_str()?.starts_with("e191-native-")
        || !local_folder(&profile.join("Eisplanet"))
    {
        return None;
    }
    let marker = profile.join("e191-review.marker");
    if !regular_file(&marker) || fs::read_to_string(marker).ok()?.trim() != MARKER {
        return None;
    }
    let failure = match phase {
        Phase::Prepare => "prepare.fail",
        Phase::Restart => "restart.fail",
    };
    if !absent(&profile.join("Eisplanet/spielstand.eis"))
        || !absent(&proof.join(phase.file()))
        || !absent(&proof.join(failure))
    {
        return None;
    }
    let prefs_path = profile.join("Eisplanet/einstellungen.toml");
    let original = match phase {
        Phase::Prepare => {
            if !reports(&profile).ok()?.is_empty() {
                return None;
            }
            if !absent(&prefs_path) {
                if !regular_file(&prefs_path) {
                    return None;
                }
                // Only authorized isolated mute preset, no real player prefs.
                let content = fs::read_to_string(&prefs_path).ok()?;
                if content.trim() != "master = 0.0" {
                    return None;
                }
                Some(content.into_bytes())
            } else {
                None
            }
        }
        Phase::Restart => {
            if !regular_file(&proof.join(Phase::Prepare.file()))
                || reports(&profile).ok()?.len() != 1
                || !regular_file(&prefs_path)
            {
                return None;
            }
            Some(fs::read(&prefs_path).ok()?)
        }
    };
    let pictures = match phase {
        Phase::Prepare => &[
            "main-de.png",
            "draft-en.png",
            "draft-graphics-en.png",
            "main-en.png",
            "report-review.png",
        ][..],
        Phase::Restart => &["restart-main-en.png", "restart-settings-en.png", "restart-graphics-en.png"][..],
    };
    if pictures.iter().any(|name| !absent(&proof.join(name))) {
        return None;
    }
    let cozy_home_capture = match std::env::var("EISPLANET_E191_COZY_HOME_CAPTURE") {
        Ok(value) if value == "1" => true,
        Ok(value) if value == "0" => false,
        Err(std::env::VarError::NotPresent) => false,
        _ => return None,
    };
    if cozy_home_capture && crate::review_ui::size() != (COZY_SIZE.x, COZY_SIZE.y) {
        return None;
    }
    Some(Review {
        phase,
        profile,
        proof,
        step: if phase == Phase::Prepare { 0 } else { 30 },
        from: Instant::now(),
        since: Instant::now(),
        frame: 0,
        released: None,
        armed: None,
        capture: None,
        accepted_captures: 0,
        cozy_home_capture,
        baseline: None,
        original,
        done: false,
    })
}
fn reports(profile: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(profile)? {
        let entry = entry?;
        let raw = entry.file_name();
        if raw
            .to_string_lossy()
            .starts_with("Eisplanet-Playtest-Bericht-")
        {
            if !entry.file_type()?.is_dir() {
                return Err(std::io::Error::other("invalid report entry"));
            }
            found.push(entry.path());
        }
    }
    Ok(found)
}
fn checked_package(profile: &Path) -> bool {
    let Ok(found) = reports(profile) else {
        return false;
    };
    if found.len() != 1 || !local_folder(&found[0]) {
        return false;
    }
    let dir = &found[0];
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let names: Option<Vec<_>> = entries
        .map(|e| {
            let e = e.ok()?;
            if !regular_file(&e.path()) {
                return None;
            }
            Some(e.file_name().to_string_lossy().into_owned())
        })
        .collect();
    let Some(mut names) = names else {
        return false;
    };
    names.sort();
    if names != ["report.html", "report.txt"] {
        return false;
    }
    let Some(build) = build_id() else {
        return false;
    };
    let (Ok(txt), Ok(html)) = (
        fs::read_to_string(dir.join("report.txt")),
        fs::read_to_string(dir.join("report.html")),
    ) else {
        return false;
    };
    let metric_rows = txt
        .split_once("Freigegebene Messwerte\n")
        .map(|(_, tail)| {
            tail.lines()
                .take_while(|line| !line.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let permitted = [
        "Frames im Fenster:",
        "Frame-Durchschnitt:",
        "Frame P95:",
        "FPS:",
    ];
    if metric_rows.len() != permitted.len()
        || !metric_rows
            .iter()
            .zip(permitted)
            .all(|(line, name)| line.starts_with(name))
    {
        return false;
    }
    txt.contains(build.commit())
        && html.contains(build.commit())
        && txt.contains(STEPS)
        && html.contains(STEPS)
        && !txt.contains(DISCARD_STEPS)
        && !html.contains(DISCARD_STEPS)
        && txt
            .lines()
            .find_map(|s| s.strip_prefix("Frames im Fenster: "))
            .and_then(|s| s.parse::<usize>().ok())
            .is_some_and(|n| n > 0)
        && txt.contains("Bild: nicht enthalten")
        && !txt.contains("RTT:")
        && !html.contains("screenshot.png")
        && html.contains("Content-Security-Policy")
}
fn native_key(
    world: &mut World,
    window: Entity,
    code: KeyCode,
    logical: Key,
    state: ButtonState,
    text: Option<&str>,
) {
    world.write_message(KeyboardInput {
        key_code: code,
        logical_key: logical,
        state,
        text: text.map(Into::into),
        repeat: false,
        window,
    });
}
fn press(
    world: &mut World,
    review: &mut Review,
    window: Entity,
    code: KeyCode,
    logical: Key,
    text: Option<&str>,
) {
    native_key(world, window, code, logical, ButtonState::Pressed, text);
    review.released = Some(code);
}
fn menu_entity(world: &mut World, key: &str) -> Option<Entity> {
    let mut q =
        world.query_filtered::<(Entity, &WidgetKey, &ComputedNode), Without<InteractionDisabled>>();
    q.iter(world)
        .find(|(_, k, n)| k.0 == key && n.size().x > 0. && n.size().y > 0.)
        .map(|(e, _, _)| e)
}
fn report_entity(world: &mut World, action: ReportAction) -> Option<Entity> {
    let mut q = world
        .query_filtered::<(Entity, &ReportActionTag, &ComputedNode), Without<InteractionDisabled>>(
        );
    q.iter(world)
        .find(|(_, k, n)| k.0 == action && n.size().x > 0. && n.size().y > 0.)
        .map(|(e, _, _)| e)
}
fn visible_text(world: &mut World, expected: &str) -> bool {
    let mut q = world.query::<(&Text, &ComputedNode)>();
    q.iter(world)
        .any(|(text, node)| text.0.contains(expected) && node.size().x > 0. && node.size().y > 0.)
}
fn activate(world: &mut World, review: &mut Review, window: Entity, e: Option<Entity>) -> bool {
    let Some(entity) = e else {
        return false;
    };
    if world.resource::<InputFocus>().get() != Some(entity)
        || !review.armed.is_some_and(|(id, _)| id == entity)
    {
        world
            .resource_mut::<InputFocus>()
            .set(entity, FocusCause::Navigated);
        review.armed = Some((entity, Instant::now()));
        return false;
    }
    if review
        .armed
        .is_some_and(|(_, at)| at.elapsed().as_secs_f64() >= 0.15)
    {
        press(world, review, window, KeyCode::Enter, Key::Enter, None);
        return true;
    }
    false
}
fn menu(world: &mut World, r: &mut Review, w: Entity, key: &str, next: u8) {
    let e = menu_entity(world, key);
    if activate(world, r, w, e) {
        r.next(next);
    }
}
fn report(world: &mut World, r: &mut Review, w: Entity, a: ReportAction, next: u8) {
    let e = report_entity(world, a);
    if activate(world, r, w, e) {
        r.next(next);
    }
}
fn photo(world: &mut World, r: &mut Review, name: &str) -> bool {
    // Explicit isolated UI evidence ONLY. Actual report target remains blocked,
    // no host/join/invite route can run, no report screenshot package.
    if r.age() < 0.8 {
        return false;
    }
    let path = r.proof.join(name);
    let attempt = match &r.capture {
        None => 1,
        Some(c) if c.path == path => match c.status {
            CaptureStatus::Pending => return false,
            CaptureStatus::Accepted => return regular_file(&path),
            CaptureStatus::Failed => {
                finish(world, r, false, "screenshot conversion/write failed");
                return false;
            }
            CaptureStatus::Retry(at) => {
                if c.attempt >= CAPTURE_ATTEMPTS {
                    finish(
                        world,
                        r,
                        false,
                        "no visible rendered UI in bounded screenshot attempts",
                    );
                    return false;
                }
                if at.elapsed().as_secs_f64() < 0.65 {
                    return false;
                }
                c.attempt + 1
            }
        },
        Some(_) => {
            finish(world, r, false, "capture state mismatch");
            return false;
        }
    };
    if !absent(&path) {
        finish(world, r, false, "screenshot destination already exists");
        return false;
    }
    let step = r.step;
    let main = name.contains("main-");
    let expected_size = crate::review_ui::size();
    let settings=matches!(name,"draft-en.png"|"restart-settings-en.png"|"draft-graphics-en.png"|"restart-graphics-en.png");
    let setting=if name.contains("graphics"){Setting::Graphics}else{Setting::Language};
    // The existing explicit isolated 1280x720 Cozy option now covers both
    // the real Home and the reskinned Settings. Report remains the original
    // gate; without the option all legacy paths stay unchanged.
    let cozy = if r.cozy_home_capture && main {
        let language = world.resource::<Preferences>().language;
        let spec=CozyCaptureSpec::centered_home("EISPLANET",language.text("Einzelspieler","Singleplayer"),language.text("Koop","Multiplayer"),language.text("Einstellungen","Settings")).unwrap();
        let Some(witness) = cozy_live_witness(world, &spec) else {
            if r.age() > 15. {
                finish(world, r, false, "Cozy Home requires actual uniquely visible ordered title and Singleplayer/Multiplayer/Settings glyph quads on the expected primary UI target");
            }
            return false;
        };
        Some((spec, witness))
    } else if r.cozy_home_capture && settings {
        // Native review already focuses this control in restart. Also make
        // the draft explicit, without pressing a key/changing any setting.
        let spec=CozyCaptureSpec::production_settings_section(world.resource::<Preferences>(),setting);
        let Some(entity)=menu_entity(world,spec.section_focus())else{
            if r.age() > 15. {finish(world,r,false,"Cozy Settings requires actual Language+ control");}
            return false;
        };
        if world.resource::<InputFocus>().get() != Some(entity) {
            world.resource_mut::<InputFocus>().set(entity,FocusCause::Navigated);
            r.since = Instant::now();
            return false;
        }
                let Some(witness) = cozy_live_witness(world,&spec) else {
            if r.age() > 15. {finish(world,r,false,"Cozy Settings requires actual visible sticky title/footer, focused category option and current label/value glyphs");}
            return false;
        };
        Some((spec,witness))
    } else { None };
    let rejected = r.proof.join(format!(
        "rejected-{}-{attempt:02}.png",
        name.trim_end_matches(".png")
    ));
    r.capture = Some(CaptureAttempt {
        path: path.clone(),
        attempt,
        status: CaptureStatus::Pending,
    });
    world.spawn(Screenshot::primary_window()).observe(move |event:On<ScreenshotCaptured>,mut review:ResMut<Review>,probe:CozyUiProbe|{
        // Stay in the same actual UI state until a rendered readback passes.
        if review.step!=step{return;}
        let Some(c)=review.capture.as_mut().filter(|c|c.path==path&&c.attempt==attempt&&matches!(c.status,CaptureStatus::Pending))else{return;};
        let Ok(img)=event.image.clone().try_into_dynamic()else{c.status=CaptureStatus::Failed;return;};
        let rgb=img.to_rgb8();
        let (accepted, gate_log)=if let Some((spec,before))=&cozy {
            let current=probe.witness(spec);
            let accepted=cozy_capture_accepts(spec,before,current.as_ref(),rgb.width(),rgb.height(),rgb.as_raw())
                && (rgb.width(),rgb.height())==expected_size;
            let log=if spec.view==CozyCaptureView::ProductionSettings {
                let coverage=before.settings.as_ref().and_then(|w|ProductionSettingsCoverage::measure(rgb.width(),rgb.height(),rgb.as_raw(),w));
                format!("gate=cozy-settings-production stage={step} attempt={attempt} accepted={accepted} semantic_match={} settings_regions={:?} section={:?} section_regions={:?} coverage={coverage:?} size={}x{} expected={:?}",current.as_ref()==Some(before),before.settings,spec.section,before.section_settings,rgb.width(),rgb.height(),expected_size)
            } else {
                let coverage=before.local_regions.as_ref().and_then(|r| ProductionHomeCoverage::measure_at(rgb.width(),rgb.height(),rgb.as_raw(),r,spec.centered_home));
                format!("gate=cozy-home-production stage={step} attempt={attempt} accepted={accepted} semantic_match={} local_regions={:?} coverage={coverage:?} size={}x{} expected={:?}",current.as_ref()==Some(before),before.local_regions,rgb.width(),rgb.height(),expected_size)
            };
            (accepted,log)
        }else{
            let Some(coverage)=CaptureCoverage::measure(rgb.width(),rgb.height(),rgb.as_raw(),main) else {c.status=CaptureStatus::Failed;return;};
            let accepted=coverage.ready() && (rgb.width(),rgb.height())==expected_size;
            let log=format!("stage={step} attempt={attempt} accepted={accepted} nonblack={:.5} bright={:.5} cyan={:.5} size={}x{} expected={:?}",coverage.nonblack,coverage.bright,coverage.cyan,rgb.width(),rgb.height(),expected_size);
            (accepted,log)
        };
        let target=if accepted{&path}else{&rejected};
        // Reject prior evidence rather than overwriting either an accepted or
        // rejected file. Saved RGB is the exact readback measured above.
        if !absent(target)||rgb.save(target).is_err(){c.status=CaptureStatus::Failed;return;}
        info!("REVIEW E191 screenshot {gate_log}");
        c.status=if accepted{CaptureStatus::Accepted}else{CaptureStatus::Retry(Instant::now())};
        if accepted {review.accepted_captures=review.accepted_captures.saturating_add(1); }
    });
    false
}
fn defaults(p: &Preferences) -> bool {
    p.language == LocalLanguage::De
        && p.graphics.profile == Profile::Quality
        && p.walk_layout == WalkLayout::Wasd
}
fn changed(p: &Preferences) -> bool {
    let d = Preferences::default();
    p.language == LocalLanguage::En
        && p.graphics.profile == Profile::Balanced
        && p.walk_layout == WalkLayout::Arrows
        && p.gamepad != d.gamepad
        && p.reduce_flash != d.reduce_flash
}
fn persisted(r: &Review, p: &Preferences) -> bool {
    let path = r.profile.join("Eisplanet/einstellungen.toml");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| toml::from_str::<Preferences>(&s).ok())
        .as_ref()
        == Some(p)
}
fn untouched(r: &Review) -> bool {
    fs::read(r.profile.join("Eisplanet/einstellungen.toml")).ok() == r.original
}
fn blocked_report(world: &mut World) -> bool {
    let Some(p) = world.get_resource::<ReportPanel>() else {
        return false;
    };
    if p.session.scene() != Scene::Menu
        || p.session.view().class != ViewClass::Sensitive
        || p.session.image_state() != ImageState::Blocked
        || p.capture_requests != 0
        || p.captures_accepted != 0
        || p.session.build() != &build_id().unwrap()
    {
        return false;
    }
    let mut q = world.query_filtered::<&ReportActionTag, With<InteractionDisabled>>();
    let blocked = q.iter(world).any(|a| a.0 == ReportAction::OfferImage);
    blocked && menu_entity(world, "menu:Report").is_none()
}
/// Check actual laid-out labels. An English preference or panel resource alone
/// previously passed while the entire rendered report remained German.
fn english_review_controls(world: &mut World) -> bool {
    if !world.get_resource::<ReportPanel>().is_some_and(|p| {
        p.language() == ReportLanguage::En
            && p.session.reviewing()
            && !p.editing()
            && !p.export_succeeded
            && p.capture_requests == 0
            && p.captures_accepted == 0
    }) {
        return false;
    }
    let mut buttons = world.query::<(
        &ReportActionTag,
        &bevy::ui::prelude::AccessibleLabel,
        &ComputedNode,
        Option<&InteractionDisabled>,
    )>();
    let mut controls = |action, name: &str, disabled| {
        buttons.iter(world).any(|(tag, label, node, off)| {
            tag.0 == action
                && label.0 == name
                && node.size().x > 0.
                && node.size().y > 0.
                && off.is_some() == disabled
        })
    };
    controls(ReportAction::OfferImage, "Screenshot blocked", true)
        && controls(ReportAction::ConfirmExport, "Confirm local save", false)
        && controls(
            ReportAction::Toggle(MetricGroup::Frame),
            "Frame: selected",
            false,
        )
        && [
            "Bug report",
            "Steps to reproduce",
            "Confirm local save",
            "Screenshot blocked",
            "Frames in window:",
            "Main menu",
            "Check the preview. No files are written until you confirm.",
        ]
        .into_iter()
        .all(|expected| visible_text(world, expected))
}

fn fresh_report(world: &mut World) -> bool {
    blocked_report(world)
        && world.get_resource::<ReportPanel>().is_some_and(|p| {
            p.session.steps().is_empty()
                && MetricGroup::ALL
                    .iter()
                    .all(|&g| !p.session.selection().contains(g))
        })
}
fn finish(world: &mut World, r: &mut Review, pass: bool, reason: &str) {
    let expected=(if r.phase==Phase::Prepare{4}else{2})+u8::from(r.cozy_home_capture);
    let (pass, reason) = if pass && r.accepted_captures != expected {
        (false, "incomplete accepted screenshot count")
    } else {
        (pass, reason)
    };
    r.done = true;
    info!(
        "REVIEW E191 {:?} {} stage={} reason={reason}",
        r.phase,
        if pass { "PASS" } else { "FAIL" },
        r.step
    );
    let outcome = if pass {
        let id = build_id().unwrap();
        let mut text = format!(
            "phase={:?}\nstatus=pass\nbuild_version={}\nbuild_commit={}\nprofile=Balanced\nlanguage=EN\nkeyboard=Arrows\nreports=1\nreport_files=2\nreport_screenshot=blocked\ndirty_draft_discarded=true\npixel_gate=passed\naccepted_screenshots={}\n",
            r.phase,
            id.version(),
            id.commit(),
            r.accepted_captures
        );
        if r.cozy_home_capture {text.push_str("cozy_home_capture=passed\ncozy_settings_capture=passed\n");}
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(r.proof.join(r.phase.file()))
            .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|_| f.sync_all()))
            .is_ok()
    } else {
        let failure_name = match r.phase {
            Phase::Prepare => "prepare.fail",
            Phase::Restart => "restart.fail",
        };
        let text = format!(
            "phase={:?}\nstatus=fail\nstage={}\nreason={reason}\n",
            r.phase, r.step
        );
        if let Ok(mut f) = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(r.proof.join(failure_name))
        {
            let _ = f.write_all(text.as_bytes());
        }
        false
    };
    world.write_message(if outcome {
        AppExit::Success
    } else {
        AppExit::error()
    });
}
fn frame(world: &mut World) {
    world.resource_scope(|world, mut r: Mut<Review>| {
        if r.done {
            return;
        }
        r.frame += 1;
        if r.from.elapsed().as_secs_f64() > 100. || r.age() > 20. || r.frame > 6000 {
            finish(world, &mut r, false, "condition timeout");
            return;
        }
        let mut q = world.query_filtered::<Entity, With<PrimaryWindow>>();
        let Ok(w) = q.single(world) else {
            return;
        };
        if let Some(code) = r.released.take() {
            let logical = match code {
                KeyCode::Enter => Key::Enter,
                KeyCode::Escape => Key::Escape,
                _ => Key::Character("a".into()),
            };
            native_key(world, w, code, logical, ButtonState::Released, None);
            return;
        }
        if *world.resource::<State<GameState>>().get() != GameState::Menu
            || *world.resource::<InputMode>() != InputMode::Menu
            || *world.resource::<Role>() != Role::Solo
        {
            if matches!(r.step, 0 | 30) && r.age() < 2. {
                return;
            }
            finish(world, &mut r, false, "review left isolated main menu");
            return;
        }
        let p = world.resource::<Preferences>().clone();
        let count = reports(&r.profile).ok().map(|dirs| dirs.len());
        match r.step {
            0 => {
                if !defaults(&p) || build_id().is_none() {
                    finish(
                        world,
                        &mut r,
                        false,
                        "default preferences or build ID unavailable",
                    );
                    return;
                }
                r.baseline = Some(p.clone());
                if visible_text(world, &build_label())
                    && visible_text(world, "Einstellungen")
                    && photo(world, &mut r, "main-de.png")
                {
                    r.next(1);
                }
            }
            1 => menu(world, &mut r, w, "menu:Options", 2),
            2 => menu(world, &mut r, w, "menu:Change(Graphics, -1)", 3),
            3 if p.graphics.profile == Profile::Balanced => {
                menu(world, &mut r, w, "menu:Change(Language, 1)", 4)
            }
            4 if p.language == LocalLanguage::En
                && p.graphics.profile == Profile::Balanced
                && visible_text(world, "Graphics profile") =>
            {
                if !untouched(&r) {
                    finish(world, &mut r, false, "draft incorrectly persisted");
                    return;
                }
                if photo(world,&mut r,"draft-en.png"){
                    let next=if r.cozy_home_capture{44}else{5};
                    r.next(next);
                }
            }
            44 if p.language==LocalLanguage::En&&p.graphics.profile==Profile::Balanced&&untouched(&r)=>{if photo(world,&mut r,"draft-graphics-en.png"){r.next(5);}}
            5 => menu(world, &mut r, w, "menu:Back", 6),
            6 if r.baseline.as_ref() == Some(&p) && visible_text(world, "Einstellungen") => {
                if !untouched(&r) {
                    finish(world, &mut r, false, "cancel changed prefs file");
                    return;
                }
                menu(world, &mut r, w, "menu:Options", 7);
            }
            7 => menu(world, &mut r, w, "menu:Change(Graphics, -1)", 8),
            8 if p.graphics.profile == Profile::Balanced => {
                menu(world, &mut r, w, "menu:Change(Language, 1)", 9)
            }
            9 if p.language == LocalLanguage::En => {
                menu(world, &mut r, w, "menu:Change(WalkLayout, 1)", 10)
            }
            10 if p.walk_layout == WalkLayout::Arrows => {
                menu(world, &mut r, w, "menu:Change(Gamepad, 1)", 11)
            }
            11 if p.gamepad != r.baseline.as_ref().unwrap().gamepad => {
                menu(world, &mut r, w, "menu:Change(ReduceFlash, 1)", 12)
            }
            12 if changed(&p) => menu(world, &mut r, w, "menu:ApplyOptions", 13),
            13 if changed(&p)
                && persisted(&r, &p)
                && visible_text(world,"Local issue report")
                && visible_text(world, "Settings saved.")
                && visible_text(world, &build_label()) =>
            {
                if photo(world, &mut r, "main-en.png") {
                    r.next(14);
                }
            }
            14 => menu(world, &mut r, w, "menu:Report", 15),
            15 if fresh_report(world) && count == Some(0) => {
                report(world, &mut r, w, ReportAction::Edit, 40)
            }
            // Discard a genuinely edited draft with a selected metric,
            // not an empty no-op. The reopened report must be clean.
            40 if world
                .get_resource::<ReportPanel>()
                .is_some_and(ReportPanel::editing) =>
            {
                press(
                    world,
                    &mut r,
                    w,
                    KeyCode::KeyA,
                    Key::Character("a".into()),
                    Some(DISCARD_STEPS),
                );
                r.next(41);
            }
            41 if world
                .get_resource::<ReportPanel>()
                .is_some_and(|p| p.session.steps().text().contains(DISCARD_STEPS)) =>
            {
                press(world, &mut r, w, KeyCode::Escape, Key::Escape, None);
                r.next(42);
            }
            42 if world
                .get_resource::<ReportPanel>()
                .is_some_and(|p| !p.editing()) =>
            {
                report(
                    world,
                    &mut r,
                    w,
                    ReportAction::Toggle(MetricGroup::Frame),
                    43,
                )
            }
            43 if world.get_resource::<ReportPanel>().is_some_and(|p| {
                p.session.selection().contains(MetricGroup::Frame)
                    && p.session.steps().text().contains(DISCARD_STEPS)
            }) && count == Some(0) =>
            {
                report(world, &mut r, w, ReportAction::Discard, 16)
            }
            16 if !world.resource::<ReportControl>().open
                && !world.contains_resource::<ReportPanel>()
                && count == Some(0) =>
            {
                menu(world, &mut r, w, "menu:Report", 17)
            }
            17 if fresh_report(world) && count == Some(0) => {
                report(world, &mut r, w, ReportAction::Edit, 18)
            }
            18 if world
                .get_resource::<ReportPanel>()
                .is_some_and(ReportPanel::editing) =>
            {
                press(
                    world,
                    &mut r,
                    w,
                    KeyCode::KeyA,
                    Key::Character("a".into()),
                    Some(STEPS),
                );
                r.next(19);
            }
            19 if world
                .get_resource::<ReportPanel>()
                .is_some_and(|p| p.session.steps().text().contains(STEPS)) =>
            {
                press(world, &mut r, w, KeyCode::Escape, Key::Escape, None);
                r.next(20);
            }
            20 if world
                .get_resource::<ReportPanel>()
                .is_some_and(|p| !p.editing()) =>
            {
                report(
                    world,
                    &mut r,
                    w,
                    ReportAction::Toggle(MetricGroup::Frame),
                    21,
                )
            }
            21 if world.get_resource::<ReportPanel>().is_some_and(|p| {
                p.session.selection().contains(MetricGroup::Frame) && !p.session.rows().is_empty()
            }) =>
            {
                report(world, &mut r, w, ReportAction::Review, 22)
            }
            22 if blocked_report(world)
                && english_review_controls(world)
                && count == Some(0) =>
            {
                if photo(world, &mut r, "report-review.png") {
                    r.next(23);
                }
            }
            23 => report(world, &mut r, w, ReportAction::ConfirmExport, 24),
            24 if !world.resource::<ReportControl>().open
                && !world.contains_resource::<ReportPanel>()
                && checked_package(&r.profile) =>
            {
                finish(
                    world,
                    &mut r,
                    true,
                    "actual cancel/apply and explicit discard/export verified",
                )
            }
            30 => {
                if !changed(&p)
                    || !persisted(&r, &p)
                    || !checked_package(&r.profile)
                    || !untouched(&r)
                {
                    finish(world, &mut r, false, "restart did not load persisted state");
                    return;
                }
                if visible_text(world, &build_label())
                    && visible_text(world,"Local issue report")
                    && photo(world, &mut r, "restart-main-en.png")
                {
                    r.next(31);
                }
            }
            31 => menu(world, &mut r, w, "menu:Options", 32),
            32 if visible_text(world, "Graphics profile")
                && visible_text(world, "Balanced")
                && visible_text(world, "English")
                && visible_text(world, "Arrow keys") =>
            {
                if let Some(entity) = menu_entity(world, "menu:Change(Language, 1)") {
                    if world.resource::<InputFocus>().get() != Some(entity) {
                        world
                            .resource_mut::<InputFocus>()
                            .set(entity, FocusCause::Navigated);
                        r.since = Instant::now();
                        return;
                    }
                }
                if photo(world,&mut r,"restart-settings-en.png"){
                    let next=if r.cozy_home_capture{45}else{33};
                    r.next(next);
                }
            }
            45 if changed(&p)&&persisted(&r,&p)=>{if photo(world,&mut r,"restart-graphics-en.png"){r.next(33);}}
            33 => menu(world, &mut r, w, "menu:Back", 34),
            34 if changed(&p)
                && untouched(&r)
                && persisted(&r, &p)
                && checked_package(&r.profile)
                && visible_text(world,"Local issue report") =>
            {
                finish(
                    world,
                    &mut r,
                    true,
                    "actual restarted local language graphics input retained",
                )
            }
            _ => {}
        }
    });
}
pub(super) fn install(app: &mut App) {
    let Ok(mode) = std::env::var("EISPLANET_E191_REVIEW") else {
        return;
    };
    let phase = match mode.as_str() {
        "prepare" => Some(Phase::Prepare),
        "restart" => Some(Phase::Restart),
        _ => None,
    };
    let Some(r) = phase.and_then(prepare_review) else {
        app.add_systems(Startup,|mut exit:MessageWriter<AppExit>|{error!("REVIEW E191 refused: explicitly marked isolated profile, fresh proof folder and no other review/start flags required");exit.write(AppExit::error());});
        return;
    };
    app.insert_resource(r)
        .add_systems(PreUpdate, frame.before(InputSystems));
}

#[cfg(test)]
mod capture_tests {
    use super::*;
    use bevy::{asset::RenderAssetUsages, image::{CompressedImageFormats, ImageSampler, ImageType}};

    const WORLD: &[u8] = include_bytes!("../docs/studio/cozy/hud/captures/00-world-only.png");
    const HOME: &[u8] = include_bytes!("../docs/studio/cozy/menus/captures/01-feldbuch.png");
    const SETTINGS: &[u8] = include_bytes!("../docs/studio/cozy/menus/captures/03-einstellungen.png");
    const WALK: &[u8] = include_bytes!("../docs/studio/cozy/hud/captures/01-unterwegs.png");
    const SCAN: &[u8] = include_bytes!("../docs/studio/cozy/hud/captures/02-bodenprobe.png");
    const VEHICLE: &[u8] = include_bytes!("../docs/studio/cozy/hud/captures/03-fahrzeug.png");
    // Real original production diagnostic frames (not generated or edited).
    const CORE_HOME_PARTIAL: &[u8] = include_bytes!("../docs/review/e191/aafa60f/rejected-main-de-01.png");
    const CORE_HOME_DIAGNOSTIC: &[u8] = include_bytes!("../docs/review/e191/aafa60f/rejected-main-de-05.png");
    const OLD_SETTINGS_DRAFT: &[u8] = include_bytes!("../docs/review/e191/a494da9/draft-en.png");
    const OLD_SETTINGS_RESTART: &[u8] = include_bytes!("../docs/review/e191/a494da9/restart-settings-en.png");
    const EARLY_NATIVE_WORLD: &[u8] = include_bytes!("../docs/review/e191/a494da9/rejected-main-de-01.png");
    const APPROVED_NATIVE_HOME: &[u8] = include_bytes!("../docs/review/e191/a494da9/main-de.png");
    fn original_rgb(bytes: &[u8]) -> Vec<u8> {
        let image = Image::from_buffer(
            bytes,
            ImageType::MimeType("image/png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::Default,
            RenderAssetUsages::MAIN_WORLD,
        ).expect("actual tracked native PNG is decodable");
        let rgb = image.try_into_dynamic().unwrap().to_rgb8();
        assert_eq!((rgb.width(), rgb.height()), (1280, 720));
        rgb.into_raw()
    }

    #[test]
    fn e191_cozy_actual_world_only_fails_where_legacy_cyan_neutral_passes() {
        let world_only = original_rgb(WORLD);
        for main in [true, false] {
            let legacy = CaptureCoverage::measure(1280, 720, &world_only, main).unwrap();
            assert!(legacy.ready(), "actual world-only false-positive regression: {legacy:?}");
        }
        let c = CozyCoverage::measure(1280, 720, &world_only).unwrap();
        for expected in [CozyCaptureView::Home, CozyCaptureView::ProductionHome, CozyCaptureView::ProductionSettings, CozyCaptureView::Settings, CozyCaptureView::Hud, CozyCaptureView::HudScan] {
            assert!(!c.ready(expected), "actual world-only must never pass {expected:?}: {c:?}");
        }
        println!("E191 Cozy actual negative world-only coverage {c:?}");
    }

    #[test]
    fn e191_cozy_actual_paper_ink_references_pass_only_matching_layout() {
        for (name, bytes, expected, scanned) in [
            ("home", HOME, CozyCaptureView::Home, false),
            ("settings", SETTINGS, CozyCaptureView::Settings, false),
            ("walk", WALK, CozyCaptureView::Hud, false),
            ("scan", SCAN, CozyCaptureView::Hud, true),
            ("vehicle", VEHICLE, CozyCaptureView::Hud, false),
        ] {
            let rgb = original_rgb(bytes);
            let c = CozyCoverage::measure(1280, 720, &rgb).unwrap();
            assert!(c.ready(expected), "actual {name}: {c:?}");
            let menu = matches!(expected, CozyCaptureView::Home | CozyCaptureView::Settings);
            // Home and Settings share a paper shell. Actual semantic witness
            // (not a pixel classifier) distinguishes them. HUD is separate.
            assert_eq!(c.ready(CozyCaptureView::Home), menu, "actual {name}");
            assert_eq!(c.ready(CozyCaptureView::Settings), menu, "actual {name}");
            assert_eq!(c.ready(CozyCaptureView::Hud), !menu, "actual {name}");
            assert_eq!(c.ready(CozyCaptureView::HudScan), scanned, "actual {name}");
            assert!(CozyCoverage::measure(1920, 1080, &rgb).is_none());
            assert!(CozyCoverage::measure(1280, 720, &rgb[..42]).is_none());
            println!("E191 Cozy actual positive {name}: {c:?}");
        }
    }

    // Visually identified loose crops from the two actual *old* Core Home
    // captures, title and Solo/Host/Join ink. Live production never uses
    // these historical coordinates; the actual current glyph geometry is
    // calculated at each readback via production_glyph_region instead.
    const DIAGNOSTIC_HOME_REGIONS: [CozyRegion; COZY_PRODUCTION_ANCHORS] = [
        CozyRegion::new(182, 98, 400, 141),
        CozyRegion::new(232, 253, 346, 290),
        CozyRegion::new(201, 338, 328, 375),
        CozyRegion::new(201, 393, 366, 431),
    ];
    #[test]
    fn e237_centered_home_and_split_settings_use_distinct_real_specs(){
        let home=CozyCaptureSpec::centered_home("EISPLANET","Einzelspieler","Koop","Einstellungen").unwrap();
        assert!(home.centered_home);assert_eq!(home.labels[0].0,COZY_CENTER_TITLE);
        let mut prefs=Preferences::default();prefs.language=LocalLanguage::En;
        let language=CozyCaptureSpec::production_settings_section(&prefs,Setting::Language);
        let graphics=CozyCaptureSpec::production_settings_section(&prefs,Setting::Graphics);
        assert_eq!(language.labels.len(),COZY_SECTION_ANCHORS);assert_eq!(graphics.labels.len(),COZY_SECTION_ANCHORS);
        assert_eq!(language.section_focus(),"menu:Change(Language, 1)");assert_eq!(graphics.section_focus(),"menu:Change(Graphics, 1)");
        assert_eq!(language.labels[1].1,"Language");assert_eq!(graphics.labels[1].1,"Graphics profile");
    }
    fn production_spec() -> CozyCaptureSpec {
        CozyCaptureSpec::production_home("EISPLANET", "Solo spielen", "Runde hosten", "Einladung einlösen").unwrap()
    }

    #[test]
    fn e191_production_cozy_actual_partial_and_world_only_fail_local_button_readiness() {
        let measure = |bytes| ProductionHomeCoverage::measure(1280, 720, bytes, &DIAGNOSTIC_HOME_REGIONS).unwrap();
        let partial = original_rgb(CORE_HOME_PARTIAL);
        let diagnostic = original_rgb(CORE_HOME_DIAGNOSTIC);
        let world_only = original_rgb(WORLD);
        let visible = measure(&diagnostic);
        assert!(visible.ready(), "actual painted (not visually approved) aafa60f Home: {visible:?}");
        assert!(!CozyCoverage::measure(1280, 720, &diagnostic).unwrap().ready(CozyCaptureView::Home),
            "old Studio body threshold wrongly refused this painted Core readback");
        let early = measure(&partial);
        assert!(early.title.title_ready());
        assert!(early.actions.iter().all(|a| a.tint < 0.01));
        assert!(!early.ready(), "actual first frame has glyphs but missing button artwork: {early:?}");
        assert!(!measure(&world_only).ready(), "world-only is not production UI");
        // Negative pixel unit fixture only: a fully painted button without
        // its true ink caption fails, even with other regions unchanged.
        let mut no_ink = diagnostic.clone();
        let solo = DIAGNOSTIC_HOME_REGIONS[1];
        for y in solo.top..solo.bottom {
            for x in solo.left..solo.right {
                let i = (y * 1280 + x) * 3;
                no_ink[i..i+3].copy_from_slice(&[213,232,217]);
            }
        }
        let missing_caption = measure(&no_ink);
        assert_eq!(missing_caption.actions[0].tint, 1.0);
        assert_eq!(missing_caption.actions[0].ink_pixels, 0);
        assert!(!missing_caption.ready());
        assert!(ProductionHomeCoverage::measure(1920,1080,&diagnostic,&DIAGNOSTIC_HOME_REGIONS).is_none());
        assert!(ProductionHomeCoverage::measure(1280,720,&diagnostic[..42],&DIAGNOSTIC_HOME_REGIONS).is_none());
        let mut invalid = DIAGNOSTIC_HOME_REGIONS;
        invalid[2] = invalid[1];
        assert!(ProductionHomeCoverage::measure(1280,720,&diagnostic,&invalid).is_none());
        invalid[2] = CozyRegion::new(1000,338,1180,375);
        assert!(ProductionHomeCoverage::measure(1280,720,&diagnostic,&invalid).is_none());
        println!("production Cozy diagnostic painted {visible:?}; partial {early:?}");
    }

    #[test]
    fn e191_production_glyph_regions_follow_quad_geometry_not_old_fixed_positions() {
        use bevy::text::{GlyphAtlasInfo, PositionedGlyph};
        let node = ComputedNode::default();
        let glyph = |x| PositionedGlyph {
            position: Vec2::new(x, 0.0) - node.content_box().min,
            atlas_info: GlyphAtlasInfo { texture: bevy::asset::AssetId::default(),
                rect: bevy::math::Rect::from_corners(Vec2::ZERO, Vec2::new(12.0,16.0)),
                offset: Vec2::ZERO, is_alpha_mask: true },
            section_index: 0, line_index: 0,
        };
        let mut layout = TextLayoutInfo::default();
        layout.glyphs = vec![glyph(0.0),glyph(24.0)];
        let region = |xy, layout: &TextLayoutInfo| production_glyph_region(COZY_PRODUCTION_ACTIONS,
            &node,&UiGlobalTransform::from_translation(xy),layout,None);
        assert_eq!(region(Vec2::new(150.0,210.0),&layout),Some(CozyRegion::new(141,199,183,221)));
        assert_eq!(region(Vec2::new(100.0,180.0),&layout),Some(CozyRegion::new(91,169,133,191)));
        assert!(region(Vec2::new(75.0,210.0),&layout).is_none());
        layout.glyphs[1].line_index = 1;
        assert!(region(Vec2::new(150.0,210.0),&layout).is_none());
    }

    #[test]
    fn e191_production_cozy_same_real_anchor_geometry_required_with_local_pixel_readback() {
        let spec = production_spec();
        assert!(CozyCaptureSpec::menu(CozyCaptureView::ProductionHome, "EISPLANET", "Solo spielen").is_none());
        assert!(CozyCaptureSpec::production_home("EISPLANET", "Solo spielen", "Solo spielen", "Einladung einlösen").is_none());
        let mut world = World::new();
        world.spawn(PrimaryWindow);
        for (_, text) in &spec.labels { world.spawn((Text::new(text.clone()), Node::default())); }
        assert!(cozy_live_witness(&mut world, &spec).is_none(), "unlaid-out labels are not a witness");
        // Synthetic witness IDs + measured historical crops check the actual
        // acceptance composition, NOT a claim to have live-rendered the new UI.
        let witness = CozySemanticWitness { camera: world.spawn_empty().id(),
            anchors: (0..COZY_PRODUCTION_ANCHORS).map(|_| world.spawn_empty().id()).collect(),
            local_regions: Some(DIAGNOSTIC_HOME_REGIONS), settings: None,section_settings:None};
        let complete = original_rgb(CORE_HOME_DIAGNOSTIC);
        let partial = original_rgb(CORE_HOME_PARTIAL);
        let world_only = original_rgb(WORLD);
        assert!(cozy_capture_accepts(&spec,&witness,Some(&witness),1280,720,&complete));
        assert!(!cozy_capture_accepts(&spec,&witness,Some(&witness),1280,720,&partial));
        assert!(!cozy_capture_accepts(&spec,&witness,Some(&witness),1280,720,&world_only));
        assert!(!cozy_capture_accepts(&spec,&witness,None,1280,720,&complete));
        let mut stale = witness.clone();
        stale.anchors[2] = world.spawn_empty().id();
        assert!(!cozy_capture_accepts(&spec,&witness,Some(&stale),1280,720,&complete));
        let mut moved = witness.clone();
        moved.local_regions.as_mut().unwrap()[1].left += 1;
        assert!(!cozy_capture_accepts(&spec,&witness,Some(&moved),1280,720,&complete));
        let mut no_geometry = witness.clone();
        no_geometry.local_regions = None;
        assert!(!cozy_capture_accepts(&spec,&no_geometry,Some(&no_geometry),1280,720,&complete));
    }

    // Representative *synthetic geometry* for exercising the new centered
    // settings validation before the actual new UI can be captured. These
    // are not expected live fixed coordinates, and not a native positive.
    fn settings_fixture(world:&mut World) -> SettingsSemanticWitness {
        SettingsSemanticWitness {
            regions:[CozyRegion::new(185,70,335,107),
                CozyRegion::new(200,230,285,252), CozyRegion::new(200,268,268,291),
                CozyRegion::new(660,230,822,252), CozyRegion::new(660,268,742,291),
                CozyRegion::new(310,268,326,291), CozyRegion::new(190,640,255,662),
                CozyRegion::new(985,640,1048,662)],
            controls: [world.spawn_empty().id(),world.spawn_empty().id(),world.spawn_empty().id()],
            control_regions:[CozyRegion::new(298,256,340,304),CozyRegion::new(175,626,270,676),
                CozyRegion::new(970,626,1063,676)],
        }
    }
    fn paint_fixture_region(rgb:&mut [u8],r:CozyRegion,color:[u8;3]) {
        for y in r.top..r.bottom {for x in r.left..r.right {let i=(y*1280+x)*3;rgb[i..i+3].copy_from_slice(&color);}}
    }
    fn settings_pixel_fixture(witness:&SettingsSemanticWitness) -> Vec<u8> {
        // Threshold-unit test only: deliberately artificial flat colors and
        // ink bars, not a mock screenshot or claim of UI render quality.
        let mut pixels=[255,241,207].repeat(1280*720);
        for (i,&r) in witness.control_regions.iter().enumerate() {
            paint_fixture_region(&mut pixels,r,if i==2{[245,178,114]}else{[213,232,217]});
        }
        for &r in &witness.regions {
            let y=r.top+(r.bottom-r.top)/3;
            paint_fixture_region(&mut pixels,CozyRegion::new(r.left+2,y,r.right-2,y+(r.bottom-r.top)/4),[23,61,66]);
        }
        pixels
    }
    #[test]
    fn e191_production_settings_actual_old_style_and_early_world_are_negative() {
        let mut world=World::new();
        let witness=settings_fixture(&mut world);
        assert!(witness.valid());
        for (name,bytes) in [("old draft",OLD_SETTINGS_DRAFT),("old restart",OLD_SETTINGS_RESTART),
            ("early actual world-only",EARLY_NATIVE_WORLD),("Doti world-only",WORLD),
            ("other valid Home view",APPROVED_NATIVE_HOME),("other Studio Settings view",SETTINGS)] {
            let rgb=original_rgb(bytes);
            let c=ProductionSettingsCoverage::measure(1280,720,&rgb,&witness).unwrap();
            assert!(!c.ready(),"{name} is not new centered production Settings: {c:?}");
            if name.starts_with("old") {
                assert!(CaptureCoverage::measure(1280,720,&rgb,false).unwrap().ready(),"actual legacy accepted {name}");
                assert_eq!([c.paper_header,c.paper_body,c.paper_footer],[0.0;3]);
            }
            println!("production Settings real negative {name}: {c:?}");
        }
    }

    #[test]
    fn e191_production_settings_semantics_use_real_preferences_and_native_focus_key_ancestry() {
        let mut prefs=Preferences::default();
        prefs.graphics.profile=Profile::Balanced;
        let de=CozyCaptureSpec::production_settings(&prefs);
        assert_eq!(de.labels.iter().map(|(_,t)|t.as_str()).collect::<Vec<_>>(),
            ["Einstellungen","Sprache","Deutsch","Grafikprofil","Ausgewogen","+","Abbrechen","Übernehmen"]);
        prefs.language=LocalLanguage::En;
        let spec=CozyCaptureSpec::production_settings(&prefs);
        assert_eq!(spec.labels.iter().map(|(_,t)|t.as_str()).collect::<Vec<_>>(),
            ["Settings","Language","English","Graphics profile","Balanced","+","Cancel","Apply"]);
        assert!(CozyCaptureSpec::menu(CozyCaptureView::ProductionSettings,"Settings","Apply").is_none());
        let mut world=World::new();
        world.spawn(PrimaryWindow);
        world.insert_resource(InputFocus::default());
        let button=|world:&mut World,key:&str| world.spawn((Button,WidgetKey(key.into()))).id();
        let language=button(&mut world,SETTINGS_FOCUS_KEY);
        let graphics=button(&mut world,"menu:Change(Graphics, 1)");
        let cancel=button(&mut world,"menu:Back");
        let apply=button(&mut world,"menu:ApplyOptions");
        // Bevy's actual hierarchy and focus resource, synthetic unlaid-out
        // nodes: no real visible witness or rendered frame is claimed here.
        let inner=world.spawn(ChildOf(language)).id();
        let plus=world.spawn((Text::new("+"),ChildOf(inner))).id();
        let other_plus=world.spawn((Text::new("+"),ChildOf(graphics))).id();
        let cancel_text=world.spawn((Text::new("Cancel"),ChildOf(cancel))).id();
        let apply_text=world.spawn((Text::new("Apply"),ChildOf(apply))).id();
        world.resource_mut::<InputFocus>().set(language,FocusCause::Navigated);
        let mut state=SystemState::<CozyUiProbe>::new(&mut world);
        {
            let probe=state.get(&world).unwrap();
            assert_eq!(probe.settings_widget_identity(plus,5),Some(language));
            assert_eq!(probe.settings_widget_identity(cancel_text,6),Some(cancel));
            assert_eq!(probe.settings_widget_identity(apply_text,7),Some(apply));
            assert!(probe.settings_widget_identity(other_plus,5).is_none());
            assert!(probe.settings_widget_identity(cancel_text,7).is_none());
            assert!(probe.witness(&spec).is_none(),"unlaid-out controls are not native rendered semantics");
        }
        world.resource_mut::<InputFocus>().set(graphics,FocusCause::Navigated);
        {
            let probe=state.get(&world).unwrap();
            assert!(probe.settings_widget_identity(plus,5).is_none());
            assert!(probe.settings_widget_identity(other_plus,5).is_none());
        }
        world.resource_mut::<InputFocus>().set(language,FocusCause::Navigated);
        world.entity_mut(language).insert(InteractionDisabled);
        assert!(state.get(&world).unwrap().settings_widget_identity(plus,5).is_none());
    }

    #[test]
    fn e191_production_settings_gate_requires_all_local_components_and_same_focus_geometry() {
        let mut prefs=Preferences::default();prefs.language=LocalLanguage::En;prefs.graphics.profile=Profile::Balanced;
        let spec=CozyCaptureSpec::production_settings(&prefs);
        let mut world=World::new();
        let geometry=settings_fixture(&mut world);
        let pixels=settings_pixel_fixture(&geometry);
        let witness=CozySemanticWitness {camera:world.spawn_empty().id(),
            anchors:(0..COZY_SETTINGS_ANCHORS).map(|_|world.spawn_empty().id()).collect(),
            local_regions:None,settings:Some(geometry.clone()),section_settings:None};
        assert!(cozy_capture_accepts(&spec,&witness,Some(&witness),1280,720,&pixels),"synthetic threshold-unit fixture only");
        assert!(!cozy_capture_accepts(&spec,&witness,None,1280,720,&pixels));
        let mut stale=witness.clone();stale.settings.as_mut().unwrap().controls[0]=world.spawn_empty().id();
        assert!(!cozy_capture_accepts(&spec,&witness,Some(&stale),1280,720,&pixels));
        let mut moved=witness.clone();moved.settings.as_mut().unwrap().regions[1].left+=1;
        assert!(!cozy_capture_accepts(&spec,&witness,Some(&moved),1280,720,&pixels));
        let mut hidden=witness.clone();hidden.settings=None;
        assert!(!cozy_capture_accepts(&spec,&hidden,Some(&hidden),1280,720,&pixels));
        // Every expected body caption and both actual footer/focused buttons
        // are independently required, not just some local color anywhere.
        for (index,&r) in geometry.regions.iter().enumerate() {
            let mut missing=pixels.clone();
            paint_fixture_region(&mut missing,r,if index>=5 {[213,232,217]}else{[255,241,207]});
            assert!(!cozy_capture_accepts(&spec,&witness,Some(&witness),1280,720,&missing),"missing glyph {index}");
        }
        let mut untinted=pixels.clone();
        paint_fixture_region(&mut untinted,geometry.control_regions[0],[255,241,207]);
        assert!(!cozy_capture_accepts(&spec,&witness,Some(&witness),1280,720,&untinted));
        let mut invalid=geometry.clone();invalid.regions[2]=invalid.regions[1];
        assert!(ProductionSettingsCoverage::measure(1280,720,&pixels,&invalid).is_none());
        invalid=geometry.clone();invalid.control_regions[0]=CozyRegion::new(1000,100,1040,145);
        assert!(ProductionSettingsCoverage::measure(1280,720,&pixels,&invalid).is_none());
        assert!(ProductionSettingsCoverage::measure(1920,1080,&pixels,&geometry).is_none());
        assert!(ProductionSettingsCoverage::measure(1280,720,&pixels[..42],&geometry).is_none());
    }

    #[test]
    fn e191_cozy_semantic_witness_is_required_and_cannot_survive_view_replacement() {
        let mut world = World::new();
        let home = CozyCaptureSpec::menu(CozyCaptureView::Home, "Eisplanet", "Solo spielen").unwrap();
        let settings = CozyCaptureSpec::menu(CozyCaptureView::Settings, "Einstellungen", "Zurück").unwrap();
        let hud = CozyCaptureSpec::hud("0,30", "Atem", "Solo unterwegs", None).unwrap();
        assert!(CozyCaptureSpec::menu(CozyCaptureView::Hud, "Eisplanet", "Solo spielen").is_none());
        assert!(CozyCaptureSpec::hud("", "Atem", "", None).is_none());
        // Missing/hidden/unlaid-out semantic text is not a real visible UI
        // merely because an old Text component exists.
        world.spawn(PrimaryWindow);
        world.spawn((Text::new("Eisplanet"), Visibility::Hidden));
        world.spawn((Text::new("Solo spielen"), Node::default()));
        for spec in [&home, &settings, &hud] {
            assert!(cozy_live_witness(&mut world, spec).is_none());
        }
        let home_rgb = original_rgb(HOME);
        let world_rgb = original_rgb(WORLD);
        // Synthetic witness IDs test the *combination and stale-token rule*,
        // NOT an assertion that the Doti example ECS ran in this test world.
        let a = CozySemanticWitness { camera: world.spawn_empty().id(), anchors: vec![world.spawn_empty().id(), world.spawn_empty().id()], local_regions: None, settings: None,section_settings:None};
        let stale = CozySemanticWitness { camera: a.camera, anchors: vec![a.anchors[0], world.spawn_empty().id()], local_regions: None, settings: None,section_settings:None};
        assert!(!cozy_capture_accepts(&home, &a, None, 1280, 720, &home_rgb));
        assert!(!cozy_capture_accepts(&home, &a, Some(&stale), 1280, 720, &home_rgb));
        assert!(!cozy_capture_accepts(&home, &a, Some(&a), 1280, 720, &world_rgb));
        assert!(cozy_capture_accepts(&home, &a, Some(&a), 1280, 720, &home_rgb));
    }
    #[test]
    fn rendered_review_gate_rejects_black_flat_world_and_missing_panel_text() {
        let (w, h) = (960u32, 540u32);
        let mut image = vec![0u8; (w * h * 3) as usize];
        let check = |bytes: &[u8]| CaptureCoverage::measure(w, h, bytes, true).unwrap().ready();
        assert!(!check(&image));
        for px in image.chunks_exact_mut(3) {
            px.copy_from_slice(&[50, 70, 100]);
        }
        assert!(!check(&image));
        // Cyan/white pixels only in scenery, not in the expected menu panel.
        for y in 90..460 {
            for x in 600..900 {
                let i = ((y * w + x) * 3) as usize;
                image[i..i + 3].copy_from_slice(if y % 6 < 3 {
                    &[240, 240, 240]
                } else {
                    &[90, 200, 220]
                });
            }
        }
        assert!(!check(&image));
        // The actual screenshot parser is exercised with both UI color types
        // in the expected panel. Synthetic input tests threshold semantics,
        // not actual UI composition (native fixture remains decisive).
        for y in 120..420 {
            for x in 75..350 {
                if y % 35 < 6 {
                    let i = ((y * w + x) * 3) as usize;
                    image[i..i + 3].copy_from_slice(if y % 70 < 35 {
                        &[240, 240, 240]
                    } else {
                        &[90, 200, 220]
                    });
                }
            }
        }
        assert!(check(&image));
        assert!(CaptureCoverage::measure(w, h, &image[..42], true).is_none());
    }
}
