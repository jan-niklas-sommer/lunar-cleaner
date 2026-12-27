//! Gehaltene Werkzeuge: lokale Eingabe, geprüfter Zielstrahl und Bodenabstand.

use crate::{
    balancing::{Balancing, ToolSettings},
    input::{
        CameraMode, InputMode,
        gamepad::{ControlAction, ControllerFrame},
    },
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        surface_query::{
            ContactKind, DepthSurface, RadialSurface, legacy_ray_ground, raycast, support_radius,
        },
    },
    session::{types::*, *},
    world_origin::{MainCamera, WorldOrigin},
};
use bevy::{math::DVec3, prelude::*, transform::TransformSystems, window::PrimaryWindow};

/// Erlaubter Versatz zwischen gemeldetem Auge und Spielerposition beim Host.
/// Deckt Sprint und gebündelte Netzpakete ab.
const EYE_TOLERANCE_M: f64 = 2.0;
/// Flammen und Strahlen dürfen über den Horizont zielen, aber nicht in den Himmel.
const MAX_SKY_AIM: f64 = 0.35;

/// Anvisierter Bodenpunkt. `point` und `feet` sind Einheitsvektoren.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundTarget {
    pub point: DVec3,
    pub feet: DVec3,
    /// Bogenlänge über der Planetenoberfläche.
    pub surface_distance_m: f64,
    /// Reichweite: Bodenbogen und tatsächliche Fußhöhe gemeinsam.
    pub distance_m: f64,
    /// Real absolute ray contact; unlike point it is not normalized or
    /// projected to the old reference radius (e.g. crater-wall contact).
    pub hit_point: DVec3,
    pub contact: ContactKind,
}

/// Geprüfte Zielrichtung, auch ohne Bodentreffer (Blick zum Horizont).
#[derive(Clone, Copy, Debug)]
pub struct ToolAim {
    pub feet: DVec3,
    /// Waagerechte Einheitsrichtung an den Füßen
    pub heading: DVec3,
    pub height_m: f64,
    pub target: Option<GroundTarget>,
}

/// Bogenlänge zwischen zwei Einheitsvektoren.
pub fn arc_m(a: DVec3, b: DVec3, radius_m: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * radius_m
}

/// Geht `meters` auf dem Großkreis in Richtung der Tangente `heading`.
pub fn travel(dir: DVec3, heading: DVec3, meters: f64, radius_m: f64) -> DVec3 {
    let (sin, cos) = (meters / radius_m).sin_cos();
    (dir * cos + heading * sin).normalize()
}

/// Einheitstangente bei `dir`, die `v` am nächsten kommt.
pub fn tangent(dir: DVec3, v: DVec3) -> Option<DVec3> {
    (v - dir * v.dot(dir)).try_normalize()
}

/// Erster Schnittpunkt eines Strahls von außen mit der Kugel.
fn ray_ground(from: DVec3, aim: DVec3, radius_m: f64) -> Option<DVec3> {
    legacy_ray_ground(from, aim, radius_m)
}

/// Prüft Auge und Blick gegen die Spielerpose und richtet das Werkzeug aus.
pub fn tool_aim(player: &PlayerState, values: &Balancing, radius_m: f64) -> Option<ToolAim> {
    let feet = player.pose.pos.try_normalize()?;
    let aim = player.aim.try_normalize()?;
    let height_m = (player.pose.pos.length() - radius_m).max(0.0);
    let eye = feet * (radius_m + height_m + values.bewegung.augenhoehe_m);
    if !player.aim_from.is_finite() || player.aim_from.distance(eye) > EYE_TOLERANCE_M {
        return None;
    }
    // Blickstrahl aus dem aktuellen (toleranzgeprüften) Kameraauge, Reichweite
    // dagegen immer aus der autoritativen Fußposition einschließlich Sprunghöhe.
    let target = ray_ground(player.aim_from, aim, radius_m).map(|point| {
        let surface_distance_m = arc_m(feet, point, radius_m);
        GroundTarget {
            point,
            feet,
            surface_distance_m,
            distance_m: surface_distance_m.hypot(height_m),
            hit_point: point * radius_m,
            contact: ContactKind::Surface,
        }
    });
    if target.is_none() && aim.dot(feet) > MAX_SKY_AIM {
        return None;
    }
    // Beim Blick fast senkrecht nach unten ist die Richtung zum Ziel wertlos.
    let heading = target
        .filter(|t| t.distance_m > 0.05)
        .and_then(|t| tangent(feet, t.point - feet))
        .or_else(|| tangent(feet, aim))
        .or_else(|| tangent(feet, player.pose.look))
        .unwrap_or_else(|| feet.any_orthonormal_vector());
    Some(ToolAim {
        feet,
        heading,
        height_m,
        target,
    })
}

