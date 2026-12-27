//! Geschosse von Lavawerfer bis Plasmawerfer.
//!
//! Der Host schießt und rechnet den Flug in `SimSet::Tools`. Jeder Einschlag wird
//! genau ein `SurfaceHit`. Kugeln und Einschlagkreise entstehen bei allen Rollen
//! aus [`Projectiles`] und `TickHits`.

use crate::{
    balancing::{Balancing, ProjectileSettings, ToolSettings},
    input::{CameraMode, HudLines, InputMode},
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        surface_query::{ContactKind, DepthSurface, outer_radius_world},
    },
    preferences::Preferences,
    session::{
        GameState, LocalPlayer, Players, ReplicateAppExt, RoundSetup, SimSet, TICK_HZ, TickHits,
        types::*,
    },
    tools::thermal,
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{light::NotShadowCaster, math::DVec3, prelude::*};
use flight::Flight;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Schwerkraft auf Lava. Mit 25 m/s reicht ein leicht angehobener Wurf an die 40 m.
const LAVA_GRAVITY: f64 = 14.0;
/// Mehr Geschosse sind nie gleichzeitig unterwegs. Darüber wartet der Schuss.
const MAX_FLYING: usize = 64;
/// So lange rechnet die Darstellung höchstens ohne neuen Stand weiter.
const MAX_EXTRAPOLATION_S: f64 = 0.25;
const IMPACT_S: f32 = 0.7;
const FADE_STEPS: usize = 6;
/// Abstand der Kreise zum Boden gegen Flimmern
const LIFT_M: f64 = 0.15;
const HUD_KEY: &str = "projektil";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Projectile {
    pub id: u32,
    pub key: String,
    pub owner: PlayerId,
    pub pos: DVec3,
    pub velocity: DVec3,
    pub remaining_m: f64,
}

/// Repliziert als "projektile".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Projectiles {
    pub flying: Vec<Projectile>,
    pub next: u32,
}

/// Sekunden bis zum nächsten erlaubten Schuss je Spieler, unabhängig vom Werkzeug.
/// Nur beim Host.
#[derive(Resource, Default)]
struct FireClock(BTreeMap<PlayerId, f64>);

pub struct ProjectilesPlugin;

impl Plugin for ProjectilesPlugin {
    fn build(&self, app: &mut App) {
        app.replicate::<Projectiles>("projektile")
            .init_resource::<FireClock>()
            .init_resource::<StateAge>()
            .add_systems(RoundSetup, reset)
            .add_systems(Startup, create_assets)
            .add_systems(OnEnter(GameState::Playing), spawn_marker)
            .add_systems(OnExit(GameState::Playing), clear_hud)
            .add_systems(FixedUpdate, simulate.in_set(SimSet::Tools))
            .add_systems(
                FixedUpdate,
                (track_age, show_impacts.run_if(in_state(GameState::Playing))).in_set(SimSet::Output),
            )
            .add_systems(
                Update,
                (draw_projectiles, fade_impacts, aim_marker).run_if(in_state(GameState::Playing)),
            );
    }
}

fn reset(mut clock: ResMut<FireClock>, mut age: ResMut<StateAge>) {
    clock.0.clear();
    age.0 = 0;
}

fn gravity(key: &str) -> f64 {
    if key == "lava" { LAVA_GRAVITY } else { 0.0 }
}

/// Reine Rechnung ohne Bevy-Zustand.
mod flight {
    use crate::planet::surface_query::{
        ContactKind, RadialSurface, SurfaceHit as Contact, segment_cast,
    };
    use bevy::math::DVec3;

    /// So weit darf das gemeldete Auge von der Spielerposition abweichen (Laufweg während der Laufzeit).
    const EYE_TOLERANCE_M: f64 = 3.0;
    /// Kein Schuss beginnt im Boden.
    const MIN_HEIGHT_M: f64 = 0.2;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Flight {
        Flying {
            pos: DVec3,
            velocity: DVec3,
            remaining_m: f64,
        },
        /// Einschlagrichtung vom Mittelpunkt
        Hit(DVec3),
        /// Reichweite verbraucht
        Gone,
    }

    /// Fliegt `dt` Sekunden und prüft die ganze Strecke gegen die Kugel.
    pub fn step(
        pos: DVec3,
        velocity: DVec3,
        remaining_m: f64,
        gravity: f64,
        dt: f64,
        radius: f64,
    ) -> Flight {
        if dt <= 0.0 {
            return Flight::Flying {
                pos,
                velocity,
                remaining_m,
            };
        }
        let acceleration = -pos.normalize_or(DVec3::Y) * gravity;
        let way = velocity * dt + acceleration * (0.5 * dt * dt);
        let length = way.length();
        if !(length.is_finite() && length > 0.0) {
            return Flight::Gone;
        }
        let dir = way / length;
        if let Some(distance) = ground_distance(pos, dir, radius)
            && distance <= length.min(remaining_m)
        {
            return Flight::Hit((pos + dir * distance).normalize_or(DVec3::Y));
        }
        if length >= remaining_m {
            return Flight::Gone;
        }
        Flight::Flying {
            pos: pos + way,
            velocity: velocity + acceleration * dt,
            remaining_m: remaining_m - length,
        }
    }

