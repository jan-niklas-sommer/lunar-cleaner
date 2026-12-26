//! E148: restrained, layout-independent movement for the station's real icons.
//! One state per logical WidgetKey survives a catalogue rebuild. Receipt cues
//! are visual only: the existing native input/audio pipeline remains authoritative.
use super::{illustration::IndustrialIcon, theme::StyledButton, widgets::WidgetKey};
use crate::{
    preferences::Preferences,
    session::{GameState, RoundSetup},
};
use bevy::{
    input_focus::InputFocus,
    picking::hover::Hovered,
    prelude::*,
    ui::{InteractionDisabled, UiSystems},
};
use std::collections::{BTreeMap, BTreeSet};

const LIFT_PX: f32 = 1.8;
const PURCHASE_S: f64 = 0.56;
const UNLOCK_S: f64 = 0.86;
const REJECT_S: f64 = 0.75;

/// Card art is a sibling of its controls; all action keys are valid anchors.
#[derive(Component)]
pub struct IconMotionAnchor(pub Vec<String>);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CueKind {
    Purchase,
    Unlock,
    Reject,
}

#[derive(Clone, Copy)]
struct Cue {
    kind: CueKind,
    at: f64,
}
impl Cue {
    fn duration(self) -> f64 {
        match self.kind {
            CueKind::Purchase => PURCHASE_S,
            CueKind::Unlock => UNLOCK_S,
            CueKind::Reject => REJECT_S,
        }
    }
}

#[derive(Resource, Default)]
pub struct IconMotionCues {
    cues: BTreeMap<String, Cue>,
    // Host action sequence is monotonic for the local player until RoundSetup.
    last_receipt: Option<u32>,
    lift: BTreeMap<String, f32>,
}
impl IconMotionCues {
    pub fn receipt(&mut self, key: String, seq: u32, kind: CueKind, at: f64) {
        if self.last_receipt.is_some_and(|last| seq <= last) {
            return;
        }
        self.last_receipt = Some(seq);
        self.cues.insert(key, Cue { kind, at });
    }
    /// A peer unlock or a local timeout has no local purchase sequence.
    pub fn transient(&mut self, key: String, kind: CueKind, at: f64) {
        self.cues.insert(key, Cue { kind, at });
    }
    fn prune(&mut self, now: f64) {
        self.cues.retain(|_, cue| now - cue.at < cue.duration());
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct MotionSample {
    scale: f32,
    lift: f32,
    outline: Color,
    glow: Color,
}

fn sample(lift: f32, cue: Option<Cue>, now: f64, reduced: bool) -> MotionSample {
    let mut result = MotionSample {
        scale: 1.,
        lift: if reduced { 0. } else { lift * LIFT_PX },
        outline: Color::NONE,
        glow: Color::NONE,
    };
    if let Some(cue) = cue {
        let t = (now - cue.at).max(0.);
        if t >= cue.duration() {
            return result;
        }
        let progress = (t / cue.duration()) as f32;
        let fade = if reduced {
            1.
        } else {
            1. - progress * progress
        };
        let (r, g, b) = match cue.kind {
            CueKind::Reject => (1., 0.58, 0.50),
            CueKind::Unlock => (1., 0.69, 0.34),
            CueKind::Purchase => (0.50, 0.86, 0.96),
        };
        result.outline = Color::srgba(r, g, b, 0.88 * fade);
        if cue.kind != CueKind::Reject {
            // Fast rise, a slight undershoot, then settle without affecting layout.
            if !reduced && t < 0.36 {
                let a = (t / 0.36) as f32;
                result.scale = 1. + 0.10 * (a * std::f32::consts::TAU).sin() * (1. - a);
            }
            result.glow = Color::srgba(r, g, b, if reduced { 0.10 } else { 0.26 * fade });
        }
    }
    result
}

/// Both mouse and keyboard feed ONE visual state. Never move native focus here.
fn is_active(hovered: bool, focused: bool, disabled: bool) -> bool {
    !disabled && (hovered || focused)
}

fn animate_icons(
    time: Res<Time<Real>>,
    prefs: Res<Preferences>,
    focus: Res<InputFocus>,
    mut motion: ResMut<IconMotionCues>,
    buttons: Query<(Entity, &WidgetKey, &Hovered, Has<InteractionDisabled>), With<StyledButton>>,
    ancestors: Query<&WidgetKey, With<StyledButton>>,
    parents: Query<&ChildOf>,
    mut icons: Query<
        (
            Entity,
            Option<&IconMotionAnchor>,
            &mut UiTransform,
            &mut Outline,
            &mut BackgroundColor,
        ),
        Or<(With<IndustrialIcon>, With<IconMotionAnchor>)>,
    >,
) {
    let now = time.elapsed_secs_f64();
    motion.prune(now);
    let mut present = BTreeSet::new();
    let dt = time.delta_secs().min(0.10);
    for (entity, key, hovered, disabled) in &buttons {
        present.insert(key.0.clone());
        let desired = if is_active(hovered.get(), focus.get() == Some(entity), disabled) {
            1.
        } else {
            0.
        };
        let current = motion.lift.entry(key.0.clone()).or_default();
        *current = if prefs.reduced_motion {
            0.
        } else {
            let next = *current + (desired - *current) * (1. - (-dt * 25.).exp());
            if (next - desired).abs() < 0.005 {
                desired
            } else {
                next
            }
        };
    }
    motion.lift.retain(|key, _| present.contains(key));
    for (entity, anchor, mut transform, mut outline, mut glow) in &mut icons {
        // Ambient HUD/map marks have no action/hover anchor and remain static.
        let mut ancestor_key = None;
        if anchor.is_none() {
            let mut cursor = entity;
            while let Ok(parent) = parents.get(cursor) {
                cursor = parent.parent();
                if let Ok(key) = ancestors.get(cursor) {
                    ancestor_key = Some(key);
                    break;
                }
            }
        }
        let mut lift: f32 = 0.;
        let mut cue: Option<Cue> = None;
        for key in anchor
            .into_iter()
            .flat_map(|a| a.0.iter())
            .chain(ancestor_key.into_iter().map(|k| &k.0))
        {
            lift = lift.max(motion.lift.get(key).copied().unwrap_or_default());
            if let Some(current) = motion.cues.get(key)
                && cue.is_none_or(|old| current.at >= old.at)
            {
                cue = Some(*current);
            }
        }
        let s = sample(lift, cue, now, prefs.reduced_motion);
        transform.set_if_neq(UiTransform {
            scale: Vec2::splat(s.scale),
            ..UiTransform::from_xy(px(0.), px(-s.lift))
        });
        outline.set_if_neq(Outline::new(px(1.5), px(2.), s.outline));
        glow.set_if_neq(BackgroundColor(s.glow));
    }
}

/// This visual channel intentionally never emits UiSignals or AudioRequests.
pub struct IconMotionPlugin;
impl Plugin for IconMotionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<IconMotionCues>()
            .add_systems(RoundSetup, reset)
            .add_systems(OnExit(GameState::Playing), reset)
            .add_systems(PostUpdate, animate_icons.before(UiSystems::Prepare));
    }
}
fn reset(mut motion: ResMut<IconMotionCues>) {
    *motion = IconMotionCues::default();
}

