//! Kleine rein visuelle Handbewegungen. Eingabe und Auftauen bleiben unverändert.

use crate::{
    balancing::Balancing,
    heat_tools::{StrikeEvents, record_strikes},
    preferences::Preferences,
    projectiles::Projectiles,
    session::{GameState, Players, RoundSetup, SimSet, SnapshotEpoch, TickHits, types::*},
};
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
pub struct MotionPose {
    pub offset: Vec3,
    pub rotate: Quat,
    pub strike_x: f32,
    pub shot_flash: f32,
}
impl Default for MotionPose {
    fn default() -> Self {
        Self {
            offset: Vec3::ZERO,
            rotate: Quat::IDENTITY,
            strike_x: 0.0,
            shot_flash: 0.0,
        }
    }
}

struct Motion {
    key: String,
    strike_serial: u64,
    strike_age: f32,
    ignition: f32,
    shot_age: f32,
    charge: f32,
    phase: f32,
    moving: f32,
    step_seq: u32,
    jump_seq: u32,
    land_seq: u32,
    step_age: f32,
    jump_age: f32,
    land_age: f32,
    pose: MotionPose,
}
impl Default for Motion {
    fn default() -> Self {
        Self {
            key: String::new(),
            strike_serial: 0,
            strike_age: 20.0,
            ignition: 0.,
            shot_age: 20.0,
            charge: 0.0,
            phase: 0.0,
            moving: 0.0,
            step_seq: 0,
            jump_seq: 0,
            land_seq: 0,
            step_age: 20.0,
            jump_age: 20.0,
            land_age: 20.0,
            pose: MotionPose::default(),
        }
    }
}

#[derive(Resource, Default)]
pub struct ToolMotion {
    players: BTreeMap<PlayerId, Motion>,
    flying: BTreeMap<u32, PlayerId>,
    seen_projectiles: bool,
    snapshot: Option<u64>,
}
impl ToolMotion {
    // Reibrad wie in art/werkzeug.html. Die Phase gehört zum Spieler,
    // damit ein neuer GLB-Import mitten im Zünden den Winkel beibehält.
    pub fn dial_angle(&self, player: PlayerId) -> f32 {
        let t = self.players.get(&player).map_or(0., |m| m.ignition);
        2.2 * t * (2. - t)
    }