    /// Same deterministic fixed-step flight, but a finite segment intersects
    /// the first actual terrain column or vertical wall. No payout on an
    /// invalid sample or a projectile restored inside solid ice.
    pub fn step_world(
        pos: DVec3,
        velocity: DVec3,
        remaining_m: f64,
        gravity: f64,
        dt: f64,
        radius: f64,
        surface: Option<&impl RadialSurface>,
    ) -> (Flight, Option<Contact>) {
        let Some(surface) = surface else {
            return (step(pos, velocity, remaining_m, gravity, dt, radius), None);
        };
        if !pos.is_finite()
            || !velocity.is_finite()
            || !remaining_m.is_finite()
            || remaining_m <= 0.0
            || !dt.is_finite()
            || !gravity.is_finite()
        {
            return (Flight::Gone, None);
        }
        if dt <= 0.0 {
            return (
                Flight::Flying {
                    pos,
                    velocity,
                    remaining_m,
                },
                None,
            );
        }
        let acceleration = -pos.normalize_or(DVec3::Y) * gravity;
        let way = velocity * dt + acceleration * (0.5 * dt * dt);
        let length = way.length();
        if !length.is_finite() || length <= 0.0 {
            return (Flight::Gone, None);
        }
        let end = pos + way * (length.min(remaining_m) / length);
        match segment_cast(surface, pos, end) {
            Ok(Some(contact)) if contact.kind != ContactKind::StartsInside => {
                return (Flight::Hit(contact.direction), Some(contact));
            }
            Ok(None) => {}
            _ => return (Flight::Gone, None),
        }
        if length >= remaining_m {
            return (Flight::Gone, None);
        }
        (
            Flight::Flying {
                pos: pos + way,
                velocity: velocity + acceleration * dt,
                remaining_m: remaining_m - length,
            },
            None,
        )
    }

    /// Abstand bis zum ersten Schnittpunkt mit der Kugel. `dir` ist ein Einheitsvektor.
    fn ground_distance(pos: DVec3, dir: DVec3, radius: f64) -> Option<f64> {
        let outside = pos.length_squared() - radius * radius;
        if outside <= 0.0 {
            return Some(0.0);
        }
        let approach = -pos.dot(dir);
        let root = approach * approach - outside;
        (approach > 0.0 && root >= 0.0).then(|| outside / (approach + root.sqrt()))
    }

    /// Zeitpunkte der Schüsse ab Tickbeginn. `wait` läuft über Ticks weiter, daher
    /// stimmt die Rate auch, wenn das Intervall kein Vielfaches des Ticks ist.
    pub fn shots(wait: &mut f64, interval: Option<f64>, dt: f64, max: usize) -> Vec<f64> {
        let mut times = Vec::new();
        if let Some(interval) = interval {
            while *wait < dt && times.len() < max {
                times.push(*wait);
                *wait += interval;
            }
        }
        *wait = (*wait - dt).max(0.0);
        times
    }

    /// Abschusspunkt: das gemeldete Auge, sofern es zur Position passt, sonst das berechnete.
    pub fn muzzle(feet: DVec3, eye_height: f64, reported: DVec3, radius: f64) -> DVec3 {
        let eye = feet + feet.normalize_or(DVec3::Y) * eye_height;
        let start = if reported.distance(eye) <= EYE_TOLERANCE_M {
            reported
        } else {
            eye
        };
        let up = start.normalize_or(DVec3::Y);
        up * start.length().max(radius + MIN_HEIGHT_M)
    }

    /// Current surface muzzle. A shifted reported eye may fall inside a
    /// neighboring wall; try the authoritative actual eye instead. Never
    /// teleport an invalid start through a thicker wall to its upper face.
    pub fn muzzle_surface(
        feet: DVec3,
        eye_height: f64,
        reported: DVec3,
        surface: &impl RadialSurface,
    ) -> Option<DVec3> {
        let up = feet.try_normalize()?;
        let eye = feet + up * eye_height;
        let prefer_reported = reported.is_finite() && reported.distance(eye) <= EYE_TOLERANCE_M;
        for start in [if prefer_reported { reported } else { eye }, eye] {
            if !start.is_finite() {
                continue;
            }
            let Some(dir) = start.try_normalize() else {
                continue;
            };
            let Some(outer) = surface.outer_radius_m(dir) else {
                continue;
            };
            if !outer.is_finite() || outer <= 0.0 || start.length() < outer - 1e-7 {
                continue;
            }
            return Some(dir * start.length().max(outer + MIN_HEIGHT_M));
        }
        None
    }

