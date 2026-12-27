//! Einheitliche lokale Einstellungsgruppen.
use crate::{
    preferences::{LocalLanguage, Preferences, WalkLayout},
    studio::display::{Graphics, Profile},
    ui::cockpit_settings::Control as CockpitControl,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Master,
    Ui,
    World,
    Tools,
    Machines,
    Ambience,
    Mouse,
    Fov,
    SpeedEffects,
    Scale,
    Motion,
    Hints,
    Heater,
    Language,
    Graphics,
    ReduceFlash,
    VisorFrost,
    VisorResidue,
    VisorReaction,
    WalkLayout,
    Gamepad,
    PadDeadzone,
    PadLook,
    Cockpit(CockpitControl),
}
pub const SETTINGS: [(Setting, &str); 31] = [
    (Setting::Master, "Master"),
    (Setting::Ui, "Menü"),
    (Setting::World, "Welt"),
    (Setting::Tools, "Werkzeuge"),
    (Setting::Machines, "Maschinen"),
    (Setting::Ambience, "Umgebung"),
    (Setting::Mouse, "Mausempfindlichkeit"),
    (Setting::Fov, "Sichtfeld"),
    (Setting::SpeedEffects, "Tempo-Effekte"),
    (Setting::Scale, "UI-Größe"),
    (Setting::Motion, "Reduzierte Bewegung"),
    (Setting::Hints, "Einstiegshinweise"),
    (Setting::Heater, "Heizroboter Glutchen"),
    (Setting::Language, "Sprache"),
    (Setting::Graphics, "Grafikprofil"),
    (Setting::ReduceFlash, "Lichtblitze reduzieren"),
    (Setting::VisorFrost, "Visierreif"),
    (Setting::VisorResidue, "Visierspuren"),
    (Setting::VisorReaction, "Visierbewegung"),
    (Setting::WalkLayout, "Tastaturpreset"),
    (Setting::Gamepad, "Controller"),
    (Setting::PadDeadzone, "Controller-Totzone"),
    (Setting::PadLook, "Controller-Blickempfindlichkeit"),
    (
        Setting::Cockpit(CockpitControl::Vehicle),
        "Cockpit auswählen",
    ),
    (
        Setting::Cockpit(CockpitControl::SeatHeight),
        "Sitzhöhe (Augenpunkt)",
    ),
    (
        Setting::Cockpit(CockpitControl::SeatForeAft),
        "Sitz vor / zurück",
    ),
    (Setting::Cockpit(CockpitControl::Pitch), "Blickneigung"),
    (
        Setting::Cockpit(CockpitControl::FovOverride),
        "Eigenes Cockpit-Sichtfeld",
    ),
    (Setting::Cockpit(CockpitControl::Fov), "Cockpit-Sichtfeld"),
    (
        Setting::Cockpit(CockpitControl::LookGain),
        "Cockpit-Blicktempo",
    ),
    (
        Setting::Cockpit(CockpitControl::Reset),
        "Cockpit-Standardwerte",
    ),
];
/// Every persisted option appears under exactly one familiar category.
/// This is only the presentation grouping, never a second settings model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    Graphics,
    Sound,
    Controls,
    Language,
    Comfort,
    Cockpit,
}
impl Category {
    pub const ALL: [Self; 6] = [
        Self::Graphics,
        Self::Sound,
        Self::Controls,
        Self::Language,
        Self::Comfort,
        Self::Cockpit,
    ];
    /// Short fixed navigation tabs; the section headings retain full names.
    pub fn tab(self,language:LocalLanguage)->&'static str{
        match self{
            Self::Comfort=>language.text("Komfort","Comfort"),
            Self::Cockpit=>"Cockpit",
            _=>self.title(language),
        }
    }
    pub fn title(self, language: LocalLanguage) -> &'static str {
        match self {
            Self::Graphics => language.text("Grafik", "Graphics"),
            Self::Sound => language.text("Sound", "Sound"),
            Self::Controls => language.text("Steuerung", "Controls"),
            Self::Language => language.text("Sprache", "Language"),
            Self::Comfort => language.text("Komfort & Barrierefreiheit", "Comfort & accessibility"),
            Self::Cockpit => language.text("Cockpit · je Fahrzeug", "Cockpit · per vehicle"),
        }
    }
}
impl Setting {
    pub fn category(self) -> Category {
        use Setting::*;
        match self {
            Master | Ui | World | Tools | Machines | Ambience => Category::Sound,
            Mouse | Fov | WalkLayout | Gamepad | PadDeadzone | PadLook => Category::Controls,
            Graphics | VisorFrost | VisorResidue => Category::Graphics,
            Language => Category::Language,
            Cockpit(_) => Category::Cockpit,
            SpeedEffects | Scale | Motion | Hints | Heater | ReduceFlash | VisorReaction => {
                Category::Comfort
            }
        }
    }
    pub fn title(self, p: &Preferences) -> &'static str {
        let (de, en) = match self {
            Self::Cockpit(control) => return control.title(p.language),
            Self::Master => ("Master", "Master"),
            Self::Ui => ("Menü", "Menu"),
            Self::World => ("Welt", "World"),
            Self::Tools => ("Werkzeuge", "Tools"),
            Self::Machines => ("Maschinen", "Machines"),
            Self::Ambience => ("Umgebung", "Ambience"),
            Self::Mouse => ("Mausempfindlichkeit", "Mouse sensitivity"),
            Self::Fov => ("Sichtfeld", "Field of view"),
            Self::SpeedEffects => ("Tempo-Effekte", "Speed effects"),
            Self::Scale => ("UI-Größe", "UI scale"),
            Self::Motion => ("Reduzierte Bewegung", "Reduced motion"),
            Self::Hints => ("Einstiegshinweise", "Getting-started hints"),
            Self::Heater => ("Heizroboter Glutchen", "Heater Glutchen"),
            Self::Language => ("Sprache", "Language"),
            Self::Graphics => ("Grafikprofil", "Graphics profile"),
            Self::ReduceFlash => ("Lichtblitze reduzieren", "Reduce flashes"),
            Self::VisorFrost => ("Visierreif", "Visor frost"),
            Self::VisorResidue => ("Visierspuren", "Visor residue"),
            Self::VisorReaction => ("Visierbewegung", "Visor camera motion"),
            Self::WalkLayout => ("Tastaturpreset", "Keyboard preset"),
            Self::Gamepad => ("Controller", "Controller"),
            Self::PadDeadzone => ("Controller-Totzone", "Controller deadzone"),
            Self::PadLook => (
                "Controller-Blickempfindlichkeit",
                "Controller look sensitivity",
            ),
        };
        p.language.text(de, en)
    }
    pub fn enabled(self, p: &Preferences) -> Option<bool> {
        Some(match self {
            Self::Cockpit(control) => return control.enabled(p),
            Self::Motion => p.reduced_motion,
            Self::Hints => p.hints,
            Self::Heater => p.heater_companion,
            Self::ReduceFlash => p.reduce_flash,
            Self::VisorFrost => p.visor_frost,
            Self::VisorResidue => p.visor_residue,
            Self::VisorReaction => p.visor_camera_reaction,
            Self::Gamepad => p.gamepad,
            _ => return None,
        })
    }
    pub fn value(self, p: &Preferences) -> String {
        if let Some(on) = self.enabled(p) {
            return if on {
                p.language.text("Ein", "On")
            } else {
                p.language.text("Aus", "Off")
            }
            .into();
        }
        match self {
            Self::Cockpit(control) => control.value(p),
            Self::Master => format!("{:.0} %", p.master * 100.),
            Self::Ui => format!("{:.0} %", p.ui * 100.),
            Self::World => format!("{:.0} %", p.world * 100.),
            Self::Tools => format!("{:.0} %", p.tools * 100.),
            Self::Machines => format!("{:.0} %", p.machines * 100.),
            Self::Ambience => format!("{:.0} %", p.ambience * 100.),
            Self::Mouse => format!("{:.2}×", p.mouse_sensitivity),
            Self::PadDeadzone => format!("{:.0} %", p.controller.deadzone * 100.),
            Self::PadLook => format!("{:.2}×", p.controller.look_sensitivity),
            Self::Fov => format!("{:.0}°", p.fov),
            Self::SpeedEffects => format!("{:.0} %", p.speed_effects * 100.),
            Self::Scale => format!("{:.0} %", p.ui_scale * 100.),
            Self::Language => match p.language {
                LocalLanguage::De => "Deutsch",
                LocalLanguage::En => "English",
            }
            .into(),
            Self::Graphics => match p.graphics.profile {
                Profile::Performance => p.language.text("Leistung", "Performance"),
                Profile::Balanced => p.language.text("Ausgewogen", "Balanced"),
                Profile::Quality => p.language.text("Qualität", "Quality"),
                Profile::Custom => p.language.text("Individuell", "Custom"),
            }
            .into(),
            Self::WalkLayout => match p.walk_layout {
                WalkLayout::Wasd => "WASD",
                WalkLayout::Arrows => p.language.text("Pfeiltasten", "Arrow keys"),
            }
            .into(),
            _ => unreachable!("toggle already returned above"),
        }
    }
    pub fn adjust(self, p: &mut Preferences, d: i8) {
        if let Self::Cockpit(control) = self {
            return control.adjust(p, d);
        }
        let d = d as f32;
        let level = |n: &mut f32| *n = (*n + d * 0.1).clamp(0., 1.);
        match self {
            Self::Cockpit(_) => unreachable!("handled above"),
            Self::Master => level(&mut p.master),
            Self::Ui => level(&mut p.ui),
            Self::World => level(&mut p.world),
            Self::Tools => level(&mut p.tools),
            Self::Machines => level(&mut p.machines),
            Self::Ambience => level(&mut p.ambience),
            Self::Mouse => p.mouse_sensitivity = (p.mouse_sensitivity + d * 0.1).clamp(0.2, 3.),
            Self::Fov => p.fov = (p.fov + d * 5.).clamp(50., 105.),
            Self::SpeedEffects => level(&mut p.speed_effects),
            Self::Scale => p.ui_scale = (p.ui_scale + d * 0.05).clamp(0.75, 1.3),
            Self::Motion => p.reduced_motion = !p.reduced_motion,
            Self::Hints => p.hints = !p.hints,
            Self::Heater => p.heater_companion = !p.heater_companion,
            Self::Language => {
                p.language = match p.language {
                    LocalLanguage::De => LocalLanguage::En,
                    LocalLanguage::En => LocalLanguage::De,
                }
            }
            Self::Graphics => {
                let prev = match p.graphics.profile {
                    Profile::Performance => 0i8,
                    Profile::Balanced => 1,
                    Profile::Quality | Profile::Custom => 2,
                };
                let profiles = [Profile::Performance, Profile::Balanced, Profile::Quality];
                p.graphics =
                    Graphics::profile(profiles[(prev + d.signum() as i8).clamp(0, 2) as usize])
                        .expect("defined graphics profile");
            }
            Self::ReduceFlash => p.reduce_flash = !p.reduce_flash,
            Self::VisorFrost => p.visor_frost = !p.visor_frost,
            Self::VisorResidue => p.visor_residue = !p.visor_residue,
            Self::VisorReaction => p.visor_camera_reaction = !p.visor_camera_reaction,
            Self::WalkLayout => {
                p.walk_layout = match p.walk_layout {
                    WalkLayout::Wasd => WalkLayout::Arrows,
                    WalkLayout::Arrows => WalkLayout::Wasd,
                }
            }
            Self::Gamepad => p.gamepad = !p.gamepad,
            Self::PadDeadzone => {
                p.controller.deadzone = (p.controller.deadzone + d * 0.03).clamp(0., 0.45)
            }
            Self::PadLook => {
                p.controller.look_sensitivity =
                    (p.controller.look_sensitivity + d * 0.1).clamp(0.2, 3.)
            }
        }
    }
    /// Reale vorhandene Samples durch den ganz normalen lokalen Audiobus.
    /// Kein alternativer Gainpfad: Master/World/Bus wirken auch hier.
    pub fn preview_target(self) -> Option<crate::audio::mixer::PreviewTarget> {
        use crate::audio::mixer::PreviewTarget;
        Some(match self {
            Self::Master => PreviewTarget::Master,
            Self::Ui => PreviewTarget::Ui,
            Self::World => PreviewTarget::World,
            Self::Tools => PreviewTarget::Tools,
            Self::Machines => PreviewTarget::Machines,
            Self::Ambience => PreviewTarget::Ambience,
            _ => return None,
        })
    }
    pub fn preview(self) -> Option<(&'static str, crate::audio::mixer::Bus)> {
        self.preview_target()
            .map(crate::audio::mixer::PreviewTarget::sample)
    }
    pub fn volume(self, p: &Preferences) -> Option<f32> {
        Some(match self {
            Self::Master => p.master,
            Self::Ui => p.ui,
            Self::World => p.world,
            Self::Tools => p.tools,
            Self::Machines => p.machines,
            Self::Ambience => p.ambience,
            _ => return None,
        })
    }
    /// One explicit action rather than a misleading pair of +/- controls.
    pub fn reset_action(self) -> bool {
        matches!(self, Self::Cockpit(CockpitControl::Reset))
    }
    pub fn toggle(self) -> bool {
        matches!(
            self,
            Self::Motion
                | Self::Cockpit(CockpitControl::FovOverride)
                | Self::Hints
                | Self::Heater
                | Self::ReduceFlash
                | Self::VisorFrost
                | Self::VisorResidue
                | Self::VisorReaction
                | Self::Gamepad
        )
    }
}