/// New volume-world aim is the first finite hit on the actual current
/// terrain. Keep the legacy function above for surface-mode compatibility.
pub fn tool_aim_on_surface(
    player: &PlayerState,
    values: &Balancing,
    surface: &(impl RadialSurface + ?Sized),
) -> Option<ToolAim> {
    let feet = player.pose.pos.try_normalize()?;
    let aim = player.aim.try_normalize()?;
    let tool = values.werkzeuge.get(&player.tool)?;
    let radius = surface.reference_radius_m();
    let actual_foot_radius = player.pose.pos.length();
    let eye_height = values.bewegung.augenhoehe_m;
    let eye = player.pose.pos + feet * eye_height;
    if !player.aim_from.is_finite() || player.aim_from.distance(eye) > EYE_TOLERANCE_M {
        return None;
    }
    let ground = support_radius(surface, feet, 0.0).ok()?;
    // The handheld reach is body-relative as before; the validated eye ray
    // can start up to eye_height plus the reported-pose tolerance away.
    let max_ray = tool.reichweite_m + eye_height + EYE_TOLERANCE_M;
    let hit = raycast(surface, player.aim_from, aim, max_ray).ok()??;
    if hit.kind == ContactKind::StartsInside {
        return None;
    }
    let surface_distance_m = arc_m(feet, hit.direction, radius);
    // Hand/face-level wall nearby is reachable without adding the entire
    // eye height to reach; a target below the feet still includes the drop.
    let relative_height = hit.point.length() - actual_foot_radius;
    let vertical_gap = (-relative_height)
        .max(relative_height - eye_height)
        .max(0.0);
    let distance_m = surface_distance_m.hypot(vertical_gap);
    let target = GroundTarget {
        point: hit.direction,
        feet,
        surface_distance_m,
        distance_m,
        hit_point: hit.point,
        contact: hit.kind,
    };
    let heading = (distance_m > 0.05)
        .then(|| tangent(feet, target.point - feet))
        .flatten()
        .or_else(|| tangent(feet, aim))
        .or_else(|| tangent(feet, player.pose.look))
        .unwrap_or_else(|| feet.any_orthonormal_vector());
    let height_m = if hit.kind == ContactKind::Wall {
        vertical_gap
    } else {
        (actual_foot_radius - ground).max(0.0)
    };
    Some(ToolAim {
        feet,
        heading,
        height_m,
        target: Some(target),
    })
}

/// Host and local replicated guest use the same volume provider and hit
/// geometry. No surface-mode fallback if a volume sample is invalid.
pub fn tool_aim_world(
    player: &PlayerState,
    values: &Balancing,
    grid: &PlanetGrid,
    ice: &IceWorld,
) -> Option<ToolAim> {
    match ice.volume() {
        Some(volume) => tool_aim_on_surface(player, values, &DepthSurface::new(grid, volume)),
        None => tool_aim(player, values, grid.radius()),
    }
}

pub fn ground_target_world(
    player: &PlayerState,
    values: &Balancing,
    grid: &PlanetGrid,
    ice: &IceWorld,
) -> Option<GroundTarget> {
    tool_aim_world(player, values, grid, ice)?.target
}

/// Zielpunkt am Boden. `None` bei Blick in den Himmel oder unglaubwürdigem Auge.
/// Die Reichweite prüft der Aufrufer über `distance_m`.
pub fn ground_target(
    player: &PlayerState,
    values: &Balancing,
    radius_m: f64,
) -> Option<GroundTarget> {
    tool_aim(player, values, radius_m)?.target
}

/// Gewähltes Werkzeug ohne Projektil, falls der Spieler es bedienen könnte.
pub fn held_tool<'a>(player: &PlayerState, values: &'a Balancing) -> Option<&'a ToolSettings> {
    if !player.connected || player.vehicle.is_some() {
        return None;
    }
    values
        .werkzeuge
        .get(&player.tool)
        .filter(|tool| tool.projektil.is_none())
}

/// Blick und Einsatz des lokalen Spielers in diesem Bild. Die Darstellung nutzt
/// ihn, damit eigene Flammen nicht der Tickrate oder dem Netz hinterherlaufen.
#[derive(Resource, Default)]
pub struct LocalAim {
    /// Auge (absolut) und Blickrichtung; `None` außerhalb der Bodenkamera
    pub view: Option<(DVec3, DVec3)>,
    pub active: bool,
    eye_height_m: f64,
    /// Maus noch gehalten
    held: bool,
    // Last controller owner of the actual local heat input. A hot disconnect
    // cancels immediately rather than letting an old brief pulse linger.
    controller_owner: Option<Entity>,
    /// Ein Tick hat den Einsatz übernommen, Loslassen darf gesendet werden
    ticked: bool,
    last: Option<(DVec3, DVec3)>,
}