    /// Kreisradius der Trefferfläche.
    pub fn hit_radius(area_m2: f64) -> f64 {
        (area_m2 / std::f64::consts::PI).sqrt()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const R: f64 = 1000.0;
        const DT: f64 = 1.0 / 30.0;

        /// Fliegt bis zum Ende. Liefert Einschlag und Zahl der Schritte.
        fn fly(aim: DVec3, tempo: f64, range: f64, gravity: f64, dt: f64) -> Option<DVec3> {
            let (mut pos, mut velocity, mut left) = (DVec3::Y * (R + 1.7), aim * tempo, range);
            for _ in 0..100_000 {
                match step(pos, velocity, left, gravity, dt, R) {
                    Flight::Flying {
                        pos: p,
                        velocity: v,
                        remaining_m,
                    } => (pos, velocity, left) = (p, v, remaining_m),
                    Flight::Hit(dir) => return Some(dir),
                    Flight::Gone => return None,
                }
            }
            panic!("Geschoss verschwindet nie");
        }

        fn aim(degrees: f64) -> DVec3 {
            let (s, c) = degrees.to_radians().sin_cos();
            DVec3::new(c, s, 0.0)
        }

        fn ground(dir: DVec3) -> f64 {
            dir.x.atan2(dir.y) * R
        }

        struct Wall;
        impl RadialSurface for Wall {
            fn reference_radius_m(&self) -> f64 {
                R
            }
            fn radial_bounds(&self) -> crate::planet::surface_query::RadialBounds {
                crate::planet::surface_query::RadialBounds {
                    min_m: R - 1.0,
                    max_m: R + 1.0,
                }
            }
            fn sample_step_m(&self) -> f64 {
                0.01
            }
            fn outer_radius_m(&self, direction: DVec3) -> Option<f64> {
                Some(if direction.x < 0.0 { R - 1.0 } else { R + 1.0 })
            }
        }

        #[test]
        fn finite_depth_flight_hits_wall_before_reference_sphere_and_respects_range() {
            let wall = Wall;
            let start = DVec3::new(-0.5, R - 0.5, 0.0);
            let velocity = DVec3::X * 60.0;
            let (flight, contact) = step_world(start, velocity, 5.0, 0.0, DT, R, Some(&wall));
            let (Flight::Hit(dir), Some(contact)) = (flight, contact) else {
                panic!("actual wall not hit")
            };
            assert_eq!(contact.kind, ContactKind::Wall);
            assert_eq!(contact.direction, dir);
            assert!((contact.distance_m - 0.5).abs() < 0.001);
            assert!(contact.point.length() < R, "hit below old reference plane");
            assert!(contact.point.x.abs() < 0.001);
            // No ray beyond the configured finite travel range.
            assert_eq!(
                step_world(start, velocity, 0.2, 0.0, DT, R, Some(&wall)),
                (Flight::Gone, None)
            );
            let inside = DVec3::new(0.5, R - 0.5, 0.0);
            assert_eq!(
                step_world(inside, velocity, 5.0, 0.0, DT, R, Some(&wall)),
                (Flight::Gone, None)
            );
        }

        #[test]
        fn actual_muzzle_stays_in_crater_and_rejects_embedded_eye() {
            let wall = Wall;
            let dir = DVec3::new(-0.5, R, 0.0).normalize();
            let feet = dir * (R - 1.0);
            let eye = feet + dir * 0.1;
            // A reported point within pose tolerance but inside the high wall
            // is not a license to spawn at the top or behind that wall.
            let reported_inside = DVec3::new(0.1, R - 0.8, 0.0);
            let muzzle = muzzle_surface(feet, 0.1, reported_inside, &wall).unwrap();
            assert!(muzzle.x < 0.0 && muzzle.length() < R);
            assert!((muzzle.length() - (R - 1.0 + MIN_HEIGHT_M)).abs() < 1e-8);
            let bad_feet = DVec3::new(0.5, R - 0.9, 0.0);
            assert!(muzzle_surface(bad_feet, 0.1, bad_feet, &wall).is_none());
            assert!(eye.distance(reported_inside) < EYE_TOLERANCE_M);
        }

        #[test]
        fn plasma_trifft_gerade_und_unabhaengig_vom_tick() {
            // 45° abwärts aus 1,7 m Höhe trifft nach rund 1,7 m.
            let near = ground(fly(aim(-45.0), 60.0, 60.0, 0.0, DT).unwrap());
            assert!((near - 1.7).abs() < 0.01, "{near}");
            let coarse = fly(aim(-4.0), 60.0, 60.0, 0.0, DT).unwrap();
            let fine = fly(aim(-4.0), 60.0, 60.0, 0.0, 0.001).unwrap();
            assert!((coarse - fine).length() * R < 1e-6);
        }

        #[test]
        fn schnelles_geschoss_fliegt_nicht_durch_die_kugel() {
            // Ein Schritt überspringt den ganzen Planeten.
            let start = DVec3::Y * (R + 1.0);
            let hit = step(start, DVec3::NEG_Y * 1e6, 1e9, 0.0, 1.0, R);
            assert_eq!(hit, Flight::Hit(DVec3::Y));
        }

        #[test]
        fn ausser_reichweite_gibt_es_keinen_treffer() {
            assert_eq!(fly(aim(30.0), 60.0, 60.0, 0.0, DT), None);
            // Bodentreffer erst nach gut 31 m Flugweg.
            assert_eq!(fly(aim(-4.0), 60.0, 30.0, 0.0, DT), None);
            assert!(fly(aim(-4.0), 60.0, 40.0, 0.0, DT).is_some());
        }

        #[test]
        fn lava_fliegt_im_bogen_bis_fast_vierzig_meter() {
            let flat = ground(fly(aim(0.0), 25.0, 40.0, 14.0, DT).unwrap());
            let raised = ground(fly(aim(22.0), 25.0, 40.0, 14.0, DT).unwrap());
            assert!((10.0..15.0).contains(&flat), "{flat}");
            assert!((32.0..40.0).contains(&raised), "{raised}");
        }

        #[test]
        fn rate_stimmt_auch_neben_dem_tickraster() {
            for interval in [0.25, 0.5, 0.07, 0.013, 2.0] {
                let mut wait = 0.0;
                let ticks = 3000;
                let count: usize = (0..ticks)
                    .map(|_| shots(&mut wait, Some(interval), DT, 64).len())
                    .sum();
                let expected = ticks as f64 * DT / interval;
                assert!(
                    (count as f64 - expected).abs() <= 1.0,
                    "{interval}: {count}"
                );
            }
        }

        #[test]
        fn klickspam_schiesst_nicht_schneller() {
            let mut wait = 0.0;
            assert_eq!(shots(&mut wait, Some(0.5), DT, 64), [0.0]);
            let count: usize = (1..300)
                .map(|i| shots(&mut wait, (i % 2 == 0).then_some(0.5), DT, 64).len())
                .sum();
            assert!(count <= 19, "{count}");
        }

        #[test]
        fn fernes_auge_wird_verworfen() {
            let feet = DVec3::Y * R;
            let near = DVec3::new(1.0, R + 1.7, 0.0);
            assert!(muzzle(feet, 1.7, near, R).distance(near) < 1e-9);
            let far = DVec3::X * R;
            assert_eq!(muzzle(feet, 1.7, far, R), DVec3::Y * (R + 1.7));
            assert!(muzzle(feet, 1.7, DVec3::Y * (R - 1.0), R).length() > R);
        }
    }
}

