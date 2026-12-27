//! E134 cockpit comfort belongs to the existing native local Settings book.
//! These are data/labels/actions for its normal Lunex widgets and Apply/Back
//! transaction; no independent modal, custom renderer or input consumer.
use crate::{
    preferences::{LocalLanguage, Preferences},
    vehicles::{
        cockpit::{self, ALL_COCKPITS},
        fleet::VehicleKind,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Vehicle,
    SeatHeight,
    SeatForeAft,
    Pitch,
    FovOverride,
    Fov,
    LookGain,
    Reset,
}
fn vehicle_name(kind: VehicleKind, lang: LocalLanguage) -> &'static str {
    match kind {
        VehicleKind::GKlasse => lang.text("Geländewagen", "Off-roader"),
        VehicleKind::Cessna => lang.text("Buschflugzeug", "Bush plane"),
        VehicleKind::Unimog => "Unimog",
        VehicleKind::Hovercraft => "Hovercraft",
        VehicleKind::Raumschiff => lang.text("Raumschiff", "Spaceship"),
    }
}
/// Keep a reachable factory centre even when a real clearance cap lands on a
/// half step (e.g. 35mm). A change into either direction has the same 10mm
/// nominal spacing and never crosses the neutral setting without stopping.
fn step_through_default(value: f32, delta: f32, default: f32) -> f32 {
    let next = value + delta;
    if (value - default) * (next - default) < 0. || (next - default).abs() < 1e-6 {
        default
    } else {
        next
    }
}
fn signed(value: f32, unit: &str, digits: usize) -> String {
    // Avoid displaying negative zero or a fake centesimal precision.
    if value.abs() < 0.0001 {
        format!("{:.*} {unit}", digits, 0.)
    } else {
        format!("{:+.*} {unit}", digits, value)
    }
}
impl Control {
    pub const fn title(self, lang: LocalLanguage) -> &'static str {
        let (de, en) = match self {
            Self::Vehicle => ("Cockpit auswählen", "Choose cockpit"),
            Self::SeatHeight => ("Sitzhöhe (Augenpunkt)", "Seat height (eye position)"),
            Self::SeatForeAft => ("Sitz vor / zurück", "Seat forward / back"),
            Self::Pitch => ("Blickneigung", "Resting view tilt"),
            Self::FovOverride => ("Eigenes Cockpit-Sichtfeld", "Custom cockpit field of view"),
            Self::Fov => ("Cockpit-Sichtfeld", "Cockpit field of view"),
            Self::LookGain => ("Cockpit-Blicktempo", "Cockpit look speed"),
            Self::Reset => ("Cockpit-Standardwerte", "Factory cockpit settings"),
        };
        // LocalLanguage::text is not const; static translation still avoids
        // cloning labels and retains the same real settings widget hierarchy.
        match lang {
            LocalLanguage::De => de,
            LocalLanguage::En => en,
        }
    }
    pub fn enabled(self, p: &Preferences) -> Option<bool> {
        (self == Self::FovOverride)
            .then(|| p.cockpit.fov_override(p.cockpit_editor_vehicle).is_some())
    }
    pub fn value(self, p: &Preferences) -> String {
        let kind = p.cockpit_editor_vehicle;
        let c = &p.cockpit;
        match self {
            Self::Vehicle => vehicle_name(kind, p.language).into(),
            Self::SeatHeight => signed(c.trim(kind).y * 1000., "mm", 0),
            Self::SeatForeAft => signed(-c.trim(kind).z * 1000., "mm", 0),
            Self::Pitch => signed(c.pitch_trim_deg(kind), "°", 0),
            Self::FovOverride => p
                .language
                .text(
                    if c.fov_override(kind).is_some() {
                        "Ein"
                    } else {
                        "Aus"
                    },
                    if c.fov_override(kind).is_some() {
                        "On"
                    } else {
                        "Off"
                    },
                )
                .into(),
            Self::Fov => {
                let requested = c
                    .requested_fov_deg(kind, p.fov)
                    .clamp(50., cockpit::spec(kind).max_fov_deg);
                if c.fov_override(kind).is_none() {
                    format!("{} ({requested:.0}°)", p.language.text("Global", "Global"))
                } else {
                    format!("{requested:.0}°")
                }
            }
            Self::LookGain => format!("{:.2}×", c.look_gain(kind)),
            Self::Reset => p
                .language
                .text(
                    if c.is_default(kind) {
                        "Standard"
                    } else {
                        "Angepasst"
                    },
                    if c.is_default(kind) {
                        "Factory"
                    } else {
                        "Adjusted"
                    },
                )
                .into(),
        }
    }
    /// Real MenuAction::Change from the existing button, keyboard or pad path.
    /// Only the specified vehicle changes. No world/authority/network effect.
    pub fn adjust(self, p: &mut Preferences, direction: i8) {
        let d = direction.signum();
        if d == 0 {
            return;
        }
        let kind = p.cockpit_editor_vehicle;
        if self == Self::Vehicle {
            let current = ALL_COCKPITS
                .iter()
                .position(|k| *k == kind)
                .expect("known cockpit kind") as i8;
            let next = (current + d).rem_euclid(ALL_COCKPITS.len() as i8) as usize;
            p.cockpit_editor_vehicle = ALL_COCKPITS[next];
            return;
        }
        let c = &mut p.cockpit;
        let d = f32::from(d);
        match self {
            Self::Vehicle => unreachable!(),
            Self::SeatHeight => {
                let mut offset = c.trim(kind);
                offset.y = step_through_default(offset.y, d * 0.01, 0.);
                c.set_trim_m(kind, offset);
            }
            Self::SeatForeAft => {
                let mut offset = c.trim(kind);
                // Root -Z is forward on all five actual GLBs.
                offset.z = step_through_default(offset.z, -d * 0.01, 0.);
                c.set_trim_m(kind, offset);
            }
            Self::Pitch => {
                let pitch = step_through_default(c.pitch_trim_deg(kind), d * 3., 0.);
                c.set_pitch_trim_deg(kind, pitch);
            }
            Self::FovOverride => {
                let request = c.fov_override(kind).is_none().then_some(p.fov);
                c.set_fov_deg(kind, request);
            }
            Self::Fov => {
                let current = c
                    .requested_fov_deg(kind, p.fov)
                    .clamp(50., cockpit::spec(kind).max_fov_deg);
                c.set_fov_deg(kind, Some(current + d * 5.));
            }
            Self::LookGain => {
                let gain = step_through_default(c.look_gain(kind), d * 0.25, 1.);
                c.set_look_gain(kind, gain);
            }
            Self::Reset => c.reset(kind),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        menu::options::Setting,
        vehicles::cockpit::{CockpitSettings, spec},
    };
    use bevy::{ecs::system::RunSystemOnce, prelude::*};

    #[test]
    fn e134_cockpit_controls_use_actual_local_settings_transaction_and_restart() {
        let old: Preferences = toml::from_str("master=0.4\nfov=78.0\n").unwrap();
        assert_eq!(old.cockpit, CockpitSettings::default());
        assert_eq!(old.cockpit_editor_vehicle, VehicleKind::GKlasse);
        let mut draft = old.clone();
        let mut expected = CockpitSettings::default();
        for (i, kind) in ALL_COCKPITS.into_iter().enumerate() {
            assert_eq!(draft.cockpit_editor_vehicle, kind);
            for _ in 0..=i {
                Setting::Cockpit(Control::SeatHeight).adjust(&mut draft, 1);
                Setting::Cockpit(Control::SeatForeAft).adjust(&mut draft, -1);
                Setting::Cockpit(Control::Pitch).adjust(&mut draft, 1);
            }
            Setting::Cockpit(Control::FovOverride).adjust(&mut draft, 1);
            Setting::Cockpit(Control::Fov).adjust(&mut draft, 1);
            Setting::Cockpit(Control::LookGain).adjust(&mut draft, -1);
            let step = (i + 1) as f32;
            expected.set_trim_m(kind, Vec3::new(0., step * 0.01, step * 0.01));
            expected.set_pitch_trim_deg(kind, step * 3.);
            expected.set_look_gain(kind, 0.75);
            expected.set_fov_deg(kind, Some(83.));
            // Repeated UI increments use floating additions, so compare to the
            // same bounded physical values, not an arbitrary exact float sum.
            assert!(draft.cockpit.trim(kind).distance(expected.trim(kind)) < 1e-6);
            assert_eq!(
                draft.cockpit.pitch_trim_deg(kind),
                expected.pitch_trim_deg(kind)
            );
            assert_eq!(
                draft.cockpit.fov_override(kind),
                expected.fov_override(kind)
            );
            assert_eq!(draft.cockpit.look_gain(kind), expected.look_gain(kind));
            assert_eq!(draft.master, old.master);
            assert_eq!(draft.fov, old.fov);
            assert_eq!(draft.controller, old.controller);
            Setting::Cockpit(Control::Vehicle).adjust(&mut draft, 1);
        }
        assert_eq!(draft.cockpit_editor_vehicle, VehicleKind::GKlasse);
        // Same local atomic writer + loader already used by the real Settings
        // Apply action. The fixture never accesses a personal profile.
        assert_eq!(draft.isolated_roundtrip().unwrap(), draft);
        let mut app = App::new();
        app.insert_resource(old.clone())
            .insert_resource(CockpitSettings::default());
        app.world_mut()
            .run_system_once(crate::preferences::apply_cockpit_comfort)
            .unwrap();
        assert_eq!(app.world().resource::<CockpitSettings>(), &old.cockpit);
        app.world_mut().insert_resource(draft.clone());
        app.world_mut()
            .run_system_once(crate::preferences::apply_cockpit_comfort)
            .unwrap();
        assert_eq!(app.world().resource::<CockpitSettings>(), &draft.cockpit);
        app.world_mut().insert_resource(old.clone()); // same full snapshot Back restores
        app.world_mut()
            .run_system_once(crate::preferences::apply_cockpit_comfort)
            .unwrap();
        assert_eq!(app.world().resource::<CockpitSettings>(), &old.cockpit);
        Setting::Cockpit(Control::Reset).adjust(&mut draft, 1);
        assert!(draft.cockpit.is_default(VehicleKind::GKlasse));
        assert!(!draft.cockpit.is_default(VehicleKind::Cessna));
        // Bounded direction, exact model-specific caps, readily reachable zero.
        for _ in 0..100 {
            Setting::Cockpit(Control::SeatForeAft).adjust(&mut draft, 1);
        }
        assert_eq!(
            draft.cockpit.trim(VehicleKind::GKlasse).z,
            -spec(VehicleKind::GKlasse).trim_limit_m.z
        );
        for _ in 0..3 {
            Setting::Cockpit(Control::SeatForeAft).adjust(&mut draft, -1);
        }
        assert_eq!(draft.cockpit.trim(VehicleKind::GKlasse).z, 0.);
    }
}