/// Fixed non-interactive backing components. They do not consume layout space.
pub fn backing() -> impl Bundle {
    (
        Outline::new(px(1.5), px(2.), Color::NONE),
        BackgroundColor(Color::NONE),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e148_one_mouse_or_keyboard_state_and_disabled_static() {
        assert!(is_active(true, false, false));
        assert!(is_active(false, true, false));
        assert!(is_active(true, true, false));
        assert!(!is_active(true, true, true));
    }
    #[test]
    fn e148_receipt_survives_rebuild_without_restarting() {
        let key = "shop:tool:feuerstock".to_owned();
        let mut cues = IconMotionCues::default();
        cues.receipt(key.clone(), 42, CueKind::Unlock, 1.);
        cues.receipt(key.clone(), 42, CueKind::Unlock, 1.2);
        assert_eq!(cues.cues[&key].at, 1.);
        let a = sample(1., Some(cues.cues[&key]), 1.06, false);
        assert!(a.scale > 1.04 && a.scale <= 1.08);
        assert!(a.lift > 0. && a.outline != Color::NONE);
        cues.prune(2.);
        assert!(cues.cues.is_empty());
        cues.receipt(key, 42, CueKind::Unlock, 3.);
        assert!(cues.cues.is_empty());
    }
    #[test]
    fn e148_reduced_motion_and_denial_have_no_overshoot() {
        let cue = Cue {
            kind: CueKind::Unlock,
            at: 1.,
        };
        for elapsed in [0.01, 0.12, 0.32, 0.6] {
            let s = sample(1., Some(cue), 1. + elapsed, true);
            assert_eq!(s.scale, 1.);
            assert_eq!(s.lift, 0.);
            assert_eq!(s.outline, Color::srgba(1., 0.69, 0.34, 0.88));
        }
        let rejection = sample(
            0.,
            Some(Cue {
                kind: CueKind::Reject,
                at: 1.,
            }),
            1.12,
            false,
        );
        assert_eq!(rejection.scale, 1.);
        assert_eq!(rejection.glow, Color::NONE);
        assert_ne!(rejection.outline, Color::NONE);
    }
}