/// Werkzeugdaten, wenn der Schlüssel ein brauchbarer Projektilwerfer ist.
fn launcher<'a>(
    values: &'a Balancing,
    tool: &str,
) -> Option<(&'a ToolSettings, &'a str, &'a ProjectileSettings, f64)> {
    let tool = values.werkzeuge.get(tool)?;
    let key = tool.projektil.as_deref()?;
    let interval = tool.intervall_s.filter(|s| s.is_finite() && *s > 0.0)?;
    Some((tool, key, values.projektile.get(key)?, interval))
}

fn simulate(
    time: Res<Time>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    players: Res<Players>,
    ice: Option<Res<IceWorld>>,
    mut clock: ResMut<FireClock>,
    mut projectiles: ResMut<Projectiles>,
    mut hits: ResMut<TickHits>,
) {
    let dt = time.delta_secs_f64();
    let radius = grid.radius();
    let volume = ice.as_deref().and_then(IceWorld::volume);
    let surface = volume.map(|v| DepthSurface::new(&grid, v));
    let mut impact = |owner: PlayerId, key: &str, center: DVec3| {
        if let Some(settings) = values.projektile.get(key) {
            // Das gespeicherte Projektil entscheidet, nicht das inzwischen
            // gewählte Werkzeug. Keine zusätzliche Wärme aus Flugzeit.
            let thermal = match volume
                .map(|v| thermal::projectile_hit(&values, &v.profile, key))
                .transpose()
            {
                Ok(offer) => offer,
                Err(reason) => {
                    error!("Projektil-Wärmeangebot verworfen: {reason}");
                    return;
                }
            };
            hits.0.push(SurfaceHit {
                cause: Cause::Player(owner),
                shape: HitShape::Disc {
                    center,
                    radius_m: flight::hit_radius(settings.flaeche_m2),
                },
                thermal,
                max_area_m2: None,
            });
        }
    };

    if !projectiles.flying.is_empty() {
        projectiles.flying.retain_mut(|p| {
            match flight::step_world(
                p.pos,
                p.velocity,
                p.remaining_m,
                gravity(&p.key),
                dt,
                radius,
                surface.as_ref(),
            )
            .0
            {
                Flight::Flying {
                    pos,
                    velocity,
                    remaining_m,
                } => {
                    p.pos = pos;
                    p.velocity = velocity;
                    p.remaining_m = remaining_m;
                    true
                }
                Flight::Hit(center) => {
                    impact(p.owner, &p.key, center);
                    false
                }
                Flight::Gone => false,
            }
        });
    }

    for player in &players.0 {
        let aim = player.aim.try_normalize();
        let ready = player.connected && player.using_tool && player.vehicle.is_none();
        let launcher = launcher(&values, &player.tool).filter(|_| ready && aim.is_some());
        let wait = clock.0.entry(player.id).or_default();
        let free = MAX_FLYING.saturating_sub(projectiles.flying.len());
        let times = flight::shots(wait, launcher.map(|l| l.3), dt, free);
        let (Some((tool, key, settings, _)), Some(aim)) = (launcher, aim) else {
            continue;
        };
        let start = match surface.as_ref() {
            Some(surface) => flight::muzzle_surface(
                player.pose.pos,
                values.bewegung.augenhoehe_m,
                player.aim_from,
                surface,
            ),
            None => Some(flight::muzzle(
                player.pose.pos,
                values.bewegung.augenhoehe_m,
                player.aim_from,
                radius,
            )),
        };
        let Some(start) = start else {
            continue;
        };
        for at in times {
            // Der Schuss fällt innerhalb des Ticks und fliegt noch dessen Rest.
            match flight::step_world(
                start,
                aim * settings.tempo_m_pro_s,
                tool.reichweite_m,
                gravity(key),
                dt - at,
                radius,
                surface.as_ref(),
            )
            .0
            {
                Flight::Flying {
                    pos,
                    velocity,
                    remaining_m,
                } => {
                    let id = projectiles.next;
                    projectiles.next = id.wrapping_add(1);
                    projectiles.flying.push(Projectile {
                        id,
                        key: key.into(),
                        owner: player.id,
                        pos,
                        velocity,
                        remaining_m,
                    });
                }
                Flight::Hit(center) => impact(player.id, key, center),
                Flight::Gone => {}
            }
        }
    }
}

