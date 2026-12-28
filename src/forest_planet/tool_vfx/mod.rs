//! Read-only presentation. The owner resolves the first visible surface and
//! advances the economy and audio once. No raycasts or gameplay messages here.
mod library;
mod mount;
pub(crate) mod review;
pub mod strokes;

use crate::{
    Control, Patch, Player, PreviewAssetRoot, preview_economy::ForestEconomy,
    preview_shop::ShopState,
};
use bevy::prelude::*;

pub const IDS: [&str; 14] = [
    "atem",
    "feuerstock",
    "feuerzeug",
    "sturmfeuerzeug",
    "bunsenbrenner",
    "unkrautbrenner",
    "doppel_unkrautbrenner",
    "flammenwerfer",
    "grosser_flammenwerfer",
    "lava_gun",
    "lavawerfer",
    "plasmapistole",
    "plasmagewehr",
    "plasmawerfer",
];

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub enum Aim {
    #[default]
    Idle,
    Free,
    Exposed,
    Blocked,
    Contact(Vec3),
}

/// The first exposed surface still supports the sound of an already
/// burning tool. It can never start a cue or stand in for a thaw receipt.
/// Losing the ray, switching or releasing clears the continuation.
#[derive(Default)]
pub struct LoopContact(Option<(usize, u64)>);
impl LoopContact {
    pub fn valid(&mut self, hot: bool, aim: Aim, id: usize, revision: u64) -> bool {
        let key = (id, revision);
        let continued = aim == Aim::Exposed && self.0 == Some(key);
        if !hot && !continued {
            self.0 = None;
        }
        hot || continued
    }

    pub fn started(&mut self, id: usize, revision: u64, playing: bool) {
        self.0 = playing.then_some((id, revision));
    }

    pub fn advance(&mut self, id: usize, revision: u64) {
        if self.0.is_some_and(|(old, _)| old == id) {
            self.0 = Some((id, revision));
        }
    }
}

#[derive(Resource)]
pub struct MeltBudget(pub usize);

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
enum Quality {
    Off,
    Low,
    Medium,
    High,
}

#[derive(Resource, Default)]
struct Frame {
    id: &'static str,
    eye: Transform,
    end: Option<Vec3>,
    equipped: bool,
    reduced: bool,
    active: bool,
    clearance: f32,
    age: f32,
    opacity: f32,
    width: Option<f32>,
    splash: Option<(Vec3, f32)>,
    previous: Aim,
}

/// Submit clipped partner strokes and existing projectile poses before this set.
#[derive(SystemSet, Debug, Eq, PartialEq, Clone, Copy, Hash)]
pub struct Present;

pub struct ToolVfx;
impl Plugin for ToolVfx {
    fn build(&self, app: &mut App) {
        let unrelated_proof = std::env::var_os("FOREST_PROOF").is_some()
            && std::env::var_os("FOREST_TOOL_REVIEW").is_none()
            && std::env::var_os("FOREST_TOOL_VFX").is_none();
        let quality = match std::env::var("FOREST_TOOL_VFX").as_deref() {
            Ok("off") => Quality::Off,
            Ok("low") => Quality::Low,
            Ok("medium") => Quality::Medium,
            Err(_) if unrelated_proof => Quality::Off,
            Ok("high") | Err(_) => Quality::High,
            _ => panic!("FOREST_TOOL_VFX: expected off, low, medium or high"),
        };
        let reduced = std::env::var("FOREST_TOOL_REDUCED").as_deref() == Ok("1");
        let limit = match quality {
            _ if unrelated_proof => 32, // original E247 contact budget
            _ if reduced => 3,
            Quality::Low => 3,
            Quality::Medium => 6,
            Quality::Off | Quality::High => 9,
        };
        app.insert_resource(MeltBudget(limit))
            .init_resource::<mount::Outlets>();
        review::install(app);
        if unrelated_proof {
            return;
        }
        // Off compares the same hands, view model, contact feedback and
        // camera without adding the paint material, atlas or effect slots.
        app.insert_resource(quality)
            .insert_resource(Frame {
                reduced,
                ..default()
            })
            .add_systems(Startup, mount::setup)
            .add_systems(PostStartup, close_view)
            .add_systems(
                Update,
                (observe, review::samples, mount::pose)
                    .chain()
                    .after(crate::sound)
                    .in_set(Present),
            );
        if quality != Quality::Off {
            app.init_resource::<strokes::Extra>()
                .add_plugins(MaterialPlugin::<library::Paint>::default())
                .add_systems(Startup, strokes::setup)
                .add_systems(Update, strokes::draw.after(mount::pose).in_set(Present));
            if std::env::var("FOREST_TOOL_REVIEW").as_deref() == Ok("depth") {
                app.add_systems(
                    Update,
                    review::depth
                        .after(mount::pose)
                        .before(strokes::draw)
                        .in_set(Present),
                );
            }
        }
    }
}

