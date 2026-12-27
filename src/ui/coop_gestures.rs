//! E208 real local overlay and cooperative input producer. The existing
//! E57 producer remains the sole ping/action dispatcher; this owns only the
//! short/hold decision, contextual labels, and transient presentation phase.
use crate::{
    game::pings::visual_tick,
    input::{CameraMode, HudLines, InputMode, gamepad::ControllerFrame},
    planet::ice::IceWorld,
    player::{
        controller::ControllerSet,
        coop_gestures::{
            self as gestures, CoopSnapshot, GesturePose, GestureRenderGate, GestureWheel,
            RenderBody, ResultCode, TaskPhase, VerifiedHandRig, WheelChoice, WheelOutput,
        },
    },
    preferences::{LocalLanguage, Preferences},
    session::{
        GameState, LocalPlayer, PlayerState, Players, Role, RoundSetup, SnapshotEpoch, TICK_HZ,
        types::PlayerId,
    },
};
use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

pub struct CoopGestureUiPlugin;
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GestureInputSet;
/// Guard existing local camera/Walk and tool-aim producers during the actual
/// wheel. Releasing a choice suppresses aim for that frame; movement/jump
/// cancellation does not suppress the ordinary movement that cancelled it.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub struct GestureCapture(pub bool);
#[derive(Resource)]
pub struct LocalGestureInput {
    pub output: WheelOutput,
    wheel: GestureWheel,
}
impl Default for LocalGestureInput {
    fn default() -> Self {
        Self {
            output: WheelOutput::None,
            wheel: GestureWheel::default(),
        }
    }
}