impl LocalAim {
    /// Spielerstand mit dem frischen lokalen Blick.
    pub fn refresh(&self, player: &PlayerState) -> PlayerState {
        let mut player = player.clone();
        player.using_tool = self.active && self.view.is_some();
        if let Some((eye, look)) = self.view {
            // Die Kamera steht auf Augenhöhe, die Pose bezeichnet die Füße.
            player.pose = PlayerPose {
                pos: eye - eye.normalize_or_zero() * self.eye_height_m,
                look,
            };
            player.aim_from = eye;
            player.aim = look;
        }
        player
    }
}

/// Bild-Systeme der Werkzeuge: nach der Kamerasteuerung, vor dem Zeichnen.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolFrame {
    Input,
    View,
}

pub struct UseToolPlugin;

impl Plugin for UseToolPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocalAim>()
            .configure_sets(
                PostUpdate,
                (ToolFrame::Input, ToolFrame::View)
                    .chain()
                    .before(TransformSystems::Propagate)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(RoundSetup, reset)
            .add_systems(OnExit(GameState::Playing), reset)
            .add_systems(PostUpdate, read_input.in_set(ToolFrame::Input))
            // Output liegt sicher hinter `begin_tick`, das die Outbox leert.
            .add_systems(FixedUpdate, mark_ticked.in_set(SimSet::Output));
    }
}

fn reset(mut local: ResMut<LocalAim>) {
    *local = default();
}

fn read_input(
    mouse: Res<ButtonInput<MouseButton>>,
    controller: Option<Res<ControllerFrame>>,
    epoch: Option<Res<crate::session::SnapshotEpoch>>,
    values: Res<Balancing>,
    mode: Res<InputMode>,
    camera_mode: Res<CameraMode>,
    origin: Res<WorldOrigin>,
    me: Res<LocalPlayer>,
    players: Res<Players>,
    window: Query<&Window, With<PrimaryWindow>>,
    camera: Single<&Transform, With<MainCamera>>,
    mut local: ResMut<LocalAim>,
    mut outbox: ResMut<Outbox>,
    gesture_capture: Option<Res<crate::ui::coop_gestures::GestureCapture>>,
) {
    let on_foot =
        *camera_mode == CameraMode::Walk && players.get(me.0).is_some_and(|p| p.vehicle.is_none());
    local.eye_height_m = values.bewegung.augenhoehe_m;
    local.view = on_foot.then(|| {
        (
            origin.absolute(camera.translation),
            camera.forward().as_dvec3(),
        )
    });
    let allowed =
        on_foot && !gesture_capture.is_some_and(|c| c.0) && *mode == InputMode::Play && window.single().is_ok_and(|window| window.focused);
    // Nach Menü oder Fokusverlust zählt erst ein neuer Klick.
    local.held = allowed
        && mouse.pressed(MouseButton::Left)
        && (local.held || mouse.just_pressed(MouseButton::Left));

    let pad = controller.as_deref().filter(|frame| {
        allowed
            && frame.context == crate::input::gamepad::ControllerContext::Walk
            && frame.current_for(me.0, epoch.as_ref().map_or(0, |e| e.0))
    });
    let pad_held =
        pad.is_some_and(|p| p.held(ControlAction::Tool) || p.pressed(ControlAction::Tool));
    let interrupted =
        local.controller_owner.is_some() && pad.and_then(|p| p.device) != local.controller_owner;
    if pad_held {
        local.controller_owner = pad.and_then(|p| p.device);
    } else if local.held {
        local.controller_owner = None;
    }
    // Existing one command producer, including a press and release between
    // rendered frames. Keyboard/mouse and controller heat cannot double-book.
    if local.held || pad_held {
        let (from, aim) = local.view.unwrap();
        if !local.active {
            local.active = true;
            local.ticked = false;
        }
        local.last = Some((from, aim));
        outbox.push(ActionKind::UseTool {
            active: true,
            from,
            aim,
        });
    } else if local.active && (!allowed || interrupted || local.ticked) {
        // Kurze Klicks bleiben einen Tick aktiv, Fokus-/Modusverlust stoppt sofort.
        local.active = false;
        local.controller_owner = None;
        if let Some((from, aim)) = local.last {
            outbox.push(ActionKind::UseTool {
                active: false,
                from,
                aim,
            });
        }
    }
}

fn mark_ticked(mut local: ResMut<LocalAim>) {
    if local.active && !local.ticked {
        local.ticked = true;
    }
}

#[cfg(test)]
mod surface_tests {
    use super::*;
    use crate::{
        balancing::strata::WorldSeed,
        game::home_base::HomeBase,
        planet::{
            surface_query::{RadialBounds, RadialSurface},
            volume_round::VolumeRound,
        },
    };