/// The native E181 editor uses the actual stable actions; labels are
/// presentation only and never identify an assignment.
pub fn controller_action_title(
    action: crate::input::gamepad::ControlAction,
    lang: LocalLanguage,
) -> &'static str {
    use crate::input::gamepad::ControlAction::*;
    let (de, en) = match action {
        JumpJetpack => ("Springen / Jetpack", "Jump / jetpack"),
        Sprint => ("Sprinten", "Sprint"),
        Tool => ("Auftauwerkzeug", "Heat tool"),
        Interact => (
            "Interaktion / Ein- und Aussteigen",
            "Interact / enter and exit",
        ),
        Workbench => ("Werkbank", "Workbench"),
        PreviousTool => ("Vorheriges Werkzeug", "Previous tool"),
        NextTool => ("Nächstes Werkzeug", "Next tool"),
        Pause => ("Pause", "Pause"),
        OpenMap => ("Karte öffnen", "Open map"),
        OpenShop => ("Shop öffnen", "Open shop"),
        Ping => ("Marker setzen", "Place ping"),
        AssignHelper => ("Helfer zuweisen", "Assign helper"),
        CameraCycle => ("Fahrzeugkamera", "Vehicle camera"),
        BuildConfirm => ("Bau bestätigen", "Confirm construction"),
        BuildCancel => ("Bau abbrechen", "Cancel construction"),
        VehicleWork => ("Fahrzeug-Auftaugerät", "Vehicle heat tool"),
        FlightToggle => ("Flug-/Schwebemodus", "Flight / hover mode"),
        ClimbUp => ("Steigen", "Ascend"),
        ClimbDown => ("Sinken", "Descend"),
        UiPrevious => ("Menü: vorherige Auswahl", "Menu: previous focus"),
        UiNext => ("Menü: nächste Auswahl", "Menu: next focus"),
        UiActivate => ("Menü: bestätigen", "Menu: activate"),
        Back => ("Zurück / Karte schließen", "Back / close map"),
        UiValueDown => (
            "Menü: Wert / Reiter zurück",
            "Menu: lower value / previous tab",
        ),
        UiValueUp => ("Menü: Wert / Reiter weiter", "Menu: raise value / next tab"),
        UiPaste => ("Einfügen", "Paste"),
        PageUp => ("Menü: Seite hoch", "Menu: page up"),
        PageDown => ("Menü: Seite runter", "Menu: page down"),
        MapSelect => ("Karte: Feld wählen", "Map: select field"),
        MapPing => ("Karte: Marker setzen", "Map: place ping"),
        MapMode => ("Karte: Modus wechseln", "Map: change mode"),
        MapHome => ("Karte: Homebase", "Map: home base"),
        MapPrevious => (
            "Karte: vorheriges Restfeld",
            "Map: previous remaining field",
        ),
        MapNext => ("Karte: nächstes Restfeld", "Map: next remaining field"),
        MapZoomIn => ("Karte: hineinzoomen", "Map: zoom in"),
        MapZoomOut => ("Karte: herauszoomen", "Map: zoom out"),
        FlyFaster => (
            "Entwicklungskamera: schneller",
            "Development camera: faster",
        ),
        FlySlower => (
            "Entwicklungskamera: langsamer",
            "Development camera: slower",
        ),
    };
    lang.text(de, en)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e191_language_graphics_and_input_use_one_serialized_preferences() {
        let mut p: Preferences = toml::from_str("master = 0.6").unwrap();
        let before = p.clone();
        assert_eq!(Setting::Graphics.value(&p), "Qualität");
        Setting::Language.adjust(&mut p, 1);
        assert_eq!(p.language, LocalLanguage::En);
        assert_eq!(Setting::Graphics.title(&p), "Graphics profile");
        Setting::Graphics.adjust(&mut p, -1);
        assert_eq!(p.graphics, Graphics::profile(Profile::Balanced).unwrap());
        Setting::WalkLayout.adjust(&mut p, 1);
        assert_eq!(p.walk_layout, WalkLayout::Arrows);
        Setting::ReduceFlash.adjust(&mut p, 1);
        Setting::Gamepad.adjust(&mut p, 1);
        assert_ne!(p.reduce_flash, before.reduce_flash);
        assert_ne!(p.gamepad, before.gamepad);
        let restored: Preferences = toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(p, restored);
    }
    #[test]
    fn e121_controller_settings_modify_only_the_draft_and_saturate_at_valid_limits() {
        let active = Preferences::default();
        let mut draft = active.clone();
        draft.language = LocalLanguage::En;
        for _ in 0..50 {
            Setting::PadDeadzone.adjust(&mut draft, 1);
            Setting::PadLook.adjust(&mut draft, -1);
        }
        assert_eq!(Setting::PadDeadzone.title(&draft), "Controller deadzone");
        assert_eq!(Setting::PadDeadzone.value(&draft), "45 %");
        assert_eq!(Setting::PadLook.value(&draft), "0.20×");
        assert_eq!(
            active.controller.deadzone,
            crate::input::gamepad::DEFAULT_DEADZONE
        );
        assert!(draft.controller.validate().is_ok());
        let serialized = toml::to_string(&draft).unwrap();
        assert_eq!(toml::from_str::<Preferences>(&serialized).unwrap(), draft);
    }
    #[test]
    fn vorschau_nimmt_den_tatsaechlichen_audiobus() {
        use crate::audio::mixer::Bus;
        use crate::audio::mixer::PreviewTarget;
        assert_eq!(
            SETTINGS
                .iter()
                .filter_map(|(s, _)| s.preview_target())
                .collect::<Vec<_>>(),
            PreviewTarget::ALL
        );
        assert_eq!(Setting::Tools.preview().unwrap().1, Bus::Tools);
        assert_eq!(Setting::Machines.preview().unwrap().1, Bus::Machines);
        assert_eq!(Setting::Ambience.preview().unwrap().1, Bus::Ambience);
        assert!(Setting::Fov.preview().is_none());
        for (setting, _) in SETTINGS {
            if let Some((path, _)) = setting.preview() {
                assert!(std::path::Path::new("assets").join(path).is_file());
            }
        }
    }
    #[test]
    fn e149_heizroboter_lokal_und_alte_datei_kompatibel() {
        let mut p: Preferences = toml::from_str("master = 0.6").unwrap();
        assert!(p.heater_companion);
        assert!(Setting::Heater.toggle());
        Setting::Heater.adjust(&mut p, 1);
        assert!(!p.heater_companion);
        assert!(p.hints);
        let loaded: Preferences = toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(p, loaded);
    }
    #[test]
    fn e87_tempo_effekte_lokal_einstellbar() {
        let mut p: Preferences = toml::from_str("master = 0.6").unwrap();
        assert_eq!(p.speed_effects, 1.);
        for _ in 0..12 {
            Setting::SpeedEffects.adjust(&mut p, -1);
        }
        assert_eq!(p.speed_effects, 0.);
        assert_eq!(Setting::SpeedEffects.value(&p), "0 %");
        let p2: Preferences = toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(p, p2);
        assert!(Setting::SpeedEffects.preview().is_none());
    }
}