// While crouched the closest original glove surfaces reach inside the
// standard 10 cm near plane. Keep one world view and its depth buffer.
fn close_view(mut view: Single<&mut Projection, With<Player>>) {
    if let Projection::Perspective(lens) = &mut **view {
        lens.near = 0.04;
        lens.near_clip_plane.w = -lens.near;
    }
}

struct Sample {
    id: &'static str,
    aim: Aim,
    eye: Transform,
    equipped: bool,
    pulse: bool,
    reach: f32,
    width: Option<f32>,
    interval: f32,
}

// The only clock here animates existing paint. Switching, losing visibility
// or invalidating the scene must invalidate every previous source immediately.
impl Frame {
    fn step(&mut self, s: Sample, dt: f32) {
        if self.id != s.id || !s.equipped || !dt.is_finite() || dt < 0. {
            *self = Self {
                reduced: self.reduced,
                ..default()
            };
        }
        if self.previous == Aim::Idle && s.aim != Aim::Idle {
            // Pressing again during release must not paint the previous
            // world target while waiting for the new tool receipt.
            self.end = None;
            self.opacity = 0.;
            self.splash = None;
        }
        if s.aim == Aim::Idle
            && let Some(p) = self.end
        {
            // A releasing flame stays on the moving outlet. Never sweep the
            // old world point back through the camera during the fade.
            let local = self.eye.rotation.inverse() * (p - self.eye.translation);
            self.end = Some(s.eye.transform_point(local));
        }
        self.id = s.id;
        self.eye = s.eye;
        self.equipped = s.equipped;
        self.width = s.width;
        if !s.equipped || s.aim == Aim::Blocked || !dt.is_finite() || dt < 0. {
            self.end = None;
            self.opacity = 0.;
            self.splash = None;
            self.active = false;
            self.previous = Aim::Idle;
            return;
        }

        let impulse = matches!(s.id, "atem" | "feuerstock");
        let free = matches!(s.aim, Aim::Free | Aim::Exposed);
        let new_free = free && self.previous == Aim::Idle;
        let touch = matches!(s.aim, Aim::Contact(_));
        self.age += dt;
        self.splash = self
            .splash
            .and_then(|(p, t)| (t + dt < 0.32).then_some((p, t + dt)));
        if touch
            && s.pulse
            && s.id == "lava_gun"
            && self.splash.is_none()
            && let Aim::Contact(point) = s.aim
        {
            self.splash = Some((point, 0.));
        }
        // Free exhalations and sparks are only decorative. On a hit, an
        // impulse starts on the same receipt as the original audio cue.
        let start = if impulse {
            new_free || (free && self.age >= s.interval) || (touch && s.pulse)
        } else {
            new_free || (touch && s.pulse && !self.active)
        };
        if start {
            self.age = 0.;
        }
        // A held tool first touching fresh snow lights on its receipt,
        // never one fixed economy step before the corresponding cue.
        if free || (touch && (start || self.active)) {
            if !impulse || start || self.active {
                self.end = match s.aim {
                    Aim::Free | Aim::Exposed => Some(s.eye.translation + s.eye.forward() * s.reach),
                    Aim::Contact(p) => Some(p),
                    _ => None,
                };
            }
            self.active = !impulse || start || (self.active && self.age < s.interval.min(0.64));
        } else {
            self.active = false;
        }
        self.previous = s.aim;
        let envelope = if self.active {
            if impulse {
                ((s.interval.min(0.64) - self.age) / 0.15).clamp(0., 1.)
            } else {
                1.
            }
        } else {
            0.
        };
        let speed = if envelope > self.opacity { 18. } else { 8. };
        self.opacity += (envelope - self.opacity).clamp(-dt * speed, dt * speed);
        if self.opacity <= 0. && !self.active {
            self.end = None;
        }
    }
}