/// Cosmetic host phase estimate only. A guest anchors to the last actual
/// accepted state publication and advances animation phase locally until its
/// finite end, never game state; a later confirmed volume tick can catch it
/// up. No gesture is replayed from a received baseline or stale epoch.
#[derive(Resource, Default)]
pub struct GesturePresentation {
    gate: GestureRenderGate,
    epoch: Option<u64>,
    revision: u64,
    observed_at_s: f64,
    observed_tick: u64,
    committed_tick: Option<u64>,
    committed_at_s: f64,
    visual: f64,
    active_identity: Option<(Option<(PlayerId, u32, u64)>, Vec<(PlayerId, u32, u64)>)>,
}
impl GesturePresentation {
    pub fn tick(&self) -> f64 {
        self.visual
    }
    pub fn pose(
        &self,
        epoch: u64,
        snapshot: &CoopSnapshot,
        p: &PlayerState,
        body: RenderBody,
        rig: VerifiedHandRig,
    ) -> Option<GesturePose> {
        self.gate.pose(epoch, snapshot, p, body, self.visual, rig)
    }
    fn update(
        &mut self,
        epoch: u64,
        s: &CoopSnapshot,
        role: Role,
        mode: InputMode,
        actual: Option<u64>,
        now: f64,
        overstep: f64,
    ) {
        let identity = if s.high_five.is_some() || !s.waves.is_empty() {
            Some((
                s.high_five.map(|h| (h.id.player, h.id.seq, h.start_tick)),
                s.waves
                    .values()
                    .map(|w| (w.id.player, w.id.seq, w.start_tick))
                    .collect(),
            ))
        } else {
            None
        };
        let new_animation = self.active_identity != identity;
        self.active_identity = identity;
        if self.epoch != Some(epoch) || mode == InputMode::Loading {
            self.gate.install(epoch, s);
            self.epoch = Some(epoch);
            self.revision = s.revision;
            self.observed_tick = s.sample_tick;
            self.observed_at_s = now;
            self.committed_tick = actual;
            self.committed_at_s = now;
            // Baseline can contain an in-flight offer; no old animated pose.
            self.visual = actual.unwrap_or(s.sample_tick) as f64;
            return;
        }
        if self.revision != s.revision {
            self.revision = s.revision;
            self.observed_tick = s.sample_tick;
            self.observed_at_s = now;
        }
        if self.committed_tick != actual {
            self.committed_tick = actual;
            self.committed_at_s = now;
        }
        self.visual = if role == Role::Guest {
            let publication =
                self.observed_tick as f64 + (now - self.observed_at_s).clamp(0., 2.) * TICK_HZ;
            let committed = if let Some(tick) = actual {
                tick as f64 + (now - self.committed_at_s).clamp(0., 2.) * TICK_HZ
            } else {
                0.
            };
            // Never rewind a pose after late packet arrival in this epoch.
            if new_animation {
                publication.max(actual.unwrap_or(0) as f64)
            } else {
                self.visual.max(publication.max(committed))
            }
        } else {
            actual.unwrap_or(s.sample_tick) as f64 + overstep.clamp(0., 1.)
        };
    }
}
impl Plugin for CoopGestureUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocalGestureInput>()
            .init_resource::<GestureCapture>()
            .init_resource::<GesturePresentation>()
            .add_systems(RoundSetup, reset)
            .add_systems(OnExit(GameState::Playing), reset)
            .configure_sets(Update, GestureInputSet.before(ControllerSet))
            .add_systems(
                Update,
                (
                    sample_input.in_set(GestureInputSet),
                    update_presentation,
                    draw_wheel.after(GestureInputSet),
                    team_hints.after(update_presentation),
                )
                    .run_if(in_state(GameState::Playing)),
            );
    }
}
fn reset(
    mut i: ResMut<LocalGestureInput>,
    mut c: ResMut<GestureCapture>,
    mut p: ResMut<GesturePresentation>,
    mut lines: ResMut<HudLines>,
) {
    *i = LocalGestureInput::default();
    *c = GestureCapture::default();
    *p = GesturePresentation::default();
    lines.clear("koop_gesture");
}
fn sample_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Option<Res<AccumulatedMouseMotion>>,
    pad: Option<Res<ControllerFrame>>,
    local: Res<LocalPlayer>,
    epoch: Res<SnapshotEpoch>,
    mode: Res<InputMode>,
    camera: Res<CameraMode>,
    players: Res<Players>,
    time: Res<Time<Real>>,
    mut input: ResMut<LocalGestureInput>,
    mut capture: ResMut<GestureCapture>,
    window: Query<(&Window, &CursorOptions), With<PrimaryWindow>>,
) {
    let connected = players
        .get(local.0)
        .is_some_and(|p| p.connected && p.vehicle.is_none());
    let focused = window
        .single()
        .is_ok_and(|(w, c)| w.focused && c.grab_mode != CursorGrabMode::None);
    let output = if connected && focused {
        input.wheel.update(
            &keys,
            pad.as_deref(),
            local.0,
            epoch.0,
            *mode,
            *camera,
            mouse.as_deref().map_or(Vec2::ZERO, |m| m.delta),
            time.delta_secs(),
        )
    } else {
        input.wheel.cancel()
    };
    let owns = input.wheel.captures_play_input() || matches!(output, WheelOutput::Commit(_));
    input.output = output;
    capture.set_if_neq(GestureCapture(owns));
}
fn update_presentation(
    role: Res<Role>,
    epoch: Res<SnapshotEpoch>,
    mode: Res<InputMode>,
    s: Res<CoopSnapshot>,
    ice: Option<Res<IceWorld>>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time<Real>>,
    mut p: ResMut<GesturePresentation>,
) {
    let actual = if *role == Role::Guest {
        ice.as_deref()
            .and_then(IceWorld::volume)
            .map(|v| v.simulation_tick)
    } else {
        Some(visual_tick(ice.as_deref(), &fixed))
    };
    p.update(
        epoch.0,
        &s,
        *role,
        *mode,
        actual,
        time.elapsed_secs_f64(),
        fixed.overstep_fraction() as f64,
    );
}
#[derive(Component)]
struct GesturePanel;
/// A temporary transparent overlay on the existing UI camera; no new camera,
/// modal, interaction/focus tree, or persistent copied Hud model.
fn draw_wheel(
    mut commands: Commands,
    input: Res<LocalGestureInput>,
    s: Res<CoopSnapshot>,
    local: Res<LocalPlayer>,
    prefs: Option<Res<Preferences>>,
    panels: Query<Entity, With<GesturePanel>>,
    mut last: Local<Option<(Option<WheelChoice>, u64, LocalLanguage, PlayerId)>>,
) {
    let l = prefs.as_deref().map_or(LocalLanguage::De, |p| p.language);
    let key = input
        .wheel
        .is_open()
        .then_some((input.wheel.selection(), s.revision, l, local.0));
    if *last == key && (key.is_none() || !panels.is_empty()) {
        return;
    }
    *last = key;
    for e in &panels {
        commands.entity(e).try_despawn();
    }
    if key.is_none() {
        return;
    }
    commands
        .spawn((
            GesturePanel,
            Node {
                position_type: PositionType::Absolute,
                left: px(0.),
                right: px(0.),
                top: px(0.),
                bottom: px(0.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(20),
            Pickable::IGNORE,
            DespawnOnExit(GameState::Playing),
        ))
        .with_children(|c| gestures::build_wheel(c, &input.wheel, l, local.0, &s));
}
fn detail(result: ResultCode, l: LocalLanguage) -> Option<&'static str> {
    Some(match result {
        ResultCode::Accepted | ResultCode::AlreadyApplied => return None,
        ResultCode::NotReachable => l.text(
            "Füreinander hinstellen, Werkzeug wegstecken und Abstand prüfen.",
            "Face each other, put away your tool, and check the distance.",
        ),
        ResultCode::InvalidContext => l.text(
            "Hier nicht möglich. Boden, freies Ziel und leere Hände prüfen.",
            "Not possible here. Check ground, target and empty hands.",
        ),
        ResultCode::Busy => l.text("Eine Geste läuft bereits.", "A gesture is already pending."),
        ResultCode::MissingPing | ResultCode::MissingTask | ResultCode::Stale => l.text(
            "Markierung ist nicht mehr aktuell.",
            "Marker is no longer current.",
        ),
        ResultCode::NotComplete => {
            l.text("Aufgabe noch nicht erledigt.", "Task not completed yet.")
        }
        ResultCode::NotPartner | ResultCode::NoOffer | ResultCode::Unauthorized => {
            l.text("Keine gültige Partneranfrage.", "No valid partner request.")
        }
    })
}
fn team_hints(
    s: Res<CoopSnapshot>,
    p: Res<GesturePresentation>,
    local: Res<LocalPlayer>,
    mode: Res<InputMode>,
    prefs: Option<Res<Preferences>>,
    mut lines: ResMut<HudLines>,
) {
    let l = prefs.as_deref().map_or(LocalLanguage::De, |p| p.language);
    if *mode != InputMode::Play {
        lines.clear("koop_gesture");
        return;
    }
    let tick = p.tick().max(0.) as u64;
    let mut hints = Vec::new();
    if s.offer
        .is_some_and(|o| o.to == local.0 && o.expires_tick > tick)
    {
        hints.push(l.text(
            "Partner bietet High Five an · P/Markieren halten → High Five",
            "High five offered · hold P/Ping → High five",
        ));
    }
    if s.tasks
        .values()
        .any(|m| m.id.player != local.0 && m.phase == TaskPhase::Offered && m.expires_tick > tick)
    {
        hints.push(l.text(
            "Partneraufgabe · P/Markieren halten → Bestätigen",
            "Partner task · hold P/Ping → Acknowledge",
        ));
    }
    if let Some(f) = s
        .feedback
        .get(&local.0)
        .filter(|f| tick.saturating_sub(f.tick) < 90)
        && let Some(message) = detail(f.receipt.result, l)
    {
        hints.push(message);
    }
    if hints.is_empty() {
        lines.clear("koop_gesture");
    } else {
        lines.set("koop_gesture", hints.join("\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e208_live_guest_phase_never_rewinds_or_plays_past_late_epoch() {
        let mut p = GesturePresentation::default();
        let mut s = CoopSnapshot::default();
        s.sample_tick = 100;
        s.revision = 1;
        p.update(7, &s, Role::Guest, InputMode::Loading, Some(100), 1., 0.);
        assert_eq!(p.tick(), 100.);
        p.update(7, &s, Role::Guest, InputMode::Play, Some(100), 1.2, 0.);
        assert!((p.tick() - 106.).abs() < 1e-8);
        s.sample_tick = 102;
        s.revision = 2;
        p.update(7, &s, Role::Guest, InputMode::Play, Some(102), 1.25, 0.);
        assert!(p.tick() >= 106.);
        p.update(7, &s, Role::Guest, InputMode::Play, Some(220), 1.3, 0.);
        assert!(p.tick() >= 220.);
        p.update(8, &s, Role::Guest, InputMode::Loading, Some(50), 4., 0.);
        assert_eq!(p.tick(), 50.);
    }
}