/// Ticks seit dem letzten Stand der Geschosse. Beim Gast kommen Stände unregelmäßig.
#[derive(Resource, Default)]
struct StateAge(u32);

fn track_age(projectiles: Res<Projectiles>, mut age: ResMut<StateAge>) {
    age.0 = if projectiles.is_changed() {
        0
    } else {
        age.0.saturating_add(1)
    };
}

struct Style {
    ball_radius_m: f32,
    ball: Handle<StandardMaterial>,
    quiet_ball: Handle<StandardMaterial>,
    /// Von kräftig bis fast durchsichtig
    fade: Vec<Handle<StandardMaterial>>,
    quiet_fade: Vec<Handle<StandardMaterial>>,
}

#[derive(Resource)]
struct ProjectileAssets {
    sphere: Handle<Mesh>,
    disc: Handle<Mesh>,
    ring: Handle<Mesh>,
    /// Lava, Plasma, Plasmaball
    styles: [Style; 3],
}

impl ProjectileAssets {
    fn style(&self, key: &str) -> &Style {
        &self.styles[match key {
            "lava" => 0,
            "plasmaball" => 2,
            _ => 1,
        }]
    }
}

// These slots are renderer-only. Preserve the existing active display count;
// retain at most this many dormant entities between uses.
use crate::fx::pool::{FramePool, Slot};
const IDLE_DISPLAY_SLOTS: usize = 64;

struct ProjectileView {
    id: u32,
    pos: DVec3,
}

struct Impact {
    epoch: u64,
    key: String,
    radius_m: f32,
    age_s: f32,
}

#[derive(Component)]
struct AimMarker;

fn create_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut style = |ball_radius_m: f32, color: LinearRgba| Style {
        ball_radius_m,
        // Werte über 1 leuchten durch das Bloom der Kamera.
        ball: materials.add(StandardMaterial {
            base_color: (color * 5.0).with_alpha(1.0).into(),
            unlit: true,
            ..default()
        }),
        quiet_ball: materials.add(StandardMaterial {
            base_color: color.with_alpha(1.0).into(),
            unlit: true,
            ..default()
        }),
        quiet_fade: (0..FADE_STEPS)
            .map(|i| {
                materials.add(StandardMaterial {
                    base_color: color
                        .with_alpha(0.30 * (1.0 - i as f32 / FADE_STEPS as f32))
                        .into(),
                    unlit: true,
                    alpha_mode: AlphaMode::Blend,
                    cull_mode: None,
                    ..default()
                })
            })
            .collect(),
        fade: (0..FADE_STEPS)
            .map(|i| {
                materials.add(StandardMaterial {
                    base_color: color
                        .with_alpha(0.7 * (1.0 - i as f32 / FADE_STEPS as f32))
                        .into(),
                    unlit: true,
                    alpha_mode: AlphaMode::Blend,
                    cull_mode: None,
                    ..default()
                })
            })
            .collect(),
    };
    let styles = [
        style(0.35, LinearRgba::rgb(1.0, 0.25, 0.02)),
        style(0.18, LinearRgba::rgb(0.05, 0.85, 1.0)),
        style(1.0, LinearRgba::rgb(0.55, 0.1, 1.0)),
    ];
    commands.insert_resource(ProjectileAssets {
        sphere: meshes.add(Sphere::new(1.0)),
        disc: meshes.add(Circle::new(1.0)),
        ring: meshes.add(Annulus::new(0.96, 1.0)),
        styles,
    });
}

