//! E265 starter walk-through: local presentation only. The existing native
//! menu, fleet, receipt and industry owners remain the sole authorities.
//! A visit is not a purchase, and the guide never creates an intent.
use super::*;
use control_settings::{BindingDevice, ControlAction as A, ControlSettings, KeyboardBinding};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Lesson {
    #[default]
    Heat,
    Tools,
    Garage,
    Build,
    Done,
}

#[derive(Default)]
struct Visits {
    first_area: Option<f64>,
    warmed: bool,
    tools: bool,
    garage: bool,
    industry: bool,
}
#[derive(Clone, Copy)]
struct Read {
    area: f64,
    tool_catalog_visible: bool,
    fleet_present: bool,
    garage_visible: bool,
    industry_present: bool,
    industry_visible: bool,
}
impl Visits {
    fn observe(&mut self, r: Read) -> Lesson {
        if r.area.is_finite() && r.area >= 0. {
            // The starter base may already be clear without paying anything.
            // Compare only the actual confirmed career area with its initial
            // read, not the visible snow or a held heat button.
            let initial = *self.first_area.get_or_insert(r.area);
            self.warmed |= r.area > initial;
        }
        self.tools |= r.tool_catalog_visible;
        self.garage |= r.fleet_present && r.garage_visible;
        self.industry |= r.industry_present && r.industry_visible;
        if !self.warmed && !self.tools {
            Lesson::Heat
        } else if !self.tools {
            Lesson::Tools
        } else if r.fleet_present && !self.garage {
            Lesson::Garage
        } else if r.industry_present && !self.industry {
            Lesson::Build
        } else {
            // Presence, not affordability, selects the available lessons.
            // Browsing a genuine disabled quote is enough to learn the route.
            Lesson::Done
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct StarterTutorial {
    enabled: bool,
    lesson: Lesson,
    age_s: f32,
    visits: Visits,
    has_fleet: bool,
    has_industry: bool,
    // A real terminal ShopOutcome is required before replacing the one known
    // old positive status after its display interval. Never clear status.
    confirmed_shop_at: Option<Instant>,
}
impl StarterTutorial {
    pub(super) fn begin(&mut self, fresh: bool) {
        *self = Self { enabled: fresh, ..default() };
    }
    fn observe(&mut self, r: Read, dt: f32) {
        self.has_fleet = r.fleet_present;
        self.has_industry = r.industry_present;
        if !self.enabled {
            return;
        }
        let next = self.visits.observe(r);
        if next != self.lesson {
            self.lesson = next;
            self.age_s = 0.;
        } else if dt.is_finite() && dt > 0. {
            // Bounded presentation timer; no catch-up on resume/focus.
            self.age_s = (self.age_s + dt.min(0.25)).min(600.);
        }
        if self.lesson == Lesson::Done && self.age_s >= 10. {
            self.enabled = false;
        }
    }
    pub(super) fn confirmed_shop(&mut self) {
        self.visits.tools = true;
        self.confirmed_shop_at = Some(Instant::now());
    }
    pub(crate) fn may_follow_positive_status(&self, status: &str) -> bool {
        self.enabled && status == "Werkzeug ausgerüstet" && self.confirmed_shop_at
            .is_some_and(|at| at.elapsed() >= Duration::from_secs(5))
    }
    fn toggle(&mut self) {
        if self.enabled && self.lesson != Lesson::Done {
            self.enabled = false;
        } else {
            // Reopen from the start; no round, input profile or save is reset.
            let confirmed_shop_at=self.confirmed_shop_at;
            self.begin(true);
            self.confirmed_shop_at=confirmed_shop_at;
        }
    }
    /// The approved notice artwork has a hard 31-character display limit.
    /// Fallback to the complete action words if a custom binding is longer;
    /// never show a clipped or invented key.
    pub(crate) fn notice(
        &self, lang: Language, controls: &ControlSettings, prefer_pad: bool,
    ) -> Option<cozy_hud::NoticeView> {
        if !self.enabled {
            return None;
        }
        let t = |de: &'static str, en: &'static str| lang.text(de, en);
        let action = |a| {
            let device = if prefer_pad && controls.allows_pad() || !controls.allows_keyboard() {
                BindingDevice::Gamepad
            } else {
                BindingDevice::KeyboardMouse
            };
            let bound = match device {
                BindingDevice::KeyboardMouse => !controls.keys(a).is_empty(),
                BindingDevice::Gamepad => controls.pad_button(a).is_some(),
            };
            if !bound {return None;}
            Some(if lang == Language::En { controls.label_en(a, device) }
                else { controls.label(a, device) })
        };
        let prompt = |base: &str, a: A, fallback: &str| {
            action(a).map(|key| format!("{base}: {key}"))
                .filter(|s| s.chars().count() <= 31)
                .unwrap_or_else(|| fallback.to_owned())
        };
        let mut lines = match self.lesson {
            Lesson::Heat => vec![
                prompt(t("1/4 · Atem", "1/4 · Breath"), A::Heat, t("1/4 · Schnee anvisieren","1/4 · Aim at snow")),
                t("Schnee tauen; Geld verdienen", "Thaw snow; earn money").into(),
                prompt(t("Werkbank","Workbench"), A::OpenShop, t("Werkbank öffnen","Open workbench")),
            ],
            Lesson::Tools => vec![
                prompt(t("2/4 · Werkbank","2/4 · Workbench"), A::OpenShop,t("2/4 · Werkbank öffnen","2/4 · Open workbench")),
                t("Werkzeug wählen, Kauf anfragen","Choose tool, request purchase").into(),
                t("Gekauftes Werkzeug ausrüsten","Equip a purchased tool").into(),
            ],
            Lesson::Garage => vec![
                prompt(t("3/4 · Basis: Garage","3/4 · Base: garage"),A::FleetGarage,t("3/4 · Garage an der Basis","3/4 · Garage at base")),
                t("Fahrzeug wählen und kaufen","Choose and buy vehicle").into(),
                t("Nächste Stufe in der Garage","Next tier in the garage").into(),
            ],
            Lesson::Build => vec![
                t("4/4 · Bauplatz nahe Basis","4/4 · Build site near base").into(),
                t("Freien, trockenen Boden zielen","Aim at clear, dry ground").into(),
                t("Pause > Feldnotizen","Pause > Field notes").into(),
                t("Versorgung & Forschung","Supply & research").into(),
                t("Angebot prüfen > Kauf","Review offer > confirm purchase").into(),
                t("Forschung: nächsten Rang","Research: next rank").into(),
            ],
            Lesson::Done => vec![
                if self.has_fleet && self.has_industry {
                    t("Alle Wege gezeigt. Viel Spaß!","Routes explored. Enjoy!").into()
                } else {
                    t("Nur verfügbare Bereiche gezeigt","Only available routes shown").into()
                },
                if !self.has_fleet && !self.has_industry {
                    t("Garage/Bau hier nicht aktiv","Garage/build not active here").into()
                } else if !self.has_fleet {
                    t("Garage hier nicht aktiv","Garage not active here").into()
                } else if !self.has_industry {
                    t("Bau hier nicht aktiv","Building not active here").into()
                } else {
                    t("In Ruhe weiter auftauen","Keep thawing at your own pace").into()
                },
            ],
        };
        if f1_unassigned(controls) {
            lines.push(t("F1 · Einführung aus/an","F1 · Guide off/on").into());
        }
        let index = (self.age_s as usize / 5) % lines.len();
        let text = std::mem::take(&mut lines[index]);
        debug_assert!(text.chars().count() <= 31);
        Some(cozy_hud::NoticeView {
            id: 0xe265_5100 + (self.lesson as u64) * 16 + index as u64,
            text,
        })
    }
}

/// F1 is a presentation-only optional shortcut, not a new game-control
/// binding. If it is assigned anywhere (including menu actions), never
/// intercept or advertise it. The gamepad guide advances on actual visits.
fn f1_unassigned(controls: &ControlSettings) -> bool {
    !A::ALL.into_iter().any(|a| controls.keys(a).contains(&KeyboardBinding::Key(KeyCode::F1)))
}

/// Read only actual admitted local session + real menu/catalogue/placement
/// readbacks. No guest or split-screen route ever suggests unsupported local
/// commerce. Failed quarantine/start/resume does not arm a new tutorial.
pub(super) fn sync(world: &mut World, owner: &NativeBookController) {
    if !world.contains_resource::<StarterTutorial>() || owner.local_split || owner.hd_sandbox || owner.waiting_guest
        || owner.station_wait.is_some() || owner.hd_wait.is_some() {
        return;
    }
    let Some(play) = world.get_resource::<NativeSessionPlay>().filter(|p|
        p.bridge.role()!=SessionRole::Guest && p.bridge.economy().is_some()
        && !p.bridge.hd_network_quarantined() && !p.bridge.station_solo_pending()
        && !p.fatal_visual && p.bridge.fault().is_none() && p.history_ready && p.snow_ready)
        else {return;};
    let Some(area)=play.controls.hud(&play.bridge).ok()
        .filter(|h|h.confirmed_local_pose.is_some()).and_then(|h|h.confirmed_area_m2)
        .filter(|a|a.is_finite()&&*a>=0.) else{return;};
    let state=world.resource::<FieldState>();
    let hidden=state.is_hidden();
    let page=state.page;
    let fleet=world.get_resource::<fleet::Fleet>();
    let fleet_present=world.get_resource::<native_fleet::NativeFleetFrame>()
        .is_some_and(|actual|actual.is_active(play)) && fleet.is_some();
    let garage_visible=hidden && fleet.is_some_and(|f| f.garage_open());
    let identity=play.bridge.extended_world_identity();
    let industry_present=owner.industry && world.get_resource::<global_extended_owner::ExtendedSessionOwner>()
        .is_some_and(|actual|Some(actual.world_identity())==identity&&actual.industry().is_some());
    let industry_visible=!hidden && page==Page::Industry && world.get_resource::<cozy_menu::ForestBookIndustry>()
        .is_some_and(|data|data.world==identity.map(|w|(w.epoch,w.profile))&&!data.options.is_empty());
    let tool_catalog_visible=!hidden&&page==Page::Shop&&workbench_available(play)
        && !world.resource::<BookData>().catalog.is_empty();
    let fleet_owns=fleet.is_some_and(|f|f.seated()||f.garage_open());
    let read=Read{area,tool_catalog_visible,fleet_present,garage_visible,industry_present,industry_visible};
    let fallback=ControlSettings::default();
    let controls=world.get_resource::<ControlSettings>().unwrap_or(&fallback);
    let toggle=hidden&&!fleet_owns&&!controls.blocked()&&f1_unassigned(controls)
        && !world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|map|map.blocks_input())
        && world.resource::<ButtonInput<KeyCode>>().just_pressed(KeyCode::F1);
    let focused=world.query_filtered::<&Window,With<PrimaryWindow>>().single(world)
        .is_ok_and(|window|window.focused);
    // Count only frames after the same actual HUD published a guide notice.
    // A weather/error overlay, menu, loading gate or unfocused window must
    // not use up a message a player did not see.
    let previously_shown=world.get_resource::<cozy_hud::HudSnapshot>().is_some_and(|h|h.active
        &&h.notice.as_ref().is_some_and(|n|(0xe265_5100..0xe265_5150).contains(&n.id)));
    let dt=if previously_shown&&hidden&&focused&&!fleet_owns{world.resource::<Time>().delta_secs()}else{0.};
    let mut tutorial=world.resource_mut::<StarterTutorial>();
    if toggle&&focused {tutorial.toggle();}
    tutorial.observe(read,dt);
}

/// Short, truthful contextual subtitle only where the actual action has not
/// already published a result/error. Never replace the price or availability
/// rows in the shop, and never touch save, host, pause or settings notices.
pub(super) fn book_hint(world: &mut World) {
    if !world.get_resource::<StarterTutorial>().is_some_and(|t|t.enabled) {return;}
    let lang=native_language::selected(world);
    let tutorial=world.resource::<StarterTutorial>();
    let state=world.resource::<FieldState>();
    if state.is_hidden()||!state.notice.is_empty(){return;}
    let hint=match state.page {
        Page::Journal if tutorial.has_industry => Some(lang.text(
            "Versorgung & Forschung öffnet den Aufbau.",
            "Supply & research opens construction.")),
        Page::Industry if tutorial.has_industry => Some(lang.text(
            "Freien Boden anvisieren, Angebot prüfen.",
            "Aim at clear ground; review offer.")),
        _ => None,
    };
    if let Some(hint)=hint {world.resource_mut::<FieldState>().notice=hint.into();}
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read(area:f64)->Read{Read{area,tool_catalog_visible:false,fleet_present:true,garage_visible:false,industry_present:true,industry_visible:false}}
    #[test]
    fn visits_follow_confirmation_without_forcing_a_purchase() {
        let mut v=Visits::default();
        assert_eq!(v.observe(read(500.)),Lesson::Heat);
        assert_eq!(v.observe(read(500.)),Lesson::Heat);
        assert_eq!(v.observe(read(501.)),Lesson::Tools);
        assert_eq!(v.observe(Read{tool_catalog_visible:true,..read(501.)}),Lesson::Garage);
        assert_eq!(v.observe(Read{garage_visible:true,..read(501.)}),Lesson::Build);
        assert_eq!(v.observe(Read{industry_visible:true,..read(501.)}),Lesson::Done);
    }
    #[test]
    fn unavailable_profiles_and_unconfirmed_data_never_require_a_fake_visit() {
        let mut v=Visits::default();
        assert_eq!(v.observe(Read{tool_catalog_visible:true,garage_visible:true,industry_visible:true,
            fleet_present:false,industry_present:false,..read(0.)}),Lesson::Done);
        assert!(!v.garage&&!v.industry);
        assert_eq!(v.observe(read(0.)),Lesson::Garage);
        assert_eq!(v.observe(Read{garage_visible:true,..read(0.)}),Lesson::Build);
    }
    #[test]
    fn skip_restart_and_every_localized_default_hint_fit_the_real_art() {
        let controls=ControlSettings::default();
        let mut guide=StarterTutorial::default();
        guide.begin(false);
        assert!(guide.notice(Language::De,&controls,false).is_none());
        guide.toggle();assert!(guide.enabled);
        for lesson in [Lesson::Heat,Lesson::Tools,Lesson::Garage,Lesson::Build,Lesson::Done] {
            guide.lesson=lesson;
            for step in 0..15 {
                guide.age_s=step as f32 * 5.;
                for lang in [Language::De,Language::En] {for pad in [false,true] {
                    let notice=guide.notice(lang,&controls,pad).unwrap();
                    assert!(notice.text.chars().count()<=31,"{}",notice.text);
                }}
            }
        }
        guide.lesson=Lesson::Tools;guide.toggle();assert!(!guide.enabled);
        guide.toggle();assert!(guide.enabled);assert_eq!(guide.lesson,Lesson::Heat);
        assert!(!guide.may_follow_positive_status("Werkzeug ausgerüstet"));
        guide.confirmed_shop_at=Some(Instant::now()-Duration::from_secs(6));
        assert!(guide.may_follow_positive_status("Werkzeug ausgerüstet"));
        assert!(!guide.may_follow_positive_status("Kauf fehlgeschlagen"));
    }
}
