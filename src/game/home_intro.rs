//! E82: no separate purchasing logic at the physical workbench. Contextual
//! guidance is local and derived from authoritative HomeBase and inventory.
use crate::{
    balancing::Balancing,
    game::home_base::HomeBase,
    input::{
        HudLines, InputMode,
        gamepad::{ControlAction, ControllerContext, ControllerFrame},
    },
    planet::ice::IceWorld,
    preferences::Preferences,
    session::{GameState, LocalPlayer, Players, RoundSetup, SnapshotEpoch, types::PlayerPose},
    shop::{self, Inventory, ShopOrigin},
};
use bevy::{math::DVec3, prelude::*};

pub struct HomeIntroPlugin;
impl Plugin for HomeIntroPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, interaction.run_if(in_state(GameState::Playing)))
            .add_systems(RoundSetup, clear)
            .add_systems(OnExit(GameState::Playing), clear);
    }
}
fn clear(mut lines: ResMut<HudLines>) {
    lines.clear("homebase");
    lines.clear("homebase_start");
}
pub fn in_station(base: &HomeBase, pos: DVec3) -> bool {
    if !base.enabled || !pos.is_finite() {
        return false;
    }
    let p = base.local(pos);
    // Station prompts are only on the deck/ramp, not below the deck, on its
    // roof, or while flying above it.
    if p.x.abs() <= base.deck_half_width()
        && p.z.abs() <= base.deck_half_length()
        && (p.y - base.spec.deck_height_m).abs() < 0.45
    {
        return true;
    }
    if p.x.abs() <= base.spec.ramp_width_m * 0.5
        && p.z >= base.ramp_front_z()
        && p.z <= -base.deck_half_length()
    {
        let t = (-p.z - base.deck_half_length()) / base.spec.ramp_length_m;
        let y = base.spec.deck_height_m + (base.ramp_toe_y() - base.spec.deck_height_m) * t;
        return (p.y - y).abs() < 0.45;
    }
    false
}
pub fn near_workbench(base: &HomeBase, pos: DVec3, reach: f64) -> bool {
    if !in_station(base, pos) {
        return false;
    }
    let center = base.workbench_center();
    let local = base.local(pos);
    let dx = (local.x - center.x).abs() - base.spec.bench_width_m * 0.5;
    let dz = (local.z - center.y).abs() - base.spec.bench_depth_m * 0.5;
    (dx.max(0.0).hypot(dz.max(0.0))) <= reach.min(base.spec.bench_width_m)
}
pub fn home_direction(pose: PlayerPose, base: &HomeBase) -> String {
    let up = pose.pos.normalize_or(base.anchor);
    let meters = up.angle_between(base.anchor) * base.radius_m;
    if meters < 1.0 {
        return "Homebase · hier".into();
    }
    let tangent = base.anchor - up * base.anchor.dot(up);
    let direction = (tangent.length_squared() > 1e-16).then(|| tangent.normalize());
    let look = (pose.look - up * pose.look.dot(up)).normalize_or(up.any_orthonormal_vector());
    let bearing = direction.map(|dir| dir.dot(look.cross(up)).atan2(dir.dot(look)).to_degrees());
    let side = match bearing {
        Some(a) if a.abs() <= 15.0 => "geradeaus".to_string(),
        Some(a) if a.abs() >= 165.0 => "hinter dir".to_string(),
        Some(a) => format!(
            "{:.0}° {}",
            a.abs(),
            if a > 0.0 { "rechts" } else { "links" }
        ),
        None => "gegenüberliegende Planetenseite".into(),
    };
    let dist = if meters >= 1000.0 {
        format!("{:.2} km", meters / 1000.)
    } else {
        format!("{meters:.0} m")
    };
    format!("Homebase · {dist} · {side} · M Karte")
}
fn interaction(
    base: Res<HomeBase>,
    values: Res<Balancing>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    stock: Res<Inventory>,
    ice: Res<IceWorld>,
    prefs: Option<Res<Preferences>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut mode: ResMut<InputMode>,
    mut origin: Option<ResMut<ShopOrigin>>,
    mut lines: ResMut<HudLines>,
    frame: Option<Res<ControllerFrame>>,
    epoch: Option<Res<SnapshotEpoch>>,
) {
    if *mode != InputMode::Play || !base.enabled {
        lines.clear("homebase");
        lines.clear("homebase_start");
        return;
    }
    let Some(me) = players.get(local.0) else {
        return;
    };
    let station = in_station(&base, me.pose.pos) && me.vehicle.is_none() && me.motion.grounded;
    let near = station && near_workbench(&base, me.pose.pos, values.bewegung.interaktion_m);
    if near {
        lines.set("homebase", "F · Werkbank öffnen · B mobiler Shop");
        let pad = frame.as_ref().is_some_and(|f| {
            f.context == ControllerContext::Walk
                && epoch.as_ref().is_some_and(|e| f.current_for(local.0, e.0))
                && f.pressed(ControlAction::Workbench)
        });
        if (keys
            .as_ref()
            .is_some_and(|keys| keys.just_pressed(KeyCode::KeyF))
            || pad)
            && let Some(origin) = origin.as_deref_mut()
        {
            shop::open_workbench(&mut mode, origin);
        }
    } else if station {
        lines.set(
            "homebase",
            "Homebase · Werkbank im Hangar, Ausgang über die Rampe",
        );
    } else if prefs.as_ref().is_none_or(|p| p.hints) {
        lines.set("homebase", home_direction(me.pose, &base));
    } else {
        lines.clear("homebase");
    }
    if station
        && stock.tools.len() == 1
        && ice.completed_count() == 0
        && prefs.as_ref().is_none_or(|p| p.hints)
    {
        lines.set("homebase_start","Erster Einsatz: durch das offene Tor die Rampe hinunter; auf Eis zielen und linke Maustaste halten.");
    } else {
        lines.clear("homebase_start");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game::home_base::HomeBaseSettings, planet::grid::PlanetGrid};
    #[test]
    fn station_hint_and_bench_are_layer_aware() {
        let grid = PlanetGrid::new(2000., 10000.);
        let values = HomeBaseSettings::default();
        let base = HomeBase::preview(&grid, &values);
        let c = base.workbench_center();
        let foot = base.point(DVec3::new(
            c.x,
            base.spec.deck_height_m,
            c.y - base.spec.bench_depth_m * 0.5 - 0.8,
        ));
        assert!(near_workbench(&base, foot, 4.0));
        assert!(!near_workbench(
            &base,
            base.point(DVec3::new(c.x, 0., c.y)),
            4.0
        ));
        assert!(!near_workbench(
            &base,
            base.point(DVec3::new(c.x, base.roof_top_y(), c.y)),
            4.0
        ));
        let opposite = PlayerPose {
            pos: -base.anchor * grid.radius(),
            look: base.forward,
        };
        assert!(home_direction(opposite, &base).contains("gegenüberliegende"));
    }
}
