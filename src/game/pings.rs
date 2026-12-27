//! Kurzlebige gemeinsame Markierungen. Ausschließlich der Host nimmt Wünsche an.
use crate::{
    balancing::Balancing,
    game::home_base::HomeBase,
    input::{
        CameraMode, HudLines, InputMode,
        gamepad::{ControlAction, ControllerContext, ControllerFrame},
    },
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        surface_query::{DepthSurface, raycast},
    },
    planet_map::{MapSteerSet, PlanetMap},
    player::coop_gestures::{
        CoopAuthority, CoopCommand, CoopContext, CoopRequest, CoopSnapshot, WheelChoice,
        WheelOutput,
    },
    preferences::{LocalLanguage, Preferences},
    session::{
        GameState, LocalPlayer, Outbox, Players, ReplicateAppExt, Role, RoundSetup, SimSet,
        SnapshotEpoch, TICK_HZ, TickActions, types::*,
    },
    supply::gas::GasNetwork,
    ui::coop_gestures::{self as gesture_ui, GestureInputSet, LocalGestureInput},
    vehicles::fleet::Fleet,
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const LIFETIME_S: u8 = 20;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ping {
    pub direction: DVec3,
    pub seconds: u8,
}
#[derive(Resource, Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pings(pub BTreeMap<PlayerId, Ping>);
pub struct PingPlugin;
impl Plugin for PingPlugin {
    fn build(&self, app: &mut App) {
        app.replicate_transient::<Pings>("pings")
            .replicate_transient::<CoopSnapshot>("coop_gestures")
            .init_resource::<CoopAuthority>()
            .add_plugins(gesture_ui::CoopGestureUiPlugin)
            .add_systems(RoundSetup, reset_authority)
            .add_systems(OnExit(GameState::Playing), reset_authority)
            .add_systems(RoundSetup, clear_hint)
            .add_systems(OnExit(GameState::Playing), clear_hint)
            .add_systems(FixedUpdate, accept.in_set(SimSet::Systems))
            .add_systems(
                Update,
                (
                    input
                        .after(MapSteerSet)
                        .after(GestureInputSet)
                        .after(crate::player::controller::ControllerSet),
                    show_hint,
                )
                    .run_if(in_state(GameState::Playing)),
            );
    }
}
fn reset_authority(mut authority: ResMut<CoopAuthority>) {
    authority.reset();
}
fn clear_hint(mut lines: ResMut<HudLines>) {
    lines.clear("koop_ping");
    lines.clear("koop_gesture");
}

