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
/// Starter movement instructions are local guidance, not a quest or a
/// progression flag. A physically removed volume/area is already real work
/// even when no entire hex is complete yet. Never use a generated clear cap
/// or a cash amount that could come from a different source as this proof.
fn initial_station_tip(ice: &IceWorld, stock: &Inventory, hints: bool) -> bool {
    hints
        && stock.tools.len() == 1
        && stock.tools.contains("atem")
        && ice
            .volume()
            .map_or_else(|| ice.total_thawed_m2() == 0., |v| v.removed_m3() == 0.)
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
    let Some(me) = players.get(local.0).filter(|p| p.connected) else {
        lines.clear("homebase");
        lines.clear("homebase_start");
        return;
    };
    let hints = prefs.as_ref().is_none_or(|p| p.hints);
    let station = in_station(&base, me.pose.pos) && me.vehicle.is_none() && me.motion.grounded;
    let near = station && near_workbench(&base, me.pose.pos, values.bewegung.interaktion_m);
    let first = station && initial_station_tip(&ice, &stock, hints);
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
    } else if station && hints && !first {
        lines.set("homebase", "Werkbank im Hangar · Ausgang: Rampe");
    } else if !station && hints {
        lines.set("homebase", home_direction(me.pose, &base));
    } else {
        lines.clear("homebase");
    }
    if first {
        // One instruction instead of repeating the same ramp information in
        // two stacked cards. Actual nearby workbench action stays available.
        lines.set(
            "homebase_start",
            "Rampe hinunter. Auf Eis zielen und linke Maustaste halten.",
        );
    } else {
        lines.clear("homebase_start");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game::home_base::HomeBaseSettings, planet::grid::PlanetGrid};
    #[test]
    fn e82_station_hint_collapses_after_actual_partial_volume_before_field_completion() {
        use crate::{
            economy::ledger::Ledger,
            planet::excavation::VolumeHit,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::{self, ToolEmission},
        };
        use bevy::ecs::system::RunSystemOnce;
        let mut values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 128.;
        values.welt.hex_ziel_m2 = 100.;
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let base = HomeBase::preview(&grid, &values.homebase);
        let stock = Inventory {
            tools: ["atem".into()].into_iter().collect(),
        };
        let mut ice = thermal::fixture_volume_ice(&values, &grid);
        assert!(initial_station_tip(&ice, &stock, true));
        assert!(!initial_station_tip(&ice, &stock, false));
        let t = 0.5;
        let z = -base.deck_half_length() - base.spec.ramp_length_m * t;
        let y = base.spec.deck_height_m + (base.ramp_toe_y() - base.spec.deck_height_m) * t;
        let spawn = PlayerPose {
            pos: base.point(DVec3::new(0., y, z)),
            look: base.forward,
        };
        assert!(
            in_station(&base, spawn.pos)
                && !near_workbench(&base, spawn.pos, values.bewegung.interaktion_m)
        );
        let mut players = Players::default();
        players.join(PlayerId::HOST, spawn);
        players.get_mut(PlayerId::HOST).unwrap().motion.grounded = true;
        let mut world = World::new();
        world.insert_resource(base.clone());
        world.insert_resource(values.clone());
        world.insert_resource(players);
        world.insert_resource(LocalPlayer(PlayerId::HOST));
        world.insert_resource(stock.clone());
        world.insert_resource(InputMode::Play);
        world.init_resource::<HudLines>();
        world.init_resource::<Preferences>();
        world.insert_resource(ice);
        world.run_system_once(interaction).unwrap();
        assert!(
            world
                .resource::<HudLines>()
                .0
                .contains_key("homebase_start")
        );
        assert!(!world.resource::<HudLines>().0.contains_key("homebase"));
        // Actual stock fictional-game heat profile and genuine volume/ledger
        // work at a generated icy direction, not a synthetic progress flag.
        ice = world.remove_resource::<IceWorld>().unwrap();
        let dir = [24., 35., 45., 65., 90.]
            .into_iter()
            .map(|offset| thermal::fixture_work_direction(&ice, &grid, offset))
            .find(|&d| {
                ice.volume()
                    .unwrap()
                    .sample(&grid, d)
                    .is_ok_and(|at| at.remaining_m > 0.)
            })
            .expect("actual covered column");
        // Atem is the actual stock pulse emitter (not a continuous rate).
        // Use the same bounded represented pulse budget as the E137 route.
        let ToolEmission::Pulse { hit: pulse, interval_s } =
            thermal::tool_emission(&values, &ice.volume().unwrap().profile, "atem").unwrap()
        else {
            panic!("actual stock starter pulse")
        };
        let seconds = 20.;
        let pulses = (seconds / interval_s).floor() as u64;
        assert!(pulses > 0);
        let heat = thermal::ThermalHit {
            family: pulse.family,
            energy_uj: pulse.energy_uj.checked_mul(pulses).unwrap(),
        };
        let hit = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: dir,
                    radius_m: 0.07,
                },
                thermal: Some(heat),
                max_area_m2: Some(values.werkzeuge["atem"].m2_pro_s.unwrap()*seconds),
            },
            thermal: heat,
        };
        let mut ledger = Ledger::default();
        let (_, receipt) = ice
            .volume_mut()
            .unwrap()
            .process(&grid, &values, &mut ledger, &[hit])
            .unwrap();
        assert!(receipt.is_some() && ice.volume().unwrap().removed_m3() > 0. && ledger.earned > 0.);
        assert_eq!(ice.completed_count(), 0);
        assert!(!initial_station_tip(&ice, &stock, true));
        world.insert_resource(ice);
        world.run_system_once(interaction).unwrap();
        assert!(
            !world
                .resource::<HudLines>()
                .0
                .contains_key("homebase_start")
        );
        assert_eq!(
            world.resource::<HudLines>().0.get("homebase").unwrap(),
            "Werkbank im Hangar · Ausgang: Rampe"
        );
        world.resource_mut::<Preferences>().hints = false;
        let c = base.workbench_center();
        let pos = base.point(DVec3::new(
            c.x,
            base.spec.deck_height_m,
            c.y - base.spec.bench_depth_m * 0.5 - 0.8,
        ));
        world
            .resource_mut::<Players>()
            .get_mut(PlayerId::HOST)
            .unwrap()
            .pose
            .pos = pos;
        world.run_system_once(interaction).unwrap();
        assert!(
            world
                .resource::<HudLines>()
                .0
                .get("homebase")
                .unwrap()
                .contains("Werkbank öffnen"),
            "actual nearby workbench action stays reachable with optional help off"
        );
        assert!(
            !world
                .resource::<HudLines>()
                .0
                .contains_key("homebase_start")
        );
    }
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
