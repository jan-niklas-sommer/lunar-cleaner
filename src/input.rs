//! Lokale Bedienung: wer bekommt gerade Maus und Tastatur, welche Kamera gilt.

use crate::session::types::VehicleId;
use bevy::prelude::*;
use std::collections::BTreeMap;

/// Vergibt Maus und Tastatur. Spielsteuerung nur bei `Play`.
/// Umschalten nur per Taste des jeweiligen Fensters; Escape f├╝hrt zu `Play`,
/// von dort ins Pausenmen├╝. Der Controller (E05) f├ñngt die Maus bei `Play` ein.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    #[default]
    Play,
    /// Pausen- und Verbindungsmen├╝ (Escape), E12
    Menu,
    /// Shop (B), E14
    Shop,
    /// Planetenkarte (M), E17
    Map,
    /// Kurze lokale Gast-Darstellung nach einem gepr├╝ften Snapshot. Kein
    /// neuer Netzwerkzustand; normale lokale Eingaben bleiben bis Play aus.
    Loading,
    /// Local photo camera: release mouse and suppress all gameplay intents.
    Photo,
}

/// Welche Steuerung die `MainCamera` f├╝hrt.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraMode {
    /// Bodenkamera, E05
    #[default]
    Walk,
    /// Verfolger-Kamera im eigenen Fahrzeug, E20
    Vehicle(VehicleId),
    /// Freiflug f├╝r die Entwicklung (F9)
    Fly,
}

/// Kurze lokale Meldungen. Jeder darf anh├ñngen, das HUD (E10) zeigt und leert sie.
#[derive(Resource, Default)]
pub struct Toasts(pub Vec<String>);

/// Dauerhafte Hinweiszeilen, etwa "E ┬À Einsteigen". Jedes Modul pflegt seinen
/// eigenen Schl├╝ssel, das HUD zeigt alle nichtleeren Zeilen nach Schl├╝ssel sortiert.
#[derive(Resource, Default)]
pub struct HudLines(pub BTreeMap<&'static str, String>);

impl HudLines {
    pub fn set(&mut self, key: &'static str, text: impl Into<String>) {
        self.0.insert(key, text.into());
    }
    pub fn clear(&mut self, key: &'static str) {
        self.0.remove(key);
    }
}

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InputMode>()
            .init_resource::<CameraMode>()
            .init_resource::<Toasts>()
            .init_resource::<HudLines>();
    }
}

/// The selected preset reaches the existing movement/drive intent rather than
/// injecting raw keyboard events (which could also buy items or operate menus).
pub fn movement_axes(keys: &ButtonInput<KeyCode>, layout: crate::preferences::WalkLayout) -> Vec2 {
    use crate::preferences::WalkLayout;
    let (forward, back, left, right) = match layout {
        WalkLayout::Wasd => (KeyCode::KeyW, KeyCode::KeyS, KeyCode::KeyA, KeyCode::KeyD),
        WalkLayout::Arrows => (
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
        ),
    };
    let axis = |plus, minus| keys.pressed(plus) as i8 as f32 - keys.pressed(minus) as i8 as f32;
    Vec2::new(axis(right, left), axis(forward, back))
}

/// One local pad, deterministic device selection, radial deadzone and finite
/// normalized axes. Do not mix multiple player's devices or accumulate drift.
pub fn primary_pad<'a>(
    pads: &'a Query<(Entity, &Gamepad)>,
    enabled: bool,
) -> Option<(Entity, &'a Gamepad)> {
    enabled
        .then(|| pads.iter().min_by_key(|(id, _)| id.to_bits()))
        .flatten()
}
pub fn pad_axes(raw: Vec2) -> Vec2 {
    if !raw.is_finite() {
        return Vec2::ZERO;
    }
    let len = raw.length();
    const DEADZONE: f32 = 0.18;
    if len <= DEADZONE {
        Vec2::ZERO
    } else {
        raw / len * ((len.min(1.) - DEADZONE) / (1. - DEADZONE))
    }
}
/// Keyboard takes precedence when pressed; analog never adds on top of it.
pub fn select_axes(keys: Vec2, pad: Vec2) -> Vec2 {
    if keys != Vec2::ZERO {
        keys
    } else {
        pad_axes(pad)
    }
}

#[cfg(test)]
mod test_local_controls {
    use super::*;
    use crate::preferences::WalkLayout;
    #[test]
    fn active_layout_and_controller_deadzone_are_independent() {
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::KeyW);
        assert_eq!(movement_axes(&keys, WalkLayout::Wasd), Vec2::Y);
        assert_eq!(movement_axes(&keys, WalkLayout::Arrows), Vec2::ZERO);
        keys.press(KeyCode::ArrowLeft);
        assert_eq!(movement_axes(&keys, WalkLayout::Arrows), Vec2::NEG_X);
        assert_eq!(pad_axes(Vec2::splat(0.1)), Vec2::ZERO);
        assert_eq!(pad_axes(Vec2::new(f32::NAN, 1.)), Vec2::ZERO);
        assert!((pad_axes(Vec2::splat(1.)).length() - 1.).abs() < 1e-6);
        assert_eq!(select_axes(Vec2::Y, Vec2::NEG_Y), Vec2::Y);
    }
}
