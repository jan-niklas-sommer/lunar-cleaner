//! E158: editable, isolated new-world fieldbook with a genuine generator
//! preview. No global rules, session authority or save mutation in this module.
use crate::{
    balancing::{
        freeplay::{
            Edit, FreeplayDraft, FrozenFreeplayProfile, Parameter, ParameterValue, Range,
            category_label,
        },
        strata::{MaterialId, WorldSeed},
    },
    game::home_base::HomeBase,
    input::gamepad::{ControlAction, ControllerFrame},
    menu::{
        theme::{self, TypeRole},
        widgets::{ResponsiveGroup, ShellPanel, UiSignal, UiSignals, WidgetKey},
    },
    planet::{
        biomes::Biome,
        coast::water_sample,
        grid::PlanetGrid,
        volume_round::{VolumeRound, VolumeSurfaceSample},
    },
    preferences::{LocalLanguage, Preferences},
};
use bevy::{
    asset::RenderAssetUsages,
    ecs::hierarchy::ChildSpawnerCommands,
    input_focus::{
        FocusCause, InputFocus,
        tab_navigation::{TabGroup, TabIndex},
    },
    math::DVec3,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    sprite::{BorderRect, TextureSlicer},
    text::{EditableText, TextCursorStyle, TextEdit},
    ui::{InteractionDisabled, ScrollPosition, VisualBox},
    ui_widgets::{
        Activate, Button, ScrollArea, SetSliderValue, Slider, SliderOrientation, SliderRange,
        SliderStep, SliderThumb, SliderValue, SliderValueChange, TextInput, ValueChange,
    },
};
use crate::{menu::freeplay_rules::{self,FutureRulePlan,ComfortOption},save::presets::{self,PresetKind}};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
};