    pub fn pose(&self, player: PlayerId) -> MotionPose {
        self.players
            .get(&player)
            .map_or(MotionPose::default(), |m| m.pose)
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ToolMotionSet;

pub struct ToolAnimationPlugin;
impl Plugin for ToolAnimationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ToolMotion>()
            .add_systems(RoundSetup, reset)
            .add_systems(OnExit(GameState::Playing), reset)
            .add_systems(
                FixedUpdate,
                confirmed_motion
                    .after(record_strikes)
                    .in_set(SimSet::Output),
            )
            .add_systems(
                PostUpdate,
                animate_motion
                    .in_set(ToolMotionSet)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

fn reset(mut motion: ResMut<ToolMotion>) {
    *motion = ToolMotion::default();
}

fn prepare<'a>(
    motion: &'a mut ToolMotion,
    p: &crate::session::PlayerState,
    serial: u64,
) -> &'a mut Motion {
    let m = motion.players.entry(p.id).or_default();
    if m.key != p.tool || !p.connected || p.vehicle.is_some() {
        // Der vorherige Schlag bleibt registriert, sein Bild läuft nicht nach.
        *m = Motion {
            key: p.tool.clone(),
            strike_serial: serial,
            step_seq: p.motion.step_seq,
            jump_seq: p.motion.jump_seq,
            land_seq: p.motion.land_seq,
            ..default()
        };
    }
    m
}

fn confirmed_motion(
    players: Res<Players>,
    strikes: Res<StrikeEvents>,
    epoch: Res<SnapshotEpoch>,
    projectiles: Res<Projectiles>,
    hits: Res<TickHits>,
    values: Res<Balancing>,
    mut motion: ResMut<ToolMotion>,
) {
    let latest: BTreeMap<u32, PlayerId> =
        projectiles.flying.iter().map(|p| (p.id, p.owner)).collect();
    if motion.snapshot != Some(epoch.0) {
        motion.players.clear();
        motion.flying = latest;
        motion.seen_projectiles = true;
        motion.snapshot = Some(epoch.0);
        for p in &players.0 {
            let serial = strikes.latest.get(&p.id).map_or(0, |event| event.serial);
            prepare(&mut motion, p, serial);
        }
        return;
    }
    let appeared = if motion.seen_projectiles {
        latest
            .iter()
            .filter(|(id, _)| !motion.flying.contains_key(id))
            .map(|(_, owner)| *owner)
            .collect::<BTreeSet<_>>()
    } else {
        BTreeSet::new()
    };
    let disappeared = motion
        .flying
        .iter()
        .filter(|(id, _)| !latest.contains_key(id))
        .map(|(_, owner)| *owner)
        .collect::<BTreeSet<_>>();
    motion.flying = latest;
    motion.seen_projectiles = true;
    for p in &players.0 {
        let serial = strikes.latest.get(&p.id).map_or(0, |event| event.serial);
        let was = motion
            .players
            .get(&p.id)
            .map(|m| (m.key.clone(), m.strike_serial));
        let m = prepare(&mut motion, p, serial);
        if p.vehicle.is_some() || !p.connected {
            continue;
        }
        if p.tool == "feuerstock"
            && serial != 0
            && was.as_ref().is_none_or(|(_, prev)| *prev != serial)
        {
            m.strike_age = 0.0;
        }
        m.strike_serial = serial;
        if m.step_seq != p.motion.step_seq {
            m.step_age = 0.0;
            m.step_seq = p.motion.step_seq;
        }
        if m.jump_seq != p.motion.jump_seq {
            m.jump_age = 0.0;
            m.jump_seq = p.motion.jump_seq;
        }
        if m.land_seq != p.motion.land_seq {
            m.land_age = 0.0;
            m.land_seq = p.motion.land_seq;
        }
        if values
            .werkzeuge
            .get(&p.tool)
            .is_some_and(|t| t.projektil.is_some())
        {
            // Tatsächlich erschienene Geschosse oder sofortiger Bodentreffer.
            // Ein später Einschlag eines alten Geschosses ist kein Rückstoß.
            let immediate = p.using_tool
                && !disappeared.contains(&p.id)
                && hits.0.iter().any(|h| {
                    matches!(h.cause, Cause::Player(owner) if owner==p.id)
                        && h.max_area_m2.is_none()
                        && matches!(h.shape, HitShape::Disc { .. })
                });
            if appeared.contains(&p.id) || immediate {
                m.shot_age = 0.0;
            }
        }
    }
}

fn animate_motion(
    time: Res<Time>,
    players: Res<Players>,
    strikes: Res<StrikeEvents>,
    preferences: Option<Res<Preferences>>,
    mut motion: ResMut<ToolMotion>,
) {
    let dt = time.delta_secs().min(0.1);
    for p in &players.0 {
        let serial = strikes.latest.get(&p.id).map_or(0, |event| event.serial);
        let m = prepare(&mut motion, p, serial);
        if p.vehicle.is_some() || !p.connected {
            continue;
        }
        m.ignition = if p.tool == "feuerzeug" && p.using_tool {
            (m.ignition + dt / 0.35).min(1.)
        } else {
            0.
        };
        let speed = p.motion.velocity.length() as f32;
        m.moving += ((speed / 8.0).clamp(0.0, 1.0) - m.moving) * (dt * 10.0).min(1.0);
        m.phase = (m.phase + dt * (5.0 + 5.0 * m.moving)) % std::f32::consts::TAU;
        m.step_age += dt;
        m.jump_age += dt;
        m.land_age += dt;
        m.charge += (if p.using_tool { 1.0 } else { 0.0 } - m.charge) * (dt * 8.0).min(1.0);
        m.strike_age += dt;
        m.shot_age += dt;
        let reduced = preferences.as_ref().is_some_and(|p| p.reduced_motion);
        let step = (1.0 - m.step_age / 0.18).max(0.0);
        let jump = (1.0 - m.jump_age / 0.2).max(0.0);
        let land = (1.0 - m.land_age / 0.24).max(0.0);
        let bob = if reduced {
            0.0
        } else {
            m.phase.sin() * m.moving * 0.009 + 0.005 * step + 0.009 * land - 0.008 * jump
        };
        let reco = if !reduced && m.shot_age < 0.22 {
            (1.0 - m.shot_age / 0.22).max(0.0) * 0.045
        } else {
            0.0
        };
        let contact = if p.tool == "feuerstock" && m.strike_age < 0.18 {
            // Auf bestätigten Schlag sofort am Kontakt, danach zurück.
            super::grip::STRIKE_CONTACT_X * (1.0 - ((m.strike_age - 0.035) / 0.145).clamp(0.0, 1.0))
        } else {
            0.0
        };
        m.pose = MotionPose {
            offset: Vec3::new(bob * 0.35, -bob.abs() - 0.008 * m.charge, reco),
            rotate: Quat::from_rotation_x(reco * 1.25),
            strike_x: contact,
            shot_flash: (1.0 - m.shot_age / 0.115).clamp(0.0, 1.0),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{heat_tools::StrikeEvent, projectiles::Projectile};
    use bevy::math::DVec3;
    use std::time::Duration;

    fn fixture() -> App {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: DVec3::Y * f64::from(values.welt.radius_m),
                look: -DVec3::Y,
            },
        );
        let mut app = App::new();
        app.insert_resource(values)
            .insert_resource(players)
            .init_resource::<Time>()
            .init_resource::<StrikeEvents>()
            .init_resource::<Projectiles>()
            .init_resource::<TickHits>()
            .init_resource::<SnapshotEpoch>()
            .init_resource::<Preferences>()
            .init_resource::<ToolMotion>()
            .add_systems(FixedUpdate, confirmed_motion)
            .add_systems(PostUpdate, animate_motion);
        app
    }
    fn equipped(app: &mut App, key: &str) {
        let mut players = app.world_mut().resource_mut::<Players>();
        let p = players.get_mut(PlayerId::HOST).unwrap();
        p.tool = key.into();
        p.using_tool = true;
    }
    fn frame(app: &mut App) -> MotionPose {
        let world = app.world_mut();
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(10));
        world.run_schedule(FixedUpdate);
        world.run_schedule(PostUpdate);
        world.resource::<ToolMotion>().pose(PlayerId::HOST)
    }

