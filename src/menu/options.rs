//! Einheitliche lokale Einstellungsgruppen.
use crate::preferences::Preferences;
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
    Scale,
    Motion,
    Hints,
}
pub const SETTINGS: [(Setting, &str); 11] = [
    (Setting::Master, "Master"),
    (Setting::Ui, "Menü"),
    (Setting::World, "Welt"),
    (Setting::Tools, "Werkzeuge"),
    (Setting::Machines, "Maschinen"),
    (Setting::Ambience, "Umgebung"),
    (Setting::Mouse, "Mausempfindlichkeit"),
    (Setting::Fov, "Sichtfeld"),
    (Setting::Scale, "UI-Größe"),
    (Setting::Motion, "Reduzierte Bewegung"),
    (Setting::Hints, "Einstiegshinweise"),
];
impl Setting {
    pub fn value(self, p: &Preferences) -> String {
        match self {
            Self::Master => format!("{:.0} %", p.master * 100.),
            Self::Ui => format!("{:.0} %", p.ui * 100.),
            Self::World => format!("{:.0} %", p.world * 100.),
            Self::Tools => format!("{:.0} %", p.tools * 100.),
            Self::Machines => format!("{:.0} %", p.machines * 100.),
            Self::Ambience => format!("{:.0} %", p.ambience * 100.),
            Self::Mouse => format!("{:.2}×", p.mouse_sensitivity),
            Self::Fov => format!("{:.0}°", p.fov),
            Self::Scale => format!("{:.0} %", p.ui_scale * 100.),
            Self::Motion => if p.reduced_motion { "Ein" } else { "Aus" }.into(),
            Self::Hints => if p.hints { "Ein" } else { "Aus" }.into(),
        }
    }
    pub fn adjust(self, p: &mut Preferences, d: i8) {
        let d = d as f32;
        let level = |n: &mut f32| *n = (*n + d * 0.1).clamp(0., 1.);
        match self {
            Self::Master => level(&mut p.master),
            Self::Ui => level(&mut p.ui),
            Self::World => level(&mut p.world),
            Self::Tools => level(&mut p.tools),
            Self::Machines => level(&mut p.machines),
            Self::Ambience => level(&mut p.ambience),
            Self::Mouse => p.mouse_sensitivity = (p.mouse_sensitivity + d * 0.1).clamp(0.2, 3.),
            Self::Fov => p.fov = (p.fov + d * 5.).clamp(50., 105.),
            Self::Scale => p.ui_scale = (p.ui_scale + d * 0.05).clamp(0.75, 1.3),
            Self::Motion => p.reduced_motion = !p.reduced_motion,
            Self::Hints => p.hints = !p.hints,
        }
    }
    pub fn toggle(self) -> bool {
        matches!(self, Self::Motion | Self::Hints)
    }
}