/// Kugeln folgen dem extrapolierten Stand. Netzruckler werden kurz ausgeglichen.
fn draw_projectiles(
    mut commands: Commands,
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    age: Res<StateAge>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    projectiles: Res<Projectiles>,
    assets: Res<ProjectileAssets>,
    origin: Res<WorldOrigin>,
    preferences: Option<Res<Preferences>>,
    camera: Single<&Transform, (With<MainCamera>, Without<Slot<ProjectileView>>)>,
    epoch: Res<crate::session::SnapshotEpoch>,
    mut last_epoch: Local<Option<u64>>,
    mut pool: Local<FramePool>,
    mut views: Query<(
        Entity,
        &mut Slot<ProjectileView>,
        &mut AbsolutePosition,
        &mut Visibility,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    // A replacement snapshot can reuse a numeric ID. Never reuse its
    // old interpolated visual history, even while Playing.
    if *last_epoch != Some(epoch.0) {
        *last_epoch = Some(epoch.0);
        for (_, mut slot, _, mut visible, _, _) in &mut views {
            slot.hide(&mut visible);
        }
    }
    pool.begin(usize::MAX);
    for (entity, slot, _, _, _, _) in &views {
        pool.record(entity, slot.idle());
    }
    if projectiles.flying.is_empty() {
        for (entity, mut slot, _, mut visible, _, _) in &mut views {
            if !slot.idle() {
                slot.hide(&mut visible);
                pool.retire(&mut commands, entity, IDLE_DISPLAY_SLOTS);
            }
        }
        pool.trim_idle(&mut commands, IDLE_DISPLAY_SLOTS);
        return;
    }
    let ahead = (age.0 as f64 / TICK_HZ + fixed.overstep().as_secs_f64()).min(MAX_EXTRAPOLATION_S);
    let eye = origin.absolute(camera.translation);
    // Neben der eigenen Kamera würde die Kugel das Bild füllen.
    let visibility = |p: &Projectile, pos: Option<DVec3>| match pos {
        Some(pos) if pos.distance(eye) > 1.0 + 2.0 * assets.style(&p.key).ball_radius_m as f64 => {
            Visibility::Inherited
        }
        _ => Visibility::Hidden,
    };
    let surface = ice
        .as_deref()
        .and_then(IceWorld::volume)
        .map(|v| DepthSurface::new(&grid, v));
    let predict = |p: &Projectile| match flight::step_world(
        p.pos,
        p.velocity,
        p.remaining_m,
        gravity(&p.key),
        ahead,
        grid.radius(),
        surface.as_ref(),
    )
    .0
    {
        Flight::Flying { pos, .. } => Some(pos),
        _ => None,
    };

    let mut shown = HashSet::new();
    let frame = time.delta_secs_f64();
    let reduced = preferences.as_ref().is_some_and(|p| p.reduced_motion);
    for (entity, mut slot, mut absolute, mut visible, mut transform, mut material) in &mut views {
        let Some(view) = slot.0.as_mut() else {
            continue;
        };
        let Some(p) = projectiles.flying.iter().find(|p| p.id == view.id) else {
            slot.hide(&mut visible);
            pool.retire(&mut commands, entity, IDLE_DISPLAY_SLOTS);
            continue;
        };
        shown.insert(p.id);
        let target = predict(p);
        if let Some(target) = target {
            let mut error = view.pos + p.velocity * frame - target;
            if error.length() > 5.0 {
                error = DVec3::ZERO;
            }
            view.pos = target + error * (-12.0 * frame).exp();
            if surface.is_some()
                && !outer_radius_world(&grid, ice.as_deref(), view.pos)
                    .is_some_and(|outer| view.pos.length() > outer)
            {
                // Smoothing is cosmetic and must not visually move a pellet
                // through a confirmed wall/column.
                view.pos = target;
            }
            absolute.0 = view.pos;
        }
        let style = assets.style(&p.key);
        let wanted = if reduced {
            &style.quiet_ball
        } else {
            &style.ball
        };
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
        transform.rotation =
            Quat::from_rotation_arc(Vec3::Z, p.velocity.normalize_or(DVec3::Z).as_vec3());
        let streak = if reduced {
            1.0
        } else if p.key == "plasma" {
            1.6
        } else {
            1.22
        };
        transform.scale = Vec3::new(
            style.ball_radius_m,
            style.ball_radius_m,
            style.ball_radius_m * streak,
        );
        visible.set_if_neq(visibility(p, target.map(|_| view.pos)));
    }
    for p in &projectiles.flying {
        if shown.contains(&p.id) {
            continue;
        }
        let style = assets.style(&p.key);
        let target = predict(p);
        let pos = target.unwrap_or(p.pos);
        pool.take(
            &mut commands,
            (
                Name::new("Geschoss"),
                Slot::active(ProjectileView { id: p.id, pos }),
                AbsolutePosition(pos),
                Mesh3d(assets.sphere.clone()),
                MeshMaterial3d(if reduced {
                    style.quiet_ball.clone()
                } else {
                    style.ball.clone()
                }),
                Transform::from_scale(Vec3::splat(style.ball_radius_m)),
                visibility(p, target),
                NotShadowCaster,
                DespawnOnExit(GameState::Playing),
            ),
        );
    }
    pool.trim_idle(&mut commands, IDLE_DISPLAY_SLOTS);
}

/// Lage eines flachen Kreises knapp über dem Boden.
fn on_ground(dir: DVec3, radius: f64) -> (AbsolutePosition, Quat) {
    (
        AbsolutePosition(dir * (radius + LIFT_M)),
        Quat::from_rotation_arc(Vec3::Z, dir.as_vec3().normalize()),
    )
}

/// Einschläge sind Scheiben eines Spielers mit genau der Fläche eines Projektils.
fn show_impacts(
    mut commands: Commands,
    hits: Res<TickHits>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    assets: Res<ProjectileAssets>,
    preferences: Option<Res<Preferences>>,
    epoch: Res<crate::session::SnapshotEpoch>,
    mut last_epoch: Local<Option<u64>>,
    mut pool: Local<FramePool>,
    mut slots: Query<(Entity, &mut Slot<Impact>, &mut Visibility)>,
) {
    let replaced = last_epoch.is_some() && *last_epoch != Some(epoch.0);
    if *last_epoch != Some(epoch.0) {
        *last_epoch = Some(epoch.0);
        for (_, mut slot, mut visible) in &mut slots {
            slot.hide(&mut visible);
        }
    }
    pool.begin(usize::MAX);
    for (e, slot, _) in &slots {
        pool.record(e, slot.idle());
    }
    if replaced {
        // Old confirmed visual samples cannot survive a replaced snapshot.
        pool.trim_idle(&mut commands, IDLE_DISPLAY_SLOTS);
        return;
    }
    let reduced = preferences.as_ref().is_some_and(|p| p.reduced_motion);
    for hit in &hits.0 {
        if hit.max_area_m2.is_some() {
            continue;
        }
        let (Cause::Player(_), HitShape::Disc { center, radius_m }) = (hit.cause, hit.shape) else {
            continue;
        };
        let Some((key, _)) = values
            .projektile
            .iter()
            .find(|(_, p)| (flight::hit_radius(p.flaeche_m2) - radius_m).abs() < 1e-6 * radius_m)
        else {
            continue;
        };
        // The confirmed hit's direction is replicated even after excavation.
        // Follow the current authoritative column, not the reference sphere.
        let Some(radius) = outer_radius_world(&grid, ice.as_deref(), center) else {
            continue;
        };
        let (position, rotation) = on_ground(center, radius);
        pool.take(
            &mut commands,
            (
                Name::new("Einschlag"),
                Slot::active(Impact {
                    epoch: epoch.0,
                    key: key.clone(),
                    radius_m: radius_m as f32,
                    age_s: 0.0,
                }),
                position,
                Mesh3d(if reduced {
                    assets.ring.clone()
                } else {
                    assets.disc.clone()
                }),
                MeshMaterial3d(if reduced {
                    assets.style(key).quiet_fade[0].clone()
                } else {
                    assets.style(key).fade[0].clone()
                }),
                Transform::from_rotation(rotation).with_scale(Vec3::splat(if reduced {
                    radius_m as f32
                } else {
                    0.2 * radius_m as f32
                })),
                Visibility::Inherited,
                NotShadowCaster,
                DespawnOnExit(GameState::Playing),
            ),
        );
    }
    pool.trim_idle(&mut commands, IDLE_DISPLAY_SLOTS);
}

/// Der Kreis springt schnell auf die echte Trefferfläche auf und verblasst.
fn fade_impacts(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<ProjectileAssets>,
    preferences: Option<Res<Preferences>>,
    epoch: Res<crate::session::SnapshotEpoch>,
    mut pool: Local<FramePool>,
    mut impacts: Query<(
        Entity,
        &mut Slot<Impact>,
        &mut Visibility,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let reduced = preferences.as_ref().is_some_and(|p| p.reduced_motion);
    pool.begin(usize::MAX);
    for (e, slot, _, _, _) in &impacts {
        pool.record(e, slot.idle());
    }
    for (entity, mut slot, mut visible, mut transform, mut material) in &mut impacts {
        let Some(impact) = slot.0.as_mut() else {
            continue;
        };
        if impact.epoch != epoch.0 {
            slot.hide(&mut visible);
            pool.retire(&mut commands, entity, IDLE_DISPLAY_SLOTS);
            continue;
        }
        impact.age_s += time.delta_secs();
        if impact.age_s >= IMPACT_S {
            slot.hide(&mut visible);
            pool.retire(&mut commands, entity, IDLE_DISPLAY_SLOTS);
            continue;
        }
        let growth = if reduced {
            1.0
        } else {
            (0.2 + impact.age_s / 0.12).min(1.0)
        };
        transform.scale = Vec3::splat(impact.radius_m * growth);
        let step = (impact.age_s / IMPACT_S * FADE_STEPS as f32) as usize;
        let style = assets.style(&impact.key);
        let fade = if reduced {
            &style.quiet_fade
        } else {
            &style.fade
        };
        let wanted = &fade[step.min(FADE_STEPS - 1)];
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
    }
}

fn spawn_marker(mut commands: Commands, assets: Res<ProjectileAssets>) {
    commands.spawn((
        Name::new("Zielkreis"),
        AimMarker,
        AbsolutePosition(DVec3::ZERO),
        Mesh3d(assets.ring.clone()),
        MeshMaterial3d(assets.styles[0].fade[0].clone()),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        DespawnOnExit(GameState::Playing),
    ));
}

fn clear_hud(mut hud: ResMut<HudLines>) {
    hud.clear(HUD_KEY);
}

/// Zeigt vorab, wo und wie groß der nächste Schuss einschlägt.
fn aim_marker(
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    input: Res<InputMode>,
    camera_mode: Res<CameraMode>,
    origin: Res<WorldOrigin>,
    assets: Res<ProjectileAssets>,
    mut hud: ResMut<HudLines>,
    camera: Single<&Transform, (With<MainCamera>, Without<AimMarker>)>,
    marker: Single<
        (
            &mut AbsolutePosition,
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        With<AimMarker>,
    >,
) {
    let (mut position, mut transform, mut visible, mut material) = marker.into_inner();
    let launcher = players
        .get(local.0)
        .filter(|p| {
            p.vehicle.is_none() && *input == InputMode::Play && *camera_mode == CameraMode::Walk
        })
        .and_then(|p| launcher(&values, &p.tool));
    let Some((tool, key, settings, _)) = launcher else {
        visible.set_if_neq(Visibility::Hidden);
        if hud.0.contains_key(HUD_KEY) {
            hud.clear(HUD_KEY);
        }
        return;
    };

    let radius = grid.radius();
    let eye = origin.absolute(camera.translation);
    let surface = ice
        .as_deref()
        .and_then(IceWorld::volume)
        .map(|v| DepthSurface::new(&grid, v));
    let start = match surface.as_ref() {
        Some(surface) => players.get(local.0).and_then(|p| {
            flight::muzzle_surface(p.pose.pos, values.bewegung.augenhoehe_m, eye, surface)
        }),
        None => Some(eye),
    };
    let mut target = None;
    if let Some(mut pos) = start {
        let mut velocity = camera.forward().as_dvec3() * settings.tempo_m_pro_s;
        let mut left = tool.reichweite_m;
        for _ in 0..600 {
            let (flight, contact) = flight::step_world(
                pos,
                velocity,
                left,
                gravity(key),
                1.0 / TICK_HZ,
                radius,
                surface.as_ref(),
            );
            match flight {
                Flight::Flying {
                    pos: p,
                    velocity: v,
                    remaining_m,
                } => (pos, velocity, left) = (p, v, remaining_m),
                Flight::Hit(dir) => {
                    target = Some((dir, contact));
                    break;
                }
                Flight::Gone => break,
            }
        }
    }

    // Nur ASCII, damit die Standardschrift sicher alles zeigt.
    let text = if let Some((dir, contact)) = target {
        let hit_radius = flight::hit_radius(settings.flaeche_m2) as f32;
        let (place, rotation, actual) = if let Some(contact) = contact {
            let normal = if contact.kind == ContactKind::Wall {
                crate::tools::use_tool::tangent(dir, eye - contact.point).unwrap_or(dir)
            } else {
                dir
            };
            (
                AbsolutePosition(contact.point + normal * LIFT_M),
                Quat::from_rotation_arc(Vec3::Z, normal.as_vec3().normalize()),
                contact.point,
            )
        } else {
            let (place, rotation) = on_ground(dir, radius);
            (place, rotation, dir * radius)
        };
        position.0 = place.0;
        transform.rotation = rotation;
        transform.scale = Vec3::splat(hit_radius);
        let wanted = &assets.style(key).fade[FADE_STEPS / 2];
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
        visible.set_if_neq(Visibility::Inherited);
        format!("Einschlag in {:.0} m", eye.distance(actual))
    } else {
        visible.set_if_neq(Visibility::Hidden);
        format!("Kein Treffer in Reichweite ({:.0} m)", tool.reichweite_m)
    };
    if hud.0.get(HUD_KEY) != Some(&text) {
        hud.set(HUD_KEY, text);
    }
}

#[cfg(test)]
mod volume_producer_tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    #[test]
    fn impact_uses_launched_projectile_not_current_tool() {
        let values = Balancing::parse(include_str!("../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let ice = thermal::fixture_volume_ice(&values, &grid);
        let up = thermal::fixture_work_direction(&ice, &grid, 24.0);
        let rad = ice.volume().unwrap().outer_radius(&grid, up).unwrap();
        let expected =
            thermal::projectile_hit(&values, &ice.volume().unwrap().profile, "lava").unwrap();
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: up * rad,
                look: -up,
            },
        );
        let p = players.get_mut(PlayerId::HOST).unwrap();
        p.tool = "plasmapistole".into();
        p.using_tool = false;
        let projectile = Projectile {
            id: 0,
            key: "lava".into(),
            owner: PlayerId::HOST,
            pos: up * (rad + 0.20),
            velocity: -up * values.projektile["lava"].tempo_m_pro_s,
            remaining_m: 10.0,
        };
        let mut clock = Time::<()>::default();
        clock.advance_by(std::time::Duration::from_secs_f64(1.0 / TICK_HZ));
        let mut world = World::new();
        world.insert_resource(values);
        world.insert_resource(grid);
        world.insert_resource(ice);
        world.insert_resource(players);
        world.insert_resource(clock);
        world.insert_resource(Projectiles {
            flying: vec![projectile],
            next: 1,
        });
        world.init_resource::<FireClock>();
        world.init_resource::<TickHits>();
        world.run_system_once(simulate).unwrap();
        assert!(world.resource::<Projectiles>().flying.is_empty());
        let hits = &world.resource::<TickHits>().0;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].thermal, Some(expected));
        assert_eq!(hits[0].cause, Cause::Player(PlayerId::HOST));
    }
}

#[cfg(test)]
pub(crate) fn e100_raster_qa_install(app: &mut App) {
    // Launch and finite flight/impact through the ordinary production system.
    app.init_resource::<Projectiles>()
        .init_resource::<FireClock>()
        .add_systems(FixedUpdate, simulate.in_set(SimSet::Tools));
}