    struct Cliff(f64);
    impl RadialSurface for Cliff {
        fn reference_radius_m(&self) -> f64 {
            self.0
        }
        fn radial_bounds(&self) -> RadialBounds {
            RadialBounds {
                min_m: self.0 - 2.0,
                max_m: self.0,
            }
        }
        fn sample_step_m(&self) -> f64 {
            0.01225
        }
        fn outer_radius_m(&self, dir: DVec3) -> Option<f64> {
            Some(if dir.x < 0.0 { self.0 - 2.0 } else { self.0 })
        }
    }

    fn actor(pos: DVec3, look: DVec3, values: &Balancing) -> PlayerState {
        let mut players = Players::default();
        players.join(PlayerId::HOST, PlayerPose { pos, look });
        let mut player = players.0.remove(0);
        player.tool = "atem".into();
        player.aim_from = pos + pos.normalize() * values.bewegung.augenhoehe_m;
        player.aim = look;
        player
    }

    #[test]
    fn short_tool_reaches_body_height_cliff_from_excavated_floor() {
        let values = Balancing::try_load().unwrap();
        let r = f64::from(values.welt.radius_m);
        let dir = DVec3::new(-0.25 / r, 1.0, 0.0).normalize();
        let mut player = actor(dir * (r - 2.0), DVec3::X, &values);
        let aim = tool_aim_on_surface(&player, &values, &Cliff(r)).unwrap();
        let target = aim.target.unwrap();
        assert_eq!(target.contact, ContactKind::Wall);
        assert!(target.hit_point.x.abs() < 1e-5);
        assert!(target.hit_point.length() < r);
        assert!(target.distance_m < values.werkzeuge["atem"].reichweite_m);
        player.aim_from += DVec3::Y * 4.0;
        assert!(tool_aim_on_surface(&player, &values, &Cliff(r)).is_none());
    }

    #[test]
    fn actual_volume_profile_and_legacy_world_target_starter_without_lod() {
        let (values, Some(strata)) = Balancing::load_bundle(crate::balancing::PATH).unwrap() else {
            panic!("missing bundled profile")
        };
        let r = f64::from(values.welt.radius_m);
        let grid = PlanetGrid::new(r, values.welt.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let profile = strata.freeze(WorldSeed(23), &values.welt).unwrap();
        let volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let player = actor(home.anchor * r, -home.anchor, &values);
        let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        let old = ground_target_world(&player, &values, &grid, &ice).unwrap();
        assert!((old.hit_point.length() - r).abs() < 1e-8);
        ice.install_volume(volume);
        let current = ground_target_world(&player, &values, &grid, &ice).unwrap();
        assert!((current.hit_point.length() - r).abs() < 1e-5);
        assert!(current.point.dot(home.anchor) > 0.999999);
        assert!(current.distance_m < 0.001);
        assert_eq!(current.contact, ContactKind::Surface);
    }
}

#[cfg(test)]
mod controller_tool_producer_tests {
    use super::*;
    use crate::{
        input::gamepad::{PadControl, producer_fixture as f},
        session::Role,
    };
    use bevy::ecs::system::RunSystemOnce;
    #[test]
    fn e121_real_heat_producer_releases_on_disconnect_and_does_not_duplicate() {
        let mut a = f::app(Role::Guest);
        a.world_mut().init_resource::<LocalAim>();
        let first = f::connect(&mut a);
        let second = f::connect(&mut a);
        f::button(&mut a, first, PadControl::Rt, 1.0);
        a.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        a.world_mut().run_system_once(read_input).unwrap();
        let actions = f::actions(&mut a);
        assert_eq!(actions.len(), 1);
        assert!(matches!(
            actions[0],
            ActionKind::UseTool { active: true, .. }
        ));
        a.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        f::button(&mut a, second, PadControl::Rt, 1.0);
        f::disconnect(&mut a, first);
        // No mark_ticked yet: old owner's active input must stop immediately.
        a.world_mut().run_system_once(read_input).unwrap();
        let actions = f::actions(&mut a);
        assert_eq!(actions.len(), 1);
        assert!(matches!(
            actions[0],
            ActionKind::UseTool { active: false, .. }
        ));
        f::button(&mut a, second, PadControl::Rt, 0.0);
        a.update();
        f::button(&mut a, second, PadControl::Rt, 1.0);
        a.world_mut().run_system_once(read_input).unwrap();
        assert!(matches!(
            f::actions(&mut a).as_slice(),
            [ActionKind::UseTool { active: true, .. }]
        ));
        let mut prefs = crate::preferences::Preferences::default();
        prefs.gamepad = false;
        a.world_mut().insert_resource(prefs);
        a.update();
        a.world_mut().run_system_once(read_input).unwrap();
        assert!(matches!(
            f::actions(&mut a).as_slice(),
            [ActionKind::UseTool { active: false, .. }]
        ));
    }
}