const W: u32 = 128;
const H: u32 = 64;
const PAGE: usize = 8;
const PAPER: Color = Color::srgb_u8(255, 241, 207);
const INK: Color = Color::srgb_u8(23, 61, 66);
const MINT: Color = Color::srgb_u8(213, 232, 217);
const APRICOT: Color = Color::srgb_u8(245, 178, 114);
const RUST: Color = Color::srgb_u8(131, 57, 38);
const BOOK: &str = "studio/cozy/menus/fieldbook.png";
const BUTTON: &str = "studio/cozy/menus/button-rest.png";
const PRIMARY: &str = "studio/cozy/menus/button-primary.png";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditorIntent {
    #[default]
    SoloFreeplay,
    HostFreeplay,
    SoloSandbox,
    HostSandbox,
}
#[derive(Clone, Debug)]
pub enum EditorOutcome {
    Cancelled,
    Create {
        intent: EditorIntent,
        profile: FrozenFreeplayProfile,
    },
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum MapLayer {
    #[default]
    Land,
    Ice,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Landmark {
    pub direction: DVec3,
    pub ground_m: f64,
    pub ice_m: f64,
    pub biome: Biome,
    pub sea_after_thaw_m: Option<f64>,
}
#[derive(Clone)]
pub struct PlanetPreview {
    pub width: u32,
    pub height: u32,
    pub field_count: usize,
    pub station: Landmark,
    pub samples: Vec<Landmark>,
    land: Vec<u8>,
    ice: Vec<u8>,
}
fn direction(x: u32, y: u32, w: u32, h: u32) -> DVec3 {
    let lon = (x as f64 + 0.5) / w as f64 * std::f64::consts::TAU - std::f64::consts::PI;
    let lat = (0.5 - (y as f64 + 0.5) / h as f64) * std::f64::consts::PI;
    DVec3::new(lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin()).normalize()
}
fn pixel(dir: DVec3, w: u32, h: u32) -> (u32, u32) {
    let u = (dir.z.atan2(dir.x) / std::f64::consts::TAU + 0.5).rem_euclid(1.);
    let v = (0.5 - dir.y.clamp(-1., 1.).asin() / std::f64::consts::PI).clamp(0., 1.);
    (
        ((u * w as f64) as u32).min(w - 1),
        ((v * h as f64) as u32).min(h - 1),
    )
}
fn landmark(round: &VolumeRound, grid: &PlanetGrid, d: DVec3) -> Result<Landmark, String> {
    let s = round.sample_full(grid, d)?;
    // Potential coast at the identical bed, after thaw. Never claim water
    // currently exists through unopened ice. Real CoastSpec also checks the
    // protected starter cap; a raw below-sea-height comparison is not enough.
    let clear = VolumeSurfaceSample {
        ground_radius_m: s.surface.ground_radius_m,
        outer_radius_m: s.surface.ground_radius_m,
        remaining_m: 0.,
        removed_m: s.surface.remaining_m,
        material: None,
        normal: s.surface.normal,
    };
    Ok(Landmark {
        direction: d,
        ground_m: s.surface.ground_radius_m - grid.radius(),
        ice_m: s.surface.remaining_m,
        biome: s.biome.dominant(),
        sea_after_thaw_m: water_sample(&round.profile, round.relief.start_direction(), d, &clear)
            .map(|w| w.depth_m),
    })
}
fn palette(b: Biome) -> [u8; 3] {
    match b {
        Biome::Conifer => [86, 139, 92],
        Biome::Coast => [176, 189, 129],
        Biome::Dryland => [218, 179, 114],
        Biome::Mountain => [154, 149, 162],
        Biome::Volcanic => [134, 91, 94],
        Biome::Fungal => [173, 131, 185],
    }
}
fn tint(rgb: [u8; 3], f: f64) -> [u8; 4] {
    let [r, g, b] = rgb.map(|v| (v as f64 * f).round().clamp(0., 255.) as u8);
    [r, g, b, 255]
}
fn mix(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    std::array::from_fn(|i| {
        (a[i] as f64 * (1. - t) + b[i] as f64 * t)
            .round()
            .clamp(0., 255.) as u8
    })
}
fn mark_station(data: &mut [u8], w: u32, h: u32, anchor: DVec3) {
    let (x, y) = pixel(anchor, w, h);
    for dy in -2i32..=2 {
        for dx in -2i32..=2 {
            let py = y as i32 + dy;
            if py < 0 || py >= h as i32 {
                continue;
            }
            let px = (x as i32 + dx).rem_euclid(w as i32);
            if dx.abs() + dy.abs() > 3 {
                continue;
            }
            let n = (py as usize * w as usize + px as usize) * 4;
            data[n..n + 4].copy_from_slice(if dx.abs() + dy.abs() <= 1 {
                &[245, 178, 114, 255]
            } else {
                &[23, 61, 66, 255]
            });
        }
    }
}
/// Uses the actual *final* grid for the canonical station and exact reference
/// cell sampling; only the number of sampled directions is reduced. Thus even
/// when target hex area changes the start anchor matches actual creation.
pub fn generate_preview(
    profile: &FrozenFreeplayProfile,
    w: u32,
    h: u32,
    cancelled: impl Fn() -> bool,
) -> Result<Option<PlanetPreview>, String> {
    if w < 2 || h < 2 || w > W || h > H {
        return Err("preview resolution outside bounded atlas".into());
    }
    if cancelled() {
        return Ok(None);
    }
    let values = profile.balancing();
    let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
    if cancelled() {
        return Ok(None);
    }
    let base = HomeBase::preview(&grid, &values.homebase);
    let round = VolumeRound::new(profile.volume().clone(), &grid, &base)?;
    let station = landmark(&round, &grid, base.anchor)?;
    let mut land = Vec::with_capacity((w * h * 4) as usize);
    let mut ice = Vec::with_capacity((w * h * 4) as usize);
    let mut samples = Vec::with_capacity((w * h) as usize);
    let relief = &profile.volume().strata.relief;
    let relspan = (relief.hoehe_max_m - relief.hoehe_min_m).max(0.001);
    let max_ice = profile.derived().max_column_mm.max(1) as f64 / 1000.;
    for y in 0..h {
        if cancelled() {
            return Ok(None);
        }
        for x in 0..w {
            let d = direction(x, y, w, h);
            let l = landmark(&round, &grid, d)?;
            let elev = ((l.ground_m - relief.hoehe_min_m) / relspan).clamp(0., 1.);
            let mut rgb = palette(l.biome);
            if let Some(depth) = l.sea_after_thaw_m {
                rgb = mix(
                    [91, 192, 186],
                    [36, 107, 153],
                    (depth / relspan * 4.).clamp(0., 1.),
                );
            }
            land.extend(tint(rgb, 0.84 + 0.26 * elev));
            ice.extend(tint(
                mix(
                    [233, 247, 241],
                    [49, 122, 166],
                    (l.ice_m / max_ice).clamp(0., 1.),
                ),
                0.9 + 0.13 * elev,
            ));
            samples.push(l);
        }
    }
    if cancelled() {
        return Ok(None);
    }
    mark_station(&mut land, w, h, base.anchor);
    mark_station(&mut ice, w, h, base.anchor);
    Ok(Some(PlanetPreview {
        width: w,
        height: h,
        field_count: grid.len(),
        station,
        samples,
        land,
        ice,
    }))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Version(u64);
struct Worker {
    version: Version,
    rx: Mutex<mpsc::Receiver<Result<Option<PlanetPreview>, String>>>,
}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
enum EditorPage{#[default] World,Rules,Presets}
#[derive(Clone)]
struct FutureSession{record:crate::session::mode::ModeRecord,epoch:u64,tick:u64}
#[derive(Resource)]
pub struct FreeplayEditor {
    draft: Option<FreeplayDraft>,
    readonly: bool,
    intent: EditorIntent,
    outcome: Option<EditorOutcome>,
    generation: Arc<AtomicU64>,
    version: Version,
    worker: Option<Worker>,
    preview: Option<(Version, PlanetPreview)>,
    preview_error: Option<String>,
    search: String,
    category: Option<&'static str>,
    page: usize,
    selected: Option<String>,
    staged: BTreeMap<String, ParameterValue>,
    error: Option<String>,
    dirty: bool,
    layer: MapLayer,
    language: LocalLanguage,
    focus_target: Option<String>,
    editor_page:EditorPage,
    preset_preview:Option<(String,FreeplayDraft)>,
    preset_name:Option<String>,
    file_path:String,
    status:Option<String>,
    future:Option<FutureSession>,
    future_plan:Option<FutureRulePlan>,
}
impl Default for FreeplayEditor {
    fn default() -> Self {
        Self {
            draft: None,
            readonly: false,
            intent: EditorIntent::default(),
            outcome: None,
            generation: Arc::new(AtomicU64::new(0)),
            version: Version(0),
            worker: None,
            preview: None,
            preview_error: None,
            search: String::new(),
            category: None,
            page: 0,
            selected: None,
            staged: BTreeMap::new(),
            error: None,
            dirty: true,
            layer: MapLayer::Land,
            language: LocalLanguage::De,
            focus_target: None,
            editor_page:EditorPage::World,preset_preview:None,preset_name:None,file_path:String::new(),status:None,future:None,future_plan:None,
        }
    }
}
impl Drop for FreeplayEditor {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }
}
impl FreeplayEditor {
    pub fn is_open(&self) -> bool {
        self.draft.is_some()
    }
    pub fn open(&mut self, seed: WorldSeed, intent: EditorIntent) -> Result<(), String> {
        self.begin(FreeplayDraft::standard(seed)?, intent, false);
        Ok(())
    }
    /// Existing worlds display their stored profile and can never be mutated
    /// here. Parent provides validated frozen facts, not current global TOML.
    pub fn open_frozen(
        &mut self,
        profile: &FrozenFreeplayProfile,
        intent: EditorIntent,
    ) -> Result<(), String> {
        self.begin(
            FreeplayDraft::from_frozen_copy_with_expedition(
                profile.balancing(),
                profile.volume(),
                profile.campaign(),
                profile.expedition(),
            )?,
            intent,
            true,
        );
        Ok(())
    }
    fn begin(&mut self, draft: FreeplayDraft, intent: EditorIntent, readonly: bool) {
        self.draft = Some(draft);
        self.intent = intent;
        self.readonly = readonly;
        self.outcome = None;
        self.editor_page=EditorPage::World;self.preset_preview=None;self.preset_name=None;self.file_path.clear();self.status=None;self.future=None;self.future_plan=None;
        self.search.clear();
        self.category = Some("planet");
        self.selected = Some("welt.radius_m".into());
        self.staged.clear();
        self.error = None;
        self.page = 0;
        self.layer = MapLayer::Land;
        self.focus_target = Some("freeplay:search".into());
        self.invalidate();
    }
    pub fn open_existing(
        &mut self,
        values: &crate::balancing::Balancing,
        volume: &crate::balancing::strata::WorldProfile,
        campaign: Option<&crate::session::FrozenCampaignProfile>,
        intent: EditorIntent,
    ) -> Result<(), String> {
        self.open_existing_with_expedition(values,volume,campaign,None,intent)
    }
    pub fn open_existing_with_expedition(
        &mut self,
        values: &crate::balancing::Balancing,
        volume: &crate::balancing::strata::WorldProfile,
        campaign: Option<&crate::session::FrozenCampaignProfile>,
        expedition: Option<&crate::balancing::campaign::ExpeditionSettings>,
        intent: EditorIntent,
    ) -> Result<(), String> {
        self.begin(
            FreeplayDraft::from_frozen_copy_with_expedition(values, volume, campaign, expedition)?,
            intent,
            true,
        );
        Ok(())
    }
    pub fn take_future_plan(&mut self)->Option<FutureRulePlan>{self.future_plan.take()}
    pub fn take_outcome(&mut self) -> Option<EditorOutcome> {
        self.outcome.take()
    }
    pub fn cancel(&mut self) {
        if self.is_open() {
            self.outcome = Some(EditorOutcome::Cancelled);
            self.close();
        }
    }
    fn close(&mut self) {
        self.draft = None;
        self.preset_preview=None;self.future=None;self.future_plan=None;
        self.staged.clear();
        self.invalidate();
    }
    fn invalidate(&mut self) {
        self.version = Version(
            self.generation
                .fetch_add(1, Ordering::SeqCst)
                .wrapping_add(1),
        );
        self.preview = None;
        self.preview_error = None;
        self.dirty = true;
    }
    fn current_preview(&self) -> Option<&PlanetPreview> {
        self.preview
            .as_ref()
            .and_then(|(v, p)| (*v == self.version).then_some(p))
    }
    fn commit(&mut self) -> Result<(), String> {
        if self.readonly || !self.staged.is_empty() || self.current_preview().is_none() {
            return Err("finish the current validated draft and preview before starting".into());
        }
        let profile = self.draft.as_ref().ok_or("editor closed")?.freeze();
        profile.expedition_preflight()?;
        self.outcome = Some(EditorOutcome::Create {
            intent: self.intent,
            profile,
        });
        self.close();
        Ok(())
    }
    fn can_edit(&self,p:&Parameter)->bool{p.editable()&&(!self.readonly||(self.future.is_some()&&freeplay_rules::future_candidate(p)))}
    fn back_page(&mut self){
        if self.editor_page==EditorPage::World&&self.future.is_none(){self.cancel();return}
        self.editor_page=EditorPage::World;self.preset_preview=None;
        if self.future.take().is_some(){self.future_plan=None;self.staged.clear();}
        self.error=None;self.status=None;self.dirty=true;
    }
    fn stage(&mut self, key: &str, v: ParameterValue) -> Result<(), String> {
        if self.readonly&&self.future.is_none() {
            return Err("existing world is locked".into());
        }
        let entry = self
            .draft
            .as_ref()
            .ok_or("editor closed")?
            .catalog()
            .remove(key)
            .ok_or("unknown parameter")?;
        if !self.can_edit(&entry) {
            return Err("parameter is locked".into());
        }
        self.future_plan=None;
        if entry.value == v {
            self.staged.remove(key);
        } else {
            self.staged.insert(key.into(), v);
        }
        Ok(())
    }
    fn reviewed_candidate(&self)->Result<FreeplayDraft,String>{
        let mut next = self.draft.as_ref().ok_or("editor closed")?.clone();
        let mut edits = self.staged.clone();
        let weights = MaterialId::ALL
            .into_iter()
            .filter_map(|id| {
                let k = format!("eisschichten.materialien.{}.verteilungsgewicht", id.key());
                edits.get(&k).and_then(|v| match v {
                    ParameterValue::Number(x) => Some((id, k, *x)),
                    _ => None,
                })
            })
            .collect::<Vec<_>>();
        if let [(id, key, value)] = weights.as_slice() {
            next.set_material_weight(next.revision(), *id, *value)?;
            edits.remove(key);
        }
        for biome in 0..6 {
            let group = (0..5)
                .filter_map(|kind| {
                    let k = format!("eisschichten.biome.habitat_gewichte[{biome}][{kind}]");
                    edits.get(&k).and_then(|v| match v {
                        ParameterValue::Number(x) => Some((kind, k, *x)),
                        _ => None,
                    })
                })
                .collect::<Vec<_>>();
            if let [(kind, key, value)] = group.as_slice() {
                next.set_habitat_weight(next.revision(), biome, *kind, *value)?;
                edits.remove(key);
            }
        }
        let batch = edits
            .into_iter()
            .map(|(key, value)| Edit { key, value })
            .collect::<Vec<_>>();
        if !batch.is_empty() {
            next.edit_batch(next.revision(), &batch)?;
        }
        Ok(next)
    }
    fn apply(&mut self)->Result<(),String>{
        if self.readonly{return Err("existing world is locked".into())}
        if self.staged.is_empty(){return Ok(())}
        self.draft=Some(self.reviewed_candidate()?);self.staged.clear();self.error=None;self.invalidate();Ok(())
    }
    fn choose_preset(&mut self,kind:PresetKind)->Result<(),String>{
        if self.readonly||!self.staged.is_empty(){return Err("apply or discard staged values before choosing a new-world preset".into())}
        let seed=self.draft.as_ref().ok_or("editor closed")?.seed();
        self.preset_preview=Some((kind.name().into(),presets::build(kind,seed)?));
        self.editor_page=EditorPage::Presets;Ok(())
    }
    fn accept_preset(&mut self)->Result<(),String>{
        if self.readonly||!self.staged.is_empty(){return Err("active world is locked or staged edits remain".into())}
        let (name,candidate)=self.preset_preview.take().ok_or("preview a preset first")?;
        let frozen=candidate.freeze();
        // Profile/category/field reset now restores the selected template,
        // not an unrelated compiled standard profile.
        self.draft=Some(FreeplayDraft::from_frozen_copy_with_expedition(frozen.balancing(),frozen.volume(),frozen.campaign(),frozen.expedition())?);
        self.preset_name=Some(name);self.editor_page=EditorPage::World;self.search.clear();self.category=Some("planet");self.selected=Some("welt.radius_m".into());self.page=0;self.invalidate();Ok(())
    }
    fn confirm_future(&mut self)->Result<(),String>{
        let live=self.future.as_ref().ok_or("no verified host rule proposal context")?;
        let old=self.draft.as_ref().ok_or("editor closed")?;
        let edits=self.staged.iter().map(|(key,value)|Edit{key:key.clone(),value:value.clone()}).collect::<Vec<_>>();
        let plan=freeplay_rules::prepare_checked(&live.record,live.epoch,live.tick,old,&edits)?;
        self.future_plan=Some(plan);
        self.status=Some(self.language.text("Host-Regeländerung wird für den nächsten gemeinsamen Tick geprüft.","Host rule change is being checked for the next shared tick.").into());
        Ok(())
    }
    fn reset(&mut self, reset: Reset) -> Result<(), String> {
        if self.readonly {
            return Err("existing world is locked".into());
        }
        let mut next = self.draft.as_ref().ok_or("editor closed")?.clone();
        match reset {
            Reset::Field(key) => {
                next.reset_field(&key)?;
                self.staged.remove(&key);
            }
            Reset::Category(cat) => {
                next.reset_category(cat)?;
                let c = next.catalog();
                self.staged
                    .retain(|k, _| c.get(k).is_some_and(|p| p.category != cat));
            }
            Reset::All => {
                next.reset_profile()?;
                self.staged.clear();
            }
        }
        self.draft = Some(next);
        self.error = None;
        self.invalidate();
        Ok(())
    }
}
enum Reset {
    Field(String),
    Category(&'static str),
    All,
}
fn update_worker(mut editor: ResMut<FreeplayEditor>) {
    let result = editor.worker.as_ref().and_then(|w| {
        match w.rx.lock().expect("preview receiver").try_recv() {
            Ok(result) => Some((w.version, result)),
            Err(mpsc::TryRecvError::Disconnected) => {
                Some((w.version, Err("preview worker stopped".into())))
            }
            Err(mpsc::TryRecvError::Empty) => None,
        }
    });
    if let Some((v, result)) = result {
        editor.worker = None;
        if editor.is_open() && v == editor.version {
            match result {
                Ok(Some(p)) => editor.preview = Some((v, p)),
                Ok(None) => (),
                Err(e) => editor.preview_error = Some(e),
            }
            editor.dirty = true;
        }
    }
    if editor.worker.is_none()
        && editor.is_open()
        && editor.current_preview().is_none()
        && editor.preview_error.is_none()
    {
        let profile = editor.draft.as_ref().unwrap().freeze();
        let version = editor.version;
        let token = editor.generation.clone();
        let (tx, rx) = mpsc::channel();
        match thread::Builder::new()
            .name("freeplay-preview".into())
            .spawn(move || {
                let result =
                    generate_preview(&profile, W, H, || token.load(Ordering::SeqCst) != version.0);
                let _ = tx.send(result);
            }) {
            Ok(_) => {
                editor.worker = Some(Worker {
                    version,
                    rx: Mutex::new(rx),
                })
            }
            Err(e) => {
                editor.preview_error = Some(e.to_string());
                editor.dirty = true;
            }
        }
    }
}

fn label_key(p: &Parameter, l: LocalLanguage) -> String {
    let key = p.key.as_str();
    let direct = match key {
        "seed" => Some(("Welt-Seed", "World seed")),
        "welt.radius_m" => Some(("Planetenradius", "Planet radius")),
        "welt.hex_ziel_m2" => Some(("Zielfläche je Hex", "Target area per hex")),
        "welt.gasfeld_chance_pro_hex" => {
            Some(("Gasfeld-Wahrscheinlichkeit", "Gas field probability"))
        }
        "bewegung.schwerkraft_m_pro_s2" => Some(("Schwerkraft", "Gravity")),
        "eisschichten.relief.kueste_hoehe_m" => {
            Some(("Meeresspiegel nach dem Auftauen", "Sea level after thaw"))
        }
        "eisschichten.relief.hoehe_min_m" => {
            Some(("Tiefstes Grundrelief", "Minimum ground relief"))
        }
        "eisschichten.relief.hoehe_max_m" => {
            Some(("Höchstes Grundrelief", "Maximum ground relief"))
        }
        "eisschichten.relief.feuchte_wellenlaenge_m" => {
            Some(("Feuchte-Regionengröße", "Moisture region size"))
        }
        "eisschichten.verteilung.max_saeule_m" => {
            Some(("Maximale Eisdicke", "Maximum ice thickness"))
        }
        "eisschichten.verteilung.max_schichten" => {
            Some(("Maximale Schichtzahl", "Maximum layer count"))
        }
        "eisschichten.biome.temperatur_hoehen_abzug" => {
            Some(("Wärmeabnahme mit Höhe", "Warmth loss with elevation"))
        }
        "eisschichten.biome.warm_start" => {
            Some(("Warmklima beginnt (0–1)", "Warm climate begins (0–1)"))
        }
        "eisschichten.biome.warm_voll" => Some(("Warmklima voll (0–1)", "Full warm climate (0–1)")),
        "eisschichten.biome.region_wellenlaenge_m" => {
            Some(("Biom-Regionengröße", "Biome region size"))
        }
        _ => None,
    };
    if let Some((de, en)) = direct {
        return l.text(de, en).into();
    }
    if key.ends_with(".verteilungsgewicht") {
        let id = key.split('.').nth(2).unwrap_or("");
        return format!(
            "{} · {id}",
            l.text("Eissortenhäufigkeit", "Ice material weight")
        );
    }
    if key.contains(".habitat_gewichte[") {
        return format!(
            "{} {}",
            l.text("Biom · Habitatgewicht", "Biome · habitat weight"),
            key.split("habitat_gewichte").nth(1).unwrap_or("")
        );
    }
    if key.contains(".habitat_dichte[") {
        return format!(
            "{} {}",
            l.text("Biom · Bewuchsdichte", "Biome · habitat density"),
            key.split("habitat_dichte").nth(1).unwrap_or("")
        );
    }
    let field = key.rsplit('.').next().unwrap_or(key);
    // Canonical schema names remain available as searchable technical IDs.
    // General catalog labels translate semantic words without renaming IDs.
    let translate = |word: &str| -> String {
        let (de, en) = match word {
            "preis" => ("Preis", "Price"),
            "basis" => ("Basis", "Base"),
            "preisfaktoren" => ("Preisfaktoren", "Price factors"),
            "wirkungsfaktoren" => ("Wirkungsfaktoren", "Effect factors"),
            "wirkung" => ("Wirkung", "Effect"),
            "tempo" => ("Tempo", "Speed"),
            "gehtempo" => ("Gehtempo", "Walk speed"),
            "sprinttempo" => ("Sprinttempo", "Sprint speed"),
            "breite" => ("Breite", "Width"),
            "reichweite" => ("Reichweite", "Range"),
            "scanner" => ("Scanner", "Scanner"),
            "dicke" => ("Dicke", "Thickness"),
            "hoehe" => ("Höhe", "Height"),
            "min" => ("min.", "min"),
            "max" => ("max.", "max"),
            "berg" => ("Gebirge", "Mountain"),
            "kuesten" => ("Küste", "Coast"),
            "uebergang" => ("Übergang", "Transition"),
            "trocken" => ("Trocken", "Dry"),
            "feuchte" => ("Feuchte", "Moisture"),
            "pilz" => ("Pilz", "Fungal"),
            "polar" => ("Polar", "Polar"),
            "start" => ("Start", "Start"),
            "ende" => ("Ende", "End"),
            "voll" => ("voll", "full"),
            "vulkan" => ("Vulkan", "Volcanic"),
            "region" => ("Region", "Region"),
            "wellenlaenge" => ("Wellenlänge", "Wavelength"),
            "grob" => ("Grob", "Coarse"),
            "fein" => ("Fein", "Fine"),
            "anteil" => ("Anteil", "Share"),
            "saeule" => ("Säule", "Column"),
            "schichten" => ("Schichten", "Layers"),
            "gewicht" => ("Gewicht", "Weight"),
            "gewichte" => ("Gewichte", "Weights"),
            "erloes" => ("Erlös", "Revenue"),
            "waerme" => ("Wärme", "Heat"),
            "effizienz" => ("Effizienz", "Efficiency"),
            "verbrauch" => ("Verbrauch", "Consumption"),
            "ladeleistung" => ("Ladeleistung", "Charging power"),
            "speicher" => ("Speicher", "Storage"),
            "tank" => ("Tank", "Tank"),
            "akku" => ("Akku", "Battery"),
            "flughoehe" => ("Flughöhe", "Flight altitude"),
            "freischaltung" => ("Freischaltung", "Unlock"),
            "bonus" => ("Bonus", "Bonus"),
            "grundwert" => ("Grundwert", "Base value"),
            "anstieg" => ("Anstieg", "Increase"),
            "restflaeche" => ("Restfläche", "Remainder"),
            "bezahlen" => ("Bezahlen", "Pay"),
            "rest" => ("Rest", "Remainder"),
            "abschluss" => ("Abschluss", "Completion"),
            "prozent" => ("Prozent", "Percent"),
            "dichte" => ("Dichte", "Density"),
            "abstand" => ("Abstand", "Spacing"),
            "mindestabstand" => ("Mindestabstand", "Minimum spacing"),
            "boden" => ("Boden", "Ground"),
            "steigung" => ("Steigung", "Slope"),
            "skala" => ("Skala", "Scale"),
            "beschleunigung" => ("Beschleunigung", "Acceleration"),
            "bremse" => ("Bremse", "Brake"),
            "luft" => ("Luft", "Air"),
            "sprung" => ("Sprung", "Jump"),
            "puffer" => ("Puffer", "Buffer"),
            "interaktion" => ("Interaktion", "Interaction"),
            "treffer" => ("Treffer", "Contact"),
            "radius" => ("Radius", "Radius"),
            "korridor" => ("Korridor", "Corridor"),
            "tageslaenge" => ("Tageslänge", "Day length"),
            "achsenneigung" => ("Achsenneigung", "Axial tilt"),
            "startphase" => ("Startphase", "Initial phase"),
            "kosten" => ("Kosten", "Cost"),
            "dauer" => ("Dauer", "Duration"),
            "zeit" => ("Zeit", "Time"),
            "faktor" => ("Faktor", "Factor"),
            "anzahl" => ("Anzahl", "Count"),
            "pro" => ("pro", "per"),
            "m" | "m2" | "m3" | "s" | "l" | "kw" | "kwh" | "grad" | "mps2" => ("", ""),
            _ => (word, word),
        };
        l.text(de, en).into()
    };
    let title = field
        .split('_')
        .map(translate)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let context = key.rsplitn(3, '.').nth(1).filter(|s| *s != p.category);
    match context {
        Some(c) => format!("{title} · {c}"),
        None => title,
    }
}
fn matches_search(p: &Parameter, query: &str, l: LocalLanguage) -> bool {
    let aliases = if p.key.contains("temperatur") || p.key.contains(".warm_") {
        "temperature temperatur warmth wärme klima climate"
    } else if p.key.contains("kueste_hoehe") {
        "water wasser sea meer coast"
    } else if p.key.contains("dicke") || p.key.contains("saeule") {
        "ice thickness eisdicke"
    } else {
        ""
    };
    let hay = format!(
        "{} {} {} {} {} {aliases}",
        p.key,
        label_key(p, l),
        label_key(p, LocalLanguage::De),
        label_key(p, LocalLanguage::En),
        category_label(p.category, l)
    )
    .to_lowercase();
    query
        .split_whitespace()
        .all(|s| hay.contains(&s.to_lowercase()))
}
fn exact(v: &ParameterValue, l: LocalLanguage) -> String {
    match v {
        ParameterValue::Number(x) => x.to_string().replace('.', l.text(",", ".")).to_owned(),
        ParameterValue::Integer(x) => x.to_string(),
        ParameterValue::Seed(x) => x.to_string(),
        ParameterValue::Toggle(x) => if *x {
            l.text("An", "On")
        } else {
            l.text("Aus", "Off")
        }
        .into(),
        ParameterValue::Text(s) => s.clone(),
        ParameterValue::Unavailable => l.text("Nicht verfügbar", "Unavailable").into(),
    }
}
fn parse_exact(p: &Parameter, s: &str) -> Result<ParameterValue, String> {
    let s = s.trim();
    if s.len() > 80 {
        return Err("value too long".into());
    }
    match p.range {
        Range::Number { min, max } => {
            // Accept decimal comma OR period, not thousands separators.
            if s.contains(',') && s.contains('.') {
                return Err("use one decimal separator".into());
            }
            let x = s
                .replace(',', ".")
                .parse::<f64>()
                .map_err(|_| "invalid decimal")?;
            if !x.is_finite() || x < min || x > max {
                return Err("number outside allowed range".into());
            }
            Ok(ParameterValue::Number(x))
        }
        Range::Integer { min, max } => {
            let x = s.parse::<i64>().map_err(|_| "invalid whole number")?;
            if x < min || x > max {
                return Err("integer outside allowed range".into());
            }
            Ok(ParameterValue::Integer(x))
        }
        Range::Seed => Ok(ParameterValue::Seed(
            s.parse::<u64>()
                .map_err(|_| "seed must be an unsigned 64-bit integer")?,
        )),
        _ => Err("field requires a different control".into()),
    }
}
fn numeric(v: &ParameterValue) -> Option<f64> {
    match v {
        ParameterValue::Number(x) => Some(*x),
        ParameterValue::Integer(x) => Some(*x as f64),
        _ => None,
    }
}
fn span(p: &Parameter) -> Option<(f64, f64, bool)> {
    match p.range {
        Range::Number { min, max } => Some((min, max, false)),
        Range::Integer { min, max } => Some((min as f64, max as f64, true)),
        _ => None,
    }
}
fn fraction(p: &Parameter, v: &ParameterValue) -> f32 {
    let Some((min, max, _)) = span(p) else {
        return 0.;
    };
    let Some(n) = numeric(v) else { return 0. };
    let f = if min > 0. && max / min > 1000. {
        (n.max(min) / min).ln() / (max / min).ln()
    } else {
        (n - min) / (max - min)
    };
    f.clamp(0., 1.) as f32
}
fn from_fraction(p: &Parameter, f: f32) -> Result<ParameterValue, String> {
    let (min, max, int) = span(p).ok_or("not a slider")?;
    if !f.is_finite() {
        return Err("invalid slider".into());
    }
    let f = f.clamp(0., 1.) as f64;
    let v = if f == 0. {
        min
    } else if f == 1. {
        max
    } else if min > 0. && max / min > 1000. {
        min * (max / min).powf(f)
    } else {
        min + (max - min) * f
    };
    if int {
        Ok(ParameterValue::Integer(v.round() as i64))
    } else {
        Ok(ParameterValue::Number(v.clamp(min, max)))
    }
}
fn entry_value<'a>(e: &'a FreeplayEditor, p: &'a Parameter) -> &'a ParameterValue {
    e.staged.get(&p.key).unwrap_or(&p.value)
}
fn stage_visible(
    e: &mut FreeplayEditor,
    fields: &Query<&EditableText, With<ExactField>>,
) -> Result<(), String> {
    let Ok(input) = fields.single() else {
        return Ok(());
    };
    let Some(key) = e.selected.clone() else {
        return Ok(());
    };
    let p = e
        .draft
        .as_ref()
        .ok_or("editor closed")?
        .catalog()
        .remove(&key)
        .ok_or("unknown parameter")?;
    if !e.can_edit(&p) {
        return Ok(());
    }
    let text = input.value().to_string();
    if text == exact(entry_value(e, &p), e.language) {
        return Ok(());
    }
    e.stage(&key, parse_exact(&p, &text)?)
}
fn warning_text(s: &str, l: LocalLanguage) -> &str {
    if l == LocalLanguage::De {
        return s;
    }
    if s.starts_with("Großes geodätisches") {
        "Large geodesic grid: more CPU time and patch management at startup."
    } else if s.starts_with("Große Referenzfelder") {
        "Large reference fields: first exact field measurement may take longer."
    } else if s.starts_with("Dicke Eissäule") {
        "Thick ice: much more thawing time and volume."
    } else if s.starts_with("Referenzzellen") {
        "Reference cell count is theoretical; real thaw data is sparse. A fully modified save may reach the 256 MiB limit."
    } else {
        s
    }
}
#[derive(Component)]
struct EditorRoot;
#[derive(Component)]
struct EditorScroll;
#[derive(Component)]
struct SearchField;
#[derive(Component)]
struct ExactField;
#[derive(Component)]
struct FileField;
#[derive(Component)]
struct EditorSlider;
#[derive(Component)]
struct EditorThumb;
#[derive(Component, Clone, Copy)]
struct EditorSkin(bool);
#[derive(Component, Clone, Debug)]
enum EditorAction {
    EditorPage(EditorPage),ChoosePreset(PresetKind),AcceptPreset,DiscardPreset,ImportPreset,ExportPreset,StartFuture,ConfirmFuture,
    Search,
    Category(Option<&'static str>),
    Page(i32),
    Select(String),
    Stage,
    Apply,
    Toggle(String),
    ResetField(String),
    ResetCategory(&'static str),
    ResetAll,
    Discard,
    Layer(MapLayer),
    Retry,
    Cancel,
    Create,
}
#[derive(Resource, Default)]
struct EditorArt {
    book: Option<Handle<Image>>,
    cover_ready:bool,
    rest: Handle<Image>,
    primary: Handle<Image>,
    // Handle::default is Bevy's shared white image, NOT a new texture.
    // Allocate both layers independently, then reuse their owned handles.
    land: Option<Handle<Image>>,
    ice: Option<Handle<Image>>,
    version: Option<Version>,
    rendered:Option<(Version,EditorPage,Option<&'static str>,usize)>,
}
#[derive(Component,Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct EditorAtlas{version:Version,layer:MapLayer}
fn load_art(server: Option<Res<AssetServer>>, mut art: ResMut<EditorArt>) {
    if let Some(s) = server {
        art.book = Some(s.load(BOOK));
        art.rest = s.load(BUTTON);
        art.primary = s.load(PRIMARY);
    }
}
fn update_image(e: &FreeplayEditor, art: &mut EditorArt, images: Option<&mut Assets<Image>>) {
    let Some(p) = e.current_preview() else { return };
    let Some(images) = images else { return };
    if art.version == Some(e.version)&&[art.land.as_ref(),art.ice.as_ref()].into_iter()
        .all(|h|h.is_some_and(|h|images.get(h).is_some())) { return; }
    let make = |bytes: Vec<u8>| {
        let mut image=Image::new(
            Extent3d {
                width: p.width,
                height: p.height,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            bytes,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        image.sampler=bevy::image::ImageSampler::nearest();
        image
    };
    // Never update a default or another system's image asset.
    if let Some(mut old)=art.land.as_ref().and_then(|h|images.get_mut(h)){
        *old=make(p.land.clone());
    }else{art.land=Some(images.add(make(p.land.clone())));}
    if let Some(mut old)=art.ice.as_ref().and_then(|h|images.get_mut(h)){
        *old=make(p.ice.clone());
    }else{art.ice=Some(images.add(make(p.ice.clone())));}
    art.version = Some(e.version);
}
/// Native E237 proof describes sample pixels of the exact current generated
/// image on the actual laid-out UI node. Merely having a completed CPU
/// preview is not a GPU visibility proof (the old shared white placeholder
/// satisfied that earlier gate).
#[derive(Clone,Debug)]
pub(crate) struct AtlasProof{
    pub entity:Entity,
    pub marker:EditorAtlas,
    samples:Vec<([u32;2],[u8;3])>,
}
impl AtlasProof{
    pub fn matches_pixels(&self,width:u32,height:u32,rgb:&[u8])->bool{
        if rgb.len()!=width as usize*height as usize*3||self.samples.len()<48{return false}
        let mut matched=0usize;
        let mut colored=0usize;
        for &([x,y],want) in &self.samples{
            if x>=width||y>=height{return false}
            // A 1px neighborhood tolerates real nearest-texel rounding and
            // minor color-space conversion, not the white loading texture.
            let good=(y.saturating_sub(1)..=(y+1).min(height-1)).any(|yy|
                (x.saturating_sub(1)..=(x+1).min(width-1)).any(|xx|{
                    let i=(yy as usize*width as usize+xx as usize)*3;
                    (0..3).all(|c|rgb[i+c].abs_diff(want[c])<=34)
                }));
            if good{
                matched+=1;
                if want.iter().any(|&v|v<165){colored+=1;}
            }
        }
        matched*5>=self.samples.len()*4&&colored>=12
    }
}
pub(crate) fn atlas_review_witness(world:&mut World,size:(u32,u32))->Option<AtlasProof>{
    use bevy::ui::{CalculatedClip,ComputedUiRenderTargetInfo,UiGlobalTransform};
    let (marker,handle,source,w,h)={
        let editor=world.get_resource::<FreeplayEditor>()?;
        let p=editor.current_preview()?;
        let art=world.get_resource::<EditorArt>()?;
        if art.version!=Some(editor.version){return None}
        let (handle,data)=if editor.layer==MapLayer::Land{(art.land.as_ref()?,&p.land)}else{(art.ice.as_ref()?,&p.ice)};
        let assets=world.get_resource::<Assets<Image>>()?;
        let image=assets.get(handle)?;
        if image.texture_descriptor.size.width!=p.width||image.texture_descriptor.size.height!=p.height
            ||image.data.as_deref()!=Some(data.as_slice()){return None}
        (EditorAtlas{version:editor.version,layer:editor.layer},handle.clone(),data.clone(),p.width,p.height)
    };
    let mut q=world.query::<(Entity,&EditorAtlas,&ImageNode,&ComputedNode,&UiGlobalTransform,&InheritedVisibility,&ComputedUiRenderTargetInfo,Option<&CalculatedClip>)>();
    let mut rows=q.iter(world).filter(|(_,m,image,node,_,visible,info,_)|**m==marker&&image.image==handle
        &&!node.is_empty()&&visible.get()&&info.physical_size()==UVec2::new(size.0,size.1));
    let (entity,_,_,node,transform,_,_,clip)=rows.next()?;
    if rows.next().is_some(){return None}
    let content=node.content_box();
    if content.size().x<120.||content.size().y<60.{return None}
    let mut samples=Vec::new();
    for sy in (2..h.saturating_sub(2)).step_by(6){
        for sx in (2..w.saturating_sub(2)).step_by(8){
            let uv=Vec2::new((sx as f32+0.5)/w as f32,(sy as f32+0.5)/h as f32);
            let xy=transform.affine().transform_point2(content.min+content.size()*uv);
            if !xy.is_finite()||xy.x<1.||xy.y<1.||xy.x>=size.0 as f32-1.||xy.y>=size.1 as f32-1.
                ||clip.is_some_and(|c|!c.contains_point(xy)){return None}
            let i=(sy as usize*w as usize+sx as usize)*4;
            if source[i+3]!=255{return None}
            samples.push(([xy.x.floor() as u32,xy.y.floor() as u32],[source[i],source[i+1],source[i+2]]));
        }
    }
    (samples.len()>=48).then_some(AtlasProof{entity,marker,samples})
}
fn label(p: &mut ChildSpawnerCommands, s: impl Into<String>, role: TypeRole) {
    theme::label_color(p, s, role, INK)
}
fn row() -> Node {
    Node {
        width: percent(100.),
        column_gap: px(6.),
        row_gap: px(5.),
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        ..default()
    }
}
fn section() -> (Node, BackgroundColor, BorderColor) {
    (
        Node {
            width: percent(100.),
            min_width: px(0.),
            padding: px(10.).all(),
            row_gap: px(6.),
            flex_direction: FlexDirection::Column,
            border: UiRect::all(px(1.)),
            border_radius: BorderRadius::all(px(7.)),
            ..default()
        },
        BackgroundColor(Color::srgb_u8(223,235,216)),
        BorderColor::all(INK.with_alpha(0.35)),
    )
}
fn button(
    p: &mut ChildSpawnerCommands,
    s: impl Into<String>,
    action: EditorAction,
    key: &str,
    main: bool,
    disabled: bool,
    art: &EditorArt,
) {
    let text = s.into();
    let mut b = p.spawn((
        Button,
        action,
        EditorSkin(main),
        WidgetKey(format!("freeplay:{key}")),
        TabIndex(0),
        Node {
            min_width: px(44.),
            max_width: percent(100.),
            min_height: px(34.),
            border: UiRect::all(px(2.)),
            border_radius: BorderRadius::all(px(5.)),
            padding: UiRect::axes(px(10.), px(6.)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BorderColor::all(INK),
        BackgroundColor(if main { APRICOT } else { MINT }),
        ImageNode::new(if main {
            art.primary.clone()
        } else {
            art.rest.clone()
        })
        .with_mode(NodeImageMode::Sliced(TextureSlicer {
            border: BorderRect::axes(19., 12.),
            ..default()
        }))
        .with_visual_box(VisualBox::BorderBox),
    ));
    if disabled {
        b.insert(InteractionDisabled).remove::<TabIndex>();
    }
    b.with_children(|b| label(b, text, TypeRole::Body));
}
fn input(p: &mut ChildSpawnerCommands, value: &str, search: bool, key: &str) {
    let mut b = p.spawn((
        TextInput,
        EditableText {
            max_characters: Some(if search { 160 } else { 80 }),
            ..EditableText::new(value)
        },
        TextCursorStyle::default(),
        TextLayout::no_wrap(),
        TextFont::from_font_size(17.),
        TextColor(INK),
        TypeRole::Metric,
        WidgetKey(format!("freeplay:{key}")),
        TabIndex(0),
        Node {
            min_width: px(100.),
            min_height: px(36.),
            max_height: if search{px(42.)}else{Val::Auto},
            flex_grow: 1.,
            border: UiRect::all(px(2.)),
            padding: UiRect::axes(px(7.),px(4.)),
            overflow: Overflow::clip_x(),
            border_radius: BorderRadius::all(px(5.)),
            ..default()
        },
        BorderColor::all(INK),
        BackgroundColor(PAPER),
    ));
    if search {
        b.insert(SearchField);
    } else {
        b.insert(ExactField);
    }
}
fn file_input(p:&mut ChildSpawnerCommands,value:&str){
    p.spawn((TextInput,EditableText{max_characters:Some(2048),..EditableText::new(value)},TextCursorStyle::default(),TextLayout::no_wrap(),
        TextFont::from_font_size(17.),TextColor(INK),TypeRole::Metric,FileField,WidgetKey("freeplay:file-path".into()),TabIndex(0),
        Node{min_width:px(100.),width:percent(100.),min_height:px(36.),border:UiRect::all(px(2.)),padding:px(7.).all(),overflow:Overflow::clip_x(),
        border_radius:BorderRadius::all(px(5.)),..default()},BorderColor::all(INK),BackgroundColor(PAPER)));
}

fn slider(p: &mut ChildSpawnerCommands, param: &Parameter, value: &ParameterValue) {
    p.spawn((
        EditorSlider,
        Slider {
            orientation: SliderOrientation::Horizontal,
            ..default()
        },
        SliderRange::new(0., 1.),
        SliderValue(fraction(param, value)),
        SliderStep(0.02),
        WidgetKey("freeplay:slider".into()),
        TabIndex(0),
        Node {
            width: percent(100.),
            height: px(30.),
            border: UiRect::all(px(2.)),
            border_radius: BorderRadius::all(px(5.)),
            ..default()
        },
        BackgroundColor(MINT),
        BorderColor::all(INK),
    ))
    .with_children(|s| {
        s.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(5.),
                right: px(5.),
                height: px(4.),
                top: px(11.),
                border_radius: BorderRadius::all(px(2.)),
                ..default()
            },
            BackgroundColor(INK),
            Pickable::IGNORE,
        ));
        s.spawn((
            EditorThumb,
            SliderThumb,
            Node {
                position_type: PositionType::Absolute,
                left: px(0.),
                top: px(1.),
                width: px(22.),
                height: px(24.),
                border: UiRect::all(px(2.)),
                border_radius: BorderRadius::all(px(6.)),
                ..default()
            },
            BorderColor::all(INK),
            BackgroundColor(APRICOT),
        ));
    });
}

fn act(
    event: On<Activate>,
    actions: Query<(&EditorAction, &WidgetKey), Without<InteractionDisabled>>,
    search: Query<&EditableText, With<SearchField>>,
    fields: Query<&EditableText, With<ExactField>>,
    path: Query<&EditableText,With<FileField>>,
    (ctx,role,record,epoch,ice):(Option<Res<crate::test_world::Context>>,Option<Res<crate::session::Role>>,Option<Res<crate::session::mode::ModeRecord>>,Option<Res<crate::session::SnapshotEpoch>>,Option<Res<crate::planet::ice::IceWorld>>),
    mut e: ResMut<FreeplayEditor>,
    mut signals: Option<ResMut<UiSignals>>,
) {
    let Ok((a, widget)) = actions.get(event.entity) else {
        return;
    };
    if !e.is_open() {
        return;
    }
    let a = a.clone();
    let key = widget.0.clone();
    let mut back = false;
    let result = (|| -> Result<(), String> {
        match a {
            EditorAction::Cancel=>{e.back_page();back=true;}
            EditorAction::EditorPage(page)=>{
                stage_visible(&mut e,&fields)?;
                if page==EditorPage::Presets&&(e.readonly||!e.staged.is_empty()){return Err("apply/discard edits before opening new-world presets".into())}
                e.editor_page=page;e.preset_preview=None;
                e.category=Some(if page==EditorPage::Rules{"economy"}else{"planet"});
                e.search.clear();e.page=0;
            }
            EditorAction::ChoosePreset(kind)=>e.choose_preset(kind)?,
            EditorAction::AcceptPreset=>e.accept_preset()?,
            EditorAction::DiscardPreset=>{e.preset_preview=None;}
            EditorAction::ImportPreset=>{
                if e.readonly||!e.staged.is_empty(){return Err("import only into an unmodified new-world draft".into())}
                let value=path.single().map(|t|t.value().to_string()).unwrap_or_default();
                if value.trim().is_empty(){return Err("choose an explicit .toml path".into())}
                e.file_path=value;
                e.preset_preview=None;
                let candidate=presets::read_preview(std::path::Path::new(e.file_path.trim()),ctx.as_deref().unwrap_or_else(||crate::test_world::active()))?;
                e.preset_preview=Some((e.language.text("Importierte Regeln","Imported rules").into(),candidate));
            }
            EditorAction::ExportPreset=>{
                if e.readonly||!e.staged.is_empty(){return Err("apply all pending rules before exporting new-world parameters".into())}
                let value=path.single().map(|t|t.value().to_string()).unwrap_or_default();
                if value.trim().is_empty(){return Err("choose an explicit new .toml path".into())}
                e.file_path=value;
                presets::write_new(std::path::Path::new(e.file_path.trim()),ctx.as_deref().unwrap_or_else(||crate::test_world::active()),e.draft.as_ref().ok_or("editor closed")?)?;
                e.status=Some(e.language.text("Parameter lokal exportiert (keine Spielstände).","Parameters exported locally (no saves).").into());
            }
            EditorAction::StartFuture=>{
                use crate::session::{Role,mode::{WorldMode,Rules}};
                if !e.readonly||!matches!(role.as_deref(),Some(Role::Host|Role::Solo)){return Err("only active solo/host may stage future rules".into())}
                let r=record.as_deref().ok_or("missing verified mode")?;
                if !matches!(r.mode(),WorldMode::Freeplay|WorldMode::Sandbox)||r.prospectively_eligible(){return Err("campaign rules immutable".into())}
                let frozen=e.draft.as_ref().ok_or("editor closed")?.freeze();
                r.encode_for_snapshot(Rules{seed:frozen.seed(),balancing:frozen.balancing(),volume:Some(frozen.volume()),campaign:frozen.campaign()},ctx.as_deref().unwrap_or_else(||crate::test_world::active()))?;
                let tick=ice.as_deref().and_then(|i|i.volume()).ok_or("actual volume required")?.simulation_tick;
                let epoch=epoch.as_deref().ok_or("mode epoch unavailable")?.0;
                e.future=Some(FutureSession{record:r.clone(),epoch,tick});e.editor_page=EditorPage::Rules;e.category=Some("economy");e.search.clear();e.page=0;
            }
            EditorAction::ConfirmFuture=>{let before=e.staged.clone();stage_visible(&mut e,&fields)?;if before!=e.staged{e.status=Some(e.language.text("Prüfe zuerst die Änderungen.","Review the changes first.").into());}else{e.confirm_future()?;}}

            EditorAction::Search => {
                stage_visible(&mut e, &fields)?;
                e.search = search
                    .single()
                    .map(|t| t.value().to_string())
                    .unwrap_or_default();
                e.category = None;
                e.page = 0;
            }
            EditorAction::Category(cat) => {
                stage_visible(&mut e, &fields)?;
                e.category = cat;
                e.search.clear();
                e.page = 0;
            }
            EditorAction::Page(dir) => {
                stage_visible(&mut e, &fields)?;
                e.page = e.page.saturating_add_signed(dir as isize);
            }
            EditorAction::Select(k) => {
                stage_visible(&mut e, &fields)?;
                e.selected = Some(k);
            }
            EditorAction::Stage => stage_visible(&mut e, &fields)?,
            EditorAction::Apply=>{
                let before=e.staged.clone();
                stage_visible(&mut e,&fields)?;
                if before!=e.staged{e.status=Some(e.language.text("Prüfe die Änderungen vor der Übernahme.","Review the changes before applying.").into());}
                else{e.apply()?;e.status=None;}
            }
            EditorAction::Toggle(k) => {
                let p = e
                    .draft
                    .as_ref()
                    .unwrap()
                    .catalog()
                    .remove(&k)
                    .ok_or("unknown parameter")?;
                let ParameterValue::Toggle(v) = entry_value(&e, &p) else {
                    return Err("not a toggle".into());
                };
                let v = !*v;
                e.stage(&k, ParameterValue::Toggle(v))?;
            }
            EditorAction::ResetField(k) => e.reset(Reset::Field(k))?,
            EditorAction::ResetCategory(cat) => e.reset(Reset::Category(cat))?,
            EditorAction::ResetAll => e.reset(Reset::All)?,
            EditorAction::Discard => {
                e.staged.clear();
                e.future_plan=None;e.status=None;
                e.error = None;
            }
            EditorAction::Layer(layer) => {
                stage_visible(&mut e, &fields)?;
                e.layer = layer;
            }
            EditorAction::Retry => e.invalidate(),
            EditorAction::Create => {
                stage_visible(&mut e, &fields)?;
                e.commit()?;
            }
        }
        Ok(())
    })();
    e.dirty = true;
    e.focus_target = Some(key);
    let signal = match result {
        Ok(()) => {
            e.error = None;
            if back {
                UiSignal::Back
            } else {
                UiSignal::Activate
            }
        }
        Err(err) => {
            e.error = Some(err);
            UiSignal::Reject
        }
    };
    if let Some(s) = signals.as_deref_mut() {
        s.emit(signal);
    }
}
fn slider_change(
    event: On<ValueChange<f32>>,
    sliders: Query<(), With<EditorSlider>>,
    mut commands: Commands,
    e: Res<FreeplayEditor>,
    mut fields: Query<&mut EditableText, With<ExactField>>,
) {
    if !sliders.contains(event.source) {
        return;
    }
    let Some(p) = e
        .selected
        .as_ref()
        .and_then(|k| e.draft.as_ref()?.catalog().remove(k))
    else {
        return;
    };
    if !e.can_edit(&p) {
        return;
    }
    let Ok(v) = from_fraction(&p, event.value) else {
        return;
    };
    if let Ok(mut text) = fields.single_mut() {
        *text = EditableText {
            max_characters: Some(80),
            ..EditableText::new(&exact(&v, e.language))
        };
    }
    commands
        .entity(event.source)
        .insert(SliderValue(event.value.clamp(0., 1.)));
}
fn editor_controls(
    frame: Option<Res<ControllerFrame>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    focus: Option<Res<InputFocus>>,
    mut e: ResMut<FreeplayEditor>,
    mut commands: Commands,
    sliders: Query<(), With<EditorSlider>>,
    mut search: Query<&mut EditableText, (With<SearchField>, Without<ExactField>)>,
    mut number: Query<&mut EditableText, With<ExactField>>,
    mut path:Query<&mut EditableText,(With<FileField>,Without<SearchField>,Without<ExactField>)>,
    mut scroll: Query<(&ComputedNode, &mut ScrollPosition), With<EditorScroll>>,
) {
    if !e.is_open() {
        return;
    }
    let pad = frame
        .as_deref()
        .filter(|f| f.armed && f.context == crate::input::gamepad::ControllerContext::Menu);
    if keys
        .as_deref()
        .is_some_and(|k| k.just_pressed(KeyCode::Escape))
        || pad.is_some_and(|f| f.pressed(ControlAction::Back))
    {
        e.back_page();
        return;
    }
    let Some(pad) = pad else { return };
    let target = focus.as_deref().and_then(InputFocus::get);
    let down = pad.pressed(ControlAction::UiValueDown);
    let up = pad.pressed(ControlAction::UiValueUp);
    if down != up
        && let Some(entity) = target.filter(|id| sliders.contains(*id))
    {
        commands.trigger(SetSliderValue {
            entity,
            change: SliderValueChange::RelativeStep(if up { 1. } else { -1. }),
        });
        return;
    }
    if pad.pressed(ControlAction::UiPaste)
        && let Some(entity) = target
    {
        if let Ok(mut text) = search.get_mut(entity) {
            text.queue_edit(TextEdit::Paste);
        } else if let Ok(mut text) = number.get_mut(entity) {
            text.queue_edit(TextEdit::Paste);
        }else if let Ok(mut text)=path.get_mut(entity){text.queue_edit(TextEdit::Paste);}
    }
    let down = pad.pressed(ControlAction::PageDown);
    let up = pad.pressed(ControlAction::PageUp);
    if down != up
        && let Ok((node, mut s)) = scroll.single_mut()
    {
        let scale = node.inverse_scale_factor();
        let h = node.size().y * scale;
        let max = (node.content_size().y * scale - h).max(0.);
        s.0.y = (s.0.y + if down { h * 0.85 } else { -h * 0.85 }).clamp(0., max);
    }
}
fn paint(
    focus: Option<Res<InputFocus>>,
    mut buttons: Query<(
        Entity,
        &EditorSkin,
        Has<InteractionDisabled>,
        Option<&bevy::picking::hover::Hovered>,
        &mut BorderColor,
        &mut BackgroundColor,
        &mut ImageNode,
    )>,
    mut fields: Query<
        (Entity, &mut BorderColor),
        (
            Or<(With<SearchField>, With<ExactField>, With<EditorSlider>,With<FileField>)>,
            Without<EditorSkin>,
        ),
    >,
) {
    let target = focus.as_deref().and_then(InputFocus::get);
    for (id, skin, disabled, hover, mut border, mut bg, mut image) in &mut buttons {
        let selected = target == Some(id);
        let hot = hover.is_some_and(|h| h.0);
        let shade = if disabled {
            Color::srgb_u8(190, 196, 181)
        } else if skin.0 {
            APRICOT
        } else {
            MINT
        };
        bg.0 = shade;
        image.color = if disabled {
            Color::srgba(0.7, 0.7, 0.65, 0.8)
        } else {
            Color::WHITE
        };
        *border = BorderColor::all(if selected {
            RUST
        } else if hot {
            Color::srgb_u8(76, 139, 112)
        } else {
            INK.with_alpha(0.7)
        });
    }
    for (id, mut border) in &mut fields {
        *border = BorderColor::all(if target == Some(id) { RUST } else { INK });
    }
}
fn position_thumb(
    sliders: Query<(&SliderValue, &ComputedNode, &Children), With<EditorSlider>>,
    mut thumbs: Query<&mut Node, With<EditorThumb>>,
) {
    for (v, c, kids) in &sliders {
        let width = (c.size().x * c.inverse_scale_factor() - 26.).max(0.);
        for id in kids.iter() {
            if let Ok(mut n) = thumbs.get_mut(id) {
                n.left = px(width * v.0);
            }
        }
    }
}
fn preview_card(p: &mut ChildSpawnerCommands, e: &FreeplayEditor, art: &EditorArt) {
    let l = e.language;
    let d = e.draft.as_ref().unwrap().derived();
    p.spawn(section()).with_children(|c| {
        label(
            c,
            l.text(
                "PLANETENATLAS · ECHTER GENERATOR",
                "PLANET ATLAS · ACTUAL GENERATOR",
            ),
            TypeRole::Overline,
        );
        c.spawn(row()).with_children(|r| {
            button(
                r,
                l.text("Biome & Tauwasser", "Biomes & thaw water"),
                EditorAction::Layer(MapLayer::Land),
                "land",
                e.layer == MapLayer::Land,
                false,
                art,
            );
            button(
                r,
                l.text("Eisdicke", "Ice depth"),
                EditorAction::Layer(MapLayer::Ice),
                "ice",
                e.layer == MapLayer::Ice,
                false,
                art,
            );
        });
        if let Some(preview) = e.current_preview() {
            let map=if e.layer==MapLayer::Land{art.land.as_ref()}else{art.ice.as_ref()};
            if let Some(image)=map.filter(|_|art.version==Some(e.version)){
                c.spawn((
                    Name::new("Actual generated planet atlas"),
                    EditorAtlas{version:e.version,layer:e.layer},
                    ImageNode::new(image.clone()).with_mode(NodeImageMode::Stretch).with_visual_box(VisualBox::ContentBox),
                    Node {
                        width: percent(100.),
                        max_width: px(400.),
                        aspect_ratio: Some(2.),
                        align_self:AlignSelf::Center,
                        border: UiRect::all(px(2.)),
                        ..default()
                    },
                    BorderColor::all(INK),
                    Pickable::IGNORE,
                ));
            }else{
                label(c,l.text("Kartentextur wird vorbereitet …","Preparing atlas texture…"),TypeRole::Caption);
            }
            label(
                c,
                format!(
                    "{} · {} × {} · {} {}",
                    l.text("Grobkarte", "Coarse map"),
                    preview.width,
                    preview.height,
                    preview.field_count,
                    l.text("echte Felder", "actual fields")
                ),
                TypeRole::Caption,
            );
            label(
                c,
                format!(
                    "{}: {} m · {}: {} m",
                    l.text(
                        "Orange Markierung: Station, Grund",
                        "Orange mark: station, ground"
                    ),
                    fmt(preview.station.ground_m, l, 2),
                    l.text("Eis", "Ice"),
                    fmt(preview.station.ice_m, l, 2)
                ),
                TypeRole::Caption,
            );
            if e.layer == MapLayer::Land {
                c.spawn(row()).with_children(|r| {
                    for b in Biome::ALL {
                        let [a, g, z] = palette(b);
                        r.spawn((
                            Node {
                                width: px(12.),
                                height: px(12.),
                                border_radius: BorderRadius::all(px(3.)),
                                ..default()
                            },
                            BackgroundColor(Color::srgb_u8(a, g, z)),
                        ));
                        let s = match b {
                            Biome::Conifer => l.text("Nadelwald", "Conifer"),
                            Biome::Coast => l.text("Küste", "Coast"),
                            Biome::Dryland => l.text("Trockenland", "Dryland"),
                            Biome::Mountain => l.text("Gebirge", "Mountain"),
                            Biome::Volcanic => l.text("Vulkan", "Volcanic"),
                            Biome::Fungal => l.text("Pilzwald", "Fungal"),
                        };
                        label(r, s, TypeRole::Caption);
                    }
                    r.spawn((
                        Node {
                            width: px(12.),
                            height: px(12.),
                            ..default()
                        },
                        BackgroundColor(Color::srgb_u8(65, 151, 172)),
                    ));
                    label(
                        r,
                        l.text("Wasser nach Tau", "Water after thaw"),
                        TypeRole::Caption,
                    );
                });
            } else {
                label(
                    c,
                    format!(
                        "{} 0 m → {} m",
                        l.text(
                            "Hell = dünn · Blau = dick ·",
                            "Light = thin · Blue = thick ·"
                        ),
                        fmt(d.max_column_mm as f64 / 1000., l, 2)
                    ),
                    TypeRole::Caption,
                );
            }
        } else if let Some(err) = &e.preview_error {
            label(
                c,
                format!(
                    "{}: {err}",
                    l.text("Vorschau nicht erzeugt", "Preview failed")
                ),
                TypeRole::Body,
            );
            button(
                c,
                l.text("Erneut versuchen", "Retry"),
                EditorAction::Retry,
                "retry",
                false,
                false,
                art,
            );
        } else {
            label(
                c,
                l.text(
                    "Echte Welt wird im Hintergrund abgetastet …",
                    "Sampling the actual world in the background…",
                ),
                TypeRole::Body,
            );
        }
        label(
            c,
            format!(
                "{}: {} m · {}: {} m²",
                l.text("Radius", "Radius"),
                fmt(d.radius_m, l, 1),
                l.text("Planetenfläche", "Planet area"),
                fmt(d.area_m2, l, 1)
            ),
            TypeRole::Metric,
        );
        label(
            c,
            format!(
                "{}: {} · {}: {} m²",
                l.text("Gerundete Feldzahl", "Rounded field count"),
                d.actual_field_count,
                l.text("Ø Feld", "Mean field"),
                fmt(d.mean_field_m2, l, 1)
            ),
            TypeRole::Metric,
        );
        label(
            c,
            format!(
                "{}: {} · {}: {} MiB",
                l.text("Theoretische Referenzzellen", "Theoretical reference cells"),
                d.estimated_reference_cells,
                l.text("Raster-Untergrenze", "Grid lower bound"),
                fmt(
                    d.static_grid_bytes_lower_bound as f64 / (1024. * 1024.),
                    l,
                    2
                )
            ),
            TypeRole::Caption,
        );
        for w in &d.warnings {
            theme::label_color(c, warning_text(w, l), TypeRole::Caption, RUST);
        }
    });
}
fn fmt(x: f64, l: LocalLanguage, places: usize) -> String {
    let s = format!("{x:.places$}");
    if l == LocalLanguage::De {
        s.replace('.', ",")
    } else {
        s
    }
}
fn detail(
    p: &mut ChildSpawnerCommands,
    e: &FreeplayEditor,
    cat: &BTreeMap<String, Parameter>,
    art: &EditorArt,
    old_exact: Option<&str>,
) {
    let l = e.language;
    p.spawn(section()).with_children(|c|{
        label(c,l.text("GENAUER WERT","EXACT VALUE"),TypeRole::Overline);
        let Some(param)=e.selected.as_ref().and_then(|k|cat.get(k))else{label(c,l.text("Wähle einen Wert aus.","Choose a parameter."),TypeRole::Body);return};
        label(c,label_key(param,l),TypeRole::Heading);label(c,&param.key,TypeRole::Caption);
        let value=entry_value(e,param);
        label(c,format!("{} {}",exact(value,l),param.unit),TypeRole::Metric);
        if !e.can_edit(param){
            label(c,if e.readonly{l.text("Bestehende Welt · unveränderlich","Existing world · read-only")}else{param.reason_text(l).unwrap_or(l.text("Gesperrt","Locked"))},TypeRole::Body);
            return
        }
        let range=match param.range{
            Range::Number{min,max}=>format!("{} – {} {}",exact(&ParameterValue::Number(min),l),exact(&ParameterValue::Number(max),l),param.unit),
            Range::Integer{min,max}=>format!("{min} – {max} {}",param.unit),
            Range::Seed=>l.text("Ganzzahl 0…18446744073709551615 (exakt)","Integer 0…18446744073709551615 (exact)").into(),
            _=>param.unit.into()
        };
        label(c,range,TypeRole::Caption);
        if span(param).is_some(){slider(c,param,value);}
        match param.range{
            Range::Toggle=>button(c,l.text("Umschalten","Toggle"),EditorAction::Toggle(param.key.clone()),"toggle",false,false,art),
            Range::Number{..}|Range::Integer{..}|Range::Seed=>{
                let exact=old_exact.map(str::to_owned).unwrap_or_else(||exact(value,l));input(c,&exact,false,"exact");
                button(c,l.text("Wert vormerken","Stage value"),EditorAction::Stage,"stage",false,false,art);
            }
            Range::Fixed=>()
        }
        if !e.readonly{button(c,l.text("Diesen Wert zurücksetzen","Reset this field"),EditorAction::ResetField(param.key.clone()),"reset-field",false,false,art);}
        if param.key.contains("verteilungsgewicht")||param.key.contains("habitat_gewichte"){
            label(c,l.text("Ein einzelnes Gewicht normiert den Rest proportional. Mehrere Gewichte müssen zusammen 1 ergeben.","One changed weight normalizes the others proportionally. Multiple changed weights must sum to 1."),TypeRole::Caption);
        }
        if param.key.starts_with("eisschichten.biome."){label(c,l.text("Klima ist normiert (0–1), keine globale Kelvin-Temperatur.","Climate uses normalized values (0–1), not a global Kelvin temperature."),TypeRole::Caption);}
        label(c,freeplay_rules::impact(param).label(l),TypeRole::Caption);
        if e.future.is_some(){label(c,l.text("Nur zukünftige Aktionen, nach echter Host-Bestätigung am gemeinsamen Tick.","Future actions only, after real host authorization at a shared tick."),TypeRole::Caption);}
        if !param.dependencies.is_empty(){
            label(c,l.text("Abhängige Regeln (Schema-IDs):","Dependent rules (schema IDs):"),TypeRole::Caption);
            label(c,param.dependencies.join(" · "),TypeRole::Caption);
        }
    });
}

fn rule_review_card(p:&mut ChildSpawnerCommands,review:&freeplay_rules::RuleReview,l:LocalLanguage){
    p.spawn(section()).with_children(|c|{
        label(c,l.text("VORHER → NACHHER · VALIDIERTE REGELN","BEFORE → AFTER · VALIDATED RULES"),TypeRole::Overline);
        let b=&review.before;let a=&review.after;
        label(c,format!("{}: {} → {} m · {}: {} → {}",l.text("Radius","Radius"),fmt(b.radius_m,l,1),fmt(a.radius_m,l,1),l.text("Felder","Fields"),b.field_count,a.field_count),TypeRole::Metric);
        label(c,format!("{}: {} → {} m²",l.text("Fläche","Area"),fmt(b.area_m2,l,1),fmt(a.area_m2,l,1)),TypeRole::Caption);
        label(c,format!("{}: {} → {} · {}: {} → {}",l.text("Startkonto nach Atemkauf","Starting wallet after Breath"),fmt(b.initial_wallet,l,2),fmt(a.initial_wallet,l,2),l.text("Erster Hexbonus","First field bonus"),fmt(b.next_bonus_at_start,l,2),fmt(a.next_bonus_at_start,l,2)),TypeRole::Caption);
        label(c,format!("{}: {} → {} · {}: {} → {} m",l.text("Bonus je weiterem Feld","Bonus increase per field"),fmt(b.bonus_increment,l,2),fmt(a.bonus_increment,l,2),l.text("Max. Eissäule","Max ice column"),fmt(b.max_ice_m,l,3),fmt(a.max_ice_m,l,3)),TypeRole::Caption);
        let expedition_label=|enabled|if enabled{l.text("Aktiv","Enabled")}else{l.text("Ohne Expeditionsfunde","No expedition finds")};
        label(c,format!("{}: {} → {}",l.text("Expedition","Expedition"),expedition_label(b.expedition_enabled),expedition_label(a.expedition_enabled)),TypeRole::Body);
        if !a.expedition_enabled{theme::label_color(c,l.text("Diese Welt enthält bewusst keine Expeditionsfunde, Museumssammlung oder offizielle Erfolge. Normales Auftauen bleibt aktiv.","This world deliberately has no expedition finds, museum collection or official achievements. Normal thaw gameplay remains enabled."),TypeRole::Caption,RUST);}
        if a.breath_only{theme::label_color(c,l.text("Nur Atem hat echte thermische Wirkung; alle anderen Familien = 0.","Only Breath has actual thermal effect; every other family = 0."),TypeRole::Body,RUST);}
        label(c,format!("{} {}",review.changes.len(),l.text("geänderte effektive Werte","changed effective values")),TypeRole::Heading);
        for change in &review.changes{
            c.spawn((Node{width:percent(100.),flex_direction:FlexDirection::Column,row_gap:px(2.),border:UiRect{bottom:px(1.),..default()},padding:px(4.).all(),..default()},BorderColor::all(INK.with_alpha(0.18)))).with_children(|item|{
                label(item,&change.key,TypeRole::Caption);
                label(item,format!("{} → {} {}",exact(&change.before,l),exact(&change.after,l),change.unit),TypeRole::Metric);
                label(item,format!("{} · {}",change.impact.label(l),match change.timing{crate::balancing::freeplay::Timing::BeforeCreation=>l.text("Vor Erstellung","Before creation"),crate::balancing::freeplay::Timing::FutureHostActionCandidate=>l.text("Künftiger Host-Vorschlag möglich","Future host proposal possible"),_=>l.text("Gesperrt","Locked")}),TypeRole::Caption);
            });
        }
    });
}
fn comfort_card(p:&mut ChildSpawnerCommands,l:LocalLanguage,art:&EditorArt){
    p.spawn(section()).with_children(|c|{
        label(c,l.text("KOMFORT · ECHTE FUNKTIONSGRENZEN","COMFORT · VERIFIED CAPABILITY LIMITS"),TypeRole::Overline);
        for kind in ComfortOption::ALL{
            // The individual choices are explicitly disabled, not editable
            // placeholder flags that would silently have no game effect.
            button(c,format!("[-] {}",kind.label(l)),EditorAction::Retry,&format!("comfort:{kind:?}"),false,true,art);
            label(c,kind.locked_reason(l),TypeRole::Caption);
        }
    });
}
fn preset_page(p:&mut ChildSpawnerCommands,e:&FreeplayEditor,art:&EditorArt,old_path:Option<&str>){
    let l=e.language;
    p.spawn((ResponsiveGroup{min_column_width:405.},ResponsiveGroup::node())).with_children(|group|{
        group.spawn(section()).with_children(|left|{
            label(left,l.text("ACHT VORLAGEN · NEUE WELT","EIGHT PRESETS · NEW WORLD"),TypeRole::Overline);
            for kind in PresetKind::ALL{
                button(left,kind.name(),EditorAction::ChoosePreset(kind),&format!("preset:{}",kind.key()),e.preset_preview.as_ref().is_some_and(|(name,_)|name==kind.name()),false,art);
                label(left,kind.description(l),TypeRole::Caption);
            }
        });
        group.spawn(Node{min_width:px(0.),flex_direction:FlexDirection::Column,row_gap:px(8.),..default()}).with_children(|right|{
            right.spawn(section()).with_children(|c|{
                label(c,l.text("LOKALER PARAMETER-AUSTAUSCH","LOCAL PARAMETER EXCHANGE"),TypeRole::Overline);
                label(c,l.text("Vollständiger versionierter UTF-8 TOML-Parametersatz. Keine Spielstände, Rechte, Konten oder Spielerprofile. Export überschreibt nie eine vorhandene Datei.","Complete versioned UTF-8 TOML parameter set. No saves, permissions, accounts or player profiles. Export never overwrites an existing file."),TypeRole::Caption);
                label(c,l.text("Dateipfad (.toml, vorhandener Ordner)","File path (.toml, existing directory)"),TypeRole::Caption);
                file_input(c,old_path.unwrap_or(&e.file_path));
                c.spawn(row()).with_children(|r|{
                    button(r,l.text("Import prüfen","Preview import"),EditorAction::ImportPreset,"import",false,false,art);
                    button(r,l.text("Gültigen Entwurf exportieren","Export valid draft"),EditorAction::ExportPreset,"export",false,false,art);
                });
            });
            if let Some((name,candidate))=&e.preset_preview{
                right.spawn(section()).with_children(|c|{
                    label(c,name,TypeRole::Heading);
                    label(c,l.text("Nur Vorschau. Der aktuelle neue Weltentwurf bleibt unverändert bis zur Übernahme.","Preview only. Current new-world draft remains unchanged until accepted."),TypeRole::Caption);
                    c.spawn(row()).with_children(|r|{
                        button(r,l.text("Vorschau verwerfen","Discard preview"),EditorAction::DiscardPreset,"discard-preset",false,false,art);
                        button(r,l.text("Geprüfte Vorlage übernehmen","Use validated preset"),EditorAction::AcceptPreset,"accept-preset",true,false,art);
                    });
                });
                if let Some(old)=e.draft.as_ref(){rule_review_card(right,&freeplay_rules::review(old,candidate),l);}
            }else{
                label(right,l.text("Wähle eine Vorlage oder prüfe eine Datei. Erst danach erscheinen die exakten Änderungen.","Choose a preset or preview a file to see the exact changes."),TypeRole::Caption);
            }
        });
    });
}

fn render(
    mut commands: Commands,
    mut e: ResMut<FreeplayEditor>,
    prefs: Option<Res<Preferences>>,
    mut art: ResMut<EditorArt>,
    mut images: Option<ResMut<Assets<Image>>>,
    roots: Query<Entity, With<EditorRoot>>,
    scrolls:Query<&ScrollPosition,With<EditorScroll>>,
    focus: Option<Res<InputFocus>>,
    keys: Query<&WidgetKey>,
    fields: Query<&EditableText, With<ExactField>>,
    search: Query<&EditableText, With<SearchField>>,
    path:Query<&EditableText,With<FileField>>,
    (role,record):(Option<Res<crate::session::Role>>,Option<Res<crate::session::mode::ModeRecord>>),
) {
    let lang = prefs.as_deref().map_or(LocalLanguage::De, |p| p.language);
    if e.language != lang {
        e.language = lang;
        e.dirty = true;
    }
    let cover_ready=art.book.as_ref().is_some_and(|h|images.as_deref().is_some_and(|a|a.get(h).is_some()));
    if art.cover_ready!=cover_ready{
        art.cover_ready=cover_ready;
        if e.is_open(){e.dirty=true;}
    }
    if !e.dirty {
        return;
    }
    e.dirty = false;
    let focused = focus
        .as_deref()
        .and_then(InputFocus::get)
        .and_then(|id| keys.get(id).ok())
        .map(|k| k.0.clone())
        .filter(|k| k.starts_with("freeplay:"));
    // A worker completion or rejected edit may rebuild, but may not eat
    // somebody's partly typed exact number or search term.
    let preserve = e.focus_target.is_none() || e.error.is_some();
    let old_exact = preserve
        .then(|| fields.single().ok().map(|t| t.value().to_string()))
        .flatten();
    let old_search = preserve
        .then(|| search.single().ok().map(|t| t.value().to_string()))
        .flatten();
    let old_path=preserve.then(||path.single().ok().map(|t|t.value().to_string())).flatten();
    if e.focus_target.is_none() {
        e.focus_target = focused;
    }
    for id in &roots {
        commands.entity(id).despawn();
    }
    if !e.is_open() {
        art.rendered=None;
        return;
    }
    update_image(&e, &mut art, images.as_deref_mut());
    let cat = e.draft.as_ref().unwrap().catalog();
    let categories = cat
        .values()
        .map(|p| p.category)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let visible = cat
        .values()
        .filter(|p| {
            e.category.is_none_or(|c| p.category == c) && matches_search(p, &e.search, lang)
        })
        .collect::<Vec<_>>();
    let pages = visible.len().div_ceil(PAGE).max(1);
    e.page = e.page.min(pages - 1);
    let stamp=(e.version,e.editor_page,e.category,e.page);
    let content_scroll=if art.rendered==Some(stamp){scrolls.single().ok().cloned().unwrap_or_default()}else{ScrollPosition::default()};
    art.rendered=Some(stamp);
    let list = visible
        .iter()
        .skip(e.page * PAGE)
        .take(PAGE)
        .copied()
        .collect::<Vec<_>>();
    let l = e.language;
    let chosen = e.category;
    let future_available=e.readonly&&e.future.is_none()&&matches!(role.as_deref(),Some(crate::session::Role::Host|crate::session::Role::Solo))&&record.as_deref().is_some_and(|r|!r.prospectively_eligible()&&matches!(r.mode(),crate::session::mode::WorldMode::Freeplay|crate::session::mode::WorldMode::Sandbox));
    let ci = chosen
        .and_then(|c| categories.iter().position(|v| *v == c))
        .unwrap_or(0);
    let next = categories.get((ci + 1) % categories.len().max(1)).copied();
    let prev = categories
        .get((ci + categories.len().saturating_sub(1)) % categories.len().max(1))
        .copied();
    commands.spawn((Name::new("Freeplay · editor modal"),EditorRoot,GlobalZIndex(1450),TabGroup::modal(),
        Node{position_type:PositionType::Absolute,width:percent(100.),height:percent(100.),align_items:AlignItems::Center,justify_content:JustifyContent::Center,..default()},
        BackgroundColor(Color::srgba(0.06,0.12,0.14,0.68))))
    .with_children(|root|{
        let mut book=root.spawn((Name::new("Cozy fieldbook · world rules"),ShellPanel,
            Node{width:px(1080.),max_width:px(1080.),height:px(680.),max_height:percent(97.),min_height:px(0.),min_width:px(0.),
                flex_direction:FlexDirection::Column,flex_shrink:1.,row_gap:px(5.),padding:UiRect{left:px(70.),right:px(58.),top:px(35.),bottom:px(35.)},
                border:if art.cover_ready{UiRect::all(px(0.))}else{UiRect::all(px(2.))},border_radius:BorderRadius::all(px(22.)),..default()},
            BackgroundColor(if art.cover_ready{Color::NONE}else{PAPER}),BorderColor::all(INK)));
        if let Some(cover)=art.book.as_ref().filter(|_|art.cover_ready){
            // Exact same hand-drawn cover and nine-slice insets as the
            // existing wide Settings book. The paper is one whole surface;
            // the binding/rings and edge tabs are not stretched as a photo.
            book.insert(ImageNode::new(cover.clone())
                .with_mode(NodeImageMode::Sliced(TextureSlicer{
                    border:BorderRect{min_inset:Vec2::new(95.,82.),max_inset:Vec2::new(170.,100.)},
                    ..default()
                })).with_visual_box(VisualBox::BorderBox));
        }
        book.with_children(|book|{
            label(book,l.text("NEUE WELT · FELDBUCH","NEW WORLD · FIELD BOOK"),TypeRole::Overline);
            label(book,if e.readonly{l.text("Gespeichertes Weltprofil","Saved world profile")}else{l.text("Dein Eisplanet","Your ice planet")},TypeRole::Heading);
            if let Some(name)=&e.preset_name{label(book,format!("{}: {name}",l.text("Profilbasis","Profile baseline")),TypeRole::Caption);}
            label(book,if e.readonly{l.text("Seed, Geometrie, Schichten und Profil bleiben unveränderlich.","Seed, geometry, layers and profile remain immutable.")}else if matches!(e.intent,EditorIntent::SoloSandbox|EditorIntent::HostSandbox){l.text("Sandbox · isolierte Testwelt, keine Erfolge. Regeln gelten nur für diese neue Welt.","Sandbox · isolated test world, no achievements. Rules apply only to this new world.")}else{l.text("Freies Spiel · kein Kampagnenfortschritt oder Erfolge. Werte gelten nur für diese neue Welt.","Freeplay · no campaign progress or achievements. Rules apply only to this new world.")},TypeRole::Caption);
            let expedition_profile=e.draft.as_ref().unwrap().freeze();
            if expedition_profile.expedition().is_none(){
                theme::label_color(book,l.text("OHNE EXPEDITIONSFUNDE · ausgewählte Profilart, kein Ausfall der normalen Schmelzlogik.","NO EXPEDITION FINDS · explicit profile type, regular thaw gameplay unchanged."),TypeRole::Caption,RUST);
            }else if !e.readonly && expedition_profile.expedition_preflight().is_err(){
                theme::label_color(book,l.text("Startbereich für Expedition zu groß. Radius erhöhen oder Tiny World / Only Breath ohne Funde wählen.","Starter area too large for expeditions. Increase radius or select Tiny World / Only Breath without finds."),TypeRole::Caption,RUST);
            }
            book.spawn(row()).with_children(|r|{
                button(r,l.text("Welt","World"),EditorAction::EditorPage(EditorPage::World),"page-world",e.editor_page==EditorPage::World,false,&art);
                button(r,l.text("Regeln & Wirtschaft","Rules & economy"),EditorAction::EditorPage(EditorPage::Rules),"page-rules",e.editor_page==EditorPage::Rules,false,&art);
                if !e.readonly{button(r,l.text("Vorlagen & Dateien","Presets & files"),EditorAction::EditorPage(EditorPage::Presets),"page-presets",e.editor_page==EditorPage::Presets,!e.staged.is_empty(),&art);}
                if future_available{button(r,l.text("Künftige Regeln vorschlagen","Propose future rules"),EditorAction::StartFuture,"start-future",false,false,&art);}
            });
            if e.future.is_some(){
                theme::label_color(book,l.text("Host-Vorschau · nur zukünftige Aktionen; keine laufende Weltänderung.","Host preview · future actions only; no live rule mutation."),TypeRole::Caption,RUST);
            }
            if e.editor_page!=EditorPage::Presets{book.spawn(row()).with_children(|r|{
                input(r,old_search.as_deref().unwrap_or(&e.search),true,"search");
                button(r,l.text("Suchen","Search"),EditorAction::Search,"search-submit",false,false,&art);
                button(r,l.text("Alle Kategorien","All categories"),EditorAction::Category(None),"all",false,false,&art);
            });}
            book.spawn((EditorScroll,ScrollArea,content_scroll,
                Node{width:percent(100.),min_height:px(0.),min_width:px(0.),flex_grow:1.,flex_basis:px(0.),flex_shrink:1.,flex_direction:FlexDirection::Column,
                    overflow:Overflow::scroll_y(),row_gap:px(8.),padding:px(2.).all(),..default()})).with_children(|body|{
                if e.editor_page==EditorPage::Presets{preset_page(body,&e,&art,old_path.as_deref());return}
                if !e.staged.is_empty(){if let Some(old)=e.draft.as_ref(){match e.reviewed_candidate(){Ok(next)=>rule_review_card(body,&freeplay_rules::review(old,&next),l),Err(err)=>theme::label_color(body,format!("{}: {err}",l.text("Ungültige Kombination","Invalid combination")),TypeRole::Body,RUST)}}}
                body.spawn((ResponsiveGroup{min_column_width:405.},ResponsiveGroup::node())).with_children(|group|{
                    group.spawn(Node{min_width:px(0.),flex_direction:FlexDirection::Column,row_gap:px(8.),..default()}).with_children(|left|{
                        preview_card(left,&e,&art);
                        detail(left,&e,&cat,&art,old_exact.as_deref());
                    });
                    group.spawn(section()).with_children(|right|{
                        label(right,l.text("REGELKATALOG","RULE CATALOG"),TypeRole::Overline);
                        label(right,chosen.map_or(l.text("Alle Kategorien","All categories"),|c|category_label(c,l)),TypeRole::Heading);
                        right.spawn(row()).with_children(|r|{
                            button(r,"‹",EditorAction::Category(prev),"category-prev",false,false,&art);
                            button(r,"›",EditorAction::Category(next),"category-next",false,false,&art);
                            let quick:&[&str]=if e.editor_page==EditorPage::Rules{&["economy","tools","research","automation","movement","jetpack","vehicles","supply","daynight","climate"]}else{&["planet","climate","ice","movement"]};
                            for &c in quick{
                                button(r,category_label(c,l),EditorAction::Category(Some(c)),&format!("cat-{c}"),chosen==Some(c),false,&art);
                            }
                        });
                        if let Some(c)=chosen{button(right,l.text("Kategorie zurücksetzen","Reset category"),EditorAction::ResetCategory(c),"reset-category",false,e.readonly||!cat.values().any(|p|p.category==c&&p.editable()),&art);}
                        label(right,format!("{} {} · {} {}/{}",visible.len(),l.text("Treffer","matches"),l.text("Seite","Page"),e.page+1,pages),TypeRole::Caption);
                        if visible.is_empty(){label(right,l.text("Keine Treffer. Suche nach Radius, Biome, Temperatur, Wasser oder Schema-ID.","No matches. Search for radius, biome, temperature, water or a schema ID."),TypeRole::Body);}
                        for param in &list{
                            let staged=e.staged.contains_key(&param.key);let selected=e.selected.as_deref()==Some(&param.key);
                            let name=label_key(param,l);
                            let value=exact(entry_value(&e,param),l);
                            let value=if value.chars().count()>40{format!("{}…",value.chars().take(40).collect::<String>())}else{value};
                            button(right,format!("{}{}\n{} {}",if staged{"* "}else if !e.can_edit(param){"[–] "}else{""},name,value,param.unit),
                                EditorAction::Select(param.key.clone()),&format!("value:{}",param.key),selected,false,&art);
                        }
                        right.spawn(row()).with_children(|r|{
                            button(r,l.text("‹ Seite","‹ Page"),EditorAction::Page(-1),"prev",false,e.page==0,&art);
                            button(r,l.text("Seite ›","Page ›"),EditorAction::Page(1),"next",false,e.page+1>=pages,&art);
                        });
                    });
                });
                if e.editor_page==EditorPage::Rules{comfort_card(body,l,&art);}
            });
            if let Some(err)=&e.error {
                // Canonical technical errors retain the exact offending key.
                theme::label_color(book,format!("{}: {err}",l.text("Nicht übernommen","Not applied")),TypeRole::Caption,RUST);
            }
            if let Some(msg)=&e.status{label(book,msg,TypeRole::Caption);}
            if !e.staged.is_empty(){
                label(book,format!("{} {} · {}",e.staged.len(),l.text("vorgemerkte Werte","staged values"),l.text("Vorschau zeigt bis zur Übernahme den gültigen Stand","Preview still shows the last valid draft")),TypeRole::Caption);
            }
            let mut footer=row();
            footer.flex_shrink=0.;
            footer.border=UiRect{top:px(1.),..default()};
            footer.padding=UiRect{top:px(6.),..default()};
            book.spawn((Name::new("Fixed world-editor actions"),footer,BorderColor::all(INK.with_alpha(0.35)))).with_children(|r|{
                button(r,if e.editor_page!=EditorPage::World||e.future.is_some(){l.text("Zurück","Back")}else if e.readonly{l.text("Schließen","Close")}else{l.text("Abbrechen","Cancel")},EditorAction::Cancel,"cancel",false,false,&art);
                if e.future.is_some(){button(r,l.text("Vorschlag verwerfen","Discard proposal"),EditorAction::Discard,"discard",false,e.staged.is_empty(),&art);button(r,l.text("Künftige Regeln bestätigen","Confirm future rules"),EditorAction::ConfirmFuture,"confirm-future",true,e.staged.is_empty(),&art);}
                if !e.readonly&&e.editor_page!=EditorPage::Presets{
                    button(r,l.text("Profil zurücksetzen","Reset profile"),EditorAction::ResetAll,"reset-all",false,false,&art);
                    button(r,l.text("Vormerkungen verwerfen","Discard staged"),EditorAction::Discard,"discard",false,e.staged.is_empty(),&art);
                    button(r,l.text("Änderungen übernehmen","Apply edits"),EditorAction::Apply,"apply",false,false,&art);
                    button(r,l.text("Welt erstellen","Create world"),EditorAction::Create,"create",true,!e.staged.is_empty()||e.current_preview().is_none()||e.draft.as_ref().unwrap().freeze().expedition_preflight().is_err(),&art);
                }
            });
        });
    });
}
fn restore(
    mut e: ResMut<FreeplayEditor>,
    focus: Option<ResMut<InputFocus>>,
    keys: Query<(Entity, &WidgetKey), Without<InteractionDisabled>>,
) {
    let Some(mut f) = focus else { return };
    if e.is_open() {
        if let Some(target) = e.focus_target.take() {
            let entity = keys
                .iter()
                .find(|(_, k)| k.0 == target)
                .or_else(|| keys.iter().find(|(_, k)| k.0 == "freeplay:search"))
                .map(|(id, _)| id);
            if let Some(entity) = entity {
                f.set(entity, FocusCause::Navigated);
            }
        }
    }
}
/// The native E159 button has already staged/reviewed visible changes. This
/// exclusive bridge rechecks the exact actual mode/epoch/tick and queues
/// only that deliberate confirmation. Solo paused menus don't commit until
/// returning to the real simulation. Closing the menu does not undo a
/// knowingly confirmed change; the displayed status distinguishes pending.
fn confirm_active_rules(world:&mut World){
    let Some(plan)=world.get_resource_mut::<FreeplayEditor>().and_then(|mut e|e.take_future_plan())else{return;};
    let result=plan.confirm(world).and_then(|proposal|crate::session::rules::queue_confirmed(world,&proposal));
    let Some(mut editor)=world.get_resource_mut::<FreeplayEditor>()else{return;};
    match result{
        Ok(preview)=>{
            editor.staged.clear();editor.future.take();editor.editor_page=EditorPage::World;
            // Return to the read-only profile page. If still paused the old
            // profile remains visible until the committed tick actually runs.
            editor.status=Some(match editor.language{LocalLanguage::De=>format!("Bestätigt: Regelrevision {} ab Tick {}. Keine rückwirkenden Änderungen.",preview.revision,preview.effective_tick),_=>format!("Confirmed: rule revision {} from tick {}. No retrospective change.",preview.revision,preview.effective_tick)});
            editor.error=None;
        }
        Err(reason)=>{editor.error=Some(reason);editor.status=None;}
    }
    editor.dirty=true;
}
/// Keep a read-only active profile view synchronized with the one committed
/// head. Never overwrite a still reviewed draft or queued confirmation.
fn refresh_active_rule_view(world:&mut World){
    let should=world.get_resource::<FreeplayEditor>().is_some_and(|e|e.readonly&&e.is_open()&&e.future.is_none()&&e.staged.is_empty());
    if !should{return;}
    let Some(facts)=crate::session::mode::active_rules(world)else{return;};
    let Some(volume)=facts.volume else{return;};
    let Some(editor)=world.get_resource::<FreeplayEditor>()else{return;};
    let Some(old)=editor.draft.as_ref().map(|d|d.freeze())else{return;};
    if crate::session::rules::same_values(old.balancing(),facts.balancing).unwrap_or(false){return;}
    let result=FreeplayDraft::from_frozen_copy_with_expedition(facts.balancing,volume,facts.campaign,world.get_resource::<crate::balancing::campaign::ExpeditionSettings>());
    let mut editor=world.resource_mut::<FreeplayEditor>();
    match result{Ok(draft)=>{editor.draft=Some(draft);editor.invalidate();},Err(reason)=>{editor.error=Some(reason);editor.dirty=true;}}
}
pub struct FreeplayWorldPlugin;
impl Plugin for FreeplayWorldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FreeplayEditor>()
            .init_resource::<EditorArt>()
            .add_systems(Startup, load_art)
            .add_observer(act)
            .add_observer(slider_change)
            .add_systems(
                Update,
                (editor_controls, confirm_active_rules, refresh_active_rule_view, update_worker, render, restore, paint).chain(),
            )
            .add_systems(
                PostUpdate,
                position_thumb.after(bevy::ui::UiSystems::Layout),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn small() -> FreeplayDraft {
        let mut d = FreeplayDraft::standard_with_expedition(WorldSeed(0x1234_5678_89ab_cdef),false).unwrap();
        d.edit_batch(
            d.revision(),
            &[
                Edit::number("welt.radius_m", 100.),
                Edit::number("welt.hex_ziel_m2", 500.),
            ],
        )
        .unwrap();
        d
    }
    #[test]
    fn e158_owned_atlas_layers_never_mutate_shared_default_white_image(){
        let mut e=FreeplayEditor::default();
        e.begin(small(),EditorIntent::SoloFreeplay,false);
        let p=generate_preview(&e.draft.as_ref().unwrap().freeze(),12,8,||false).unwrap().unwrap();
        e.preview=Some((e.version,p.clone()));
        let mut images=Assets::<Image>::default();
        let fallback=Handle::<Image>::default();
        images.insert(fallback.id(),Image::default()).unwrap();
        let original=images.get(&fallback).unwrap().data.clone();
        let mut art=EditorArt::default();
        update_image(&e,&mut art,Some(&mut images));
        let land=art.land.as_ref().unwrap().clone();
        let ice=art.ice.as_ref().unwrap().clone();
        assert_ne!(land.id(),ice.id());
        assert_ne!(land.id(),fallback.id());assert_ne!(ice.id(),fallback.id());
        assert_eq!(images.get(&fallback).unwrap().data,original);
        assert_eq!(images.get(&land).unwrap().data.as_deref(),Some(p.land.as_slice()));
        assert_eq!(images.get(&ice).unwrap().data.as_deref(),Some(p.ice.as_slice()));
        e.invalidate();e.preview=Some((e.version,p));
        update_image(&e,&mut art,Some(&mut images));
        assert_eq!(art.land.as_ref().unwrap().id(),land.id());
        assert_eq!(art.ice.as_ref().unwrap().id(),ice.id());
        assert_eq!(images.get(&fallback).unwrap().data,original);
    }
    #[test]
    fn e237_rendered_atlas_gate_rejects_white_or_wrong_texture(){
        // Deterministic unit test of the screenshot pixel gate, NOT a GPU
        // witness: actual GPU proof is required by the E237 capture observer.
        let mut rgb=vec![255u8;128*64*3];
        let samples=(4u32..60).step_by(4).flat_map(|y|
            (4u32..124).step_by(8).map(move|x|([x,y],if (x+y)%8==0{[86,139,92]}else{[154,149,162]}))
        ).collect::<Vec<_>>();
        let proof=AtlasProof{entity:Entity::PLACEHOLDER,marker:EditorAtlas{version:Version(1),layer:MapLayer::Land},samples};
        assert!(!proof.matches_pixels(128,64,&rgb));
        for &([x,y],c) in &proof.samples{let i=(y as usize*128+x as usize)*3;rgb[i..i+3].copy_from_slice(&c);}
        assert!(proof.matches_pixels(128,64,&rgb));
    }
    #[test]
    fn e158_real_preview_matches_created_world_landmarks_and_samples() {
        let d = small();
        let frozen = d.freeze();
        let p = generate_preview(&frozen, 12, 8, || false).unwrap().unwrap();
        let b = frozen.balancing();
        let g = PlanetGrid::new(b.welt.radius_m as f64, b.welt.hex_ziel_m2);
        let home = HomeBase::preview(&g, &b.homebase);
        let live = VolumeRound::new(frozen.volume().clone(), &g, &home).unwrap();
        assert_eq!(p.field_count, g.len());
        assert_eq!(p.station, landmark(&live, &g, home.anchor).unwrap());
        for v in p.samples {
            assert_eq!(landmark(&live, &g, v.direction).unwrap(), v)
        }
        assert_eq!(p.land.len(), 12 * 8 * 4);
        assert_eq!(p.ice.len(), 12 * 8 * 4);
        assert_ne!(p.land, p.ice);
    }
    #[test]
    fn e158_stale_generation_cancels_and_cannot_create_unseen_draft() {
        let d = small();
        let frozen = d.freeze();
        let calls = std::cell::Cell::new(0);
        let result = generate_preview(&frozen, 12, 8, || {
            calls.set(calls.get() + 1);
            calls.get() > 4
        })
        .unwrap();
        assert!(result.is_none());
        let mut e = FreeplayEditor::default();
        e.begin(d, EditorIntent::SoloFreeplay, false);
        let old = e.version;
        let p = generate_preview(&frozen, 6, 4, || false).unwrap().unwrap();
        e.preview = Some((old, p.clone()));
        assert!(e.current_preview().is_some());
        e.stage("seed", ParameterValue::Seed(42)).unwrap();
        assert!(e.commit().is_err());
        e.apply().unwrap();
        e.preview = Some((old, p));
        assert!(e.current_preview().is_none());
        assert!(e.commit().is_err());
    }
    #[test]
    fn e158_exact_local_input_search_and_readonly_boundary() {
        let d = small();
        let c = d.catalog();
        let p = &c["welt.radius_m"];
        let seed = &c["seed"];
        assert_eq!(
            parse_exact(p, "123,456").unwrap(),
            ParameterValue::Number(123.456)
        );
        assert_eq!(
            parse_exact(p, "123.456").unwrap(),
            ParameterValue::Number(123.456)
        );
        assert!(parse_exact(p, "NaN").is_err());
        assert!(parse_exact(p, "1,234.56").is_err());
        assert_eq!(
            parse_exact(seed, "18446744073709551615").unwrap(),
            ParameterValue::Seed(u64::MAX)
        );
        assert!(parse_exact(seed, "18446744073709551616").is_err());
        assert!(matches_search(
            &c["eisschichten.relief.kueste_hoehe_m"],
            "sea level",
            LocalLanguage::En
        ));
        assert!(matches_search(
            &c["bewegung.schwerkraft_m_pro_s2"],
            "schwerkraft",
            LocalLanguage::En
        ));
        assert_eq!(from_fraction(p, 0.).unwrap(), ParameterValue::Number(50.));
        let frozen = d.freeze();
        let mut e = FreeplayEditor::default();
        e.open_frozen(&frozen, EditorIntent::SoloFreeplay).unwrap();
        assert!(e.stage("seed", ParameterValue::Seed(5)).is_err());
        assert!(e.reset(Reset::All).is_err());
        assert!(e.commit().is_err());
        e.cancel();
        assert!(matches!(e.take_outcome(), Some(EditorOutcome::Cancelled)));
    }
    #[test]
    fn e158_published_candidate_is_typed_atomic_and_does_not_mutate_source() {
        let d = small();
        let frozen = d.freeze();
        let mut e = FreeplayEditor::default();
        e.begin(d, EditorIntent::HostFreeplay, false);
        let old = e.draft.as_ref().unwrap().revision();
        e.stage("welt.radius_m", ParameterValue::Number(0.))
            .unwrap();
        assert!(e.apply().is_err());
        assert_eq!(e.draft.as_ref().unwrap().revision(), old);
        e.staged.clear();
        e.stage("seed", ParameterValue::Seed(42)).unwrap();
        e.apply().unwrap();
        let next = e.draft.as_ref().unwrap().freeze();
        assert_ne!(next.seed(), frozen.seed());
        e.preview = Some((
            e.version,
            generate_preview(&next, 6, 4, || false).unwrap().unwrap(),
        ));
        e.commit().unwrap();
        match e.take_outcome().unwrap() {
            EditorOutcome::Create {
                intent: EditorIntent::HostFreeplay,
                profile,
            } => assert_eq!(profile.seed(), WorldSeed(42)),
            o => panic!("{o:?}"),
        }
        assert!(!e.is_open());
    }
    #[test]
    fn e158_native_widgets_accept_real_events_and_both_languages() {
        let mut app = App::new();
        app.init_resource::<FreeplayEditor>()
            .init_resource::<EditorArt>()
            .init_resource::<Preferences>()
            .init_resource::<InputFocus>()
            .init_resource::<UiSignals>()
            .add_observer(act)
            .add_observer(slider_change)
            .add_systems(Update, (render, restore).chain());
        let d = small();
        let f = d.freeze();
        let p = generate_preview(&f, 6, 4, || false).unwrap().unwrap();
        {
            let mut r = app.world_mut().resource_mut::<FreeplayEditor>();
            r.begin(d, EditorIntent::SoloFreeplay, false);
            r.preview = Some((r.version, p));
        }
        app.update();
        let entity = |app: &mut App, key: &str| {
            let world = app.world_mut();
            let mut q = world.query::<(Entity, &WidgetKey)>();
            q.iter(world)
                .find(|(_, k)| k.0 == key)
                .map(|(e, _)| e)
                .unwrap()
        };
        let exact = entity(&mut app, "freeplay:exact");
        let slider = entity(&mut app, "freeplay:slider");
        assert!(app.world().get::<TextInput>(exact).is_some());
        assert!(app.world().get::<Slider>(slider).is_some());
        // Real native ValueChange: the number field updates from the same headless
        // slider observer that handles mouse, keyboard or E121 gamepad event.
        app.world_mut().trigger(ValueChange::<f32> {
            source: slider,
            value: 0.1,
            is_final: true,
        });
        assert_ne!(
            app.world()
                .get::<EditableText>(exact)
                .unwrap()
                .value()
                .to_string(),
            "100"
        );
        app.world_mut()
            .entity_mut(exact)
            .insert(EditableText::new("120,5"));
        let stage = entity(&mut app, "freeplay:stage");
        assert!(app.world().get::<Button>(stage).is_some());
        app.world_mut().trigger(Activate { entity: stage });
        app.update();
        assert_eq!(
            app.world()
                .resource::<FreeplayEditor>()
                .staged
                .get("welt.radius_m"),
            Some(&ParameterValue::Number(120.5))
        );
        let apply = entity(&mut app, "freeplay:apply");
        app.world_mut().trigger(Activate { entity: apply });
        app.update();
        assert_eq!(
            app.world()
                .resource::<FreeplayEditor>()
                .draft
                .as_ref()
                .unwrap()
                .derived()
                .radius_m,
            120.5
        );
        let create = entity(&mut app, "freeplay:create");
        assert!(app.world().get::<InteractionDisabled>(create).is_some());
        app.world_mut().resource_mut::<Preferences>().language = LocalLanguage::En;
        app.update();
        let w = app.world_mut();
        let mut q = w.query::<&Text>();
        assert!(q.iter(w).any(|t| t.0 == "Your ice planet"));
        let search = entity(&mut app, "freeplay:search");
        app.world_mut()
            .entity_mut(search)
            .insert(EditableText::new("temperature"));
        let submit = entity(&mut app, "freeplay:search-submit");
        app.world_mut().trigger(Activate { entity: submit });
        app.update();
        assert_eq!(
            app.world().resource::<FreeplayEditor>().search,
            "temperature"
        );
        let cancel = entity(&mut app, "freeplay:cancel");
        app.world_mut().trigger(Activate { entity: cancel });
        app.update();
        assert!(!app.world().resource::<FreeplayEditor>().is_open());
    }
    #[test]
    fn e160_native_preset_accept_preserves_explicit_expedition_in_both_directions(){
        let mut editor=FreeplayEditor::default();
        editor.open(WorldSeed(42),EditorIntent::SoloFreeplay).unwrap();
        assert!(editor.draft.as_ref().unwrap().freeze().expedition().is_some());
        editor.choose_preset(PresetKind::TinyWorld).unwrap();
        assert!(editor.preset_preview.as_ref().unwrap().1.freeze().expedition().is_none());
        assert!(editor.draft.as_ref().unwrap().freeze().expedition().is_some());
        editor.accept_preset().unwrap();
        assert!(editor.draft.as_ref().unwrap().freeze().expedition().is_none());
        editor.choose_preset(PresetKind::CozyPlanet).unwrap();
        editor.accept_preset().unwrap();
        let f=editor.draft.as_ref().unwrap().freeze();
        assert!(f.expedition().is_some());
        assert!(f.expedition_preflight().is_ok());
        editor.open_frozen(&f,EditorIntent::SoloFreeplay).unwrap();
        assert!(editor.draft.as_ref().unwrap().freeze().expedition().is_some());
    }
    #[test]
    fn e160_native_preset_preview_and_accept_remain_detached_until_confirmation(){
        let mut app=App::new();
        app.init_resource::<FreeplayEditor>().init_resource::<EditorArt>().init_resource::<Preferences>()
            .init_resource::<InputFocus>().init_resource::<UiSignals>().add_observer(act).add_systems(Update,(render,restore).chain());
        let d=small();let seed=d.seed();
        app.world_mut().resource_mut::<FreeplayEditor>().begin(d,EditorIntent::SoloFreeplay,false);
        app.update();
        let fire=|app:&mut App,key:&str|{
            let world=app.world_mut();
            let id={let mut q=world.query::<(Entity,&WidgetKey)>();q.iter(world).find(|(_,k)|k.0==key).map(|(id,_)|id).unwrap()};
            world.trigger(Activate{entity:id});app.update();
        };
        fire(&mut app,"freeplay:page-presets");
        fire(&mut app,"freeplay:preset:millionaire");
        {
            let e=app.world().resource::<FreeplayEditor>();
            assert_eq!(e.draft.as_ref().unwrap().freeze().balancing().wirtschaft.startgeld,0.01);
            assert_eq!(e.preset_preview.as_ref().unwrap().1.freeze().balancing().wirtschaft.startgeld,1_000_000.);
            assert!(e.is_open()&&e.outcome.is_none());
        }
        fire(&mut app,"freeplay:accept-preset");
        let mut e=app.world_mut().resource_mut::<FreeplayEditor>();
        let frozen=e.draft.as_ref().unwrap().freeze();
        assert_eq!(frozen.seed(),seed);
        assert_eq!(frozen.balancing().wirtschaft.startgeld,1_000_000.);
        assert!(e.current_preview().is_none()&&e.commit().is_err());
        e.stage("wirtschaft.startgeld",ParameterValue::Number(12.)).unwrap();
        e.apply().unwrap();e.reset(Reset::All).unwrap();
        assert_eq!(e.draft.as_ref().unwrap().freeze().balancing().wirtschaft.startgeld,1_000_000.);
    }

}
