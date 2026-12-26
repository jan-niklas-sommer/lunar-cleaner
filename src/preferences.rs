//! Lokale Einstellungen. Diese Werte verlassen den Rechner nicht.
use bevy::{prelude::*, ui::UiScale};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
        }
    }
}
impl Preferences {
    pub fn path() -> Result<PathBuf, String> {
        crate::save::default_path()?
            .parent()
            .map(|p| p.join("einstellungen.toml"))
            .ok_or("Kein Einstellungsverzeichnis.".into())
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
    }
    pub fn load() -> Self {
        let mut p: Self = Self::path()
            .ok()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default();
        p.normalize();
        p
    }
    pub fn save(&self) -> Result<(), String> {
        let path = Self::path()?;
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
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
        let result = result.and_then(|_| std::fs::rename(&temp, &path));
        if result.is_err() {
            let _ = std::fs::remove_file(temp);
        }
        result.map_err(|e| e.to_string())
    }
}
pub struct PreferencesPlugin;
impl Plugin for PreferencesPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Preferences::load())
            .add_systems(Update, apply_scale);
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
