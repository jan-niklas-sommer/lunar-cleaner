//! Kurzlebige gemeinsame Markierungen. Ausschließlich der Host nimmt Wünsche an.
use crate::{
    input::{
        HudLines, InputMode,
        gamepad::{ControlAction, ControllerContext, ControllerFrame},
    },
    planet::grid::PlanetGrid,
    planet_map::{MapSteerSet, PlanetMap},
    session::{
        GameState, LocalPlayer, Outbox, Players, ReplicateAppExt, RoundSetup, SimSet,
        SnapshotEpoch, TickActions, types::*,
    },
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
            .add_systems(RoundSetup, clear_hint)
            .add_systems(OnExit(GameState::Playing), clear_hint)
            .add_systems(FixedUpdate, accept.in_set(SimSet::Systems))
            .add_systems(
                Update,
                (input.after(MapSteerSet), show_hint).run_if(in_state(GameState::Playing)),
            );
    }
}
fn clear_hint(mut lines: ResMut<HudLines>) {
    lines.clear("koop_ping");
}

fn update_pings(pings: &mut Pings, players: &Players, actions: &[Action], second: bool) {
    pings.0.retain(|id, ping| {
        if second {
            ping.seconds = ping.seconds.saturating_sub(1);
        }
        ping.seconds > 0 && players.get(*id).is_some_and(|p| p.connected)
    });
    for action in actions {
        if let ActionKind::Ping { direction } = action.kind
            && players.get(action.player).is_some_and(|p| p.connected)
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
        }
    }
}
fn accept(
    mut pings: ResMut<Pings>,
    players: Res<Players>,
    actions: Res<TickActions>,
    mut ticks: Local<u32>,
) {
    *ticks = (*ticks + 1) % 30;
    let mut next = pings.clone();
    update_pings(&mut next, &players, &actions.0, *ticks == 0);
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
    if !keys.just_pressed(KeyCode::KeyP) && !pad {
        return;
    }
    let direction = match *mode {
        InputMode::Map => map
            .selected
            .filter(|hex| (hex.0 as usize) < grid.len())
            .map(|hex| grid.center(hex)),
        InputMode::Play => camera.single().ok().and_then(|cam| {
            ray_target(
                origin.absolute(cam.translation),
                cam.forward().as_dvec3(),
                grid.radius(),
            )
        }),
        _ => None,
    };
    if let Some(direction) = direction {
        outbox.push(ActionKind::Ping { direction });
    }
}
fn show_hint(
    players: Res<Players>,
    local: Res<LocalPlayer>,
    pings: Res<Pings>,
    grid: Res<PlanetGrid>,
    mut lines: ResMut<HudLines>,
) {
    let Some(me) = players.get(local.0) else {
        return;
    };
    let text = pings
        .0
        .iter()
        .map(|(&id, ping)| {
            crate::menu::markers::line(
                id,
                local.0,
                me.pose,
                ping.direction,
                grid.radius(),
                ping.seconds,
            )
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
