//! Lokale Einstellungen. Diese Werte verlassen den Rechner nicht.
use crate::studio::{
    display::{Graphics, Profile},
    locale::Language,
};
use crate::vehicles::{cockpit::CockpitSettings, fleet::VehicleKind};
use bevy::{prelude::*, ui::UiScale};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The core owns the active local language; Studio reads this single choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LocalLanguage {
    #[default]
    De,
    En,
}
impl LocalLanguage {
    pub const fn studio(self) -> Language {
        match self {
            Self::De => Language::De,
            Self::En => Language::En,
        }
    }
    pub fn text<'a>(self, de: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::De => de,
            Self::En => en,
        }
    }
}

/// A confirmed, persisted local input preset. The ordinary keyboard and
/// controller path in player::controller consumes it, never a second Outbox.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WalkLayout {
    #[default]
    Wasd,
    Arrows,
}

#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub master: f32,
    pub ui: f32,
    pub world: f32,
    pub tools: f32,
    pub machines: f32,
    pub ambience: f32,
    pub mouse_sensitivity: f32,
    pub fov: f32,
    pub ui_scale: f32,
    pub reduced_motion: bool,
    pub speed_effects: f32, // 0..1: local speed FOV and secondary motion FX
    pub hints: bool,
    pub heater_companion: bool,
    pub language: LocalLanguage,
    pub graphics: Graphics,
    pub reduce_flash: bool,
    pub visor_frost: bool,
    pub visor_residue: bool,
    pub visor_camera_reaction: bool,
    pub walk_layout: WalkLayout,
    pub gamepad: bool,
    /// Typed, local controller configuration. Existing gamepad=true/false remains compatible.
    pub controller: crate::input::gamepad::GamepadConfig,
    /// Private eye/lens adjustments keyed by the original five vehicle types.
    pub cockpit: CockpitSettings,
    /// Last vehicle selected on the local cockpit-comfort settings page.
    pub cockpit_editor_vehicle: VehicleKind,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            master: 0.8,
            ui: 0.8,
            world: 0.8,
            tools: 1.,
            machines: 1.,
            ambience: 1.,
            mouse_sensitivity: 1.,
            fov: 75.,
            ui_scale: 1.,
            reduced_motion: false,
            speed_effects: 1.,
            hints: true,
            heater_companion: true,
            language: LocalLanguage::De,
            graphics: Graphics::profile(Profile::Quality).unwrap(),
            reduce_flash: false,
            visor_frost: true,
            visor_residue: true,
            visor_camera_reaction: false,
            walk_layout: WalkLayout::Wasd,
            gamepad: true,
            controller: Default::default(),
            cockpit: CockpitSettings::default(),
            cockpit_editor_vehicle: VehicleKind::GKlasse,
        }
    }
}
impl Preferences {
    pub fn path() -> Result<PathBuf, String> {
        let path = crate::save::default_path()?
            .parent()
            .map(|p| p.join("einstellungen.toml"))
            .ok_or_else(|| "Kein Einstellungsverzeichnis.".to_string())?;
        crate::test_world::active().check_preferences_path(&path)?;
        Ok(path)
    }
    fn normalize(&mut self) {
        let d = Self::default();
        for (f, default) in [
            (&mut self.master, d.master),
            (&mut self.ui, d.ui),
            (&mut self.world, d.world),
            (&mut self.tools, d.tools),
            (&mut self.machines, d.machines),
            (&mut self.ambience, d.ambience),
            (&mut self.speed_effects, d.speed_effects),
        ] {
            *f = if f.is_finite() {
                f.clamp(0., 1.)
            } else {
                default
            };
        }
        let bounded =
            |v: f32, d: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.mouse_sensitivity = bounded(self.mouse_sensitivity, d.mouse_sensitivity, 0.2, 3.);
        self.fov = bounded(self.fov, d.fov, 50., 105.);
        self.ui_scale = bounded(self.ui_scale, d.ui_scale, 0.75, 1.3);
        self.cockpit.normalize();
        self.controller.add_developer_defaults();
        self.controller.deadzone =
            bounded(self.controller.deadzone, d.controller.deadzone, 0., 0.45);
        self.controller.look_sensitivity = bounded(
            self.controller.look_sensitivity,
            d.controller.look_sensitivity,
            0.2,
            3.,
        );
        if let Err(reason) = self.controller.validate() {
            warn!("Invalid saved controller bindings; restored defaults: {reason}");
            // Keep valid sensitivity preferences if an individual binding was invalid.
            let (deadzone, look) = (self.controller.deadzone, self.controller.look_sensitivity);
            self.controller = d.controller;
            self.controller.deadzone = deadzone;
            self.controller.look_sensitivity = look;
        }
        // Named profiles always refer to the accepted Studio definitions, not
        // arbitrary persisted combinations masquerading as a named profile.
        if let Some(graphics) = Graphics::profile(self.graphics.profile) {
            self.graphics = graphics;
        } else if ![35, 70, 120].contains(&self.graphics.sight_m) {
            self.graphics.sight_m = d.graphics.sight_m;
        }
    }
    pub fn load() -> Self {
        Self::path()
            .ok()
            .map_or_else(Self::default, |path| Self::load_profile(&path))
    }
    fn load_profile(path: &Path) -> Self {
        let mut p: Self = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default();
        p.normalize();
        p
    }
    pub fn save(&self) -> Result<(), String> {
        self.save_profile(&Self::path()?)
    }
    fn save_profile(&self, path: &Path) -> Result<(), String> {
        self.controller.validate()?;
        let mut normalized = self.clone();
        normalized.cockpit.normalize();
        let text = toml::to_string(&normalized).map_err(|e| e.to_string())?;
        let dir = path.parent().ok_or("Kein Einstellungsverzeichnis.")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let temp = dir.join(format!("einstellungen.{}.tmp", std::process::id()));
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        let result = f.write_all(text.as_bytes()).and_then(|_| f.sync_all());
        drop(f);
        let result = result.and_then(|_| std::fs::rename(&temp, path));
        if result.is_err() {
            let _ = std::fs::remove_file(temp);
        }
        result.map_err(|e| e.to_string())
    }
    /// The UI CPU fixture invokes the identical real atomic writer/loader in
    /// an independent disposable directory. Never touch the player's profile.
    #[cfg(test)]
    pub(crate) fn isolated_roundtrip(&self) -> Result<Self, String> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "eisplanet-controller-prefs-test-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("einstellungen.toml");
        let result = self.save_profile(&path).map(|_| Self::load_profile(&path));
        if path.is_file() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        std::fs::remove_dir(&dir).map_err(|e| e.to_string())?;
        result
    }
}
pub struct PreferencesPlugin;
impl Plugin for PreferencesPlugin {
    fn build(&self, app: &mut App) {
        let prefs = Preferences::load();
        let cockpit = prefs.cockpit.clone();
        app.insert_resource(prefs)
            .insert_resource(cockpit)
            .add_systems(Update, apply_scale)
            .add_systems(
                Update,
                apply_cockpit_comfort.before(crate::vehicles::drive::DriveCameraSet),
            );
    }
}
/// The Settings page writes the same local transaction as all other settings.
/// Copy only actual cockpit changes into the existing checked camera consumer;
/// not a second camera writer. Back rolls the preference back, and the next
/// frame uses that exact previous local setting even while still seated.
pub(crate) fn apply_cockpit_comfort(prefs: Res<Preferences>, mut applied: ResMut<CockpitSettings>) {
    if applied.as_ref() != &prefs.cockpit {
        let mut candidate = prefs.cockpit.clone();
        candidate.normalize();
        if applied.as_ref() != &candidate {
            *applied = candidate;
        }
    }
}
fn apply_scale(prefs: Res<Preferences>, scale: Option<ResMut<UiScale>>) {
    if prefs.is_changed()
        && let Some(mut scale) = scale
    {
        scale.0 = prefs.ui_scale;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_language_graphics_input_roundtrip_and_legacy_defaults() {
        use crate::studio::display::Level;
        let mut p: Preferences = toml::from_str("master=0.5\n").unwrap();
        assert_eq!(p.language, LocalLanguage::De);
        assert_eq!(p.graphics, Graphics::profile(Profile::Quality).unwrap());
        assert_eq!(p.walk_layout, WalkLayout::Wasd);
        p.language = LocalLanguage::En;
        p.graphics = Graphics::profile(Profile::Performance).unwrap();
        p.walk_layout = WalkLayout::Arrows;
        p.gamepad = false;
        p.reduce_flash = true;
        p.visor_frost = false;
        let mut restored: Preferences = toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
        restored.normalize();
        assert_eq!(p, restored);
        assert_eq!(restored.language.studio(), Language::En);
        assert_eq!(restored.graphics.shadows, Level::Off);
        restored.graphics.sight_m = 65535;
        restored.normalize();
        assert_eq!(restored.graphics.sight_m, 35);
    }
    #[test]
    fn e121_controller_prefs_legacy_default_draft_cancel_commit_and_restart_roundtrip() {
        use crate::input::gamepad::{ControlAction, PadControl};
        let active: Preferences = toml::from_str("gamepad=true\nmaster=0.6\n").unwrap();
        assert!(active.gamepad && active.controller.validate().is_ok());
        let mut draft = active.clone();
        let a = draft.controller.binding(ControlAction::UiPrevious);
        let b = draft.controller.binding(ControlAction::UiNext);
        draft
            .controller
            .rebind(
                draft.controller.revision,
                &[(ControlAction::UiPrevious, b), (ControlAction::UiNext, a)],
            )
            .unwrap();
        draft.controller.deadzone = 0.32;
        draft.controller.look_sensitivity = 1.8;
        assert_eq!(
            active.controller.binding(ControlAction::UiPrevious)[0],
            Some(PadControl::Up)
        );
        assert_eq!(active.controller.revision, 0); // draft/cancel cannot change active
        let serialized = toml::to_string(&draft).unwrap();
        let mut restart: Preferences = toml::from_str(&serialized).unwrap();
        restart.normalize();
        assert_eq!(restart, draft);
        assert_eq!(restart.controller.binding(ControlAction::UiPrevious), b);
        assert_eq!(restart.controller.revision, 1);
        let mut invalid = restart;
        invalid.controller.deadzone = f32::NAN;
        invalid.controller.look_sensitivity = 10.;
        assert!(invalid.controller.validate().is_err());
        invalid.normalize();
        assert!(invalid.controller.validate().is_ok());
        assert_eq!(invalid.controller.binding(ControlAction::UiPrevious), b);
    }
    #[test]
    fn e134_valid_partial_and_damaged_cockpit_scalars_recover_without_overwriting_other_prefs() {
        use crate::vehicles::cockpit::{PITCH_TRIM_LIMIT_DEG, spec};
        let mut p: Preferences = toml::from_str(
            r#"
master = 0.53
fov = 77.0
[cockpit.g_klasse]
offset_m = [nan, 9.0, -100.0]
fov_deg = nan
pitch_deg = inf
look_gain = -100.0
[cockpit.unimog]
fov_deg = 500.0
pitch_deg = -400.0
look_gain = 1.5
"#,
        )
        .unwrap();
        p.normalize();
        let g = VehicleKind::GKlasse;
        let u = VehicleKind::Unimog;
        assert_eq!(
            p.cockpit.trim(g),
            Vec3::new(0., spec(g).trim_limit_m.y, -spec(g).trim_limit_m.z)
        );
        assert_eq!(p.cockpit.fov_override(g), None);
        assert_eq!(p.cockpit.pitch_trim_deg(g), 0.);
        assert_eq!(p.cockpit.look_gain(g), 0.25);
        assert_eq!(p.cockpit.fov_override(u), Some(spec(u).max_fov_deg));
        assert_eq!(p.cockpit.pitch_trim_deg(u), -PITCH_TRIM_LIMIT_DEG);
        assert_eq!(p.cockpit.look_gain(u), 1.5);
        assert!(p.cockpit.is_default(VehicleKind::Cessna));
        assert_eq!((p.fov, p.master), (77., 0.53));
        assert_eq!(p.isolated_roundtrip().unwrap(), p);
    }
    #[test]
    fn alte_werte_und_neue_lautstaerken() {
        let mut p: Preferences = toml::from_str("master = 12.0\nreduced_motion = true\n").unwrap();
        p.normalize();
        assert_eq!(p.master, 1.);
        assert_eq!(p.tools, 1.);
        assert!(p.reduced_motion);
        assert!(p.heater_companion);
        let round: Preferences = toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(p, round);
    }
}