fn observe(
    state: Res<Control>,
    shop: Res<ShopState>,
    patch: Res<Patch>,
    economy: Res<ForestEconomy>,
    player: Single<&Transform, With<Player>>,
    time: Res<Time>,
    mut frame: ResMut<Frame>,
) {
    let tool = economy.selected();
    let id = IDS[economy.selected_index()];
    debug_assert_eq!(id, tool.id);
    frame.step(
        Sample {
            id,
            aim: state.tool_aim,
            equipped: !shop.open && state.capture && tool.supported,
            eye: **player,
            pulse: state.tool_receipt,
            reach: tool.reach_m,
            width: tool.width_m,
            interval: tool.pulse_s,
        },
        time.delta_secs(),
    );
    // Bound the view model even between pulses when looking down while
    // crouched. Only the presentation moves. No extra contact query.
    frame.clearance =
        player.translation.y - patch.support(player.translation.x, player.translation.z) - 0.15;
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(id: &'static str, aim: Aim, pulse: bool) -> Sample {
        Sample {
            id,
            aim,
            pulse,
            eye: Transform::IDENTITY,
            equipped: true,
            width: Some(0.2),
            reach: 1.,
            interval: 1.,
        }
    }
    #[test]
    fn dry_surface_can_only_continue_the_current_confirmed_voice() {
        let mut c = LoopContact::default();
        assert!(!c.valid(false, Aim::Exposed, 8, 11));
        assert!(c.valid(true, Aim::Contact(Vec3::Y), 8, 12));
        c.started(8, 12, true);
        c.advance(8, 13);
        assert!(c.valid(false, Aim::Exposed, 8, 13));
        assert!(!c.valid(false, Aim::Exposed, 8, 14));
        c.started(8, 14, true);
        assert!(!c.valid(false, Aim::Exposed, 7, 14));
        for loss in [Aim::Blocked, Aim::Free, Aim::Idle] {
            c.started(8, 14, true);
            assert!(!c.valid(false, loss, 8, 14));
            assert!(!c.valid(false, Aim::Exposed, 8, 14));
        }
    }

    #[test]
    fn quick_repress_drops_the_old_point_before_a_new_receipt() {
        let mut f = Frame::default();
        let hit = Aim::Contact(Vec3::NEG_Z);
        f.step(sample("lava_gun", hit, true), 0.07);
        f.step(sample("lava_gun", Aim::Idle, false), 0.016);
        assert!(f.opacity > 0. && f.splash.is_some());
        let mut next = sample("lava_gun", Aim::Contact(Vec3::X), false);
        next.eye.rotation = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
        f.step(next, 0.016);
        assert!(f.end.is_none() && f.splash.is_none());
        assert_eq!(f.opacity, 0.);
    }

    #[test]
    fn miss_block_stop_switch_and_receipts() {
        let mut f = Frame::default();
        let target = Aim::Contact(-Vec3::Z);
        f.step(sample("atem", target, false), 0.1);
        assert!(f.end.is_none());
        f.step(sample("atem", target, true), 0.1);
        assert!(f.active);
        f.step(sample("feuerstock", target, false), 0.1);
        assert!(!f.active && f.end.is_none());
        f.step(sample("lava_gun", Aim::Free, true), 0.1);
        assert!(f.active && f.splash.is_none());
        f.step(sample("lava_gun", target, true), 0.1);
        assert!(f.splash.is_some());
        f.step(sample("lava_gun", Aim::Blocked, false), 0.01);
        assert!(f.splash.is_none() && f.end.is_none());
        f.step(sample("bunsenbrenner", target, true), 0.1);
        f.step(sample("bunsenbrenner", Aim::Idle, false), 0.04);
        assert!(!f.active && f.opacity > 0. && f.opacity < 1.);
        f.step(sample("bunsenbrenner", Aim::Idle, false), 0.2);
        assert!(f.end.is_none());
    }
}