    #[test]
    fn lighter_wheel_moves_once_per_ignition() {
        let mut app = fixture();
        equipped(&mut app, "feuerzeug");
        let angle = |app: &App| {
            app.world()
                .resource::<ToolMotion>()
                .dial_angle(PlayerId::HOST)
        };
        frame(&mut app);
        assert!(angle(&app) > 0.);
        for _ in 0..40 {
            frame(&mut app);
        }
        assert_eq!(angle(&app), 2.2);
        app.world_mut()
            .resource_mut::<Players>()
            .get_mut(PlayerId::HOST)
            .unwrap()
            .using_tool = false;
        frame(&mut app);
        assert_eq!(angle(&app), 0.);
    }

    #[test]
    fn bestaetigter_schlag_und_wechsel_ohne_zweiten_treffer() {
        let mut app = fixture();
        equipped(&mut app, "feuerstock");
        assert_eq!(frame(&mut app).strike_x, 0.0);
        app.world_mut()
            .resource_mut::<StrikeEvents>()
            .latest
            .insert(
                PlayerId::HOST,
                StrikeEvent {
                    serial: 1,
                    target: DVec3::Y,
                },
            );
        let stroke = frame(&mut app);
        assert!(stroke.strike_x < -0.05);
        assert!(
            app.world().resource::<TickHits>().0.is_empty(),
            "Animation darf keine Spiellogik auslösen"
        );
        equipped(&mut app, "feuerzeug");
        assert_eq!(frame(&mut app).strike_x, 0.0);
        equipped(&mut app, "feuerstock");
        assert_eq!(
            frame(&mut app).strike_x,
            0.0,
            "alter Schlag kommt nicht mit zurück"
        );
        app.world_mut()
            .resource_mut::<StrikeEvents>()
            .latest
            .insert(
                PlayerId::HOST,
                StrikeEvent {
                    serial: 2,
                    target: DVec3::Y,
                },
            );
        assert!(frame(&mut app).strike_x < 0.0);
        app.world_mut()
            .resource_mut::<Players>()
            .get_mut(PlayerId::HOST)
            .unwrap()
            .vehicle = Some(VehicleId(1));
        assert_eq!(frame(&mut app).strike_x, 0.0);
    }

    #[test]
    fn sichtbarer_schuss_kein_replay_bei_snapshot_und_weniger_bewegung() {
        let mut app = fixture();
        equipped(&mut app, "plasmapistole");
        assert_eq!(frame(&mut app).offset.z, 0.0);
        app.world_mut()
            .resource_mut::<Projectiles>()
            .flying
            .push(Projectile {
                id: 1,
                key: "plasma".into(),
                owner: PlayerId::HOST,
                pos: DVec3::Y * 1001.8,
                velocity: DVec3::X,
                remaining_m: 1.0,
            });
        let firing = frame(&mut app);
        assert!(firing.offset.z > 0.0);
        assert!(firing.shot_flash > 0.0);
        app.world_mut().resource_mut::<Preferences>().reduced_motion = true;
        assert_eq!(frame(&mut app).offset.z, 0.0);
        app.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        app.world_mut().resource_mut::<Preferences>().reduced_motion = false;
        assert_eq!(
            frame(&mut app).offset.z,
            0.0,
            "bestehendes Geschoss nicht erneut abspielen"
        );
        assert!(app.world().resource::<TickHits>().0.is_empty());
    }
}
