//! Local visual settings intent and transactional display preview (E182).
//! The production adapter owns persistence, renderer and current screen mode.
use serde::{Deserialize, Serialize};

pub const PREVIEW_SECONDS: f64 = 8.;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Level {
    Off,
    Low,
    High,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Profile {
    Performance,
    Balanced,
    Quality,
    Custom,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Vision {
    Standard,
    Deutan,
    Protan,
    Tritan,
    Monochrome,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Screen {
    Compact,
    Wide,
}
impl Screen {
    /// Reference local-window sizes in logical pixels; backend may decline a
    /// requested mode. The production adapter must report actual dimensions.
    pub fn logical(self) -> (u32, u32) {
        match self {
            Self::Compact => (853, 480),
            Self::Wide => (1680, 720),
        }
    }
    pub fn physical_target(self) -> (u32, u32) {
        match self {
            Self::Compact => (1280, 720),
            Self::Wide => (2520, 1080),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Graphics {
    pub profile: Profile,
    pub shadows: Level,
    pub fog: Level,
    pub particles: Level,
    pub sight_m: u16,
}
impl Graphics {
    pub fn profile(p: Profile) -> Option<Self> {
        Some(match p {
            Profile::Performance => Self {
                profile: p,
                shadows: Level::Off,
                fog: Level::Off,
                particles: Level::Low,
                sight_m: 35,
            },
            Profile::Balanced => Self {
                profile: p,
                shadows: Level::Low,
                fog: Level::Low,
                particles: Level::Low,
                sight_m: 70,
            },
            Profile::Quality => Self {
                profile: p,
                shadows: Level::High,
                fog: Level::High,
                particles: Level::High,
                sight_m: 120,
            },
            Profile::Custom => return None,
        })
    }
    pub fn particles_count(self) -> usize {
        match self.particles {
            Level::Off => 0,
            Level::Low => 32,
            Level::High => 96,
        }
    }
    pub fn shadows_enabled(self) -> bool {
        self.shadows != Level::Off
    }
    /// Preview mapping; the renderer adapts shadow resolution, not gameplay.
    pub fn shadow_map_px(self) -> u32 {
        match self.shadows {
            Level::Off => 512,
            Level::Low => 1024,
            Level::High => 2048,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    pub high_contrast: bool,
    pub vision: Vision,
    pub extra_symbols: bool,
    pub reduce_motion: bool,
    pub reduce_flash: bool,
}
impl Default for Access {
    fn default() -> Self {
        Self {
            high_contrast: false,
            vision: Vision::Standard,
            extra_symbols: false,
            reduce_motion: false,
            reduce_flash: false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub graphics: Graphics,
    pub access: Access,
    pub screen: Screen,
}
impl Settings {
    pub fn new(screen: Screen) -> Self {
        Self {
            graphics: Graphics::profile(Profile::Balanced).unwrap(),
            access: Access::default(),
            screen,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Profile,
    Shadows,
    Fog,
    Particles,
    Sight,
    Screen,
    Contrast,
    Vision,
    Symbols,
    Motion,
    Flash,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Clean,
    Draft,
    VisualPreview,
    RiskyPreview,
    Applied,
    Cancelled,
    TimedOut,
    BackendRejected,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trial {
    pub previous: Settings,
    pub candidate: Settings,
    pub deadline: f64,
}
#[derive(Clone, Debug)]
pub struct DisplayDraft {
    committed: Settings,
    pending: Settings,
    effective: Settings,
    trial: Option<Trial>,
    status: Status,
}
fn cycle<T: Copy + PartialEq>(values: &[T], now: T, step: i32) -> T {
    let i = values.iter().position(|&x| x == now).unwrap_or(0) as i32;
    values[(i + step.signum()).rem_euclid(values.len() as i32) as usize]
}
impl DisplayDraft {
    pub fn new(initial: Settings) -> Self {
        Self {
            committed: initial,
            pending: initial,
            effective: initial,
            trial: None,
            status: Status::Clean,
        }
    }
    pub fn committed(&self) -> Settings {
        self.committed
    }
    pub fn pending(&self) -> Settings {
        self.pending
    }
    pub fn effective(&self) -> Settings {
        self.effective
    }
    pub fn trial(&self) -> Option<Trial> {
        self.trial
    }
    pub fn status(&self) -> Status {
        self.status
    }
    pub fn dirty(&self) -> bool {
        self.pending != self.committed
    }
    pub fn change(&mut self, field: Field, step: i32) -> bool {
        if self.trial.is_some() || step == 0 {
            return false;
        }
        let p = &mut self.pending;
        match field {
            Field::Profile => {
                let profiles = [Profile::Performance, Profile::Balanced, Profile::Quality];
                let next = if p.graphics.profile == Profile::Custom {
                    if step > 0 {
                        Profile::Balanced
                    } else {
                        Profile::Quality
                    }
                } else {
                    cycle(&profiles, p.graphics.profile, step)
                };
                p.graphics = Graphics::profile(next).unwrap();
            }
            Field::Shadows => {
                p.graphics.shadows = cycle(
                    &[Level::Off, Level::Low, Level::High],
                    p.graphics.shadows,
                    step,
                );
                p.graphics.profile = Profile::Custom;
            }
            Field::Fog => {
                p.graphics.fog =
                    cycle(&[Level::Off, Level::Low, Level::High], p.graphics.fog, step);
                p.graphics.profile = Profile::Custom;
            }
            Field::Particles => {
                p.graphics.particles = cycle(
                    &[Level::Off, Level::Low, Level::High],
                    p.graphics.particles,
                    step,
                );
                p.graphics.profile = Profile::Custom;
            }
            Field::Sight => {
                p.graphics.sight_m = cycle(&[35, 70, 120], p.graphics.sight_m, step);
                p.graphics.profile = Profile::Custom;
            }
            Field::Screen => p.screen = cycle(&[Screen::Compact, Screen::Wide], p.screen, step),
            Field::Contrast => p.access.high_contrast = !p.access.high_contrast,
            Field::Vision => {
                p.access.vision = cycle(
                    &[
                        Vision::Standard,
                        Vision::Deutan,
                        Vision::Protan,
                        Vision::Tritan,
                        Vision::Monochrome,
                    ],
                    p.access.vision,
                    step,
                )
            }
            Field::Symbols => p.access.extra_symbols = !p.access.extra_symbols,
            Field::Motion => p.access.reduce_motion = !p.access.reduce_motion,
            Field::Flash => p.access.reduce_flash = !p.access.reduce_flash,
        }
        self.status = Status::Draft;
        true
    }
    /// Non-risky preview changes effective only. Display changes always require
    /// confirmation, with a fixed monotonic-clock deadline.
    pub fn preview(&mut self, now: f64) -> bool {
        if self.trial.is_some() || !now.is_finite() || now < 0. {
            return false;
        }
        self.effective = self.pending;
        if self.pending.screen != self.committed.screen {
            self.trial = Some(Trial {
                previous: self.committed,
                candidate: self.pending,
                deadline: now + PREVIEW_SECONDS,
            });
            self.status = Status::RiskyPreview;
        } else {
            self.status = Status::VisualPreview
        }
        true
    }
    pub fn apply(&mut self, now: f64) -> bool {
        if !now.is_finite() || now < 0. {
            return false;
        }
        if self.tick(now) {
            return false;
        }
        if self.trial.is_none() && self.pending.screen != self.committed.screen {
            return self.preview(now);
        }
        // A second Apply cannot bypass explicit verified confirmation.
        if self.trial.is_some() {
            return false;
        }
        self.committed = self.pending;
        self.effective = self.pending;
        self.trial = None;
        self.status = Status::Applied;
        true
    }
    /// Confirm only a risky candidate the backend has actually reported active.
    /// A mismatch restores the entire previously committed snapshot.
    pub fn confirm_preview(&mut self, now: f64, observed: Screen) -> bool {
        if !now.is_finite() || now < 0. || self.tick(now) {
            return false;
        }
        let Some(trial) = self.trial else {
            return false;
        };
        if observed != trial.candidate.screen {
            self.backend_rejected();
            return false;
        }
        self.committed = trial.candidate;
        self.effective = trial.candidate;
        self.pending = trial.candidate;
        self.trial = None;
        self.status = Status::Applied;
        true
    }
    pub fn cancel(&mut self) {
        self.restore(Status::Cancelled);
    }
    pub fn backend_rejected(&mut self) {
        self.restore(Status::BackendRejected);
    }
    fn restore(&mut self, status: Status) {
        self.pending = self.committed;
        self.effective = self.committed;
        self.trial = None;
        self.status = status;
    }
    pub fn remaining(&self, now: f64) -> Option<f64> {
        self.trial.map(|t| (t.deadline - now).max(0.))
    }
    pub fn tick(&mut self, now: f64) -> bool {
        if self
            .trial
            .is_some_and(|t| !now.is_finite() || now >= t.deadline)
        {
            self.restore(Status::TimedOut);
            true
        } else {
            false
        }
    }
}
/// High contrast palette intended for users with these color perception modes,
/// rather than claiming a medical simulation of an individual's vision.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub accent: [u8; 3],
    pub ice: [u8; 3],
    pub glacier: [u8; 3],
    pub black_ice: [u8; 3],
    pub warning: [u8; 3],
}
impl Palette {
    pub fn for_vision(v: Vision) -> Self {
        match v {
            Vision::Standard => Self {
                accent: [103, 219, 240],
                ice: [35, 105, 143],
                glacier: [34, 83, 166],
                black_ice: [42, 48, 69],
                warning: [172, 83, 24],
            },
            Vision::Deutan => Self {
                accent: [255, 216, 112],
                ice: [27, 94, 153],
                glacier: [93, 68, 140],
                black_ice: [46, 52, 66],
                warning: [149, 99, 15],
            },
            Vision::Protan => Self {
                accent: [138, 220, 246],
                ice: [31, 96, 134],
                glacier: [99, 61, 126],
                black_ice: [44, 51, 65],
                warning: [149, 101, 19],
            },
            Vision::Tritan => Self {
                accent: [255, 183, 181],
                ice: [25, 108, 92],
                glacier: [115, 62, 107],
                black_ice: [44, 52, 59],
                warning: [162, 73, 67],
            },
            Vision::Monochrome => Self {
                accent: [248, 248, 248],
                ice: [74, 74, 74],
                glacier: [53, 53, 53],
                black_ice: [36, 36, 36],
                warning: [86, 86, 86],
            },
        }
    }
}
pub fn warning_intensity(a: Access, t: f64) -> f32 {
    // At most a small, slow local indication; no full-screen flash.
    if a.reduce_flash || a.reduce_motion {
        1.
    } else {
        (0.91 + 0.07 * (t * std::f64::consts::TAU / 2.5).sin()) as f32
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draft_preview_apply_cancel() {
        let settings = Settings::new(Screen::Compact);
        let mut s = DisplayDraft::new(settings);
        s.change(Field::Profile, 1);
        assert_ne!(s.pending(), settings);
        assert_eq!(s.effective(), settings);
        s.preview(1.);
        assert_eq!(s.effective(), s.pending());
        assert_eq!(s.committed(), settings);
        s.cancel();
        assert_eq!(s.effective(), settings);
        assert_eq!(s.pending(), settings);
        s.change(Field::Contrast, 1);
        assert!(s.apply(2.));
        assert!(s.committed().access.high_contrast);
        assert!(!s.dirty());
    }
    #[test]
    fn custom_graphics_change_individual_fields() {
        let mut s = DisplayDraft::new(Settings::new(Screen::Compact));
        s.change(Field::Profile, 1);
        assert_eq!(
            s.pending().graphics,
            Graphics::profile(Profile::Quality).unwrap()
        );
        for f in [Field::Shadows, Field::Fog, Field::Particles, Field::Sight] {
            assert!(s.change(f, 1));
        }
        let g = s.pending().graphics;
        assert_eq!(g.profile, Profile::Custom);
        assert_eq!(g.shadows, Level::Off);
        assert_eq!(g.fog, Level::Off);
        assert_eq!(g.particles_count(), 0);
        assert_eq!(g.sight_m, 35);
        assert!(s.preview(1.));
        assert_eq!(s.effective().graphics, g);
        s.cancel();
        assert_eq!(
            s.effective().graphics,
            Graphics::profile(Profile::Balanced).unwrap()
        );
    }
    #[test]
    fn risk_has_one_deadline_and_timeout_restores_everything() {
        let initial = Settings::new(Screen::Compact);
        let mut s = DisplayDraft::new(initial);
        s.change(Field::Screen, 1);
        s.change(Field::Motion, 1);
        s.apply(2.);
        let t = s.trial().unwrap();
        assert_eq!(t.deadline, 2. + PREVIEW_SECONDS);
        assert_ne!(s.effective(), initial);
        assert!(!s.preview(4.));
        assert!(!s.change(Field::Screen, 1));
        assert!(!s.tick(t.deadline - 0.01));
        assert!(s.tick(t.deadline));
        assert_eq!(s.committed(), initial);
        assert_eq!(s.pending(), initial);
        assert_eq!(s.effective(), initial);
        assert_eq!(s.status(), Status::TimedOut);
    }
    #[test]
    fn risk_explicit_keep_cancel_reject_and_expired_confirm() {
        let mut s = DisplayDraft::new(Settings::new(Screen::Compact));
        s.change(Field::Screen, 1);
        s.preview(0.);
        s.cancel();
        assert_eq!(s.effective().screen, Screen::Compact);
        s.change(Field::Screen, 1);
        s.preview(1.);
        s.backend_rejected();
        assert_eq!(s.status(), Status::BackendRejected);
        s.change(Field::Screen, 1);
        s.preview(2.);
        assert!(!s.apply(3.));
        assert!(s.confirm_preview(3., Screen::Wide));
        assert_eq!(s.committed().screen, Screen::Wide);
        s.change(Field::Screen, 1);
        s.preview(10.);
        assert!(!s.confirm_preview(10. + PREVIEW_SECONDS, Screen::Compact));
        assert_eq!(s.committed().screen, Screen::Wide);
        s.change(Field::Screen, 1);
        s.preview(20.);
        assert!(!s.confirm_preview(21., Screen::Wide));
        assert_eq!(s.status(), Status::BackendRejected);
        assert_eq!(s.effective().screen, Screen::Wide);
    }
    #[test]
    fn reduced_effects_are_static() {
        let mut a = Access::default();
        assert_ne!(warning_intensity(a, 0.), warning_intensity(a, 0.5));
        a.reduce_flash = true;
        assert_eq!(warning_intensity(a, 0.), warning_intensity(a, 1.3));
        a.reduce_flash = false;
        a.reduce_motion = true;
        assert_eq!(warning_intensity(a, 0.), warning_intensity(a, 1.3));
        assert_eq!(
            Palette::for_vision(Vision::Monochrome).accent,
            [248, 248, 248]
        );
    }
}