/// Return actual accepted E57 replacement order IDs (even if direction did
/// not change), not raw claims. ContextPing is the same E57 action plus intent.
fn update_pings(
    pings: &mut Pings,
    players: &Players,
    actions: &[Action],
    second: bool,
) -> BTreeMap<PlayerId, OrderId> {
    pings.0.retain(|id, ping| {
        if second {
            ping.seconds = ping.seconds.saturating_sub(1);
        }
        ping.seconds > 0 && players.get(*id).is_some_and(|p| p.connected)
    });
    let mut accepted = BTreeMap::new();
    for action in actions {
        let direction = match action.kind {
            ActionKind::Ping { direction } | ActionKind::ContextPing { direction, .. } => direction,
            _ => continue,
        };
        if players.get(action.player).is_some_and(|p| p.connected)
            && direction.is_finite()
            && let Some(direction) = direction.try_normalize()
        {
            pings.0.insert(
                action.player,
                Ping {
                    direction,
                    seconds: LIFETIME_S,
                },
            );
            accepted.insert(action.player, action.order());
        }
    }
    accepted
}
/// Use the actual host volume tick. Historical worlds have no volume clock;
/// their accepted E57 actions are already on Time<Fixed> so use that existing
/// simulation schedule, never a new independent tick counter for gestures.
pub(crate) fn visual_tick(ice: Option<&IceWorld>, time: &Time<Fixed>) -> u64 {
    ice.and_then(IceWorld::volume).map_or_else(
        || (time.elapsed_secs_f64() * TICK_HZ).round().max(0.) as u64,
        |v| v.simulation_tick,
    )
}
fn apply_context_batch(
    next: &Pings,
    replaced: &BTreeMap<PlayerId, OrderId>,
    actions: &[Action],
    ctx: &CoopContext,
    role: Role,
    authority: &mut CoopAuthority,
) {
    debug_assert_eq!(next.0.len(), ctx.pings.0.len());
    let owners: Vec<_> = replaced.keys().copied().collect();
    authority.tick(ctx, role, &owners);
    // If a player issued several replacements in one fixed tick only the
    // final actually accepted E57 ping can receive metadata. A rejected
    // ContextPing can NEVER annotate an earlier marker as if accepted.
    for action in actions {
        let command = match action.kind {
            ActionKind::ContextPing { intent, .. }
                if replaced.get(&action.player) == Some(&action.order()) =>
            {
                CoopCommand::TaskFromPing(intent)
            }
            ActionKind::CoopGesture { command }
                if !matches!(command, CoopCommand::TaskFromPing(_)) =>
            {
                command
            }
            _ => continue,
        };
        authority.accept(
            ctx,
            role,
            CoopRequest {
                order: action.order(),
                command,
            },
        );
    }
}
fn accept(
    mut pings: ResMut<Pings>,
    players: Res<Players>,
    actions: Res<TickActions>,
    mut ticks: Local<u32>,
    role: Res<Role>,
    time: Res<Time<Fixed>>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    values: Res<Balancing>,
    home: Option<Res<HomeBase>>,
    gas: Res<GasNetwork>,
    fleet: Res<Fleet>,
    mut authority: ResMut<CoopAuthority>,
    mut snapshot: ResMut<CoopSnapshot>,
) {
    if *role == Role::Guest {
        return;
    }
    *ticks = (*ticks + 1) % 30;
    let mut next = pings.clone();
    let replaced = update_pings(&mut next, &players, &actions.0, *ticks == 0);
    let ctx = CoopContext {
        tick: visual_tick(Some(&ice), &time),
        grid: &grid,
        ice: &ice,
        home: home.as_deref(),
        values: &values,
        players: &players,
        pings: &next,
        gas: &gas,
        fleet: &fleet,
    };
    apply_context_batch(&next, &replaced, &actions.0, &ctx, *role, &mut authority);
    snapshot.set_if_neq(authority.snapshot().clone());
    pings.set_if_neq(next);
}
fn ray_target(eye: DVec3, direction: DVec3, radius: f64) -> Option<DVec3> {
    let direction = direction.try_normalize()?;
    let b = eye.dot(direction);
    let dis = b * b - (eye.length_squared() - radius * radius);
    if dis < 0. || !dis.is_finite() {
        return None;
    }
    let distance = -b - dis.sqrt();
    (distance >= 0.).then(|| (eye + direction * distance).normalize_or(DVec3::Y))
}
fn input(
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<InputMode>,
    map: Res<PlanetMap>,
    grid: Res<PlanetGrid>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, With<MainCamera>>,
    mut outbox: ResMut<Outbox>,
    frame: Option<Res<ControllerFrame>>,
    local: Option<Res<LocalPlayer>>,
    epoch: Option<Res<SnapshotEpoch>>,
    gesture: Option<Res<LocalGestureInput>>,
    camera_mode: Option<Res<CameraMode>>,
    snapshot: Option<Res<CoopSnapshot>>,
    ice: Option<Res<IceWorld>>,
) {
    let pad = frame.as_ref().is_some_and(|f| {
        local
            .as_ref()
            .zip(epoch.as_ref())
            .is_some_and(|(p, e)| f.current_for(p.0, e.0))
            && match *mode {
                InputMode::Map => {
                    f.context == ControllerContext::Map && f.pressed(ControlAction::MapPing)
                }
                InputMode::Play => f.play_context() && f.pressed(ControlAction::Ping),
                _ => false,
            }
    });
    let mut contextual = None;
    let walk = *mode == InputMode::Play && camera_mode.as_deref() == Some(&CameraMode::Walk);
    if walk && let Some(gesture) = gesture.as_deref() {
        let Some(actor) = local.as_deref().map(|p| p.0) else {
            return;
        };
        let Some(snapshot) = snapshot.as_deref() else {
            return;
        };
        match gesture.output {
            WheelOutput::TapPing => (),
            WheelOutput::Commit(choice) => {
                if let Some(command) = choice.gesture(actor, snapshot) {
                    outbox.push(ActionKind::CoopGesture { command });
                    return;
                }
                contextual = choice.task();
                if contextual.is_none() && choice != WheelChoice::Ping {
                    return;
                }
            }
            _ => return,
        }
    } else if !keys.just_pressed(KeyCode::KeyP) && !pad {
        return;
    }
    let direction = match *mode {
        InputMode::Map => map
            .selected
            .filter(|hex| (hex.0 as usize) < grid.len())
            .map(|hex| grid.center(hex)),
        InputMode::Play => camera.single().ok().and_then(|cam| {
            let eye = origin.absolute(cam.translation);
            let aim = cam.forward().as_dvec3();
            if let Some(volume) = ice.as_deref().and_then(IceWorld::volume) {
                raycast(
                    &DepthSurface::new(&grid, volume),
                    eye,
                    aim,
                    grid.radius() * 2.0,
                )
                .ok()
                .flatten()
                .map(|hit| hit.direction)
            } else {
                ray_target(eye, aim, grid.radius())
            }
        }),
        _ => None,
    };
    if let Some(direction) = direction {
        outbox.push(contextual.map_or(ActionKind::Ping { direction }, |intent| {
            ActionKind::ContextPing { direction, intent }
        }));
    }
}
fn show_hint(
    players: Res<Players>,
    local: Res<LocalPlayer>,
    pings: Res<Pings>,
    grid: Res<PlanetGrid>,
    mut lines: ResMut<HudLines>,
    snapshot: Option<Res<CoopSnapshot>>,
    prefs: Option<Res<Preferences>>,
) {
    let Some(me) = players.get(local.0) else {
        return;
    };
    let l = prefs.as_deref().map_or(LocalLanguage::De, |p| p.language);
    let text = pings
        .0
        .iter()
        .map(|(&id, ping)| {
            let line = crate::menu::markers::line(
                id,
                local.0,
                me.pose,
                ping.direction,
                grid.radius(),
                ping.seconds,
            );
            if let Some(task) = snapshot
                .as_deref()
                .and_then(|s| s.tasks.get(&id))
                .filter(|m| m.direction.distance(ping.direction) < 1e-7)
            {
                format!("{} · {} · {}", task.label(l), task.phase_label(l), line)
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    if text.is_empty() {
        lines.clear("koop_ping");
    } else {
        lines.set("koop_ping", text);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e121_map_ping_uses_the_existing_same_selected_field_producer_once() {
        use crate::input::gamepad::{PadControl, producer_fixture as f};
        let mut a = f::app(crate::session::Role::Guest);
        let grid = PlanetGrid::new(300., 2000.);
        let selected = grid.hex_at(DVec3::Z);
        let expected = grid.center(selected);
        a.insert_resource(grid).insert_resource(PlanetMap {
            selected: Some(selected),
            ..default()
        });
        a.insert_resource(InputMode::Map).add_systems(Update, input);
        let pad = f::connect(&mut a);
        f::button(&mut a, pad, PadControl::West, 1.);
        let actions = f::actions(&mut a);
        assert!(matches!(actions.as_slice(),[ActionKind::Ping{direction}] if *direction==expected));
        a.update();
        assert!(f::actions(&mut a).is_empty());
        f::button(&mut a, pad, PadControl::West, 0.);
        f::disconnect(&mut a, pad);
        assert!(f::actions(&mut a).is_empty());
    }
    #[test]
    fn e208_live_e57_context_batch_uses_only_last_accepted_marker() {
        use crate::balancing::strata::WorldSeed;
        use crate::planet::volume_round::VolumeRound;
        use crate::player::coop_gestures::{TaskIntent, TaskTarget};
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut ice = IceWorld::new(&grid, profile.abschluss_prozent);
        ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: DVec3::Y * grid.radius(),
                look: DVec3::X,
            },
        );
        players.join(
            PlayerId::GUEST,
            PlayerPose {
                pos: DVec3::Y * grid.radius(),
                look: DVec3::X,
            },
        );
        let gas = GasNetwork::default();
        let fleet = Fleet::default();
        let mut pings = Pings::default();
        let mut auth = CoopAuthority::default();
        let host = |seq, kind| Action {
            player: PlayerId::HOST,
            seq,
            kind,
        };
        let batch = |tick, pings: &mut Pings, auth: &mut CoopAuthority, actions: &[Action]| {
            let replacements = update_pings(pings, &players, actions, false);
            let ctx = CoopContext {
                tick,
                grid: &grid,
                ice: &ice,
                home: Some(&home),
                values: &values,
                players: &players,
                pings,
                gas: &gas,
                fleet: &fleet,
            };
            apply_context_batch(pings, &replacements, actions, &ctx, Role::Host, auth);
        };
        batch(
            1,
            &mut pings,
            &mut auth,
            &[host(
                1,
                ActionKind::ContextPing {
                    direction: DVec3::Y,
                    intent: TaskIntent::Meet,
                },
            )],
        );
        let marker = auth.snapshot().tasks[&PlayerId::HOST];
        assert_eq!(marker.id.seq, 1);
        assert_eq!(marker.target, TaskTarget::Meet);
        let guest = Action {
            player: PlayerId::GUEST,
            seq: 1,
            kind: ActionKind::CoopGesture {
                command: CoopCommand::Acknowledge(marker.id),
            },
        };
        batch(2, &mut pings, &mut auth, &[guest]);
        assert!(matches!(
            auth.snapshot().tasks[&PlayerId::HOST].phase,
            crate::player::coop_gestures::TaskPhase::Acknowledged(PlayerId::GUEST)
        ));
        // Same-direction final ordinary ping invalidates old and preceding
        // contextual replacement; old order can never annotate new E57 ID.
        batch(
            3,
            &mut pings,
            &mut auth,
            &[
                host(
                    2,
                    ActionKind::ContextPing {
                        direction: DVec3::X,
                        intent: TaskIntent::Meet,
                    },
                ),
                host(
                    3,
                    ActionKind::Ping {
                        direction: DVec3::X,
                    },
                ),
            ],
        );
        assert_eq!(pings.0[&PlayerId::HOST].direction, DVec3::X);
        assert!(auth.snapshot().tasks.is_empty());
        batch(
            4,
            &mut pings,
            &mut auth,
            &[
                host(
                    4,
                    ActionKind::ContextPing {
                        direction: DVec3::NAN,
                        intent: TaskIntent::Meet,
                    },
                ),
                host(
                    5,
                    ActionKind::CoopGesture {
                        command: CoopCommand::TaskFromPing(TaskIntent::Meet),
                    },
                ),
            ],
        );
        assert_eq!(pings.0[&PlayerId::HOST].direction, DVec3::X);
        assert!(auth.snapshot().tasks.is_empty());
        let mut corrupt = auth.snapshot().clone();
        corrupt.feedback.get_mut(&PlayerId::HOST).unwrap().tick = corrupt.sample_tick + 1;
        assert!(
            postcard::from_bytes::<CoopSnapshot>(&postcard::to_stdvec(&corrupt).unwrap()).is_err()
        );
    }
    #[test]
    fn e208_live_wheel_output_uses_single_existing_outbox_action() {
        use crate::input::gamepad::producer_fixture as f;
        use crate::player::coop_gestures::TaskIntent;
        let mut a = f::app(Role::Host);
        a.insert_resource(PlanetGrid::new(300., 2000.))
            .init_resource::<PlanetMap>()
            .init_resource::<CoopSnapshot>()
            .init_resource::<LocalGestureInput>();
        a.add_systems(Update, input);
        {
            let w = a.world_mut();
            let mut q = w.query_filtered::<&mut Transform, With<MainCamera>>();
            q.single_mut(w).unwrap().rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        }
        a.world_mut().resource_mut::<LocalGestureInput>().output =
            WheelOutput::Commit(WheelChoice::Meet);
        a.update();
        let actions = f::actions(&mut a);
        assert!(
            matches!(actions.as_slice(),[ActionKind::ContextPing{direction,intent:TaskIntent::Meet}] if direction.dot(DVec3::Y)>0.999)
        );
        a.world_mut().resource_mut::<LocalGestureInput>().output = WheelOutput::None;
        a.update();
        assert!(f::actions(&mut a).is_empty());
    }
    #[test]
    fn ersetzen_timeout_und_getrennter_spieler() {
        let mut p = Pings::default();
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: DVec3::Y,
                look: DVec3::X,
            },
        );
        let action = |id, direction| Action {
            player: id,
            seq: 1,
            kind: ActionKind::Ping { direction },
        };
        update_pings(
            &mut p,
            &players,
            &[
                action(PlayerId::HOST, DVec3::Z),
                action(PlayerId::GUEST, DVec3::X),
            ],
            false,
        );
        assert_eq!(p.0.len(), 1);
        update_pings(&mut p, &players, &[action(PlayerId::HOST, DVec3::X)], false);
        assert_eq!(p.0[&PlayerId::HOST].direction, DVec3::X);
        for _ in 0..LIFETIME_S {
            update_pings(&mut p, &players, &[], true);
        }
        assert!(p.0.is_empty());
    }
}
